//! The features that need the game itself on its client tick, and Pick Block done by the client.
use super::{Game, Screen};
use horizon_client::first_person::Hand;
use horizon_client::items::ItemStack;
use horizon_client::item_data;
use horizon_core::nbt::{Compound, Tag};
use horizon_world::registry::BlockStateId;
use mod_api::{ClientHost, Host};
use mod_tweakermore::flags::{self, held, message, number, on};

/// Once a client tick.
pub(crate) fn tick(game: &mut Game<'_>) {
    sync_tick(game);
    auto_respawn(game);
    server_to_top(game);
    safe_afk(game);
    pistorder_tick(game);
    if game.player.is_none() {
        flags::forget_commands();
    } else {
        flags::highlight(|command, cut| highlight(game, command, cut));
    }
    if let Some(sample) = game.debug_charts.tick_times.latest_sample() {
        flags::mspt_sample(sample);
    }
    for action in flags::take_actions() {
        match action {
            "refreshInventory" => refresh_inventory(game),
            "copyItemDataToClipBoard" => copy_item(game),
            "copySignTextToClipBoard" => copy_sign(game),
            "windowSizeApply" => window_size(game, false),
            "windowSizePinned" if on("windowSizePinned") => window_size(game, true),
            _ => {}
        }
    }
}

/// `autoRespawn.DeathScreenMixin`: on the screen's 20th tick, when its buttons come alive.
fn auto_respawn(game: &mut Game<'_>) {
    static TICKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if game.screen != Screen::Dead {
        TICKS.store(0, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    if TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 == 20 && on("autoRespawn") {
        let _ = game.respawn_player();
    }
}

/// `SafeAfkHelper.onHealthUpdate`.
fn safe_afk(game: &mut Game<'_>) {
    let Some(player) = game.player.as_ref() else {
        flags::HURT.reset();
        return;
    };
    let health = player.health.health();
    let max = player.attribute("minecraft:max_health").unwrap_or(20.0) as f32;
    if !flags::HURT.health_changed(health) || !on("safeAfk") || !flags::HURT.recent() {
        return;
    }
    if max <= 0.0 || f64::from(health) >= number("safeAfkHealthThreshold") {
        return;
    }
    flags::HURT.reset();
    let now = mod_tweakermore::stash::local_time(game, game.unix_millis());
    let line = format!("Received damage at {now}\nHealth remaining: {health:.1} / {max:.1} ({:.0}%)", health / max * 100.0);
    let reason = horizon_client::text::Text::literal(line);
    if game.remote.is_some() {
        let host: &mut dyn ClientHost = &mut *game;
        let _ = host.disconnect(Some(mod_api::Text::literal(reason.plain())));
    } else {
        let _ = game.begin_integrated_disconnect(reason);
    }
}

/// `InventoryRefresher.refresh`: a click the server cannot agree with, so it sends everything again.
fn refresh_inventory(game: &mut Game<'_>) {
    if game.remote.is_some() && game.player.is_some() {
        crate::game::remote::wire::tweakermore_wire::desync(game);
    }
    message("Inventory refreshed".into());
}

/// `ItemDataCopier.copyItemData`: the hovered stack as `/give` takes it, defaults included.
fn copy_item(game: &mut Game<'_>) {
    let host: &dyn ClientHost = &*game;
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else { return };
    let Some(stack) = menu.hovered_slot(host).and_then(|i| menu.slot(host, i).flatten()).filter(|s| s.count() > 0) else { return };
    let name = stack.display_name_plain(host).unwrap_or_default();
    let Ok(stack) = horizon_gameplay::api_values::stack_value(&stack) else { return };
    let mut all = Compound::new();
    if let Some(defaults) = game.pack.item_renderer.models.prototypes.get(&*stack.item).and_then(|p| p.as_object()) {
        for (id, value) in defaults {
            all.insert(id.as_str().into(), horizon_client::scoreboard::json_to_tag(value));
        }
    }
    if let Some(Tag::Compound(own)) = item_data::encode_components(&stack) {
        for (id, value) in own {
            match id.to_string_lossy().strip_prefix('!') {
                Some(removed) => {
                    all.remove(&removed.into());
                }
                None => {
                    all.insert(id, value);
                }
            }
        }
    }
    let parts: Vec<String> = all.iter().map(|(id, v)| format!("{}={}", id.to_string_lossy(), horizon_client::snbt::to_snbt(v))).collect();
    let list = if parts.is_empty() { String::new() } else { format!("[{}]", parts.join(",")) };
    (&*game as &dyn ClientHost).set_clipboard_text(&format!("/give @s {}{list}", stack.item));
    message(format!("Copied data of {name} to clipboard"));
}

/// `ClientSidePickBlockHelper`: whether the pick was done here.
pub(crate) fn pick(game: &mut Game<'_>, block: Option<mod_api::BlockPos>, entity: Option<mod_api::EntityRef>) -> bool {
    if !on("clientSidePickBlock") || !(game.client_pick_target_ok(block, entity) || entity.is_some() && extended(game) == entity) {
        return false;
    }
    let stack = if let Some(entity) = entity {
        game.pick_result_of(entity.id() as i32).or_else(|| special_pick(game, entity))
    } else if let Some(block) = block {
        let pos = [block.x, block.y, block.z];
        let data = game.creative && game.has_control_down();
        game.acting_clone_stack(pos, data).map(|mut stack| {
            if data {
                game.add_block_data(pos, &mut stack);
            }
            with_state(game, pos, stack)
        })
    } else {
        None
    };
    let Some(stack) = stack else { return true };
    if game.remote.is_none() {
        let infinite = game.creative;
        game.pick_into_inventory(&stack, infinite);
        return true;
    }
    let found = game.inventory[..36].iter().position(|s| s.as_ref().is_some_and(|s| s.same_item_same_components(&stack)));
    match found {
        _ if game.creative => {
            game.pick_into_inventory(&stack, true);
            game.send_creative_slots();
        }
        Some(slot) if slot < 9 => {
            game.pick_into_inventory(&stack, false);
        }
        Some(slot) => {
            let menu = game.remote.as_ref().is_some_and(|r| r.menu.as_ref().is_some());
            if game.spectator() || menu {
                return true;
            }
            // The hotbar slot `Inventory.getSuitableHotbarSlot` gives: where the pick would land.
            let before = (game.inventory.clone(), game.selected);
            game.pick_into_inventory(&stack, false);
            let hotbar = game.selected;
            game.inventory = before.0;
            let host: &mut dyn ClientHost = &mut *game;
            if let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) {
                let with = mod_api::SwapWith::Hotbar(hotbar as u8);
                menu.click(host, &[mod_api::MenuClick::Swap { slot, with }]);
            }
        }
        None => {}
    }
    true
}

/// `CreativePickBlockWithStateHelper.storeBlockState`.
fn with_state(game: &Game<'_>, pos: [i32; 3], mut stack: ItemStack) -> ItemStack {
    if !game.creative || !held("creativePickBlockWithState") {
        return stack;
    }
    let id = game.world.block(pos[0], pos[1], pos[2]);
    let Some(state) = game.pack.assets.registry.state(id) else { return stack };
    if game.items().get(&stack.item).and_then(|i| i.block.as_ref()).is_some_and(|b| game.pack.assets.registry.state(*b).is_none_or(|b| b.name != state.name)) {
        return stack;
    }
    let mut properties = Compound::new();
    for (key, value) in state.properties.iter() {
        properties.insert(key.to_string().as_str().into(), Tag::String(value.to_string().as_str().into()));
    }
    let mut all = match item_data::encode_components(&stack) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    all.insert("minecraft:block_state".into(), Tag::Compound(properties));
    (stack.damage, stack.extra) = item_data::decode_components(Some(&Tag::Compound(all)));
    let name = horizon_client::text::Text::translate(&format!("block.{}", state.name.to_string().replace(':', ".")), &[]).plain();
    message(format!("Block state of {name} stored"));
    stack
}

/// `fireworkRocketThrottler.checkCooldown`, when `hand` holds a rocket.
pub(crate) fn throttled(game: &mut Game<'_>, hand: Hand) -> bool {
    if !on("fireworkRocketThrottler") || !game.with_hand(hand, |g| g.held().is_some_and(|s| &*s.item == "minecraft:firework_rocket")) {
        return false;
    }
    let remaining = number("fireworkRocketThrottlerCooldown") - flags::since_rocket();
    if remaining <= 0.0 {
        return false;
    }
    message(format!("Firework rocket usage throttled (CD {remaining:.1}s)"));
    true
}

/// `SignTextCopier.copySignText`: the schematic's sign under the crosshair, else the world's.
fn copy_sign(game: &mut Game<'_>) {
    let mut from = " (schematic)";
    let mut found = mod_tweakermore::schematic::crosshair_sign(&*game).and_then(|(pos, block, tile)| {
        let front = crate::game::client_ambient::tweakermore_native::facing_front_of(game, pos, &block)?;
        let side = horizon_core::nbt::compound_field(&tile, if front { "front_text" } else { "back_text" });
        let lines: Vec<String> = match side {
            Some(Tag::Compound(t)) => match horizon_core::nbt::compound_field(t, "messages") {
                Some(Tag::List(l)) => l.iter().map(|m| horizon_client::component::name_text(&m).plain()).collect(),
                _ => vec![String::new(); 4],
            },
            _ => vec![String::new(); 4],
        };
        Some((block.0, lines.join("\n")))
    });
    if found.is_none() && !game.entity_targeted()
        && let Some(hit) = game.pick()
    {
        let p = hit.pos;
        if let Some(horizon_client::containers::BlockEntity::Sign(sign)) = game.world.block_entities.get(&(p[0], p[1], p[2])) {
            from = "";
            let front = crate::game::client_ambient::tweakermore_native::facing_front(game, p);
            let text = if front { &sign.front } else { &sign.back };
            let id = game.world.block(p[0], p[1], p[2]);
            let name = game.pack.assets.registry.state(id).map(|s| s.name.to_string()).unwrap_or_default();
            found = Some((name, text.lines.join("\n")));
        }
    }
    let Some((block, text)) = found else {
        message("You are not pointing to a sign block".into());
        return;
    };
    let name = horizon_client::text::Text::translate(&format!("block.{}", block.replace(':', ".")), &[]).plain();
    if text.is_empty() {
        message(format!("{name} does not contain any text"));
    } else {
        (&*game as &dyn ClientHost).set_clipboard_text(&text);
        message(format!("Copied texts from {name}{from}"));
    }
}

/// The window's level for `pistorder`.
struct Pistons<'a, 'g>(&'a Game<'g>);

fn direction([x, y, z]: [i32; 3]) -> horizon_core::geometry::Direction {
    horizon_core::geometry::Direction::ALL[match [x, y, z] {
        [0, -1, 0] => 0,
        [0, 1, 0] => 1,
        [0, 0, -1] => 2,
        [0, 0, 1] => 3,
        [-1, 0, 0] => 4,
        _ => 5,
    }]
}

impl Pistons<'_, '_> {
    fn id(&self, pos: [i32; 3]) -> BlockStateId {
        self.0.world.block(pos[0], pos[1], pos[2])
    }
    fn named(&self, state: u32, name: &str) -> bool {
        self.0.pack.assets.registry.state(BlockStateId(state)).is_some_and(|s| *s.name.to_string() == *name)
    }
    fn piston(&self, pos: [i32; 3]) -> Option<mod_tweakermore::pistorder::Piston> {
        let id = self.id(pos);
        let state = self.0.pack.assets.registry.state(id)?;
        let sticky = match &*state.name.to_string() {
            "minecraft:piston" => false,
            "minecraft:sticky_piston" => true,
            _ => return None,
        };
        let facing = match &*state.properties.get("facing")?.to_string() {
            "down" => [0, -1, 0],
            "up" => [0, 1, 0],
            "north" => [0, 0, -1],
            "south" => [0, 0, 1],
            "west" => [-1, 0, 0],
            _ => [1, 0, 0],
        };
        let extended = state.properties.get("extended").is_some_and(|v| v.to_string() == "true");
        Some(mod_tweakermore::pistorder::Piston { pos, state: id.0, facing, sticky, extended })
    }
}

impl mod_tweakermore::pistorder::Level for Pistons<'_, '_> {
    fn state(&self, pos: [i32; 3]) -> Option<u32> {
        let id = self.id(pos);
        (!self.0.res.behaviours().is_air(id)).then(|| id.0)
    }
    fn pushable(&self, state: Option<u32>, pos: [i32; 3], d: [i32; 3], destroy: bool, connection: [i32; 3]) -> bool {
        use horizon_world::level::PushReaction;
        let game = self.0;
        let (min, max) = (game.world.shape.min_y, game.world.shape.max_y() - 1);
        if pos[1] < min || pos[1] > max || !game.border.contains(f64::from(pos[0]), f64::from(pos[2])) {
            return false;
        }
        let Some(state) = state else { return true };
        if d[1] < 0 && pos[1] == min || d[1] > 0 && pos[1] == max {
            return false;
        }
        let id = BlockStateId(state);
        let b = game.res.behaviours();
        if let Some(p) = self.piston(pos).filter(|p| p.state == state) {
            if p.extended {
                return false;
            }
        } else {
            if b.facts(id).hardness == -1.0 {
                return false;
            }
            match b.piston_reaction(id) {
                PushReaction::Immoveable => return false,
                PushReaction::Popped => return destroy,
                PushReaction::Push if direction(d) != direction(connection) => return false,
                _ => {}
            }
        }
        b.facts(id).flags & horizon_world::level::data::state_flags::BLOCK_ENTITY == 0
    }
    fn slime(&self, state: u32) -> bool {
        self.named(state, "minecraft:slime_block")
    }
    fn honey(&self, state: u32) -> bool {
        self.named(state, "minecraft:honey_block")
    }
    fn popped(&self, state: u32) -> bool {
        let id = BlockStateId(state);
        self.0.res.behaviours().piston_reaction(id) == horizon_world::level::PushReaction::Popped
    }
}

fn pistorder_tick(game: &Game<'_>) {
    let Some(player) = game.player.as_ref() else { return };
    let world = game.native_lifecycle.epoch().map_or(0, |e| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{e:?}").hash(&mut h);
        h.finish()
    });
    let at = player.position;
    mod_tweakermore::pistorder::tick(&Pistons(game), world, [at.x, at.y, at.z], &|p| game.world.loaded(p[0], p[2]));
}

/// `tkmPistorder_onPlayerRightClickBlock`: whether the click ends with a swing.
pub(crate) fn piston_click(game: &mut Game<'_>, hand: Hand) -> bool {
    if hand != Hand::Main || !on("pistorder") || game.spectator() || game.stack_in(game.selected).is_some() {
        return false;
    }
    let sneaking = crate::game::client_ambient::tweakermore_native::sneaking(game);
    let Some(hit) = game.pick().filter(|_| !sneaking) else { return false };
    let level = Pistons(game);
    let Some(piston) = level.piston(hit.pos) else { return false };
    if !mod_tweakermore::pistorder::click(&level, piston) || !on("pistorderSwingHand") {
        return false;
    }
    game.swing_hand(Hand::Main, horizon_client::first_person::SwingAnimation::DEFAULT);
    true
}

/// `shulkerBoxTooltipHints` and `tadpoleBucketTooltipHints`, on a finished tooltip.
pub(crate) fn tooltip(game: &Game<'_>, stack: &ItemStack, lines: &mut Vec<(horizon_client::text::Text, u32)>) {
    use horizon_client::text::Text;
    const GRAY: u32 = 0xAA_AAAA;
    if lines.is_empty() {
        return;
    }
    if &*stack.item == "minecraft:tadpole_bucket" && on("tadpoleBucketGrowthLeftTime") {
        let age = match stack.data().and_then(|d| d.other("minecraft:bucket_entity_data")).and_then(|t| t.get("Age")) {
            Some(Tag::Int(age)) => *age,
            _ => 0,
        };
        let seconds = ((24000 - age).max(0) + 19) / 20;
        beside_name(game, lines, Text::colored(format!("{}:{:02}", seconds / 60, seconds % 60), GRAY));
    }
    if !stack.item.ends_with("shulker_box") {
        return;
    }
    let Some(data) = stack.data().filter(|d| !d.container.is_empty()) else { return };
    let mut slots: Vec<&(u8, ItemStack)> = data.container.iter().collect();
    slots.sort_by_key(|(slot, _)| *slot);
    let (enchantments, potions) = (on("shulkerBoxTooltipEnchantmentHint"), on("shulkerBoxTooltipPotionInfoHint"));
    if enchantments || potions {
        let translate = |key: &str| Some(Text::translate(key, &[]).plain()).filter(|t| t != key);
        let shown = horizon_client::item_tooltip::container_lines(stack, &|s| game.stack_hover_name(s), &translate);
        let first = lines.iter().position(|(text, _)| Some(text.plain()) == shown.first().cloned());
        if let Some(first) = first {
            for (i, (_, inner)) in slots.iter().take(5).enumerate() {
                let Some(line) = lines.get_mut(first + i) else { break };
                let mut hints = Vec::new();
                if enchantments {
                    let stored = inner.stored_enchantments();
                    let levels = if stored.is_empty() { inner.enchantments() } else { stored };
                    let list = game.active_enchantment_definitions().tooltip(levels);
                    hints.push(list.into_iter().map(|(t, curse)| Text::colored(t, if curse { 0xFF_5555 } else { GRAY })).collect::<Vec<_>>());
                }
                let ratio = match &*inner.item {
                    "minecraft:lingering_potion" => 0.25,
                    "minecraft:tipped_arrow" => 0.125,
                    "minecraft:potion" | "minecraft:splash_potion" => 1.0,
                    _ => 0.0,
                };
                if potions && ratio > 0.0 {
                    let rate = game.clock.rate();
                    let list = horizon_client::brewing::tooltip(inner, ratio, rate, &translate);
                    let color = |c| match c {
                        horizon_client::brewing::Category::Beneficial => 0x55_55FF,
                        horizon_client::brewing::Category::Harmful => 0xFF_5555,
                        horizon_client::brewing::Category::Neutral => GRAY,
                    };
                    hints.push(list.into_iter().map(|(t, c)| Text::colored(t, color(c))).collect());
                }
                for hint in hints {
                    if let Some(text) = segments(game, hint) {
                        line.0 = line.0.clone().append(text);
                    }
                }
            }
        }
    }
    if on("shulkerBoxTooltipFillLevelHint") {
        let ratio = slots.iter().map(|(_, s)| f64::from(s.count) / f64::from(game.max_stack(s))).sum::<f64>() / 27.0;
        let color = if ratio >= 1.0 { 0x00_AA00 } else { GRAY };
        beside_name(game, lines, Text::colored(format!("{:.2}%", 100.0 * ratio), color));
    }
}

fn width(game: &Game<'_>, text: &str) -> f32 {
    horizon_client::hud::HudBatch::text_width(&game.gui.atlas, text)
}

/// `AbstractHintBuilder.buildSegments`.
fn segments(game: &Game<'_>, texts: Vec<horizon_client::text::Text>) -> Option<horizon_client::text::Text> {
    use horizon_client::text::Text;
    let amount = texts.len();
    if amount == 0 {
        return None;
    }
    let limit = number("shulkerBoxTooltipHintLengthLimit") as f32;
    let mut out = Text::colored(" | ", 0x55_5555);
    let mut done = 0;
    for (i, text) in texts.into_iter().enumerate() {
        if i > 0 && width(game, &(out.plain() + &text.plain())) > limit {
            break;
        }
        out = out.append(text);
        if i < amount - 1 {
            out = out.append(Text::colored(", ", 0xAA_AAAA));
        }
        done = i + 1;
    }
    if done < amount {
        out = out.append(Text::colored(format!("... {}x", amount - done), 0xAA_AAAA));
    }
    Some(out)
}

/// `applyFillLevelHint`: a text behind the name, moved right to the tooltip's widest line.
fn beside_name(game: &Game<'_>, lines: &mut [(horizon_client::text::Text, u32)], text: horizon_client::text::Text) {
    let widest = lines.iter().map(|(t, _)| width(game, &t.plain())).fold(0.0, f32::max);
    let own = width(game, &lines[0].0.plain()) + width(game, &text.plain());
    let mut spaces = 1;
    while own + width(game, &" ".repeat(spaces + 1)) <= widest {
        spaces += 1;
    }
    let name = std::mem::replace(&mut lines[0].0, horizon_client::text::Text::literal(""));
    lines[0].0 = name.append(horizon_client::text::Text::literal(" ".repeat(spaces))).append(text);
}

/// `WindowSizeHelper`, in the screen coordinates GLFW uses.
fn window_size(game: &Game<'_>, pinned: bool) {
    let Some(window) = &game.window else { return };
    if window.fullscreen().is_some() {
        if !pinned {
            message("\u{a7}6Cannot perform window resize in full screen".into());
        }
        return;
    }
    let want = [number("windowSizeWidth"), number("windowSizeHeight")].map(|v| v.max(1.0));
    let now = window.inner_size().to_logical::<f64>(window.scale_factor());
    if !pinned || now.width.round() != want[0] || now.height.round() != want[1] {
        let _ = window.request_inner_size(winit::dpi::LogicalSize::new(want[0], want[1]));
    }
}

/// `CommandSuggestions.formatText` of the parsed `command` over `cut`, with formatting codes.
fn highlight(game: &Game<'_>, command: &str, cut: &str) -> String {
    let start = usize::from(command.starts_with('/'));
    let parse = crate::game::chat::chat_tree(&game.remote).parse_at(command, start, &game.ui.registries);
    let mut out = String::new();
    let mut done = 0;
    for (i, arg) in parse.context.last_child().args.iter().enumerate() {
        if arg.range.0 >= cut.len() {
            break;
        }
        let end = arg.range.1.min(cut.len());
        if end > 0 {
            out += &format!("\u{a7}7{}\u{a7}{}{}", &cut[done..arg.range.0], ['b', 'e', 'a', 'd', '6'][i % 5], &cut[arg.range.0..end]);
            done = end;
        }
    }
    if parse.can_read() && parse.cursor < cut.len() {
        out += &format!("\u{a7}7{}\u{a7}c{}", &cut[done..parse.cursor], &cut[parse.cursor..]);
        done = cut.len();
    }
    out + "\u{a7}7" + &cut[done..]
}

/// `MoveConnectedServerEntryToTopHelper.onJoinWorld`: once a connection has its player.
fn server_to_top(game: &Game<'_>) {
    use horizon_protocol::servers;
    static JOINED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let here = game.remote.is_some() && game.player.is_some();
    // `SignEditRejectionTracker` and `SignPlacementTracker` forget everything with the level or when their option changes.
    static LEVEL: std::sync::Mutex<Option<(bool, mod_api::DimensionKey, bool, bool)>> = std::sync::Mutex::new(None);
    let level = Some((here, game.dim.key(), on("disableSignGuiOnPlacement"), on("signEditingRequireHotkey")));
    if std::mem::replace(&mut *LEVEL.lock().unwrap(), level) != level {
        flags::REJECTED_SIGNS.clear();
        flags::PLACED_SIGNS.clear();
    }
    if JOINED.swap(here, std::sync::atomic::Ordering::Relaxed) || !here || !on("moveConnectedServerEntryToTop") {
        return;
    }
    let (Some(remote), Some(name), Ok(dir)) = (&game.remote, &game.server_packs.server_name, std::env::current_dir()) else {
        return;
    };
    let file = horizon_client::multiplayer::servers_file(&dir.join("saves"));
    let _guard = servers::lock();
    let (mut shown, hidden) = servers::load_all(&file);
    let at = shown.iter().position(|e| e.name == *name && e.ip == remote.session.address);
    if let Some(at) = at.filter(|at| *at > 0) {
        shown[..=at].rotate_right(1);
        let _ = servers::save_all(&file, &shown, &hidden);
    }
}

/// `getExtendedEntityHitResult$TKM`: the nearest entity of any kind on the view line, before any block.
pub(crate) fn extended(game: &Game<'_>) -> Option<mod_api::EntityRef> {
    if !on("clientEntityTargetingSelectAll") {
        return None;
    }
    let (eye, dir) = game.aim()?;
    let reach = game.entity_interaction_range();
    let host: &dyn ClientHost = game;
    let level = host.client_session().client_level()?;
    let own = host.camera_entity().map(|e| e.id());
    let (low, high) = (eye.map(|c| c - reach - 2.0), eye.map(|c| c + reach + 2.0));
    let hit = |e: &mod_api::EntityRef| {
        let id = e.id();
        if Some(id) == own || game.same_camera_vehicle_chain(id) {
            return None;
        }
        let [mut min, mut max] = e.bounding_box(host)?;
        let kind = e.kind(host).map(|k| k.id(host)).unwrap_or_default();
        // `AbstractHurtingProjectile.getPickRadius`.
        if matches!(kind.as_str(), "minecraft:fireball" | "minecraft:small_fireball" | "minecraft:dragon_fireball" | "minecraft:wither_skull" | "minecraft:wind_charge" | "minecraft:breeze_wind_charge") {
            (min, max) = (min.map(|c| c - 1.0), max.map(|c| c + 1.0));
        }
        let (mut near, mut far) = (0.0f64, reach);
        for i in 0..3 {
            if dir[i].abs() < 1e-9 {
                if eye[i] < min[i] || eye[i] > max[i] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((min[i] - eye[i]) / dir[i], (max[i] - eye[i]) / dir[i]);
            (near, far) = (near.max(a.min(b)), far.min(a.max(b)));
        }
        (near <= far).then_some(near)
    };
    let found = level.entities_in(host, low, high).unwrap_or_default().into_iter().filter_map(|e| hit(&e).map(|d| (d, e)));
    found.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| game.before_block(*d)).map(|(_, e)| e)
}

pub(crate) fn extended_target(game: &Game<'_>) -> Option<(u32, String, [f64; 3])> {
    let entity = extended(game)?;
    let host: &dyn ClientHost = game;
    let kind = entity.kind(host)?.id(host);
    Some((entity.id(), kind, entity.position(host)?))
}

pub(crate) fn extended_uuid(game: &Game<'_>) -> Option<String> {
    let id = extended(game)?.id();
    game.persist.uuids.get(&id).copied().map(horizon_client::save::uuid_text)
}

/// `EntityItemPickHelper.pickItem`.
fn special_pick(game: &Game<'_>, entity: mod_api::EntityRef) -> Option<ItemStack> {
    if !on("clientEntityTargetingSelectAll") {
        return None;
    }
    let host: &dyn ClientHost = game;
    let id = entity.id();
    match entity.kind(host)?.id(host).as_str() {
        "minecraft:item" => game.dropped.iter().find(|e| e.id == id).map(|e| e.stack.clone()),
        "minecraft:experience_orb" => Some(ItemStack::new("minecraft:experience_bottle", 1)),
        "minecraft:falling_block" => {
            let state = game.falling.iter().find(|f| f.id == id)?.state;
            let name = game.pack.assets.registry.state(state)?.name.to_string();
            game.items().get(&name).map(|_| ItemStack::new(&name, 1))
        }
        _ => None,
    }
}

/// `SpectatorTeleportCommand`: true when the line was this command, whatever came of it.
pub(crate) fn spectator_teleport(game: &mut Game<'_>, command: &str) -> bool {
    use horizon_client::command::{CommandError, Reader, args::{Arg, ArgType}};
    use horizon_client::text::Text;
    if !on("spectatorTeleportCommand") {
        return false;
    }
    let prefix = flags::string("spectatorTeleportCommandPrefix");
    if !command.strip_prefix(&*prefix).is_some_and(|rest| rest.starts_with(' ') && rest.len() > 1) {
        return false;
    }
    let mut reader = Reader::new(command);
    reader.cursor = prefix.len() + 1;
    let parsed = ArgType::Entity { single: true, players: false }.parse(&mut reader, &game.ui.registries);
    let selector = match parsed {
        Ok(Arg::Entity(_)) if reader.can_read() => {
            game.syntax_failure(&CommandError::tr_at("command.expected.separator", &[], &reader), command);
            return true;
        }
        Ok(Arg::Entity(selector)) => selector,
        Ok(_) => return true,
        Err(error) => {
            game.syntax_failure(&error, command);
            return true;
        }
    };
    let Some(uuid) = selected_uuid(game, &selector) else {
        let what = if selector.player_name.is_some() { "player" } else { "entity" };
        game.command_failure(Text::translate(&format!("argument.entity.notfound.{what}"), &[]));
        return true;
    };
    if !game.spectator() {
        game.command_failure(Text::literal("You need to be in spectator mode to use this command"));
        return true;
    }
    let host: &mut dyn ClientHost = game;
    host.send_spectator_teleport([(uuid >> 64) as u64, uuid as u64]);
    true
}

/// `FreecamTeleportCommand`: true when the line was this command, whatever came of it.
pub(crate) fn freecam_teleport(game: &mut Game<'_>, command: &str) -> bool {
    use horizon_client::command::{CommandError, Reader, args::{Arg, ArgType, Coordinates}};
    use horizon_client::text::Text;
    if !on("freecamTeleportCommand") {
        return false;
    }
    let prefix = flags::string("freecamTeleportCommandPrefix");
    if !command.strip_prefix(&*prefix).is_some_and(|rest| rest.starts_with(' ') && rest.len() > 1) {
        return false;
    }
    let mut reader = Reader::new(command);
    reader.cursor = prefix.len() + 1;
    let start = reader.cursor;
    let location = match (ArgType::Vec3 { center: true }).parse(&mut reader, &game.ui.registries) {
        Ok(Arg::Coords(Coordinates::World(at))) if !reader.can_read() => Some(at),
        _ => None,
    };
    let mut selector = None;
    if location.is_none() {
        reader.cursor = start;
        selector = match (ArgType::Entity { single: true, players: false }).parse(&mut reader, &game.ui.registries) {
            Ok(Arg::Entity(selector)) if !reader.can_read() => Some(selector),
            Ok(_) => None,
            Err(_) => {
                reader.cursor = start;
                None
            }
        };
        if selector.is_none() {
            // Neither argument takes the line: Brigadier's `dispatcherUnknownArgument`.
            game.syntax_failure(&CommandError::tr_at("command.unknown.argument", &[], &reader), command);
            return true;
        }
    }
    let Some(from) = ::mod_tweakermore::link::free_camera(&*game) else {
        game.command_failure(Text::literal("You need to enable tweakeroo's freecam to use this command"));
        return true;
    };
    let to = match (location, selector) {
        (Some(at), _) => Some([at[0].get(from[0]), at[1].get(from[1]), at[2].get(from[2])]),
        (None, Some(selector)) => {
            let to = selected_place(game, &selector, from);
            if to.is_none() {
                let what = if selector.player_name.is_some() { "player" } else { "entity" };
                game.command_failure(Text::translate(&format!("argument.entity.notfound.{what}"), &[]));
            }
            to
        }
        (None, None) => None,
    };
    if let Some(to) = to {
        ::mod_tweakermore::link::move_free_camera(&*game, to);
    }
    true
}

/// `EntitySelectorHack.getSingleEntity`: where that entity stands.
fn selected_place(game: &mut Game<'_>, s: &horizon_client::command::args::Selector, from: [f64; 3]) -> Option<[f64; 3]> {
    if s.player_name.is_none() && s.uuid.is_none() {
        return selected(game, s, from).first().map(|f| f.2);
    }
    let tab = game.remote_tab_players().map_or_else(Vec::new, |(players, _, _)| players);
    let host: &dyn ClientHost = game;
    let level = host.client_session().client_level()?;
    level.entities_in(host, [-3.2e7, -4096.0, -3.2e7], [3.2e7, 4096.0, 3.2e7]).unwrap_or_default().into_iter().find_map(|e| {
        let player = e.kind(host).is_some_and(|k| k.id(host) == "minecraft:player");
        let name = e.name(host).unwrap_or_default();
        let fits = match &s.player_name {
            Some(wanted) => player && name.eq_ignore_ascii_case(wanted),
            None => {
                let listed = tab.iter().find(|p| player && p.name == name).map(|p| p.uuid);
                listed.or_else(|| game.persist.uuids.get(&e.id()).map(|u| u.iter().fold(0u128, |a, i| (a << 32) | u128::from(*i as u32)))) == s.uuid
            }
        };
        fits.then(|| e.position(host)).flatten()
    })
}

/// `EntitySelectorHack.getSingleEntityUuid`, over what the client knows.
fn selected_uuid(game: &mut Game<'_>, s: &horizon_client::command::args::Selector) -> Option<u128> {
    let tab = game.remote_tab_players().map_or_else(Vec::new, |(players, _, _)| players);
    if let Some(name) = &s.player_name {
        return tab.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| p.uuid);
    }
    if s.uuid.is_some() {
        return s.uuid;
    }
    let host: &dyn ClientHost = game;
    let from = host.local_player()?.entity().position(host)?;
    selected(game, s, from).into_iter().find_map(|f| f.1)
}

/// The selector's entities, in its order: distance, UUID and place.
fn selected(game: &mut Game<'_>, s: &horizon_client::command::args::Selector, from: [f64; 3]) -> Vec<(f64, Option<u128>, [f64; 3])> {
    use horizon_client::command::args::Sort;
    let tab = game.remote_tab_players().map_or_else(Vec::new, |(players, _, _)| players);
    // What the client has no data for never matches.
    if !(s.scores.is_empty() && s.nbt.is_empty() && s.predicates.is_empty() && s.advancements.is_empty() && s.x_rotation.is_none() && s.y_rotation.is_none() && s.level.is_none()) || s.tags.iter().any(|(_, not)| !not) {
        return Vec::new();
    }
    let host: &dyn ClientHost = game;
    let Some(me) = host.local_player().map(|p| p.entity()) else { return Vec::new() };
    let origin: [f64; 3] = std::array::from_fn(|i| s.pos[i].unwrap_or(from[i]));
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let all = if s.is_self() { vec![me] } else { level.entities_in(host, [-3.2e7, -4096.0, -3.2e7], [3.2e7, 4096.0, 3.2e7]).unwrap_or_default() };
    let mut found: Vec<(f64, Option<u128>, [f64; 3])> = Vec::new();
    for e in all {
        let (Some(kind), Some(at), Some([min, max])) = (e.kind(host).map(|k| k.id(host)), e.position(host), e.bounding_box(host)) else { continue };
        let player = kind == "minecraft:player";
        if !player && !s.include_entities && !s.is_self() {
            continue;
        }
        let name = e.name(host).unwrap_or_default();
        let info = tab.iter().find(|p| player && p.name == name);
        let typed = |want: &str| match want.strip_prefix('#') {
            Some(tag) => game.entity_tag_matches(tag, &kind),
            None => want == kind,
        };
        let d2: f64 = (0..3).map(|i| (at[i] - origin[i]).powi(2)).sum();
        let mode = |want: &str| info.is_some_and(|p| ["survival", "creative", "adventure", "spectator"].get(p.game_mode as usize) == Some(&want));
        let within = s.delta.iter().all(Option::is_none)
            || (0..3).all(|i| {
                let d = s.delta[i].unwrap_or(0.0);
                let (low, high) = (origin[i] + d.min(0.0), origin[i] + d.max(0.0) + 1.0);
                min[i] < high && max[i] > low
            });
        let team = |want: &str| game.score.board.teams.iter().find(|t| t.players.iter().any(|p| *p == name)).map_or(want.is_empty(), |t| t.name == want);
        let ok = s.types.iter().all(|(w, not)| typed(w) != *not)
            && s.names.iter().all(|(w, not)| (*w == name) != *not)
            && s.gamemodes.iter().all(|(w, not)| info.is_some() && mode(w) != *not)
            && s.teams.iter().all(|(w, not)| team(w) != *not)
            && s.distance.is_none_or(|(lo, hi)| lo.is_none_or(|l| d2 >= l * l) && hi.is_none_or(|h| d2 <= h * h))
            && within;
        if !ok {
            continue;
        }
        let uuid = info.map(|p| p.uuid).or_else(|| game.persist.uuids.get(&e.id()).map(|u| u.iter().fold(0u128, |a, i| (a << 32) | u128::from(*i as u32))));
        found.push((d2, uuid, at));
    }
    match s.sort {
        Sort::Nearest => found.sort_by(|a, b| a.0.total_cmp(&b.0)),
        Sort::Furthest => found.sort_by(|a, b| b.0.total_cmp(&a.0)),
        Sort::Random if !found.is_empty() => {
            let i = (flags::random() * found.len() as f64) as usize % found.len();
            found.swap(0, i);
        }
        _ => {}
    }
    found
}

/// serverDataSyncer's way to the game.
struct Sync<'g, 'a>(&'g mut Game<'a>);
impl mod_tweakermore::syncer::Native for Sync<'_, '_> {
    fn send(&mut self, transaction: i32, of: mod_tweakermore::syncer::Of) {
        use horizon_protocol::packets::play::{BlockEntityTagQuery, EntityTagQuery, Serverbound};
        use mod_tweakermore::syncer::Of;
        self.0.send(match of {
            Of::Block(pos) => Serverbound::BlockEntityTagQuery(BlockEntityTagQuery { transaction, pos }),
            Of::Entity(entity) => Serverbound::EntityTagQuery(EntityTagQuery { transaction, entity }),
        });
    }
    fn block(&self, [x, y, z]: [i32; 3]) -> String {
        let state = self.0.state_string(self.0.world.block(x, y, z));
        state.split('[').next().unwrap_or_default().to_string()
    }
    fn load(&mut self, pos: [i32; 3], data: &Compound) {
        let mut data = data.clone();
        for (k, v) in ["x", "y", "z"].into_iter().zip(pos) {
            data.insert(k.into(), Tag::Int(v));
        }
        // The answer has no type (`saveWithoutMetadata`): it goes into the block entity the client has.
        if !data.contains_key(&"id".into()) {
            let Some(Tag::Compound(own)) = self.0.block_entity_nbt(pos) else { return };
            let Some(id) = own.get(&"id".into()) else { return };
            data.insert("id".into(), id.clone());
        }
        let block = self.block(pos);
        if let Some((key, mut e)) = horizon_client::save::decode_block_entity_for_block(&Tag::Compound(data), &block) {
            e.clean_stacks(&self.0.items().component_defaults);
            self.0.world.block_entities.insert(key, e);
        }
    }
    fn other_half(&self, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
        let state = |p: [i32; 3]| self.0.state_string(self.0.world.block(p[0], p[1], p[2]));
        let of = |s: &str, key: &str| s.split(['[', ',', ']']).find_map(|p| p.strip_prefix(key)?.strip_prefix('=').map(str::to_string));
        let name = |s: &str| s.split('[').next().unwrap_or_default().to_string();
        let own = state([x, y, z]);
        let (kind, facing) = (of(&own, "type")?, of(&own, "facing")?);
        if !name(&own).ends_with("chest") || kind == "single" {
            return None;
        }
        let ahead = match facing.as_str() {
            "north" => [0, -1],
            "south" => [0, 1],
            "west" => [-1, 0],
            _ => [1, 0],
        };
        let side = if kind == "left" { [-ahead[1], ahead[0]] } else { [ahead[1], -ahead[0]] };
        let at = [x + side[0], y, z + side[1]];
        let other = state(at);
        let theirs = of(&other, "type")?;
        (name(&own) == name(&other) && theirs != "single" && theirs != kind && of(&other, "facing")? == facing).then_some(at)
    }
}
fn sync_tick(game: &mut Game<'_>) {
    let allowed = on("serverDataSyncer") && game.player.is_some() && game.remote.is_some() && game.ui.registries.permission >= 2;
    let dimension = if game.player.is_some() { let host: &dyn ClientHost = game; host.dimension().to_string() } else { String::new() };
    mod_tweakermore::syncer::tick(&mut Sync(game), allowed, &dimension);
}

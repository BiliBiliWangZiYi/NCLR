//! The game's side of `schematic.rs`.
use super::Game;
use horizon_client::first_person::Hand;
use horizon_client::hud::HudBatch;
use horizon_client::items::ItemStack as GameStack;
use horizon_client::{block_entity_item, item_data};
use horizon_core::nbt as gnbt;
use horizon_world::level::classes::Class;
use mod_api::{ClientHost, ItemStack};
use mod_tweakermore::schematic::{Click, Clicks};

/// The use click of one hand.
pub(crate) fn refuses(game: &mut Game<'_>, hand: Hand) -> bool {
    if game.remote.is_some() {
        sign_click(game, hand);
    }
    if !["schematicProPlace", "autoPickSchematicBlock", "schematicBlockPlacementRestriction"].iter().any(|o| mod_tweakermore::flags::on(o)) {
        return false;
    }
    let Some(hit) = game.pick() else { return false };
    let click = Click { pos: hit.pos, side: hit.face, at: hit.point, offhand: hand != Hand::Main, sneaking: sneaking(game) };
    mod_tweakermore::schematic::refuses(&mut Here(game), click)
}

struct Here<'a, 'g>(&'a mut Game<'g>);

fn patch(stack: &mut GameStack, patch: gnbt::Compound) {
    if patch.is_empty() {
        return;
    }
    let mut all = match item_data::encode_components(stack) {
        Some(gnbt::Tag::Compound(c)) => c,
        _ => gnbt::Compound::new(),
    };
    all.extend(patch);
    (stack.damage, stack.extra) = item_data::decode_components(Some(&gnbt::Tag::Compound(all)));
}

/// The items `getCloneItemStack` gives that the block's own item is not.
fn clone_name(name: &str) -> Option<&'static str> {
    Some(match name.strip_prefix("minecraft:")? {
        "pumpkin_stem" | "attached_pumpkin_stem" => "minecraft:pumpkin_seeds",
        "melon_stem" | "attached_melon_stem" => "minecraft:melon_seeds",
        "wheat" => "minecraft:wheat_seeds",
        "carrots" => "minecraft:carrot",
        "potatoes" => "minecraft:potato",
        "beetroots" => "minecraft:beetroot_seeds",
        "torchflower_crop" => "minecraft:torchflower_seeds",
        "bamboo_sapling" => "minecraft:bamboo",
        "sweet_berry_bush" => "minecraft:sweet_berries",
        "cave_vines" | "cave_vines_plant" => "minecraft:glow_berries",
        "big_dripleaf_stem" => "minecraft:big_dripleaf",
        "kelp_plant" => "minecraft:kelp",
        "tall_seagrass" => "minecraft:seagrass",
        "twisting_vines_plant" => "minecraft:twisting_vines",
        "weeping_vines_plant" => "minecraft:weeping_vines",
        n if n == "candle_cake" || n.ends_with("_candle_cake") => "minecraft:cake",
        _ => return None,
    })
}

impl Clicks for Here<'_, '_> {
    fn host(&self) -> &dyn ClientHost {
        &*self.0
    }
    fn host_mut(&mut self) -> &mut dyn ClientHost {
        &mut *self.0
    }
    fn placed(&mut self, click: Click, item: &ItemStack) -> Option<(String, Vec<(String, String)>)> {
        let item = item.item().id(&*self.0).to_string();
        let face = horizon_core::geometry::Direction::ALL[match click.side {
            [0, -1, 0] => 0,
            [0, 1, 0] => 1,
            [0, 0, -1] => 2,
            [0, 0, 1] => 3,
            [-1, 0, 0] => 4,
            _ => 5,
        }];
        let input = horizon_world::level::PlaceContext {
            clicked_pos: horizon_core::position::BlockPos::new(click.pos[0], click.pos[1], click.pos[2]),
            face,
            hit: horizon_core::geometry::Vec3::new(click.at[0], click.at[1], click.at[2]),
            inside: false,
            source: horizon_world::level::PlacementSource::Player { yaw: self.0.yaw, pitch: self.0.pitch, sneaking: click.sneaking },
            item: item.clone(),
            can_use_game_master_blocks: self.0.can_use_game_master_blocks(),
        };
        let state = self.0.with_level_dry(|behaviours, live, _| {
            let block = behaviours.item_binding(&item)?.block;
            let mut dry = crate::game::remote::dry_level::DryLevel::new(live);
            behaviours.state_for_placement(&mut dry, &mut horizon_world::level::Ticks::default(), block, &input)
        })?;
        let state = self.0.pack.assets.registry.state(state)?;
        Some((state.name.to_string(), state.properties.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()))
    }
    fn clone_item(&self, block: &str, props: &[(String, String)], tile: Option<&mod_api::Compound>) -> Option<ItemStack> {
        use horizon_gameplay::api_values::TryIntoApi;
        let registry = self.0.pack.assets.registry;
        let mut id = registry.default_state(block)?;
        for (key, value) in props {
            if let Some(next) = crate::game::native_hooks::with_property(registry, id, key, value) {
                id = next;
            }
        }
        let facts = self.0.res.facts().get(id);
        let behaviours = self.0.res.behaviours();
        let data = behaviours.data(id);
        let potted = data.is(Class::FlowerPot).then_some(data.link).flatten().map(|b| behaviours.block_data(b).item.to_string()).filter(|i| i != "minecraft:air");
        let item = potted.unwrap_or_else(|| clone_name(block).map_or_else(|| facts.pick_item.to_string(), str::to_string));
        if item == "minecraft:air" {
            return None;
        }
        let mut stack = GameStack::new(&item, 1);
        let mut add = gnbt::Compound::new();
        for (kind, prop) in [("copper_golem_statue", "copper_golem_pose"), ("minecraft:light", "level")] {
            if block.ends_with(kind)
                && let Some((_, v)) = props.iter().find(|(k, _)| k == prop)
            {
                add.insert("minecraft:block_state".into(), gnbt::Tag::compound([(prop, gnbt::Tag::String(v.as_str().into()))]));
            }
        }
        let pot = block == "minecraft:decorated_pot";
        if (pot || block.ends_with("banner") || block.ends_with("copper_golem_statue"))
            && let Some(t) = tile
        {
            let mut picked = block_entity_item::pick(&gnbt::Tag::Compound(t.clone()));
            if pot {
                picked.retain(|k, _| *k == gnbt::JavaString::from("minecraft:pot_decorations"));
            }
            add.extend(picked);
        }
        patch(&mut stack, add);
        stack.try_into_api().ok()
    }
    fn with_tile(&self, stack: &ItemStack, tile: &mod_api::Compound) -> ItemStack {
        use horizon_gameplay::api_values::TryIntoApi;
        let Ok(mut s) = horizon_gameplay::api_values::stack_value(stack) else { return stack.clone() };
        patch(&mut s, block_entity_item::pick(&gnbt::Tag::Compound(tile.clone())));
        s.try_into_api().unwrap_or_else(|_| stack.clone())
    }
    fn put_in_slot(&mut self, slot: usize, stack: &ItemStack) {
        if let Ok(s) = horizon_gameplay::api_values::stack_value(stack) {
            *self.0.stack_in_mut(slot) = Some(s);
            self.0.send_creative_slots();
        }
    }
}

pub(crate) fn sneaking(game: &Game<'_>) -> bool {
    if game.remote.is_some() { game.remote_shift_down() } else { game.keys.held(crate::game::Mapping::Sneak) }
}

/// The trackers of signEditingRequireHotkey and disableSignGuiOnPlacement.
fn sign_click(game: &mut Game<'_>, hand: Hand) {
    use mod_tweakermore::flags::{PLACED_SIGNS, REJECTED_SIGNS, held, on};
    let (hotkey, placement) = (on("signEditingRequireHotkey"), on("disableSignGuiOnPlacement"));
    if !hotkey && !placement || !game.may_build() {
        return;
    }
    let Some(hit) = game.pick() else { return };
    let item = game.with_hand(hand, |g| g.held().map(|s| s.item.to_string())).unwrap_or_default();
    let both_empty = game.stack_in(game.selected).is_none() && game.offhand.is_none();
    let sign = |game: &Game<'_>, p: [i32; 3]| match game.world.block_entities.get(&(p[0], p[1], p[2])) {
        Some(horizon_client::containers::BlockEntity::Sign(s)) => Some(s.waxed),
        _ => None,
    };
    if let Some(waxed) = sign(game, hit.pos)
        && (!sneaking(game) || both_empty)
    {
        let applicator = item.ends_with("_dye") || ["minecraft:honeycomb", "minecraft:glow_ink_sac", "minecraft:ink_sac"].contains(&&*item);
        if hotkey && !waxed && !applicator && !held("signEditingRequireHotkey") {
            let front = facing_front(game, hit.pos);
            REJECTED_SIGNS.record(hit.pos, front);
        }
        return;
    }
    if placement && item.ends_with("_sign") {
        // The block clicked if the sign replaces it, else the one beside.
        for p in [hit.pos, std::array::from_fn(|i| hit.pos[i] + hit.face[i])] {
            if sign(game, p).is_none() {
                PLACED_SIGNS.record(p, true);
            }
        }
    }
}

/// `SignBlockEntity.getSlotPlayerIsFacing`, as `Game::facing_sign_front`.
pub(crate) fn facing_front(game: &Game<'_>, pos: [i32; 3]) -> bool {
    let id = game.world.block(pos[0], pos[1], pos[2]);
    facing(game, pos, id)
}

/// The same for a block that is not in the world; `None` when it is no sign.
pub(crate) fn facing_front_of(game: &Game<'_>, pos: [i32; 3], block: &(String, Vec<(String, String)>)) -> Option<bool> {
    let registry = game.pack.assets.registry;
    let mut id = registry.default_state(&block.0)?;
    for (key, value) in &block.1 {
        if let Some(next) = crate::game::native_hooks::with_property(registry, id, key, value) {
            id = next;
        }
    }
    game.res.facts().get(id).sign_form()?;
    Some(facing(game, pos, id))
}

fn facing(game: &Game<'_>, pos: [i32; 3], id: horizon_world::registry::BlockStateId) -> bool {
    let Some(player) = game.player.as_ref() else { return true };
    let Some(state) = game.pack.assets.registry.state(id) else { return true };
    let form = game.res.facts().get(id).sign_form();
    let prop = |key: &str| state.properties.get(key).map(|v| v.to_string());
    let y_rot = if form.is_some_and(|f| f.wall) {
        match prop("facing").as_deref() {
            Some("west") => 90.0,
            Some("north") => 180.0,
            Some("east") => 270.0,
            _ => 0.0,
        }
    } else {
        prop("rotation").and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.0) * 22.5
    };
    let centre = if form.is_some_and(|f| f.wall && !f.hanging) {
        match y_rot as i32 {
            90 => (0.9375, 0.5),
            180 => (0.5, 0.9375),
            270 => (0.0625, 0.5),
            _ => (0.5, 0.0625),
        }
    } else {
        (0.5, 0.5)
    };
    let xd = player.position.x - (f64::from(pos[0]) + centre.0);
    let zd = player.position.z - (f64::from(pos[2]) + centre.1);
    let diff = ((zd.atan2(xd).to_degrees() - 90.0) as f32 - y_rot).rem_euclid(360.0);
    diff.min(360.0 - diff) <= 90.0
}

/// The buttons the two options add to the sign editor: which, the text, the place.
pub(crate) fn sign_buttons(w: f32, h: f32) -> Vec<(usize, String, [f32; 4])> {
    use mod_tweakermore::flags::on;
    let (x, y) = ((w.ceil() / 2.0).floor(), (h.ceil() / 4.0).floor() + 120.0);
    let cancel = on("signEditScreenCancelButton");
    let mut out = Vec::new();
    if cancel {
        out.push((0, crate::game::screen_info::tr("gui.cancel", &[]), [x - 100.0, y + 25.0, 200.0, 20.0]));
    }
    if on("signEditScreenClearAllButton") {
        out.push((1, "\u{d7}".into(), [x + 105.0, if cancel { y } else { y + 24.0 }, 20.0, 20.0]));
    }
    out
}

pub(crate) fn draw_sign_buttons(game: &Game<'_>, batch: &mut HudBatch) {
    let atlas = &game.gui.atlas;
    let (mx, my) = game.cursor.pixel();
    for (i, text, r) in sign_buttons(batch.width, batch.height) {
        horizon_client::widgets::record(&text, r, true);
        horizon_client::widgets::target(r);
        let hovered = mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        let sprite = if hovered { "gui/sprites/widget/button_highlighted" } else { "gui/sprites/widget/button" };
        horizon_client::ui::nine_slice(batch, atlas, sprite, r[0], r[1], r[2], r[3], u32::MAX);
        let w = HudBatch::text_width(atlas, &text);
        batch.text(atlas, &text, r[0] + r[2] / 2.0 - (w / 2.0).floor(), r[1] + 6.0, u32::MAX, true);
        if hovered && i == 1 {
            horizon_client::ui::tooltip(batch, atlas, &["Clear sign messages".into()], (mx, my));
        }
    }
}

//! `impl/features/schematicProPlace`: picking the block the schematic wants, and refusing clicks
//! that would place something else. Both need Litematica.
use mod_api::{ClientHost, ItemStack};

/// A click on a block (`BlockHitResult` and the hand).
#[derive(Clone, Copy)]
pub struct Click {
    pub pos: [i32; 3],
    /// The side's normal.
    pub side: [i32; 3],
    pub at: [f64; 3],
    pub offhand: bool,
    pub sneaking: bool,
}

/// What the game's own code does here (`mixin/native.rs`).
pub trait Clicks {
    fn host(&self) -> &dyn ClientHost;
    fn host_mut(&mut self) -> &mut dyn ClientHost;
    /// `BlockItem.getPlacementState` of the item for this click: the block and its properties.
    fn placed(&mut self, click: Click, item: &ItemStack) -> Option<(String, Vec<(String, String)>)>;
    /// `BlockState.getCloneItemStack`.
    fn clone_item(&self, block: &str, props: &[(String, String)], tile: Option<&mod_api::Compound>) -> Option<ItemStack>;
    /// `BlockUtils.setStackNbt`.
    fn with_tile(&self, stack: &ItemStack, tile: &mod_api::Compound) -> ItemStack;
    /// The creative inventory's slot change, sent to the server.
    fn put_in_slot(&mut self, slot: usize, stack: &ItemStack);
}

/// `ProPlaceImpl.handleRightClick`: whether the click fails.
#[allow(unused_variables, unused_mut)]
pub fn refuses(game: &mut dyn Clicks, click: Click) -> bool {
    let mut refused = false;
    #[cfg(feature = "litematica")]
    if installed(game.host()) {
        refused = linked::right_click(game, click);
    }
    refused
}

/// An open container: its slots, those of the player's inventory and the screen's title.
pub struct Container<'a> {
    pub menu: mod_api::MenuRef,
    pub slots: Vec<usize>,
    pub player: Vec<usize>,
    pub title: &'a str,
}

/// `ContainerMaterialListItemCollector.process`; without Litematica nothing is done.
#[allow(unused_variables)]
pub fn collect(host: &mut dyn ClientHost, container: &Container<'_>) -> bool {
    #[cfg(feature = "litematica")]
    if installed(host) {
        linked::collect(host, container);
        return true;
    }
    false
}

/// `lmAutoRefreshMaterialList` and `lmKeepMaterialListCrossDimension`, once a client tick.
#[allow(unused_variables)]
pub fn tick(host: &dyn ClientHost) {
    #[cfg(feature = "litematica")]
    if installed(host) {
        linked::tick(host);
    }
}

/// A schematic's block, its properties and its block entity.
pub type SchematicBlock = ([i32; 3], (String, Vec<(String, String)>), mod_api::Compound);

/// The schematic sign under the crosshair, while Litematica renders.
#[allow(unused_variables)]
pub fn crosshair_sign(host: &dyn ClientHost) -> Option<SchematicBlock> {
    #[cfg(feature = "litematica")]
    if installed(host) {
        return linked::crosshair_sign(host);
    }
    None
}

#[cfg(feature = "litematica")]
fn installed(host: &dyn ClientHost) -> bool {
    mod_api::prelude::LevelsHost::is_loaded(host, "litematica")
}

#[cfg(feature = "litematica")]
mod linked {
    use super::{Click, Clicks};
    use crate::flags::{self, on};
    use litematica::cfg::Get;
    use litematica::options::{generic as g, visuals};
    use litematica::pos::{Dir, P};
    use litematica::st::St;
    use litematica::{app, easy, pick, st, trace};
    use mod_api::{ClientHost, ItemStack};

    pub fn right_click(game: &mut dyn Clicks, click: Click) -> bool {
        if g::EASY_PLACE_MODE.on() || !st::ready() {
            return false;
        }
        let pro = on("schematicProPlace");
        if pro || on("autoPickSchematicBlock") {
            pick_block(game, click);
        }
        (pro || on("schematicBlockPlacementRestriction")) && !can_place(game, click)
    }

    fn held(host: &dyn ClientHost, offhand: bool) -> Option<ItemStack> {
        pick::held(host, offhand)
    }

    fn client(host: &dyn ClientHost, p: P) -> St {
        host.client_session().client_level().map_or(st::AIR, |l| trace::client_state(host, l, p))
    }

    /// `BlockPlaceContext.getClickedPos`.
    fn clicked_pos(host: &dyn ClientHost, click: Click) -> P {
        let side = Dir::ALL.into_iter().find(|d| d.vec() == click.side).unwrap_or(Dir::Up);
        let to = litematica::native_api::Click { pos: click.pos, side, at: click.at };
        let state = client(host, click.pos);
        let item = held(host, click.offhand).map(|s| s.item());
        if litematica::native_api::can_be_replaced(host, state, state, to, item, click.sneaking) {
            click.pos
        } else {
            std::array::from_fn(|i| click.pos[i] + click.side[i])
        }
    }

    /// `ProPlaceUtils.getItemForState`, through `MaterialCache.getRequiredBuildItemForState`.
    fn item_for(game: &dyn Clicks, state: St, p: P) -> Option<ItemStack> {
        let host = game.host();
        let one = |id: &str| pick::stack_of(host, id, 1);
        let stack = match state.id() {
            "air" | "cave_air" | "void_air" | "piston_head" | "moving_piston" | "nether_portal" | "end_portal" | "end_gateway" => None,
            "bubble_column" => one("minecraft:water_bucket"),
            "farmland" => one("minecraft:dirt"),
            "brown_mushroom_block" | "red_mushroom_block" => one(state.name()),
            l @ ("lava" | "water") => {
                if state.int("level") == 0 { one(&format!("minecraft:{l}_bucket")) } else { None }
            }
            _ if state.get("half") == Some("upper") => None,
            _ if state.get("part") == Some("head") && state.has("occupied") => None,
            _ => {
                let tile = app::lock().manager.world.tile(p).map(|t| t.to_game());
                game.clone_item(state.name(), &props(state), tile.as_ref())
            }
        };
        stack.map(|s| sized(state, s))
    }
    /// `LitematicaUtils.getSchematicWorldCrosshairTargetPos`.
    pub fn crosshair_sign(host: &dyn ClientHost) -> Option<super::SchematicBlock> {
        if !visuals::ENABLE_RENDERING.on() {
            return None;
        }
        let view = trace::View::of(host)?;
        let app = app::lock();
        let pos = match trace::generic(host, &app, &view, 10.0, true, litematica::options::info_overlays::INFO_OVERLAYS_TARGET_FLUIDS.on(), None)? {
            trace::Target::Schematic(h) | trace::Target::Vanilla(h) => h.pos,
            _ => return None,
        };
        let state = app.manager.world.get(pos);
        let tile = app.manager.world.tile(pos)?.to_game();
        state.id().ends_with("sign").then(|| (pos, (state.name().to_string(), props(state)), tile))
    }

    /// `Block.getDescriptionId`: a wall torch, sign, banner or head is named like the standing one.
    fn description_id(name: &str) -> String {
        const WALL: [&str; 6] = ["wall_torch", "_wall_sign", "_wall_hanging_sign", "_wall_banner", "_wall_skull", "_wall_head"];
        let wall = name.starts_with("minecraft:") && WALL.iter().any(|e| name.ends_with(e));
        let name = if wall { name.replace("wall_", "") } else { name.to_string() };
        format!("block.{}", name.replace([':', '/'], "."))
    }

    fn props(s: St) -> Vec<(String, String)> {
        s.info().props.iter().filter_map(|(n, _)| Some((n.to_string(), s.get(n)?.to_string()))).collect()
    }
    /// `MaterialCache.overrideStackSize`.
    fn sized(s: St, mut stack: ItemStack) -> ItemStack {
        let id = s.id();
        let n = if s.get("type") == Some("double") && id.ends_with("slab") {
            2
        } else if id == "snow" {
            s.int("layers")
        } else if id == "turtle_egg" {
            s.int("eggs")
        } else if id == "sea_pickle" {
            s.int("pickles")
        } else if s.has("candles") {
            s.int("candles")
        } else if matches!(id, "glow_lichen" | "sculk_vein" | "resin_clump") {
            ["down", "up", "north", "south", "west", "east"].into_iter().filter(|d| s.flag(d)).count() as i32
        } else {
            1
        };
        if n > 1 {
            let _ = stack.set_count(n as u32);
        }
        stack
    }

    /// `SchematicBlockPicker.doSchematicWorldPickBlock`.
    fn pick_block(game: &mut dyn Clicks, click: Click) {
        if !visuals::ENABLE_RENDERING.on() || !visuals::ENABLE_SCHEMATIC_RENDERING.on() {
            return;
        }
        let p = clicked_pos(game.host(), click);
        let state = {
            let a = app::lock();
            if !a.range.has(p) {
                return;
            }
            a.manager.world.get(p)
        };
        let Some(stack) = item_for(game, state, p) else { return };
        let already = !pick::ctrl_down() && held(game.host(), false).is_some_and(|h| same(&h, &stack));
        if !already {
            from_schematic(game, stack, p);
        }
    }
    fn same(a: &ItemStack, b: &ItemStack) -> bool {
        a.same_item(b) && a.same_components(b)
    }

    /// Litematica's `InventoryUtils.schematicWorldPickBlock`.
    fn from_schematic(game: &mut dyn Clicks, mut stack: ItemStack, p: P) {
        let inv = pick::inventory(game.host());
        if pick::creative(game.host()) {
            let tile = app::lock().manager.world.tile(p).map(|t| t.to_game());
            if let Some(t) = tile.filter(|_| pick::ctrl_down())
                && client(game.host(), p).is_air()
            {
                stack = game.with_tile(&stack, &t);
            }
            to_hand(game, pick::find_slot(&inv, &stack), &stack);
            if let (Some(slot), Some(h)) = (game.host().local_selected_slot(), held(game.host(), false)) {
                game.put_in_slot(slot as usize, &h);
            }
            return;
        }
        let selected = game.host().local_selected_slot().map(usize::from);
        match pick::find_slot(&inv, &stack) {
            Some(s) if selected != Some(s) => to_hand(game, Some(s), &stack),
            None if g::PICK_BLOCK_SHULKERS.on() => {
                let holds = |i: &usize| inv[*i].as_ref().is_some_and(|b| pick::box_holds(game.host(), b, &stack));
                let boxed = (9..inv.len()).chain(0..9.min(inv.len())).find(holds);
                if let Some(b) = boxed.and_then(|i| inv[i].clone()) {
                    to_hand(game, pick::find_slot(&inv, &b), &b);
                }
            }
            _ => {}
        }
    }

    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn pick_slots() -> Vec<usize> {
        let mut out = vec![];
        for n in g::PICK_BLOCKABLE_SLOTS.s().split(',').filter_map(|p| p.parse::<i32>().ok()) {
            let n = n - 1;
            if (0..9).contains(&n) && !out.contains(&(n as usize)) {
                out.push(n as usize);
            }
        }
        out
    }
    fn can_pick_to(host: &dyn ClientHost, inv: &[Option<ItemStack>], slot: usize) -> bool {
        let Some(s) = inv.get(slot).and_then(|s| s.as_ref()) else { return true };
        let id = s.item().id(host).to_string();
        let tool = ["_pickaxe", "_axe", "_hoe", "_shovel"].iter().any(|t| id.ends_with(t))
            || (id.ends_with("shears") && host.item_default_component(s.item(), "minecraft:tool").is_some());
        !(g::PICK_BLOCK_AVOID_DAMAGEABLE.on() && mod_api::ItemResource::of(s).damageable(host)) && !(g::PICK_BLOCK_AVOID_TOOLS.on() && tool)
    }
    /// `getPickBlockTargetSlot`.
    fn target_slot(host: &dyn ClientHost, inv: &[Option<ItemStack>], slots: &[usize]) -> Option<usize> {
        use std::sync::atomic::Ordering::Relaxed;
        let now = host.local_selected_slot()? as usize;
        if slots.contains(&now) && can_pick_to(host, inv, now) {
            return Some(now);
        }
        for _ in 0..slots.len() {
            let n = NEXT.load(Relaxed) % slots.len();
            NEXT.store((n + 1) % slots.len(), Relaxed);
            if can_pick_to(host, inv, slots[n]) {
                return Some(slots[n]);
            }
        }
        None
    }
    /// `setPickedItemToHand`.
    fn to_hand(game: &mut dyn Clicks, source: Option<usize>, stack: &ItemStack) {
        if let Some(s) = source.filter(|s| *s < 9) {
            let _ = game.host_mut().select_hotbar_slot(s as u8);
            return;
        }
        let slots = pick_slots();
        if slots.is_empty() {
            return litematica::msg::warn(litematica::lang::tr("litematica.message.warn.pickblock.no_valid_slots_configured", &[]));
        }
        let inv = pick::inventory(game.host());
        let empty = slots.iter().copied().find(|s| inv.get(*s).is_some_and(|s| s.is_none()));
        let Some(slot) = empty.or_else(|| target_slot(game.host(), &inv, &slots)) else {
            return litematica::msg::warn(litematica::lang::tr("litematica.message.warn.pickblock.no_suitable_slot_found", &[]));
        };
        let _ = game.host_mut().select_hotbar_slot(slot as u8);
        if pick::creative(game.host()) {
            game.put_in_slot(slot, stack);
        } else if !inv.get(slot).and_then(|s| s.as_ref()).is_some_and(|h| h.same_item(stack)) {
            // malilib's `swapItemToMainHand`: from the last menu slot.
            let like = |s: &ItemStack| {
                let (mut a, mut b) = (s.clone(), stack.clone());
                a.clear_damage();
                b.clear_damage();
                same(&a, &b)
            };
            let from = (0..9).rev().chain((9..inv.len()).rev()).find(|i| inv[*i].as_ref().is_some_and(like));
            if let Some(i) = from.filter(|i| *i != slot) {
                game.host_mut().swap_inventory_slots(i as u8, slot as u8);
            }
        }
        easy::picked_now();
    }

    // ---- PlacementRestrictor

    /// The kinds of refusal `schematicBlockPlacementRestrictionHint` tells of.
    #[derive(PartialEq, PartialOrd)]
    enum Hint {
        NotPossible,
        NotAllowed,
        WrongItem,
    }
    fn info(kind: Hint, text: String) -> bool {
        let shown = match &*flags::string("schematicBlockPlacementRestrictionHint") {
            "operation_not_allowed" => kind >= Hint::NotAllowed,
            "wrong_item_only" => kind == Hint::WrongItem,
            "never" => false,
            _ => true,
        };
        if shown {
            flags::message(text);
        }
        false
    }

    /// `PlacementRestrictor.canDoBlockPlacement`.
    fn can_place(game: &mut dyn Clicks, click: Click) -> bool {
        let margin = flags::number("schematicBlockPlacementRestrictionMargin") as i32;
        let p = clicked_pos(game.host(), click);
        let (state, clicked, inside) = {
            let a = app::lock();
            if !easy::near_regions(&a, p, margin) {
                return true;
            }
            let axis = p[a.range.axis as usize];
            if axis + margin < a.range.lo() || axis - margin > a.range.hi() {
                return true;
            }
            (a.manager.world.get(p), a.manager.world.get(click.pos), a.range.has(p))
        };
        match interaction(game.host(), click, clicked) {
            Interaction::None => {}
            Interaction::Good => return true,
            Interaction::Bad(why) => return info(Hint::NotAllowed, format!("Block interaction not allowed ({why})")),
        }
        let host = game.host();
        let stack = item_for(game, state, p);
        let using = held(host, false).or_else(|| held(host, true));
        let using_id = using.as_ref().map_or_else(|| "minecraft:air".to_string(), |s| s.item().id(host).to_string());
        if flags::list("schematicBlockPlacementRestrictionItemWhitelist").iter().any(|e| *e == using_id || format!("minecraft:{e}") == using_id) {
            return true;
        }
        if !inside {
            return info(Hint::NotPossible, "Block placement not allowed (outside the layer)".into());
        }
        let name = || host.translate(&description_id(state.name())).unwrap_or_else(|| state.name().to_string());
        let using_block = using.as_ref().and_then(|s| pick::item_block(host, s));
        // The living coral of the dead one wanted; ice where water is.
        let loose_item = using_block.is_some_and(|b| {
            loose(state, b) || !strict() && dead_coral(state) && living_coral(b) && dead_item(host, b).is_some_and(|d| stack.as_ref().is_some_and(|s| s.item() == d))
        });
        if !loose_item {
            let Some(stack) = &stack else {
                return info(Hint::NotPossible, if state.is_air() { "Block placement not allowed (is air)".into() } else { format!("No item for {}", name()) });
            };
            if !using.as_ref().is_some_and(|u| u.same_item(stack)) {
                return info(Hint::WrongItem, format!("Require {}", host.hover_name(stack)));
            }
        }
        let Some(using) = using.filter(|_| using_block.is_some()) else { return true };
        let Some((block, props)) = game.placed(click, &using) else { return true };
        let Some(placed) = st::block(&block) else { return true };
        let correct = loose(state, placed)
            || state.id().starts_with("potted_") && placed.is("flower_pot")
            || state.id() == "cauldron" && placed.is("cauldron")
            || placed.same_block(state);
        if !correct {
            return info(Hint::NotAllowed, format!("Wrong block type, should be {}", state.name()));
        }
        let of = |name: &str| props.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
        if on("schematicBlockPlacementRestrictionCheckSlab") && placed.id().ends_with("_slab") && state.id().ends_with("_slab") {
            let wanted = state.get("type").unwrap_or("double");
            if wanted != "double" && of("type") != Some(wanted) {
                return info(Hint::NotAllowed, format!("Wrong slab type, should be {wanted}"));
            }
        }
        if on("schematicBlockPlacementRestrictionCheckFacing") {
            // facing (all three), rotation, half (stairs, trapdoors) and the axes.
            for prop in ["facing", "rotation", "half", "axis"] {
                let (Some(a), Some(b)) = (of(prop), state.get(prop)) else { continue };
                if prop == "half" && !matches!(b, "top" | "bottom") {
                    continue;
                }
                if a != b {
                    return info(Hint::NotAllowed, format!("Wrong block facing, should be {b}"));
                }
            }
        }
        true
    }

    // ---- LooseCaseChecker

    fn strict() -> bool {
        on("schematicBlockPlacementRestrictionStrict")
    }
    /// The block placed for the one wanted: a living coral for its dead one, ice for water.
    fn loose(wanted: St, placed: St) -> bool {
        !strict()
            && (dead_coral(wanted) && living_coral(placed) && wanted.id().strip_prefix("dead_") == Some(placed.id())
                || matches!(placed.id(), "ice" | "frosted_ice") && wanted.is_water())
    }
    fn coral(id: &str) -> bool {
        id.ends_with("_coral") || id.ends_with("_coral_fan") || id.ends_with("_coral_wall_fan")
    }
    fn dead_coral(s: St) -> bool {
        s.id().starts_with("dead_") && coral(s.id())
    }
    fn living_coral(s: St) -> bool {
        !s.id().starts_with("dead_") && coral(s.id())
    }
    fn dead_item(host: &dyn ClientHost, living: St) -> Option<mod_api::ItemKey> {
        host.block_item(st::block(&format!("minecraft:dead_{}", living.id()))?.key())
    }

    // ---- BlockInteractionRestrictor

    enum Interaction {
        None,
        Good,
        Bad(&'static str),
    }
    /// `checkInteract` with the block clicked.
    fn interaction(host: &dyn ClientHost, click: Click, wanted: St) -> Interaction {
        if click.sneaking && (held(host, false).is_some() || held(host, true).is_some()) {
            return Interaction::None;
        }
        let world = client(host, click.pos);
        let player = host.local_player();
        let builds = || player.and_then(|p| p.may_build(host)).unwrap_or(false);
        let id = world.id();
        // Allowed only while the property (or the block) is not what the schematic has.
        let differs = |prop: &str| {
            if !world.same_block(wanted) || world.get(prop) != wanted.get(prop) {
                Interaction::Good
            } else {
                Interaction::Bad("block property protection")
            }
        };
        match id {
            "cauldron" => Interaction::Bad("operation not allowed"),
            _ if id.ends_with("_button") => Interaction::Bad("operation not allowed"),
            "cake" if player.and_then(|p| p.can_eat(host, false)).unwrap_or(false) => differs("bites"),
            "comparator" if builds() => differs("mode"),
            "daylight_detector" if builds() => differs("inverted"),
            "repeater" if builds() => differs("delay"),
            "cake" | "comparator" | "daylight_detector" | "repeater" => Interaction::None,
            // `BlockSetType.canOpenByHand`.
            "iron_door" | "iron_trapdoor" => Interaction::None,
            _ if id.ends_with("_door") || id.ends_with("_trapdoor") || id.ends_with("_fence_gate") => differs("open"),
            "lever" => differs("powered"),
            "note_block" => differs("note"),
            "furnace" | "blast_furnace" | "smoker" | "anvil" | "chipped_anvil" | "damaged_anvil" | "barrel" | "beacon" | "brewing_stand"
            | "cartography_table" | "crafting_table" | "fletching_table" | "smithing_table" | "dispenser" | "dropper"
            | "enchanting_table" | "ender_chest" | "grindstone" | "loom" | "shulker_box" | "stonecutter" => Interaction::Good,
            _ if ["_sign", "_bed", "chest", "_shulker_box"].iter().any(|e| id.ends_with(e)) => Interaction::Good,
            _ => Interaction::None,
        }
    }

    // ---- ContainerMaterialListItemCollector

    use super::Container;
    use litematica::materials::{self, Entry};
    use litematica::msg;
    use mod_api::{ItemRarity, MenuClick, MouseButton};

    const RESET: &str = "\u{a7}r";
    const GOLD: &str = "\u{a7}6";
    const GREEN: &str = "\u{a7}a";

    fn full() -> bool {
        &*flags::string("autoCollectMaterialListItemMessageType") == "full"
    }
    fn say(kind: msg::Kind, text: String) {
        if full() {
            msg::show(kind, text);
        } else {
            flags::message(format!("{}{text}{RESET}", kind.code()));
        }
    }

    /// `MaterialCollection`: one entry of the list and what the container has of it.
    struct Collection {
        stack: ItemStack,
        required: i64,
        target: i64,
        loose: i64,
        /// Shulker boxes of nothing else: slot and content, the fullest first.
        boxes: Vec<(usize, i64)>,
        taken: i64,
    }
    impl Collection {
        fn left(&self) -> i64 {
            (self.target - self.taken).max(0)
        }
    }

    fn count(host: &dyn ClientHost, at: &Container<'_>, slot: usize) -> i64 {
        at.menu.slot(host, slot).flatten().map_or(0, |s| i64::from(s.count()))
    }
    fn movable(stack: &ItemStack) -> i64 {
        let keep = if on("autoCollectMaterialListItemRetainItem") { flags::number("autoCollectMaterialListItemRetainItemAmount") as i64 } else { 0 };
        (i64::from(stack.count()) - keep).max(0)
    }
    fn shulker(host: &dyn ClientHost, stack: &ItemStack) -> bool {
        stack.item().id(host).to_string().ends_with("shulker_box")
    }
    /// `getShulkerBoxContentAmount`.
    fn content(host: &dyn ClientHost, boxed: &ItemStack, wanted: &ItemStack) -> i64 {
        let inside = boxed.contained_stacks(host);
        if inside.iter().any(|s| s.count() > 0 && !same(wanted, s)) {
            return 0;
        }
        let amount: i64 = inside.iter().map(|s| i64::from(s.count())).sum();
        let whole = 27 * i64::from(pick::max_stack(host, wanted));
        if (amount as f64 / whole as f64) < flags::number("autoCollectMaterialListItemShulkerBoxFillThreshold") { 0 } else { amount }
    }

    fn collection(host: &dyn ClientHost, at: &Container<'_>, stack: ItemStack, required: i64) -> Collection {
        let mut target = required + flags::number("autoCollectMaterialListItemExtraAmount") as i64;
        if on("autoCollectMaterialListItemRoundUpToStack") {
            let max = i64::from(pick::max_stack(host, &stack));
            target = target.max((required + max - 1) / max * max);
        }
        let mut c = Collection { stack, required, target, loose: 0, boxes: vec![], taken: 0 };
        for &slot in &at.slots {
            let Some(s) = at.menu.slot(host, slot).flatten().filter(|s| s.count() > 0) else { continue };
            if same(&c.stack, &s) {
                c.loose += movable(&s);
            } else if on("autoCollectMaterialListItemTakeShulkerBoxes") && shulker(host, &s) {
                let amount = content(host, &s, &c.stack);
                if amount > 0 {
                    c.boxes.extend((0..s.count()).map(|_| (slot, amount)));
                }
            }
        }
        c.boxes.sort_by(|a, b| b.1.cmp(&a.1));
        c
    }

    fn take(host: &mut dyn ClientHost, at: &Container<'_>, c: &mut Collection) {
        while c.left() > 0 {
            let left = c.left();
            // The fullest box within the target, or the smallest when loose items cannot fill the rest.
            let next = c.boxes.iter().position(|b| b.1 <= left).or_else(|| (left > c.loose && !c.boxes.is_empty()).then(|| c.boxes.len() - 1));
            let Some(next) = next else { break };
            let (slot, amount) = c.boxes.remove(next);
            let before = count(host, at, slot);
            to_player(host, at, slot, 1);
            if count(host, at, slot) < before {
                c.taken += amount;
            }
        }
        for &slot in &at.slots {
            let left = c.left();
            if left <= 0 {
                break;
            }
            let Some(s) = at.menu.slot(host, slot).flatten().filter(|s| same(&c.stack, s)) else { continue };
            let amount = left.min(movable(&s));
            if amount <= 0 {
                continue;
            }
            to_player(host, at, slot, amount);
            let moved = i64::from(s.count()) - count(host, at, slot);
            c.taken += moved;
            if moved == 0 {
                break;
            }
        }
    }

    /// `moveToPlayerInventory`.
    fn to_player(host: &mut dyn ClientHost, at: &Container<'_>, from: usize, amount: i64) {
        let Some(stack) = at.menu.slot(host, from).flatten() else { return };
        if amount == i64::from(stack.count()) {
            at.menu.click(host, &[MenuClick::QuickMove { slot: from }]);
            return;
        }
        if amount > i64::from(stack.count()) {
            return;
        }
        let pickup = MenuClick::Pickup { slot: Some(from), button: MouseButton::Left };
        at.menu.click(host, std::slice::from_ref(&pickup));
        let mut left = amount;
        for &slot in at.player.iter().rev() {
            let clicks = match at.menu.slot(host, slot).flatten().filter(|s| s.count() > 0) {
                Some(s) if same(&s, &stack) => (i64::from(pick::max_stack(host, &s)) - i64::from(s.count())).min(left),
                Some(_) => 0,
                None => left,
            };
            if clicks > 0 {
                let clicks: Vec<MenuClick> = (0..clicks).map(|_| MenuClick::Pickup { slot: Some(slot), button: MouseButton::Right }).collect();
                at.menu.click(host, &clicks);
                left -= clicks.len() as i64;
            }
            if left <= 0 {
                break;
            }
        }
        at.menu.click(host, &[pickup]);
    }

    pub fn collect(host: &mut dyn ClientHost, at: &Container<'_>) {
        let Some(list) = app::lock().materials.clone() else {
            return say(msg::Kind::Warning, "No material list is activated".into());
        };
        let entries: Vec<(Entry, i64)> = {
            let mut l = materials::open(&list);
            l.update_available(host);
            let missing = l.missing_only(host, true);
            missing.into_iter().map(|e| (i64::from(l.needed(&e)) - i64::from(e.available), e)).map(|(n, e)| (e, n)).collect()
        };
        let mut summaries = vec![];
        let mut took = false;
        for (entry, required) in entries {
            if required <= 0 {
                continue;
            }
            let mut c = collection(host, at, entry.stack, required);
            let supply = c.loose + c.boxes.iter().map(|b| b.1).sum::<i64>();
            if on("autoCollectMaterialListItemRequireSufficientSupply") && supply < c.target {
                continue;
            }
            take(host, at, &mut c);
            if c.taken <= 0 {
                continue;
            }
            if !took && full() {
                say(msg::Kind::Info, format!("Items took from container {}", at.title));
            }
            took = true;
            let color = match mod_api::ItemResource::of(&c.stack).rarity(host) {
                ItemRarity::Uncommon => "\u{a7}e",
                ItemRarity::Rare => "\u{a7}b",
                ItemRarity::Epic => "\u{a7}d",
                _ => "\u{a7}f",
            };
            let name = format!("{color}{}{RESET}", host.hover_name(&c.stack));
            let over = c.taken - c.required;
            let over = if over > 0 { format!(" (+{GOLD}{over}{RESET} over required)") } else { String::new() };
            if full() {
                let max = pick::max_stack(host, &c.stack);
                let text = |n: i64| format!("{GOLD}{}{RESET}", materials::count_text(n as i32, max));
                let progress = match (c.required - c.taken, c.left()) {
                    (n, _) if n > 0 => format!(", still missing {}", text(n)),
                    (_, n) if n > 0 => format!(", {} short of collection target", text(n)),
                    _ => String::new(),
                };
                say(msg::Kind::Info, format!("- {GOLD}{}{RESET}x {name}{over}{progress}", c.taken));
            } else {
                let tint = if c.left() == 0 { GREEN } else { GOLD };
                summaries.push(format!("{name} +{tint}{}{RESET}{over}", c.taken));
            }
        }
        if !took {
            say(msg::Kind::Info, format!("Took nothing required in the material list from {}", at.title));
        } else if !full() {
            say(msg::Kind::Info, summaries.join(", "));
        }
    }

    // ---- lmAutoRefreshMaterialList, lmKeepMaterialListCrossDimension

    #[derive(Default)]
    struct Seen {
        layers: Option<(usize, i32, i32)>,
        world: Option<(Option<String>, String)>,
        list: Option<materials::List>,
    }
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);

    // ---- lmMaterialListIgnoreStateMismatches, lmOriginOverride000, lmRemoveEntityCommand

    fn hook() {
        litematica::tweaks::install(litematica::tweaks::Tweaks {
            ignore_state_mismatches: || on("lmMaterialListIgnoreStateMismatches"),
            origin_000: || on("lmOriginOverride000"),
            origin_marked: |name| msg::gui(msg::Kind::Info, format!("The origin of '{name}' will be override to [0, 0, 0]")),
            origin_placed: |name| msg::gui(msg::Kind::Success, format!("Set origin of '{name}' to [0, 0, 0]")),
            remove_entities,
            sync_selection,
            synced_block: crate::syncer::block,
            synced_entity: crate::syncer::entity,
            look_at_block: crate::syncer::sync_block,
        });
    }
    /// `SchematicUtilsMixin.syncEverything`, where `shouldSyncSelection`.
    fn sync_selection(game: &mut dyn litematica::native_api::Native, name: &str, boxes: &[litematica::pos::SelBox]) {
        use crate::syncer::{Shown, sync_area};
        if !crate::syncer::allowed() {
            return;
        }
        let say = |kind, text| msg::timed(kind, 3000, text);
        say(msg::Kind::Info, format!("Syncing block entities and entities in the selection area {name}"));
        let level = game.host().client_session().client_level();
        let (mut blocks, mut entities) = (Vec::new(), Vec::new());
        let mut seen = std::collections::HashSet::new();
        for b in boxes {
            let (Some(a), Some(c), Some(level)) = (b.pos1, b.pos2, level) else { continue };
            let bb = litematica::pos::Bb::of(a, c);
            for y in bb.min[1]..=bb.max[1] {
                for z in bb.min[2]..=bb.max[2] {
                    for x in bb.min[0]..=bb.max[0] {
                        if game.tile_type([x, y, z]).is_some() && seen.insert([x, y, z]) {
                            blocks.push([x, y, z]);
                        }
                    }
                }
            }
            for f in game.world_entities(level, &bb) {
                if f.number != 0 && !entities.contains(&f.number) {
                    entities.push(f.number);
                }
            }
        }
        sync_area(blocks, entities, |shown| {
            let say = |kind, text| msg::timed(kind, 3000, text);
            match shown {
                Shown::Progress(b, e) => {
                    let percent = 100.0 * (b[0] + e[0]) as f64 / (b[1] + e[1]) as f64;
                    // The Java's text names the first number twice.
                    say(msg::Kind::Info, format!("Synced {}/{} block entities and {}/{} entities ({percent:.1}%)", b[0], b[0], e[0], e[1]));
                }
                Shown::Synced(b, e) => say(msg::Kind::Success, format!("Synced {b} block entities and {e} entities from the server")),
            }
        });
    }
    /// `isCommandValid`
    fn valid(command: &str) -> Option<bool> {
        litematica::tweaks::COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|c| c.contains(command))
    }
    /// `LitematicaRemoveEntityCommandOverrider.applyOverride`
    fn remove_entities(formatter: String) -> String {
        let command = flags::string("lmRemoveEntityCommand");
        if &*command != "kill" && (valid(&command) == Some(true) || &*flags::string("lmRemoveEntityCommandPolicy") == "always") {
            return formatter.replacen("kill", &command, 1);
        }
        formatter
    }
    /// `onCommandOverrideChanged`
    fn command_changed() {
        static LAST: std::sync::Mutex<Option<std::sync::Arc<str>>> = std::sync::Mutex::new(None);
        let now = flags::string("lmRemoveEntityCommand");
        let before = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now.clone());
        if before.is_some_and(|b| b != now) && !now.is_empty() && valid(&now) == Some(false) {
            msg::gui(msg::Kind::Warning, format!("Invalid command \"{now}\", wrong value or not enough permission?"));
        }
    }

    pub fn tick(host: &dyn ClientHost) {
        hook();
        command_changed();
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let seen = seen.get_or_insert_with(Seen::default);
        let mut refresh = None;
        {
            let mut a = app::lock();
            let layers = Some((a.range.axis as usize, a.range.lo(), a.range.hi()));
            if a.world != seen.world {
                let same_place = matches!((&a.world, &seen.world), (Some(a), Some(b)) if a.0 == b.0);
                if on("lmKeepMaterialListCrossDimension") && same_place && a.materials.is_none() {
                    a.materials = seen.list.clone();
                }
                // Between two worlds there is none for a moment.
                if a.world.is_some() {
                    seen.world = a.world.clone();
                }
            } else {
                seen.list = a.materials.clone();
                if layers != seen.layers && seen.layers.is_some() && on("lmAutoRefreshMaterialList") {
                    refresh = a.materials.clone();
                }
            }
            seen.layers = layers;
        }
        if let Some(list) = refresh
            && materials::open(&list).layers
        {
            materials::recreate(host, &list);
        }
    }
}

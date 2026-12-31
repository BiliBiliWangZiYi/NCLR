//! Game-side glue for Apothic Enchanting's table slice, as SDK-v2 Parts.
//!
//! The table is a new block, not a replacement of `minecraft:enchanting_table`
//! (a content block cannot replace a vanilla one), so it carries its own block
//! entity, menu and screen. Its numbers are the upstream engine's (see
//! [`crate::runtime`]): the stats of every shelf in vanilla's 32 bookcase
//! positions, the three offer levels they produce, and the enchantments those
//! offers roll. Read from Apothic Enchanting 1.6.4 (`EnchantmentTableStats`,
//! `EnchantingStatRegistry`, `ApothEnchantmentHelper`, `ApothEnchantmentMenu`,
//! `Arcana`, `MiscUtil`); see `FINDINGS.md`.

use std::sync::{Mutex, PoisonError};

use mod_api::{
    self, BlockClick, BlockEntityEvent, BlockEntityPart, BlockPart, ClientHost,
    CommandArgumentValue, ComponentId, Compound, Flow, Host, InteractionResult, ItemResource,
    ItemStack, LegacyRandom, LevelRef, LevelSide, MenuButtonEvent, MenuClickedEvent,
    MenuClosedEvent, MenuPart, MenuSlotRulesEvent, ModContainer, RandomSource, Registrar,
    RegistrationContext, RunModCommandEvent, Screen, ScreenClickEvent, ScreenDrawEvent,
    ScreenEvent, ServerHost, ServerTickEvent, ServerTickPhase, Tag, Text, UseItemOnEvent,
    UseWithoutItemEvent,
};

use crate::runtime::{
    DATA_ARCANA, DATA_COST, DATA_ETERNA, DATA_QUANTA, DEEPSHELF_STATS, FLOOR_ETERNA, ITEM_SLOT,
    LAPIS_SLOT, Random as TableRandom, SEASHELF_STATS, SLOT_COUNT, TABLE_BLOCK, TABLE_MENU,
    TableStats, click_allowed, costs, power, quanta_factor, total_points, xp_cost,
};

/// The block-entity type's path in this mod's namespace.
const TABLE_ENTITY: &str = "enchanting_table";
/// The table block's path in this mod's namespace.
const TABLE_BLOCK_PATH: &str = "apothic_enchanting_table";
/// The Hellshelf block (the first carried Apothic shelf).
const SHELF_BLOCK: &str = "apothic_enchanting:hellshelf";
/// The Seashelf block (the second carried Apothic shelf).
const SEASHELF_BLOCK: &str = "apothic_enchanting:seashelf";
/// The Deepshelf block (the third carried Apothic shelf).
const DEEPSHELF_BLOCK: &str = "apothic_enchanting:deepshelf";
/// The tag that marks a block as transmitting enchanting power.
const TRANSMITTER: &str = "minecraft:enchantment_power_transmitter";
/// The tag that marks a block as providing enchanting power.
const PROVIDER: &str = "minecraft:enchantment_power_provider";
/// The pool the table rolls from (`EnchantmentTags.IN_ENCHANTING_TABLE`).
const ENCHANTING_POOL: &str = "minecraft:in_enchanting_table";

/// How far the offers sit from the screen's top left, as vanilla draws its
/// three offers (`EnchantmentScreen`: 60, 14 + 19 * slot, 108 x 18).
const OFFER_X: f32 = 60.0;
/// The first offer's y on the screen.
const OFFER_Y: f32 = 14.0;
/// The height of one offer row.
const OFFER_H: f32 = 19.0;
/// The width of one offer row.
const OFFER_W: f32 = 108.0;
/// An offer row's text: opaque arcane green (`DrawContext::text` takes ARGB;
/// a colour without the `0xFF` alpha draws nothing).
const OFFER_COLOR: u32 = 0xFF80_FF20;
/// An empty offer row's dash: opaque grey.
const OFFER_EMPTY_COLOR: u32 = 0xFF60_6060;
/// The stats line under the slots: opaque dark grey.
const STATS_COLOR: u32 = 0xFF40_4040;

/// The table each player last opened, so a click in its menu can recompute the
/// offers from the shelves around it. `menu_clicked` says which window and
/// slot, not which block.
static OPEN: Mutex<Option<(u128, [i32; 3])>> = Mutex::new(None);

/// An experience charge waiting for a server tick: the console is the only
/// surface that takes points (no helper takes points off a player).
static PENDING: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// The block entity and its container, menu and parts, declared in
/// `Hooks::register`.
pub(crate) fn declare(registrar: &mut dyn Registrar, context: &RegistrationContext) {
    let block = registrar.block_key(TABLE_BLOCK);
    registrar.block_container(&block, container());
    registrar.block_part(block, TableClick);
    // The Hellshelf: a plain content block whose Part answers the pin's
    // enchant-power hook (a vanilla table's shelf channel).
    let shelf = registrar.block_key(SHELF_BLOCK);
    registrar.block_part(shelf, crate::shelf::ShelfPower);
    let sea = registrar.block_key(SEASHELF_BLOCK);
    registrar.block_part(sea, crate::shelf::SeashelfPower);
    let deep = registrar.block_key(DEEPSHELF_BLOCK);
    registrar.block_part(deep, crate::shelf::DeepshelfPower);
    let kind = registrar
        .block_entity_type(TABLE_ENTITY)
        .blocks(&[TABLE_BLOCK_PATH])
        .build();
    if let Err(error) = registrar.block_entity_part(&kind, TableEntity) {
        context.refuse(&error.to_string());
    }
    registrar.menu_part(TABLE_MENU, TableMenu);
}

/// The table's container: two slots, both reachable from every face (a hopper
/// may feed lapis in and take the item out), and its content menu.
pub(crate) fn container() -> ModContainer {
    // `..ModContainer::default()` keeps a field a later game build adds from
    // breaking this literal.
    #[expect(
        clippy::needless_update,
        reason = "the update is for a field a later game build may add"
    )]
    ModContainer {
        slots: SLOT_COUNT,
        faces: std::array::from_fn(|_| vec![ITEM_SLOT, LAPIS_SLOT]),
        inputs: vec![ITEM_SLOT, LAPIS_SLOT],
        outputs: vec![ITEM_SLOT],
        menu: Some(TABLE_MENU.to_owned()),
        ..ModContainer::default()
    }
}

/// Vanilla's `EnchantingTableBlock.BOOKSHELF_OFFSETS`: the 32 positions around a
/// table (the 16-cell ring where `|dx|` or `|dz|` is 2, at `dy` 0 and 1).
pub(crate) fn bookshelf_offsets() -> [[i32; 3]; 32] {
    let mut offsets = [[0_i32; 3]; 32];
    let mut index = 0;
    for dy in [0, 1] {
        for dx in -2_i32..=2 {
            for dz in -2_i32..=2 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    offsets[index] = [dx, dy, dz];
                    index += 1;
                }
            }
        }
    }
    offsets
}

// ---------------------------------------------------------------------------
// The click that opens the table
// ---------------------------------------------------------------------------

/// The table's clicks: remember which table the player is opening, fill its
/// offers, then let the click through so the container opens the menu.
pub(crate) struct TableClick;

#[mod_api::horizon_part]
impl BlockPart for TableClick {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        open(host, event.click);
        None
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        open(host, event.click);
        None
    }
}

/// Fires once per hand, which is harmless: the same entries are recomputed.
fn open(host: &mut dyn ServerHost, click: &BlockClick<'_>) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    remember(click.player, click.pos);
    refresh(host, level, click.pos);
}

// ---------------------------------------------------------------------------
// The block entity, its screen and its press
// ---------------------------------------------------------------------------

/// The table's block entity: its saved compound, its screen and its offers.
pub(crate) struct TableEntity;

#[mod_api::horizon_part]
impl BlockPart for TableEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for TableEntity {
    /// A fresh table starts with an empty compound (`newBlockEntity`).
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// Upstream's two slots at 15 / 35, y 47, in a 176 x 166 screen.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        // `..Screen::default()` keeps a field a later game build adds from
        // breaking this literal.
        #[expect(
            clippy::needless_update,
            reason = "the update is for a field a later game build may add"
        )]
        Some(Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![Some(mod_api::ScreenSlot { position: [15.0, 47.0], no_item_icon: None }), Some(mod_api::ScreenSlot { position: [35.0, 47.0], no_item_icon: None })],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: false,
            own_background: false,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Screen::default()
        })
    }

    /// The three offers, each its level and the experience points it costs
    /// (`ApothEnchantmentScreen`'s tooltip numbers, on the row itself), and one
    /// line of the table's stats under the slots.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let data = event.data;
        let origin = event.origin;
        let draw = &mut *event.draw;
        for slot in 0..3 {
            let Some(&level) = data.get(DATA_COST + slot) else {
                continue;
            };
            let y = origin[1] + OFFER_Y + OFFER_H * slot as f32 + 5.0;
            if level <= 0 {
                draw.text(
                    "-",
                    [origin[0] + OFFER_X + 2.0, y],
                    OFFER_EMPTY_COLOR,
                    false,
                );
                continue;
            }
            let points = xp_cost(level, slot);
            let label = format!("{level}  ({points} xp)");
            draw.text(&label, [origin[0] + OFFER_X + 2.0, y], OFFER_COLOR, false);
        }
        let stats = format!(
            "E {}  Q {}  A {}",
            data.get(DATA_ETERNA).copied().unwrap_or(0),
            data.get(DATA_QUANTA).copied().unwrap_or(0),
            data.get(DATA_ARCANA).copied().unwrap_or(0),
        );
        draw.text(
            &stats,
            [origin[0] + 8.0, origin[1] + 66.0],
            STATS_COLOR,
            false,
        );
    }

    /// A press on one of the three offer rows names that menu button.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if event.right {
            return None;
        }
        let data = event.data;
        let at = event.at;
        for slot in 0..3 {
            let top = OFFER_Y + OFFER_H * slot as f32;
            let inside = at[0] >= OFFER_X
                && at[0] <= OFFER_X + OFFER_W
                && at[1] >= top
                && at[1] <= top + OFFER_H;
            // An offer with no level is not a button.
            if inside && data.get(DATA_COST + slot).is_some_and(|level| *level > 0) {
                return Some(slot as i32);
            }
        }
        None
    }

    /// A press on one of the three offers (`ApothEnchantmentMenu.clickMenuButton`):
    /// check the fuel and the player's levels, roll the enchantments the table's
    /// stats give at that level, apply them, spend the lapis and queue the
    /// experience charge.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        press(host, event);
    }
}

/// `MenuItem::press`: the offer's enchantment is rolled and applied.
fn press(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
    let context = event.context;
    let Ok(slot) = usize::try_from(context.id) else {
        return;
    };
    if slot > 2 {
        return;
    }
    let Some(player) = host.player(context.player) else {
        return;
    };
    let Some(experience) = player.experience(&*host) else {
        return;
    };
    let Some(item) = event.entity.items.first().and_then(Clone::clone) else {
        return;
    };
    if !enchantable(&*host, &item) {
        return;
    }
    let lapis = event
        .entity
        .items
        .get(LAPIS_SLOT)
        .and_then(Option::as_ref)
        .map_or(0, ItemStack::count);
    let Some(level) = player.level(&*host) else {
        return;
    };
    let stats = table_stats(&*host, level, context.pos);
    let seed = level.seed(&*host).unwrap_or(0);
    let offers = costs(&mut LegacyRandom::new(seed), effective_eterna(&stats));
    let offer = offers[slot];
    let creative = player.game_mode(&*host) == Some(mod_api::GameMode::Creative);
    if click_allowed(offer, slot, lapis, experience.level, creative).is_err() {
        return;
    }
    let factor = quanta_factor(
        &mut LegacyRandom::new(seed.wrapping_add(slot as i64)),
        stats.quanta,
        stats.stable,
    );
    let pool = mod_api::Identifier::parse(ENCHANTING_POOL).ok();
    let Some(pool) = pool else {
        return;
    };
    let Ok(Some(enchanted)) =
        ItemResource::of(&item).enchant_randomly(host, level, power(offer, factor), &pool)
    else {
        return;
    };
    let Some(stack) = enchanted.to_stack(item.count()) else {
        return;
    };
    event.entity.items[ITEM_SLOT] = Some(stack);
    if !creative {
        let need = slot as u32 + 1;
        if let Some(lapis) = event
            .entity
            .items
            .get_mut(LAPIS_SLOT)
            .and_then(Option::take)
        {
            let left = lapis.shrink(need);
            event.entity.items[LAPIS_SLOT] = left;
        }
        queue_charge(
            &player.name(&*host).unwrap_or_default(),
            xp_cost(offer, slot),
        );
    }
    let stats = table_stats(&*host, level, context.pos);
    let item = event.entity.items.first().and_then(Clone::clone);
    let offers = offers_for(&*host, level, &stats, item.as_ref());
    event.entity.data = stats.data(offers).to_vec();
}

// ---------------------------------------------------------------------------
// The menu's slot rules
// ---------------------------------------------------------------------------

/// The table's slot rules, on its menu (API 130's `menu_slot_rules`).
pub(crate) struct TableMenu;

#[mod_api::horizon_part]
impl MenuPart for TableMenu {
    /// The item slot holds one; the fuel slot takes only enchanting fuel
    /// (lapis lazuli). The rules are the pure engine's, shared with the runtime
    /// tests.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let item = event.stack.item().id(host);
        crate::runtime::slot_rule(
            event.menu,
            event.slot,
            &item,
            &mut event.may_place,
            &mut event.max_stack,
        );
    }
}

// ---------------------------------------------------------------------------
// Offers and the roll
// ---------------------------------------------------------------------------

/// Recomputes the offers of the table at `pos` into its data slots.
fn refresh(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let stats = table_stats(&*host, level, pos);
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let item = entity
        .item_slot(&*host, u32::try_from(ITEM_SLOT).unwrap_or(0))
        .ok()
        .flatten();
    let offers = offers_for(&*host, level, &stats, item.as_ref());
    let _ = entity.set_data_slots(host, stats.data(offers).to_vec());
}

/// The three offers for `item`, or all zeros when it cannot be enchanted
/// (`ApothEnchantmentMenu.slotsChanged`'s gate).
fn offers_for(
    host: &dyn Host,
    level: LevelRef,
    stats: &TableStats,
    item: Option<&ItemStack>,
) -> [i32; 3] {
    let Some(item) = item.filter(|item| enchantable(host, item)) else {
        return [0; 3];
    };
    let _ = item;
    let seed = level.seed(host).unwrap_or(0);
    costs(&mut LegacyRandom::new(seed), effective_eterna(stats))
}

/// Vanilla's no-shelf floor: the menu treats an Eterna under 1.5 as 1.5.
fn effective_eterna(stats: &TableStats) -> f32 {
    stats.eterna.max(FLOOR_ETERNA)
}

/// `ItemStack.isEnchantable` as the menu asks it: one item, an enchantable
/// item, and no enchantment yet.
fn enchantable(host: &dyn Host, item: &ItemStack) -> bool {
    item.count() == 1 && ItemResource::of(item).enchantable(host)
}

/// The game's own Java-compatible random, so the table's draws are the same
/// stream upstream's `RandomSource` gives it.
impl TableRandom for LegacyRandom {
    fn next_float(&mut self) -> f32 {
        RandomSource::next_float(self)
    }

    fn next_gaussian(&mut self) -> f32 {
        // Upstream casts the double draw to a float.
        RandomSource::next_gaussian(self) as f32
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        RandomSource::next_int_bound(self, bound).unwrap_or(0)
    }
}

// ---------------------------------------------------------------------------
// The world reads
// ---------------------------------------------------------------------------

/// Every shelf in vanilla's bookcase positions whose line of sight is clear.
fn table_stats(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> TableStats {
    let mut shelves = Vec::new();
    for offset in bookshelf_offsets() {
        let between = [
            pos[0] + offset[0] / 2,
            pos[1] + offset[1],
            pos[2] + offset[2] / 2,
        ];
        if !in_tag(host, level, between, TRANSMITTER) {
            continue;
        }
        let at = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let Some(shelf) = shelf_at(host, level, at) {
            shelves.push(shelf);
        }
    }
    TableStats::from_shelves(&shelves)
}

/// The block id at `pos`, if the level is loaded there.
fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|block| block.id(host))
}

/// Whether the block at `pos` is in `tag`.
fn in_tag(host: &dyn Host, level: LevelRef, pos: [i32; 3], tag: &str) -> bool {
    let Some(id) = block_id(host, level, pos) else {
        return false;
    };
    let Some(key) = host.block_key(&id) else {
        return false;
    };
    host.block_in_tag(key, tag).unwrap_or(false)
}

/// One block's contribution: the jar's own stat files first (they cover three
/// vanilla blocks), then the vanilla bookshelf rule (enchant power 1 → 2
/// Eterna, cap 30).
fn shelf_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<crate::runtime::ShelfStats> {
    let name = block_id(host, level, pos)?;
    if name.ends_with("air") {
        return None;
    }
    if let Some(stats) = stat_file(&name) {
        return Some(stats);
    }
    in_tag(host, level, pos, PROVIDER).then(crate::runtime::ShelfStats::vanilla_bookshelf)
}

/// The three `enchanting_stats` files whose blocks exist at this pin
/// (`data/apothic_enchanting/enchanting_stats/` in the jar).
fn stat_file(name: &str) -> Option<crate::runtime::ShelfStats> {
    use crate::runtime::ShelfStats;
    match name {
        "minecraft:amethyst_cluster" => Some(ShelfStats::new(40.0, 1.0, -1.0, 0.0)),
        "minecraft:wither_skeleton_skull" | "minecraft:wither_skeleton_wall_skull" => {
            Some(ShelfStats::new(0.0, 0.0, 10.0, 0.0))
        }
        "minecraft:skeleton_skull"
        | "minecraft:skeleton_wall_skull"
        | "minecraft:creeper_head"
        | "minecraft:creeper_wall_head"
        | "minecraft:zombie_head"
        | "minecraft:zombie_wall_head"
        | "minecraft:piglin_head"
        | "minecraft:piglin_wall_head" => Some(ShelfStats::new(0.0, 0.0, 5.0, 0.0)),
        "apothic_enchanting:hellshelf" => Some(crate::runtime::HELLSHELF_STATS),
        "apothic_enchanting:seashelf" => Some(SEASHELF_STATS),
        "apothic_enchanting:deepshelf" => Some(DEEPSHELF_STATS),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The deferred experience charge
// ---------------------------------------------------------------------------

fn queue_charge(name: &str, points: u32) {
    if points == 0 {
        return;
    }
    lock_pending().push((name.to_owned(), points));
}

/// `Hooks::server_tick`: run the charges the presses queued. The command
/// service's console route is the surface that takes experience points.
pub(crate) fn server_tick(host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
    let ServerTickPhase::ServerTickEnd { world_running } = event.phase else {
        return;
    };
    if !world_running {
        return;
    }
    let pending = std::mem::take(&mut *lock_pending());
    for (name, points) in pending {
        let line = format!("xp add {name} -{points} points");
        host.commands().run_command(&line);
    }
}

// ---------------------------------------------------------------------------
// `/apothic_enchanting stats <x> <y> <z>`
// ---------------------------------------------------------------------------

/// `Hooks::run_mod_command`: the readout - the table's stats, the three offers
/// and the experience each costs, and what its two slots hold. Upstream has no
/// such command; the harness and players read the same numbers the screen
/// draws.
pub(crate) fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
    if literals.first() != Some(&"apothic_enchanting") {
        return Flow::Continue;
    }
    let pos = match event.command.argument("pos") {
        Some(CommandArgumentValue::BlockPos(pos)) => Some(*pos),
        _ => None,
    };
    let player = match event.source {
        mod_api::CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    };
    let line = match (literals.get(1), pos) {
        (Some(&"stats"), Some(pos)) => readout(host, player, pos),
        _ => "usage: /apothic_enchanting stats <x> <y> <z>".to_owned(),
    };
    let _ = host.commands().feedback(Text::literal(line));
    Flow::Cancel
}

fn readout(host: &mut dyn ServerHost, player: Option<mod_api::PlayerRef>, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return "no level".to_owned();
    };
    let Some(block) = block_id(&*host, level, pos) else {
        return format!("@ {},{}: no block", pos[0], pos[2]);
    };
    if block != TABLE_BLOCK {
        return format!(
            "{block} @{},{},{}: not an apothic enchanting table",
            pos[0], pos[1], pos[2]
        );
    }
    let stats = table_stats(&*host, level, pos);
    let entity = host.block_entity(level, pos);
    let item = entity.and_then(|entity| {
        entity
            .item_slot(&*host, u32::try_from(ITEM_SLOT).unwrap_or(0))
            .ok()
            .flatten()
    });
    let lapis = entity
        .and_then(|entity| {
            entity
                .item_slot(&*host, u32::try_from(LAPIS_SLOT).unwrap_or(0))
                .ok()
                .flatten()
        })
        .map_or(0, |lapis| lapis.count());
    let offers = offers_for(&*host, level, &stats, item.as_ref());
    let points: Vec<u32> = (0..3).map(|slot| xp_cost(offers[slot], slot)).collect();
    let (xp, level_xp) =
        player
            .and_then(|player| player.experience(&*host))
            .map_or((0, 0), |experience| {
                (
                    total_points(experience.level, experience.progress),
                    experience.level,
                )
            });
    let item_name = item.as_ref().map(|item| item.item().id(&*host));
    let item_id = item_name.as_deref().unwrap_or("none");
    let ench = item
        .as_ref()
        .map_or(0, |item| enchantment_count(&*host, item));
    format!(
        "{block} @{},{},{}: eterna={} quanta={} arcana={} clues={} costs={},{},{} xp={},{},{} item={} ench={ench} lapis={lapis} points={xp} level={level_xp}",
        pos[0],
        pos[1],
        pos[2],
        stats.eterna_level(),
        stats.quanta.round() as i32,
        stats.arcana.round() as i32,
        stats.clues,
        offers[0],
        offers[1],
        offers[2],
        points[0],
        points[1],
        points[2],
        item_id,
    )
}

/// The number of enchantments on `item` (`ItemStack.getEnchantments().size()`),
/// read from its effective `minecraft:enchantments` component; zero for an
/// unenchanted item or one whose component is absent.
fn enchantment_count(host: &dyn Host, item: &ItemStack) -> usize {
    let Some(id) = ComponentId::new("minecraft:enchantments") else {
        return 0;
    };
    match ItemResource::of(item).value(host, &id) {
        Some(Tag::Compound(levels)) => levels.len(),
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

fn remember(uuid: u128, pos: [i32; 3]) {
    *lock_open() = Some((uuid, pos));
}

fn remember_pos(uuid: u128) -> Option<[i32; 3]> {
    lock_open()
        .as_ref()
        .filter(|(open, _)| *open == uuid)
        .map(|(_, pos)| *pos)
}

/// A click in the table's menu: recompute its offers.
pub(crate) fn menu_clicked(host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
    let Some(pos) = remember_pos(event.uuid) else {
        return;
    };
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    refresh(host, level, pos);
}

/// The table's menu is gone: forget it.
pub(crate) fn menu_closed(event: &mut MenuClosedEvent) {
    if let Some((open, _)) = *lock_open()
        && open == event.uuid
    {
        *lock_open() = None;
    }
}

fn lock_open() -> std::sync::MutexGuard<'static, Option<(u128, [i32; 3])>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lock_pending() -> std::sync::MutexGuard<'static, Vec<(String, u32)>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offsets_are_vanillas_32_ring_positions() {
        let offsets = bookshelf_offsets();
        assert_eq!(offsets.len(), 32);
        // Every offset is on the ring and two heights leave 16 per height.
        assert!(offsets.iter().all(|o| o[0].abs() == 2 || o[2].abs() == 2));
        assert_eq!(offsets.iter().filter(|o| o[1] == 0).count(), 16);
        assert_eq!(offsets.iter().filter(|o| o[1] == 1).count(), 16);
    }

    #[test]
    fn the_stat_files_carry_the_jars_numbers() {
        let cluster = stat_file("minecraft:amethyst_cluster").unwrap();
        assert_eq!(
            (cluster.max_eterna, cluster.eterna, cluster.quanta),
            (40.0, 1.0, -1.0)
        );
        let skull = stat_file("minecraft:wither_skeleton_wall_skull").unwrap();
        assert_eq!((skull.max_eterna, skull.quanta), (0.0, 10.0));
        assert!(stat_file("minecraft:stone").is_none());
        // The Hellshelf is the first Apothic shelf carried: its jar file.
        let shelf = stat_file("apothic_enchanting:hellshelf").unwrap();
        assert_eq!(
            (shelf.max_eterna, shelf.eterna, shelf.quanta, shelf.arcana),
            (45.0, 3.0, 3.0, 0.0)
        );
        let sea = stat_file("apothic_enchanting:seashelf").unwrap();
        assert_eq!(
            (sea.max_eterna, sea.eterna, sea.quanta, sea.arcana),
            (45.0, 3.0, 0.0, 3.0)
        );
        let deep = stat_file("apothic_enchanting:deepshelf").unwrap();
        assert_eq!(
            (deep.max_eterna, deep.eterna, deep.quanta, deep.arcana),
            (70.0, 5.0, 5.0, 5.0)
        );
    }

    #[test]
    fn the_screen_text_colours_are_opaque() {
        // `DrawContext::text` takes ARGB and fully transparent text draws
        // nothing: the `table-offers.png` gap was 0x00RRGGBB colours.
        for colour in [OFFER_COLOR, OFFER_EMPTY_COLOR, STATS_COLOR] {
            assert_eq!(colour >> 24, 0xFF, "colour {colour:#010x} is not opaque");
        }
    }

    #[test]
    fn the_container_exposes_both_slots_on_every_face() {
        let container = container();
        assert_eq!(container.slots, SLOT_COUNT);
        assert!(
            container
                .faces
                .iter()
                .all(|face| face == &[ITEM_SLOT, LAPIS_SLOT])
        );
        assert_eq!(container.menu.as_deref(), Some(TABLE_MENU));
    }
}

//! Seed Heart (Семенное сердце) — native Horizon API 0.2 mod.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mod_api::{
    self, BlockAnimateTickEvent, BlockDropsEvent, BlockEntityEvent, BlockEntityPart,
    BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityTypeKey,
    BlockKey, BlockPart, CanPlaceItemEvent, ClientHost, Compound, Flow, GameMode, Hooks, Host, HostSide,
    InteractionResult, ItemKey, ItemPart, ItemStack, LevelHost, LevelRef, LevelSide, MenuButtonEvent,
    MenuPart, MenuSlotRulesEvent, ModContainer, ParticleKey, ParticleOptions, RandomSource,
    Registrar, RegistrationContext, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, SetPlacedByEvent, Tag, UseItemEvent, UseItemOnEvent,
    UseOnEvent, UseWithoutItemEvent,
};

const BLOCK_ID: &str = "seedheart:seed_heart";
const MENU_ID: &str = "seedheart:seed_heart";
const GUI_TEXTURE: &str = "seedheart:gui/container/seed_heart";
const SPROUT_TEXTURES: [&str; 6] = [
    "seedheart:block/sprout_0",
    "seedheart:block/sprout_1",
    "seedheart:block/sprout_2",
    "seedheart:block/sprout_3",
    "seedheart:block/sprout_4",
    "seedheart:block/sprout_5",
];

/// Growth multiplier labels K shown in light hover tooltip (SPEC.md).
const MULTIPLIERS: [u32; 5] = [2, 3, 4, 5, 12];

/// Exact GUI rects (x, y, w, h) relative to window top-left (0..176, 0..166).
const RECT_DOME: [f32; 4] = [11.0, 19.0, 50.0, 52.0];
const RECT_SLOT: [f32; 4] = [80.0, 35.0, 16.0, 16.0];
const RECT_BAR: [f32; 4] = [71.0, 63.0, 94.0, 6.0];
const RECT_ZONE_BTN: [f32; 4] = [146.0, 14.0, 20.0, 18.0];
const LIGHT_X0: f32 = 107.0;
const LIGHT_STEP: f32 = 13.0;
const LIGHT_Y: f32 = 37.0;
const LIGHT_SIZE: f32 = 7.0;
const BTN_SHOW_ZONE: i32 = 1;

fn in_rect(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key).unwrap_or_else(|| fallback.to_owned())
}

fn fmt_tr(host: &dyn ClientHost, key: &str, fallback: &str, args: &[String]) -> String {
    let mut s = tr(host, key, fallback);
    for a in args {
        if let Some(pos) = s.find("%s") {
            s.replace_range(pos..pos + 2, a);
        }
    }
    s
}

fn tooltip_for(host: &dyn ClientHost, at: [f32; 2], level: usize, progress: u32) -> Option<String> {
    if in_rect(at, RECT_DOME) {
        return Some(fmt_tr(
            host,
            "gui.seedheart.tooltip.dome",
            "Level %s of 5",
            &[level.to_string()],
        ));
    }
    if in_rect(at, RECT_SLOT) {
        return Some(tr(
            host,
            "gui.seedheart.tooltip.slot",
            "Insert seeds here. Used only for upgrading",
        ));
    }
    if in_rect(at, RECT_BAR) {
        return if level >= 5 {
            Some(tr(
                host,
                "gui.seedheart.tooltip.bar_max",
                "The heart is fully grown",
            ))
        } else {
            let need = THRESHOLDS[level];
            Some(fmt_tr(
                host,
                "gui.seedheart.tooltip.bar",
                "To level %s: %s / %s",
                &[(level + 1).to_string(), progress.to_string(), need.to_string()],
            ))
        };
    }
    for i in 0..5usize {
        let lr = [LIGHT_X0 + (i as f32) * LIGHT_STEP, LIGHT_Y, LIGHT_SIZE, LIGHT_SIZE];
        if in_rect(at, lr) {
            let lvl = i + 1;
            let side = RADII[lvl] * 2 + 1;
            let mult = MULTIPLIERS[i];
            return Some(fmt_tr(
                host,
                "gui.seedheart.tooltip.light",
                "Level %s: %sx%s zone, x%s growth",
                &[lvl.to_string(), side.to_string(), side.to_string(), mult.to_string()],
            ));
        }
    }
    if in_rect(at, RECT_ZONE_BTN) {
        return Some(tr(host, "gui.seedheart.tooltip.zone", "Show zone"));
    }
    None
}

/// Seeds accepted by Seed Heart (SPEC.md).
const ACCEPTED_SEEDS: [&str; 5] = [
    "minecraft:wheat_seeds",
    "minecraft:beetroot_seeds",
    "minecraft:melon_seeds",
    "minecraft:pumpkin_seeds",
    "minecraft:torchflower_seeds",
];

/// Seeds required per level transition: 0->1:16, 1->2:32, 2->3:64, 3->4:128, 4->5:256.
const THRESHOLDS: [u32; 5] = [16, 32, 64, 128, 256];
/// Horizontal radius by level 0..5 (zones: 0, 5x5, 9x9, 13x13, 17x17, 21x21).
const RADII: [i32; 6] = [0, 2, 4, 6, 8, 10];
/// Extra growth tick chance (%) per crop every 40 ticks (2s) by level 0..5.
const CHANCES: [u32; 6] = [0, 3, 6, 9, 12, 32];

const FEED_INTERVAL: u32 = 4;
const PULSE_INTERVAL: u32 = 40;
const HIGHLIGHT_TICKS: u32 = 60;

#[derive(Default)]
struct SharedState {
    /// Active Seed Hearts (dimension, pos) -> level (used for non-stacking highest-level check).
    hearts: Mutex<HashMap<(String, [i32; 3]), u32>>,
    /// Remaining highlight ticks when Shift+right-clicked with empty hand.
    highlights: Mutex<HashMap<(String, [i32; 3]), u32>>,
    /// Per-heart ephemeral tick counter (never stuck when BlockEntityTickReply::Unchanged).
    ticks: Mutex<HashMap<(String, [i32; 3]), u32>>,
    /// Pending (Level, Progress) to restore into a newly placed Seed Heart's block entity NBT.
    pending_restore: Mutex<HashMap<(String, [i32; 3]), (u32, u32)>>,
    /// Cached block & item keys for zero-lookup comparison in LevelHost-only hooks like `block_drops`.
    heart_block_key: Mutex<Option<BlockKey>>,
    heart_item_key: Mutex<Option<ItemKey>>,
    /// Cached crop positions per Seed Heart (refreshed on pulse).
    seed_keys: Mutex<Vec<ItemKey>>,
    pollen_key: Mutex<Option<ParticleKey>>,
}

impl SharedState {
    fn is_seed_key(&self, key: &ItemKey) -> bool {
        self.seed_keys
            .lock()
            .map(|keys| keys.iter().any(|k| k == key))
            .unwrap_or(false)
    }

    fn is_seed_id(id: &str) -> bool {
        ACCEPTED_SEEDS.contains(&id)
    }

    fn next_tick(&self, dim: &str, pos: [i32; 3]) -> u32 {
        let Ok(mut map) = self.ticks.lock() else {
            return 0;
        };
        let entry = map.entry((dim.to_owned(), pos)).or_insert(0);
        *entry = entry.wrapping_add(1);
        *entry
    }

    fn update_heart(&self, dim: &str, pos: [i32; 3], level: u32) {
        if let Ok(mut map) = self.hearts.lock() {
            map.insert((dim.to_owned(), pos), level);
        }
    }

    /// Returns true iff THIS heart is the unique owner of `crop_pos`
    /// (highest level wins; equal levels break ties deterministically by position so
    /// two adjacent hearts of the same level NEVER double-boost the same crop).
    fn owns_crop(&self, dim: &str, heart_pos: [i32; 3], heart_level: u32, crop_pos: [i32; 3]) -> bool {
        if heart_level == 0 {
            return false;
        }
        let Ok(map) = self.hearts.lock() else {
            return false;
        };
        let mut best: Option<(u32, [i32; 3])> = None;
        for ((d, hpos), &lvl) in map.iter() {
            if lvl == 0 || d != dim {
                continue;
            }
            let r = RADII[lvl.min(5) as usize];
            if (crop_pos[0] - hpos[0]).abs() <= r
                && (crop_pos[2] - hpos[2]).abs() <= r
                && (crop_pos[1] - hpos[1]).abs() <= 1
            {
                let cand = (lvl, *hpos);
                if best.is_none_or(|b| cand > b) {
                    best = Some(cand);
                }
            }
        }
        best == Some((heart_level, heart_pos))
    }

    fn trigger_highlight(&self, dim: &str, pos: [i32; 3]) {
        if let Ok(mut map) = self.highlights.lock() {
            map.insert((dim.to_owned(), pos), HIGHLIGHT_TICKS);
        }
    }

    fn queue_restore(&self, dim: &str, pos: [i32; 3], level: u32, progress: u32) {
        if level == 0 && progress == 0 {
            return;
        }
        if let Ok(mut map) = self.pending_restore.lock() {
            map.insert((dim.to_owned(), pos), (level.min(5), progress));
        }
    }

    fn take_restore(&self, dim: &str, pos: [i32; 3]) -> Option<(u32, u32)> {
        self.pending_restore
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&(dim.to_owned(), pos)))
    }

    fn take_highlight_tick(&self, dim: &str, pos: [i32; 3]) -> bool {
        let Ok(mut map) = self.highlights.lock() else {
            return false;
        };
        let key = (dim.to_owned(), pos);
        if let Some(left) = map.get_mut(&key) {
            if *left > 0 {
                *left -= 1;
                return true;
            }
            map.remove(&key);
        }
        false
    }
}

fn read_saved_from_stack(stack: &ItemStack) -> Option<(u32, u32)> {
    let patch = stack.components()?.as_nbt();
    let custom = match patch.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(c)) => c,
        _ => return None,
    };
    let level = saved_u32(custom, "seedheart_level").min(5);
    let progress = saved_u32(custom, "seedheart_progress");
    if level > 0 || progress > 0 {
        Some((level, progress))
    } else {
        None
    }
}

fn saved_u32(nbt: &Compound, key: &str) -> u32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => u32::try_from(*v).unwrap_or(0),
        _ => 0,
    }
}

fn set_saved_u32(nbt: &mut Compound, key: &str, value: u32) {
    nbt.insert(key.into(), Tag::Int(i32::try_from(value).unwrap_or(i32::MAX)));
}

fn in_place_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

fn max_crop_age(block_id: &str) -> Option<u32> {
    match block_id {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" => Some(7),
        "minecraft:beetroots" => Some(3),
        "minecraft:melon_stem" | "minecraft:pumpkin_stem" => Some(7),
        "minecraft:torchflower_crop" => Some(1),
        _ => None,
    }
}

/// Vanilla max column height for pillar crops accelerated by Seed Heart v0.1.2.
fn tall_crop_max_height(block_id: &str) -> Option<i32> {
    match block_id {
        "minecraft:sugar_cane" => Some(3),
        "minecraft:cactus" => Some(3),
        "minecraft:bamboo" => Some(16),
        _ => None,
    }
}

fn is_water_source(host: &dyn Host, lv: &LevelRef, pos: [i32; 3]) -> bool {
    let is_water = lv
        .block(host, pos)
        .is_some_and(|b| b.id(host) == "minecraft:water");
    if !is_water {
        return false;
    }
    lv.block_property(host, pos, "level").as_deref() == Some("0")
}

fn is_air(host: &dyn Host, lv: &LevelRef, pos: [i32; 3]) -> bool {
    lv.block(host, pos)
        .is_some_and(|b| matches!(b.id(host).as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
}

fn cactus_can_grow_at(host: &dyn Host, lv: &LevelRef, pos: [i32; 3]) -> bool {
    if !is_air(host, lv, pos) {
        return false;
    }
    for [ox, oz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
        if !is_air(host, lv, [pos[0] + ox, pos[1], pos[2] + oz]) {
            return false;
        }
    }
    true
}

/// Grows the top block of a sugar cane, cactus, or bamboo column by one vanilla growth tick.
fn tick_tall_crop(
    host: &mut dyn ServerHost,
    lv: &LevelRef,
    dim: &str,
    base_pos: [i32; 3],
    block_id: &str,
    max_h: i32,
) {
    // Only tick from the base block of the column so one column = one plant.
    let below = [base_pos[0], base_pos[1] - 1, base_pos[2]];
    if lv.block(&*host, below).is_some_and(|b| b.id(&*host) == block_id) {
        return;
    }
    let mut top = base_pos;
    let mut height = 1i32;
    while height < max_h {
        let next = [top[0], top[1] + 1, top[2]];
        if lv.block(&*host, next).is_some_and(|b| b.id(&*host) == block_id) {
            top = next;
            height += 1;
        } else {
            break;
        }
    }
    if height >= max_h {
        return;
    }
    let above = [top[0], top[1] + 1, top[2]];
    if block_id == "minecraft:cactus" {
        if !cactus_can_grow_at(&*host, lv, above) {
            return;
        }
    } else if !is_air(&*host, lv, above) {
        return;
    }

    if block_id == "minecraft:bamboo" {
        let cmd = format!(
            "execute in {dim} run setblock {} {} {} minecraft:bamboo",
            above[0], above[1], above[2]
        );
        let _ = host.commands().run_command(&cmd);
        return;
    }

    // Sugar cane & cactus advance age 0..15; place new block above on 15.
    let age = lv
        .block_property(&*host, top, "age")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if age < 15 {
        let _ = host.set_block_property(top, "age", &(age + 1).to_string());
    } else {
        let _ = host.set_block_property(top, "age", "0");
        let cmd = format!(
            "execute in {dim} run setblock {} {} {} {block_id}",
            above[0], above[1], above[2]
        );
        let _ = host.commands().run_command(&cmd);
    }
}

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn container() -> ModContainer {
    let all = vec![0usize];
    ModContainer { facing: None,
        slots: 1,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: vec![0],
        outputs: vec![],
        menu: Some(MENU_ID.to_owned()),
    }
}

fn screen_layout() -> Screen {
    Screen {
        width: 176.0,
        height: 166.0,
        slots: vec![Some(mod_api::ScreenSlot { position: [80.0, 35.0], no_item_icon: None })],
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: false,
        ..Screen::default()
    }
}

struct HeartPart {
    shared: Arc<SharedState>,
}

#[mod_api::horizon_part]
impl BlockPart for HeartPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for HeartPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut c = Compound::new();
        c.insert("Level".into(), Tag::Int(0));
        c.insert("Progress".into(), Tag::Int(0));
        c.insert("Tick".into(), Tag::Int(0));
        Some(c)
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(screen_layout())
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let [x, y] = event.origin;
        // Background 176x166
        let _ = event.draw.sprite(
            GUI_TEXTURE,
            [0.0, 0.0, 176.0, 166.0],
            [x, y, 176.0, 166.0],
            None,
        );
        let level = event.data.first().copied().unwrap_or(0).clamp(0, 5) as usize;
        let progress = event.data.get(1).copied().unwrap_or(0).max(0) as u32;

        let title = tr(host, "container.seedheart.seed_heart", "Seed Heart");
        event
            .draw
            .text(&title, [x + 8.0, y + 7.0], 0xFF40_4040, false);

        // Sprout inside dome (11,19, 50x52), x2 scale = 32x32, bottom at y=63 -> top at y=31, center x=11+9=20
        let _ = event.draw.sprite(
            SPROUT_TEXTURES[level.min(5)],
            [0.0, 0.0, 16.0, 16.0],
            [x + 20.0, y + 31.0, 32.0, 32.0],
            None,
        );

        // 5 level indicator lights: sprite UV (176,8) 7x7 at x=107+i*13, y=37 (SPEC.md).
        for i in 0..level.min(5) {
            let ix = x + LIGHT_X0 + (i as f32) * LIGHT_STEP;
            let _ = event.draw.sprite(
                GUI_TEXTURE,
                [176.0, 8.0, LIGHT_SIZE, LIGHT_SIZE],
                [ix, y + LIGHT_Y, LIGHT_SIZE, LIGHT_SIZE],
                None,
            );
        }

        // Progress bar fill UV (0,170) 94x6 at (71,63)
        let (frac, label) = if level >= 5 {
            (1.0f32, tr(host, "gui.seedheart.max", "MAX"))
        } else {
            let need = THRESHOLDS[level];
            let f = (progress as f32 / need as f32).clamp(0.0, 1.0);
            (f, format!("{progress} / {need}"))
        };
        let fill_w = (frac * 94.0).round();
        if fill_w > 0.0 {
            let _ = event.draw.sprite(
                GUI_TEXTURE,
                [0.0, 170.0, fill_w, 6.0],
                [x + 71.0, y + 63.0, fill_w, 6.0],
                None,
            );
        }
        event
            .draw
            .text(&label, [x + 98.0, y + 73.0], 0xFF40_4040, false);

        // Zone label hint inside button area (146,14, 20x18)
        let zone = if level == 0 { 0 } else { RADII[level] * 2 + 1 };
        let ztxt = if zone == 0 {
            "-".to_owned()
        } else {
            format!("{zone}x{zone}")
        };
        event
            .draw
            .text(&ztxt, [x + 146.0, y + 3.0], 0xFF2D_6B3A, false);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let level = event.data.first().copied().unwrap_or(0).clamp(0, 5) as usize;
        let progress = event.data.get(1).copied().unwrap_or(0).max(0) as u32;
        if let Some(line) = tooltip_for(host, event.at, level, progress) {
            event.lines.push(line);
        }
    }

    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if !event.right && in_rect(event.at, RECT_ZONE_BTN) {
            return Some(BTN_SHOW_ZONE);
        }
        None
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if event.context.id == BTN_SHOW_ZONE {
            set_saved_u32(&mut event.entity.nbt, "Highlight", HIGHLIGHT_TICKS);
        }
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(lv) = in_place_level(host) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let dim = lv.dimension().id(&*host).unwrap_or_else(|| host.dimension().to_owned());
        let pos = event.pos;

        let mut level = saved_u32(&event.entity.nbt, "Level").min(5);
        let mut progress = saved_u32(&event.entity.nbt, "Progress");
        let tick = self.shared.next_tick(&dim, pos);
        let mut changed = false;

        if let Some((rlvl, rprog)) = self.shared.take_restore(&dim, pos) {
            level = rlvl.min(5);
            progress = rprog;
            set_saved_u32(&mut event.entity.nbt, "Level", level);
            set_saved_u32(&mut event.entity.nbt, "Progress", progress);
            changed = true;
        }

        self.shared.update_heart(&dim, pos, level);
        let stage_str = level.min(5).to_string();
        if lv.block_property(&*host, pos, "stage").as_deref() != Some(stage_str.as_str()) {
            let _ = host.set_block_property(pos, "stage", &stage_str);
        }

        // Sync water-surface roots: NEVER break/drop when water is removed; just hide/show roots.
        let below_heart = [pos[0], pos[1] - 1, pos[2]];
        let in_water_str = if is_water_source(&*host, &lv, below_heart) {
            "true"
        } else {
            "false"
        };
        if lv.block_property(&*host, pos, "in_water").as_deref() != Some(in_water_str) {
            let _ = host.set_block_property(pos, "in_water", in_water_str);
        }

        // 1. Seed consumption: 1 seed every 4 ticks (stops at level 4)
        if event.entity.items.is_empty() {
            event.entity.items.resize(1, None);
        }
        if level < 5 && tick % FEED_INTERVAL == 0 {
            if let Some(stack) = event.entity.items[0].as_ref() {
                let id = stack.item().id(&*host);
                if SharedState::is_seed_id(&id) && stack.count() > 0 {
                    let next_count = stack.count() - 1;
                    if next_count == 0 {
                        event.entity.items[0] = None;
                    } else {
                        let mut updated = stack.clone();
                        updated.set_count(next_count);
                        event.entity.items[0] = Some(updated);
                    }
                    progress += 1;
                    let need = THRESHOLDS[level as usize];
                    if progress >= need {
                        progress -= need;
                        level += 1;
                        self.shared.update_heart(&dim, pos, level);
                        self.shared.trigger_highlight(&dim, pos);
                    }
                    changed = true;
                }
            }
        }

        // 2. Growth pulse: every 60 ticks, boost crops on farmland in zone
        if level > 0 && tick % PULSE_INTERVAL == 0 {
            let r = RADII[level as usize];
            let chance = CHANCES[level as usize];
            let mut h = hash_u32(
                tick.wrapping_mul(374_761_393)
                    ^ (pos[0] as u32).wrapping_mul(668_265_263)
                    ^ (pos[2] as u32).wrapping_mul(2_246_822_519),
            );
            for dx in -r..=r {
                for dz in -r..=r {
                    for dy in -1..=1 {
                        let cpos = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                        if !self.shared.owns_crop(&dim, pos, level, cpos) {
                            continue;
                        }
                        let Some(block) = lv.block(&*host, cpos) else {
                            continue;
                        };
                        let bid = block.id(&*host);
                        if let Some(max_h) = tall_crop_max_height(&bid) {
                            let below_base = [cpos[0], cpos[1] - 1, cpos[2]];
                            if lv.block(&*host, below_base).is_some_and(|b| b.id(&*host) == bid) {
                                continue;
                            }
                            h = hash_u32(h.wrapping_add(1));
                            if (h % 100) < chance {
                                tick_tall_crop(host, &lv, &dim, cpos, &bid, max_h);
                            }
                            continue;
                        }
                        let Some(max_age) = max_crop_age(&bid) else {
                            continue;
                        };
                        // Check farmland directly underneath
                        let below = [cpos[0], cpos[1] - 1, cpos[2]];
                        let on_farmland = lv
                            .block(&*host, below)
                            .is_some_and(|b| b.id(&*host) == "minecraft:farmland");
                        if !on_farmland {
                            continue;
                        }
                        let age = lv
                            .block_property(&*host, cpos, "age")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(max_age);
                        if age >= max_age {
                            continue;
                        }
                        h = hash_u32(h.wrapping_add(1));
                        if (h % 100) < chance {
                            let next_age = (age + 1).to_string();
                            let _ = host.set_block_property(cpos, "age", &next_age);
                        }
                    }
                }
            }
        }

        // Sync saved state & menu data slots [level, progress]
        set_saved_u32(&mut event.entity.nbt, "Level", level);
        set_saved_u32(&mut event.entity.nbt, "Progress", progress);
        if event.entity.data.len() < 2 {
            event.entity.data.resize(2, 0);
        }
        let next_data = [level as i32, progress as i32];
        if event.entity.data[..2] != next_data {
            event.entity.data[..2].copy_from_slice(&next_data);
            changed = true;
        }
        let nbt_hl = saved_u32(&event.entity.nbt, "Highlight");
        if nbt_hl > 0 {
            self.shared.trigger_highlight(&dim, pos);
            set_saved_u32(&mut event.entity.nbt, "Highlight", 0);
            changed = true;
        }
        if self.shared.take_highlight_tick(&dim, pos) {
            changed = true;
        }
        *event.reply = if changed {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        if event.slot == 0 {
            Some(self.shared.is_seed_key(&event.stack.item()))
        } else {
            Some(false)
        }
    }
}

struct ClickPart {
    shared: Arc<SharedState>,
}

#[mod_api::horizon_part]
impl BlockPart for ClickPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if sneaking {
            let dim = click.dimension.key().id().to_string();
            self.shared.trigger_highlight(&dim, click.pos);
            return Some(InteractionResult::Success);
        }
        None
    }

    fn use_item_on(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        None
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        if let Some(stack) = event.stack {
            if let Some((lvl, prog)) = read_saved_from_stack(stack) {
                let dim = event
                    .level
                    .dimension()
                    .id(&*host)
                    .unwrap_or_else(|| host.dimension().to_owned());
                self.shared.queue_restore(&dim, event.pos, lvl, prog);
            }
        }
    }
}

struct HeartItemPart {
    shared: Arc<SharedState>,
}

/// Raycasts up to 5 blocks from player eye for a water source surface (like a lily pad).
fn try_place_on_water(
    shared: &SharedState,
    host: &mut dyn ServerHost,
    player_uuid: u128,
    hand: mod_api::Hand,
    stack: &ItemStack,
    max_dist: f64,
) -> Option<InteractionResult> {
    let lv = in_place_level(host)?;
    let dim = lv.dimension().id(&*host).unwrap_or_else(|| host.dimension().to_owned());
    let player = host.player(player_uuid)?;
    let ent = player.entity();
    let pos = ent.position(&*host)?;
    let [yaw_deg, pitch_deg] = ent.rotation(&*host)?;
    let sneaking = ent.is_shift_key_down(&*host) == Some(true);
    let eye_y = pos[1] + if sneaking { 1.27 } else { 1.62 };

    let yaw = (yaw_deg as f64).to_radians();
    let pitch = (pitch_deg as f64).to_radians();
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];

    let mut d = 0.05;
    while d <= max_dist {
        let bx = (pos[0] + dir[0] * d).floor() as i32;
        let by = (eye_y + dir[1] * d).floor() as i32;
        let bz = (pos[2] + dir[2] * d).floor() as i32;
        let bpos = [bx, by, bz];
        if let Some(block) = lv.block(&*host, bpos) {
            let bid = block.id(&*host);
            if bid == "minecraft:water" {
                if is_water_source(&*host, &lv, bpos) {
                    let place = [bx, by + 1, bz];
                    if is_air(&*host, &lv, place) {
                        let (lvl, prog) = read_saved_from_stack(stack).unwrap_or((0, 0));
                        shared.queue_restore(&dim, place, lvl, prog);
                        let cmd = format!(
                            "execute in {dim} run setblock {} {} {} {BLOCK_ID}[in_water=true,stage={lvl}]",
                            place[0], place[1], place[2]
                        );
                        let _ = host.commands().run_command(&cmd);
                        // Only consume the EXACT held stack if the block was actually placed!
                        let placed = lv
                            .block(&*host, place)
                            .is_some_and(|b| b.id(&*host) == BLOCK_ID);
                        if placed {
                            let mode = player.game_mode(&*host);
                            if mode != Some(GameMode::Creative) {
                                let remaining = stack.count().saturating_sub(1);
                                let next = if remaining == 0 {
                                    None
                                } else {
                                    let mut s = stack.clone();
                                    s.set_count(remaining);
                                    Some(s)
                                };
                                let slot = match hand {
                                    mod_api::Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
                                    mod_api::Hand::Off => Some(40u32),
                                };
                                if let Some(slot) = slot {
                                    let _ = player.set_inventory_slot(host, slot, next);
                                }
                            }
                            return Some(InteractionResult::SuccessServer);
                        }
                        let _ = shared.take_restore(&dim, place);
                        return Some(InteractionResult::Fail);
                    }
                }
                // Stop on flowing water or non-air surface above water (don't cancel normal clicks).
                return None;
            }
            if !matches!(bid.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") {
                return None;
            }
        }
        d += 0.05;
    }
    None
}

/// Places Seed Heart on the water surface directly above a clicked underwater spot.
fn place_above_water_column(
    shared: &SharedState,
    host: &mut dyn ServerHost,
    player_uuid: u128,
    hand: mod_api::Hand,
    stack: &ItemStack,
    start_water: [i32; 3],
) -> Option<InteractionResult> {
    let lv = in_place_level(host)?;
    let dim = lv.dimension().id(&*host).unwrap_or_else(|| host.dimension().to_owned());
    let mut top = start_water;
    // Walk up at most 6 blocks to find the water surface.
    for _ in 0..6 {
        let above = [top[0], top[1] + 1, top[2]];
        if lv.block(&*host, above).is_some_and(|b| b.id(&*host) == "minecraft:water") {
            top = above;
        } else {
            break;
        }
    }
    if !is_water_source(&*host, &lv, top) {
        return None;
    }
    let place = [top[0], top[1] + 1, top[2]];
    if !is_air(&*host, &lv, place) {
        return None;
    }
    let player = host.player(player_uuid)?;
    let (lvl, prog) = read_saved_from_stack(stack).unwrap_or((0, 0));
    shared.queue_restore(&dim, place, lvl, prog);
    let cmd = format!(
        "execute in {dim} run setblock {} {} {} {BLOCK_ID}[in_water=true,stage={lvl}]",
        place[0], place[1], place[2]
    );
    let _ = host.commands().run_command(&cmd);
    let placed = lv
        .block(&*host, place)
        .is_some_and(|b| b.id(&*host) == BLOCK_ID);
    if placed {
        if player.game_mode(&*host) != Some(GameMode::Creative) {
            let remaining = stack.count().saturating_sub(1);
            let next = if remaining == 0 {
                None
            } else {
                let mut s = stack.clone();
                s.set_count(remaining);
                Some(s)
            };
            let slot = match hand {
                mod_api::Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
                mod_api::Hand::Off => Some(40u32),
            };
            if let Some(slot) = slot {
                let _ = player.set_inventory_slot(host, slot, next);
            }
        }
        return Some(InteractionResult::SuccessServer);
    }
    let _ = shared.take_restore(&dim, place);
    None
}

#[mod_api::horizon_part]
impl ItemPart for HeartItemPart {
    fn use_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let lv = in_place_level(server)?;
        // Only intercept when vanilla would replace a water block (never solid-block placement!).
        let target = [
            event.pos[0] + event.face[0],
            event.pos[1] + event.face[1],
            event.pos[2] + event.face[2],
        ];
        if lv.block(&*server, target).is_some_and(|b| b.id(&*server) == "minecraft:water") {
            return place_above_water_column(
                &self.shared,
                server,
                event.player,
                event.hand,
                event.stack,
                target,
            );
        }
        None
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        try_place_on_water(&self.shared, server, event.player, event.hand, event.stack, 5.0)
    }
}

struct SeedMenuRules;

#[mod_api::horizon_part]
impl MenuPart for SeedMenuRules {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != MENU_ID {
            return;
        }
        if event.slot == 0 {
            let item = event.stack.item().id(host);
            event.may_place = SharedState::is_seed_id(&item);
        }
    }
}

#[derive(Default)]
struct SeedHeartMod {
    shared: Arc<SharedState>,
}

#[mod_api::horizon_mod]
impl Hooks for SeedHeartMod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let mut keys = Vec::with_capacity(ACCEPTED_SEEDS.len());
        for id in ACCEPTED_SEEDS {
            keys.push(registrar.item_key(id));
        }
        if let Ok(mut guard) = self.shared.seed_keys.lock() {
            *guard = keys;
        }
        if let Ok(mut g) = self.shared.pollen_key.lock() {
            *g = Some(registrar.particle_key("minecraft:spore_blossom_air"));
        }

        let block = registrar.block_key(BLOCK_ID);
        let item_key = registrar.item_key(BLOCK_ID);
        if let Ok(mut g) = self.shared.heart_block_key.lock() {
            *g = Some(block);
        }
        if let Ok(mut g) = self.shared.heart_item_key.lock() {
            *g = Some(item_key);
        }
        registrar.block_container(&block, container());
        let kind: BlockEntityTypeKey = registrar
            .block_entity_type(BLOCK_ID)
            .blocks(&[BLOCK_ID])
            .build();
        let _ = registrar.block_entity_part(
            &kind,
            HeartPart {
                shared: Arc::clone(&self.shared),
            },
        );
        let _ = registrar.block_part(
            block,
            ClickPart {
                shared: Arc::clone(&self.shared),
            },
        );
        let _ = registrar.menu_part(MENU_ID, SeedMenuRules);
        let _ = registrar.item_part(
            item_key,
            HeartItemPart {
                shared: Arc::clone(&self.shared),
            },
        );
    }

    fn block_drops(&self, host: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let block_key = self.shared.heart_block_key.lock().ok().and_then(|g| *g);
        let item_key = self.shared.heart_item_key.lock().ok().and_then(|g| *g);
        if block_key != Some(event.state.block()) {
            return Flow::Continue;
        }
        let Some(be) = event.block_entity else {
            return Flow::Continue;
        };
        let Some(nbt) = host.block_entity_data(be) else {
            return Flow::Continue;
        };
        let level = saved_u32(&nbt, "Level").min(5);
        let progress = saved_u32(&nbt, "Progress");
        if level == 0 && progress == 0 {
            return Flow::Continue;
        }
        let mut custom = Compound::new();
        set_saved_u32(&mut custom, "seedheart_level", level);
        set_saved_u32(&mut custom, "seedheart_progress", progress);
        let mut patch = Compound::new();
        patch.insert("minecraft:max_stack_size".into(), Tag::Int(1));
        let mut name_comp = Compound::new();
        if level >= 5 || progress == 0 {
            name_comp.insert(
                "translate".into(),
                Tag::String("item.seedheart.seed_heart.level".into()),
            );
            name_comp.insert(
                "with".into(),
                Tag::List(vec![Tag::String(level.to_string().as_str().into())]),
            );
        } else {
            let need = THRESHOLDS[level as usize];
            name_comp.insert(
                "translate".into(),
                Tag::String("item.seedheart.seed_heart.level_progress".into()),
            );
            name_comp.insert(
                "with".into(),
                Tag::List(vec![
                    Tag::String(level.to_string().as_str().into()),
                    Tag::String(progress.to_string().as_str().into()),
                    Tag::String(need.to_string().as_str().into()),
                ]),
            );
        }
        patch.insert("minecraft:item_name".into(), Tag::Compound(name_comp));
        patch.insert("minecraft:custom_data".into(), Tag::Compound(custom));
        for drop in event.drops.iter_mut() {
            if item_key == Some(drop.stack.item()) {
                let _ = drop.stack.set_components(patch.clone());
            }
        }
        Flow::Continue
    }

    fn block_animate_tick(&self, host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent<'_>) {
        if event.state.block().id(&*host) != BLOCK_ID {
            return;
        }
        if event.random.next_int_bound(6).unwrap_or(1) == 0 {
            if let Ok(guard) = self.shared.pollen_key.lock() {
                if let Some(key) = *guard {
                    let at = [
                        event.pos[0] as f64 + 0.5,
                        event.pos[1] as f64 + 0.75,
                        event.pos[2] as f64 + 0.5,
                    ];
                    host.add_particle(&ParticleOptions::simple(key), at, [0.0, 0.02, 0.0]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_filter_accepts_only_five_seeds() {
        for s in ACCEPTED_SEEDS {
            assert!(SharedState::is_seed_id(s), "should accept {s}");
        }
        assert!(!SharedState::is_seed_id("minecraft:diamond"));
        assert!(!SharedState::is_seed_id("minecraft:dirt"));
    }

    #[test]
    fn thresholds_radii_chances_match_spec() {
        assert_eq!(THRESHOLDS, [16, 32, 64, 128, 256]);
        assert_eq!(RADII, [0, 2, 4, 6, 8, 10]);
        assert_eq!(CHANCES, [0, 3, 6, 9, 12, 32]);
    }

    #[test]
    fn range_all_directions_and_levels() {
        let state = SharedState::default();
        for lvl in 1..=5u32 {
            let r = RADII[lvl as usize];
            state.update_heart("minecraft:overworld", [0, 64, 0], lvl);
            // All 4 cardinal directions & 4 corners at exact edge + dy in -1..=1
            for dy in -1..=1 {
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [r, 64 + dy, 0]));
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [-r, 64 + dy, 0]));
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [0, 64 + dy, r]));
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [0, 64 + dy, -r]));
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [r, 64 + dy, r]));
                assert!(state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [-r, 64 + dy, -r]));
            }
            // Strictly outside horizontal & vertical bounds
            assert!(!state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [r + 1, 64, 0]));
            assert!(!state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [0, 64, -(r + 1)]));
            assert!(!state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [0, 66, 0]));
            assert!(!state.owns_crop("minecraft:overworld", [0, 64, 0], lvl, [0, 62, 0]));
        }
    }

    #[test]
    fn two_adjacent_hearts_different_levels_no_stack() {
        let state = SharedState::default();
        let a = [0, 64, 0];
        let b = [1, 64, 0];
        state.update_heart("minecraft:overworld", a, 1);
        state.update_heart("minecraft:overworld", b, 3);
        // Overlap belongs ONLY to higher-level heart B
        assert!(!state.owns_crop("minecraft:overworld", a, 1, [0, 64, 1]));
        assert!(state.owns_crop("minecraft:overworld", b, 3, [0, 64, 1]));
    }

    #[test]
    fn two_adjacent_hearts_same_level_no_double_boost() {
        let state = SharedState::default();
        let a = [0, 64, 0];
        let b = [1, 64, 0];
        state.update_heart("minecraft:overworld", a, 2);
        state.update_heart("minecraft:overworld", b, 2);
        // Exactly ONE of the two owns every overlapping crop (never both!)
        for dx in -4..=5 {
            for dz in -4..=4 {
                let c = [dx, 64, dz];
                let oa = state.owns_crop("minecraft:overworld", a, 2, c);
                let ob = state.owns_crop("minecraft:overworld", b, 2, c);
                assert!(!(oa && ob), "double boost at {c:?}");
            }
        }
    }

    #[test]
    fn tall_crop_vanilla_heights() {
        assert_eq!(tall_crop_max_height("minecraft:sugar_cane"), Some(3));
        assert_eq!(tall_crop_max_height("minecraft:cactus"), Some(3));
        assert_eq!(tall_crop_max_height("minecraft:bamboo"), Some(16));
        assert_eq!(tall_crop_max_height("minecraft:wheat"), None);
    }
}

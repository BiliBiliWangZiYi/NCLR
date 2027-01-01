//! Crafted hearths and bound bundles. Loose wood has its own block states.
pub(crate) mod bow;
pub(crate) mod bundling;
pub(crate) mod cooking;
pub(crate) mod ember;
pub(crate) mod firewood;
pub(crate) mod frame;
mod loose;
pub(crate) mod remainder;
pub(crate) mod strike;
use crate::lang::{number, tr};
use crate::tinder::{AMADOU, BARK, FLUFF, PUNK};
use mod_api::*;
use std::sync::OnceLock;

const IGNITION: i32 = 40;
const BASE_WOOD: i32 = 4;
const HEARTH: &str = "civilization:hearth";
const WOOD: &str = "civilization:firewood";
const BUNDLE: &str = "civilization:firewood_bundle";
pub(crate) const NEST: &str = "civilization:tinder_nest";
const ASH: &str = "civilization:wood_ash";
#[cfg(test)]
const STICK: &str = "minecraft:stick";
struct Keys {
    block: BlockKey,
    loose: BlockKey,
    wood: ItemKey,
    cord: ItemKey,
    bundle: ItemKey,
    tinder: [ItemKey; 4],
    bark: ItemKey,
    ash: ItemKey,
    board: ItemKey,
    shaft: BlockKey,
    winding: BlockKey,
    spit: ItemKey,
    griddle: ItemKey,
    burnt: ItemKey,
    cone: ItemKey,
    steam: ParticleKey,
    drill_smoke: ParticleKey,
    smoke: ParticleKey,
    spark: ParticleKey,
}
static KEYS: OnceLock<Keys> = OnceLock::new();

// The defaults hook runs before datapack tags are available.
pub fn stack_limit(id: &str) -> Option<u32> {
    let name = id.strip_prefix("minecraft:")?;
    match name.strip_prefix("stripped_").unwrap_or(name) {
        "stick" => Some(1),
        "crimson_stem" | "warped_stem" | "bamboo_block" => Some(1),
        n if n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_hyphae") => Some(1),
        _ => None,
    }
}

pub fn items(e: &mut ItemsEvent) {
    bow::items(e);
    for (id, size) in [
        (cooking::SPIT, 8),
        (cooking::STONE, 1),
        (cooking::BURNT, 16),
        (cooking::CONE, 16),
        (WOOD, 8),
        (HEARTH, 1),
        (BUNDLE, 1),
        (NEST, 16),
        (ASH, 64),
        (bow::BOARD, 8),
    ] {
        let mut item = Item::new(id, "minecraft:stick");
        item.max_stack_size = Some(size);
        item.components
            .push(("minecraft:cooking_fuel".into(), None));
        e.items.push(item);
    }
}
pub fn blocks(e: &mut BlocksEvent) {
    bow::blocks(e);
    loose::blocks(e);
    let mut b = Block::new(HEARTH, "minecraft:moss_carpet").with_item(false);
    b.properties = BlockProperties {
        hardness: Some(0.4),
        occludes: Some(false),
        replaceable: Some(false),
        push_reaction: Some(PushReaction::Popped),
        ..Default::default()
    };
    b.state_properties.insert(
        "stage".into(),
        BlockStateProperty::Enum {
            values: stages().map(String::from).collect(),
        },
    );
    b.default_state.insert("stage".into(), "unlit".into());
    let shapes = BlockShapes {
        properties: vec!["stage".into()],
        values: stages()
            .map(|stage| {
                let bounds = match stage {
                    stage if PILES.contains(&stage) => return (stage.into(), pile_shapes(stage)),
                    "unlit" | "small" | "roaring" => {
                        return (
                            stage.into(),
                            vec![
                                [0.06, 0., 0.1, 0.94, 0.25, 0.94],
                                [0.18, 0.25, 0.18, 0.82, 0.52, 0.82],
                                [0.34, 0.52, 0.34, 0.66, 0.82, 0.66],
                            ],
                        );
                    }
                    "coals" => [0., 0., 0., 1., 0.33, 1.],
                    "ash" => [0.125, 0., 0.125, 0.875, 0.125, 0.875],
                    _ => [0.0625, 0., 0.0625, 0.9375, 0.3125, 0.9375],
                };
                (stage.into(), vec![bounds])
            })
            .collect(),
        default: None,
    };
    // Only the selection outline includes thin tools. Players don't stand on skewers.
    b.state_properties.insert(
        "rack".into(),
        BlockStateProperty::Enum {
            values: (0..32).map(|i| i.to_string()).collect(),
        },
    );
    b.default_state.insert("rack".into(), "0".into());
    let mut outline = BlockShapes {
        properties: vec!["stage".into(), "rack".into()],
        values: Default::default(),
        default: None,
    };
    for (stage, base) in &shapes.values {
        for rack in 0..32 {
            let mut boxes = base.clone();
            if !PILES.contains(&stage.as_str()) {
                cooking::outline(&mut boxes, rack);
            }
            outline.values.insert(format!("{stage},{rack}"), boxes);
        }
    }
    b.state_light = Some(StateLight {
        properties: vec!["stage".into()],
        values: stages()
            .map(|stage| (stage.to_owned(), fire_light(stage)))
            .collect(),
        default: None,
    });
    b.shapes = Some(outline);
    b.collision_shapes = Some(shapes);
    e.blocks.push(b);
}
pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(HEARTH);
    let _ = KEYS.set(Keys {
        block,
        loose: r.block_key(loose::ID),
        wood: r.item_key(WOOD),
        cord: r.item_key(crate::tools::FIBER_CORD_ID),
        bundle: r.item_key(BUNDLE),
        tinder: [NEST, FLUFF, PUNK, AMADOU].map(|id| r.item_key(id)),
        bark: r.item_key(BARK),
        ash: r.item_key(ASH),
        board: r.item_key(bow::BOARD),
        shaft: r.block_key("minecraft:stripped_oak_log"),
        winding: r.block_key("minecraft:sandstone"),
        spit: r.item_key(cooking::SPIT),
        griddle: r.item_key(cooking::STONE),
        burnt: r.item_key(cooking::BURNT),
        cone: r.item_key(cooking::CONE),
        steam: r.particle_key("civilization:hearth_steam"),
        drill_smoke: r.particle_key("minecraft:smoke"),
        spark: r.particle_key("civilization:strike_spark"),
        smoke: r.particle_key("minecraft:campfire_cosy_smoke"),
    });
    bow::register(r);
    ember::register(r);
    bundling::register(r);
    strike::register(r);
    let be = r.block_entity_type(HEARTH).blocks(&[HEARTH]).build();
    let _ = r.block_entity_part(&be, Hearth);
}

const PILES: [&str; 4] = ["stack_1", "stack_2", "stack_3", "stack_4"];

fn stages() -> impl Iterator<Item = &'static str> {
    [
        "unlit", "small", "roaring", "banked", "ash", "coals", "hot_ash",
    ]
    .into_iter()
    .chain(PILES)
}

// Cross sections in model pixels, from the ground up. Each row spans the
// length of the bundle. Keep the rope and the irregular ends inside its bounds.
fn pile_shapes(stage: &str) -> Vec<[f64; 6]> {
    let bands: &[(u8, u8, u8)] = match stage {
        "stack_1" => &[(0, 5, 8), (5, 7, 6)],
        "stack_2" => &[(0, 2, 8), (2, 7, 12), (7, 10, 8)],
        "stack_3" => &[
            (0, 3, 10),
            (3, 5, 12),
            (5, 8, 14),
            (8, 10, 12),
            (10, 13, 10),
        ],
        "stack_4" => &[(0, 2, 10), (2, 12, 16), (12, 15, 10)],
        _ => unreachable!(),
    };
    bands
        .iter()
        .map(|&(bottom, top, width)| {
            let half = f64::from(width) / 32.;
            [
                0.,
                f64::from(bottom) / 16.,
                0.5 - half,
                1.,
                f64::from(top) / 16.,
                0.5 + half,
            ]
        })
        .collect()
}

// Fuel is stored in tenths of a tick so banking never loses precision.
const UNIT: i32 = 105 * 20 * 10;
const HOT: i32 = 30 * 20;
const STEADY: i32 = HOT + 45 * 20;
const RESIDUAL: i32 = 45 * 20;
const EMBER_WARMUP: i32 = 5 * 20;
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Tinder {
    #[default]
    None,
    Nest,
    Fluff,
    Punk,
    Amadou,
}
impl Tinder {
    fn read(value: i32) -> Self {
        match value {
            1 => Self::Nest,
            2 => Self::Fluff,
            3 => Self::Punk,
            4 => Self::Amadou,
            _ => Self::None,
        }
    }
    fn sparks(self) -> bool {
        matches!(self, Self::Fluff | Self::Punk | Self::Amadou)
    }
    fn key(self, k: &Keys) -> Option<ItemKey> {
        k.tinder.get((self as usize).checked_sub(1)?).copied()
    }
}
#[derive(Default, Debug, PartialEq)]
struct Fire {
    groups: u8,
    wood: i32,
    tinder: Tinder,
    bark: bool,
    strike_progress: i32,
    fuel: i32,
    heat: i32,
    banked: bool,
    ash: i32,
    dimension: String,
    residual: i32,
    kitchen: cooking::Kitchen,
}
impl Fire {
    fn read(data: &Compound) -> Self {
        let mut f = Self::default();
        for (key, value) in data {
            match (key.to_string_lossy().as_str(), value) {
                ("groups", Tag::Int(v)) => f.groups = (*v).clamp(0, bundling::MAX.into()) as u8,
                ("wood", Tag::Int(v)) => f.wood = *v,
                ("nest", Tag::Int(v)) => f.tinder = Tinder::read(*v),
                ("bark", Tag::Int(v)) => f.bark = *v != 0,
                // Preserve the saved key for partially completed flint strikes.
                ("drill", Tag::Int(v)) => f.strike_progress = *v,
                ("fuel", Tag::Int(v)) => f.fuel = *v,
                ("heat", Tag::Int(v)) => f.heat = *v,
                ("banked", Tag::Int(v)) => f.banked = *v != 0,
                ("ash", Tag::Int(v)) => f.ash = *v,
                ("residual", Tag::Int(v)) => f.residual = (*v).clamp(0, RESIDUAL),
                ("dimension", Tag::String(v)) => f.dimension = v.to_string_lossy(),
                _ => {}
            }
        }
        f.kitchen = cooking::Kitchen::read(data);
        f
    }
    fn save(&self) -> Compound {
        let Tag::Compound(mut data) = Tag::compound([
            ("groups", Tag::Int(self.groups.into())),
            ("wood", Tag::Int(self.wood)),
            ("nest", Tag::Int(self.tinder as i32)),
            ("bark", Tag::Int(self.bark as i32)),
            ("drill", Tag::Int(self.strike_progress)),
            ("fuel", Tag::Int(self.fuel)),
            ("heat", Tag::Int(self.heat)),
            ("banked", Tag::Int(self.banked as i32)),
            ("ash", Tag::Int(self.ash)),
            ("residual", Tag::Int(self.residual)),
            ("dimension", Tag::String(self.dimension.as_str().into())),
        ]) else {
            unreachable!()
        };
        self.kitchen.save(&mut data, false);
        data
    }
    fn stage(&self) -> &'static str {
        if self.groups > 0 {
            PILES[usize::from(self.groups - 1)]
        } else if self.fuel == 0 {
            if self.residual > 0 {
                "hot_ash"
            } else if self.ash > 0 {
                "ash"
            } else {
                "unlit"
            }
        } else if self.banked {
            "banked"
        } else if self.heat >= STEADY {
            "coals"
        } else if self.heat >= HOT {
            "roaring"
        } else {
            "small"
        }
    }
    fn status(&self, weather: &str) -> Text {
        let label = match self.stage() {
            "banked" => "action.civilization.hearth.banked",
            "coals" => "action.civilization.hearth.coals",
            "roaring" => "action.civilization.hearth.roaring",
            _ => "action.civilization.hearth.small",
        };
        let status = Text::translate(
            "action.civilization.hearth.status",
            vec![
                tr(label),
                number(self.heat.min(HOT) * 100 / HOT),
                number(self.fuel / if self.banked { 20 } else { 200 }),
                tr(weather),
            ],
        );
        if self.banked {
            status.append(tr("action.civilization.hearth.unbank"))
        } else if self.heat >= HOT {
            status.append(tr("action.civilization.hearth.bank"))
        } else {
            status
        }
    }

    fn strike(&mut self, speed: i32) -> bool {
        let rate = match self.tinder {
            Tinder::Fluff => 2,
            Tinder::Punk => 4,
            Tinder::Amadou => 8,
            _ => return false,
        };
        if self.wood == 0 || speed == 0 {
            return false;
        }
        self.strike_progress += rate * if self.bark && speed == 1 { 2 } else { speed };
        if self.strike_progress < IGNITION {
            return false;
        }
        self.light(0)
    }
    fn light_from_ember(&mut self, id: &str) -> Option<i32> {
        let warmup = match id {
            FLUFF | NEST if self.tinder != Tinder::None => HOT,
            PUNK | AMADOU => EMBER_WARMUP,
            _ => return None,
        };
        self.light(HOT - warmup).then_some(warmup)
    }

    fn light(&mut self, initial_heat: i32) -> bool {
        if !(1..=8).contains(&self.wood) || self.fuel != 0 || self.groups != 0 || self.ash != 0 {
            return false;
        }
        self.heat = initial_heat;
        self.fuel = self.wood * UNIT;
        self.wood = 0;
        self.tinder = Tinder::None;
        self.bark = false;
        self.strike_progress = 0;
        true
    }

    fn tick(&mut self, rain: bool) -> u16 {
        let finished = self.kitchen.tick(self.stage());
        if self.fuel == 0 {
            self.residual = (self.residual - if rain { 4 } else { 1 }).max(0);
            return finished;
        }
        let cost = if self.banked { 1 } else { 10 };
        let old = self.fuel;
        self.fuel = (old - cost * if rain { 4 } else { 1 }).max(0);
        if self.fuel == 0 || (old - 1) / UNIT != (self.fuel - 1) / UNIT {
            self.ash += 1;
        }
        if self.fuel == 0 {
            self.banked = false;
            self.residual = RESIDUAL;
            self.heat = 0;
        } else if !self.banked {
            self.heat = (self.heat + 1).min(STEADY);
        }
        finished
    }
}
// The journal and the level use the same emission point, cadence and particle.
pub(crate) fn smoke(heat: i32, [x, y, z]: [i32; 3]) -> Option<(i64, SceneParticle)> {
    let k = KEYS.get()?;
    let (period, key) = if heat < HOT {
        (5, k.smoke)
    } else if heat >= STEADY {
        (70, k.drill_smoke)
    } else {
        (22, k.smoke)
    };
    Some((
        period,
        SceneParticle::new(
            ParticleOptions::simple(key),
            [x as f64 + 0.5, y as f64 + 0.34, z as f64 + 0.5],
            [0., 0.065, 0.],
        ),
    ))
}

pub(crate) fn drill_smoke() -> Option<ParticleOptions> {
    Some(ParticleOptions::simple(KEYS.get()?.drill_smoke))
}

struct Hearth;
#[mod_api::horizon_part]
impl BlockPart for Hearth {}
fn fire_light(stage: &str) -> u8 {
    match stage {
        "small" | "banked" => 3,
        "roaring" => 15,
        "coals" => 11,
        "hot_ash" => 5,
        _ => 0,
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Hearth {
    fn block_entity(&self, _: LevelSide, e: &mut BlockEntityEvent) -> Option<Compound> {
        (e.block == HEARTH).then(|| Fire::default().save())
    }
    fn block_entity_update_tag(&self, e: &mut BlockEntityUpdateTagEvent) -> Option<Compound> {
        let f = Fire::read(&e.entity.nbt);
        let mut data = Compound::default();
        data.insert("nest".into(), Tag::Int(f.tinder as i32));
        data.insert("bark".into(), Tag::Int(f.bark as i32));
        f.kitchen.save(&mut data, true);
        Some(data)
    }
    fn block_entity_submit(&self, h: &dyn ClientHost, e: &mut BlockEntitySubmitEvent) {
        if crate::journal::submit_preview(h, e) {
            return;
        }
        cooking::draw(h, e);
        frame::contents(e);
    }
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickEvent) {
        let mut f = Fire::read(&e.entity.nbt);
        if f.fuel == 0 && f.residual == 0 {
            *e.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let before = f.stage();
        let [x, y, z] = e.pos;
        let level = h.level(&f.dimension);
        if !f.banked
            && f.fuel > 0
            && let Some(level) = level
            && let Some((period, smoke)) = smoke(f.heat, e.pos)
        {
            let time = level.game_time(h).unwrap_or_default();
            if (time + i64::from(x) + i64::from(z)).rem_euclid(period) == 0 {
                let _ =
                    level.send_particles(h, &smoke.options, None, smoke.pos, smoke.velocity, 1., 0);
            }
        }
        let rain = level
            .and_then(|l| crate::paleo::raining(h, l, [x, y + 1, z]))
            .unwrap_or(false);
        let old_visual = f.kitchen.visual();
        let finished = f.tick(rain);
        if old_visual != f.kitchen.visual() {
            h.block_entity_sync(e.pos);
        }
        if let (Some(level), Some(k)) = (level, KEYS.get()) {
            f.kitchen.effects(h, level, e.pos, before, finished, k);
        }
        if before != f.stage() {
            let _ = h.set_block_property(e.pos, "stage", f.stage());
        }
        e.entity.nbt = f.save();
    }
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        e: &mut PreRemoveSideEffectsEvent,
    ) {
        let Some(k) = KEYS.get() else { return };
        let f = Fire::read(&e.entity.nbt);
        f.kitchen.drops(k, e.drops);
        if let Some(stack) = bundling::bundle(k.bundle, f.groups) {
            e.drops.push(stack);
        }
        if let Some(key) = f.tinder.key(k) {
            e.drops.push(ItemStack::of(key));
        }
        for (key, mut n, cap) in [
            (k.wood, f.wood, 8),
            (k.bark, f.bark as i32, 1),
            (k.ash, f.ash, 64),
        ] {
            while n > 0 {
                e.drops
                    .push(ItemStack::new(key, n.min(cap) as u32).unwrap());
                n -= cap;
            }
        }
    }
}

fn climate(h: &dyn ServerHost, l: LevelRef, [x, y, z]: [i32; 3]) -> (&'static str, i32) {
    let above = [x, y + 1, z];
    if crate::paleo::raining(h, l, above) == Some(true) {
        return ("action.civilization.climate.rain", 0);
    }
    let biome = l.biome_at(h, above).unwrap_or_default();
    if biome.contains("swamp")
        || [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|[dx, dz]| {
            [y, y - 1].iter().any(|&a| {
                l.block_state(h, [x + dx, a, z + dz])
                    .is_some_and(|s| s.block().id(h) == "minecraft:water")
            })
        })
    {
        return ("action.civilization.climate.damp", 1);
    }
    if l.can_see_sky(h, above) == Some(false) || crate::paleo::covered(h, l, above) {
        return ("action.civilization.climate.cover", 4);
    }
    if ["desert", "badlands", "savanna"]
        .iter()
        .any(|name| biome.contains(name))
    {
        return ("action.civilization.climate.dry", 4);
    }
    ("action.civilization.climate.open", 2)
}

fn place(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    l: LevelRef,
    pos: [i32; 3],
    id: &str,
    groups: u8,
) -> Option<bool> {
    let [x, y, z] = pos;
    let at = [x, y + 1, z];
    if !p.may_interact(h, at)?
        || !l.block_face_sturdy(h, pos, BlockFace::Up, SupportType::Full)?
        || l.block_state(h, at)?.block().id(h) != "minecraft:air"
    {
        let _ = p.action_bar(h, tr("action.civilization.place"));
        return Some(false);
    }
    if id == WOOD {
        return loose::set(h, l, at, 1);
    }
    let initial = Fire {
        groups,
        wood: if id == HEARTH { BASE_WOOD } else { 0 },
        dimension: p.dimension(h)?.to_string(),
        ..Default::default()
    };
    let block = h.block_state_id(&format!("{HEARTH}[stage={}]", initial.stage()))?;
    if l.set_block(h, at, block, BlockUpdateFlags::CLIENTS) != Ok(true) {
        return Some(false);
    }
    if h.block_entity(l, at)
        .and_then(|be| be.replace_data(h, initial.save()).ok())
        .is_none()
    {
        l.remove_block(h, at, false);
        return Some(false);
    }
    Some(true)
}

pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let k = KEYS.get()?;
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let pos = e.click.pos;
    if p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return None;
    }
    let state = l.block_state(h, pos)?;
    let held = e.click.stack.map(|s| s.item().id(h)).unwrap_or_default();
    let id = held.as_str();
    let ember_end = e.click.stack.and_then(ember::deadline);
    let sneak = p.entity().is_shift_key_down(h)?;
    let creative = p.is_creative(h)?;
    let living = LivingRef::new(p.entity());
    let mut consume = 0;
    let mut wear = false;
    let mut return_cord = false;
    let mut output = None;
    let mut pickup = None;
    let mut cooked_by = None;
    let mut practice = None;
    let held_groups = match id {
        BUNDLE => bundling::groups(e.click.stack?),
        _ => 0,
    };
    let msg;
    if state.block() == k.loose {
        let n = state
            .property(&h.block_states(), "count")
            .ok()??
            .parse::<u8>()
            .ok()?;
        if id == WOOD && n < loose::MAX {
            if !loose::set(h, l, pos, n + 1)? {
                return Some(());
            }
            consume = 1;
            msg = Text::translate("action.civilization.wood.loose", vec![number(n + 1)]);
        } else {
            msg = Text::translate("action.civilization.wood.hint", vec![number(n)]);
        }
    } else if state.block() != k.block {
        if (matches!(id, WOOD | HEARTH) || (held_groups > 0 && !sneak))
            && e.click.hit.face == [0, 1, 0]
        {
            if !place(h, p, l, pos, id, held_groups)? {
                return Some(());
            }
            consume = 1;
            msg = tr(if held_groups > 0 {
                "action.civilization.bundle.placed"
            } else if id == HEARTH {
                "action.civilization.hearth.placed"
            } else {
                "action.civilization.wood.placed"
            });
        } else if id.ends_with("_axe")
            && h.block_in_tag(state.block(), "minecraft:logs") == Some(true)
        {
            if crate::trees::standing(h, l, pos, state)
                || false
                || !l.remove_block(h, pos, false)
            {
                return Some(());
            }
            wear = true;
            for _ in 0..4 {
                let _ = l.pop_resource(h, pos, ItemStack::of(k.wood));
            }
            crate::journal::result(h, p, WOOD, Some("split"));
            msg = tr("action.civilization.wood.split");
        } else if sneak && id == BUNDLE {
            return_cord = true;
            consume = 1;
            output = Some((k.wood, i32::from(held_groups) * 8));
            practice = Some("unpack");
            msg = tr("action.civilization.bundle.unpacked");
        } else {
            return None;
        }
    } else {
        let be = h.block_entity(l, pos)?;
        let mut f = Fire::read(&be.data(h)?);
        let before = f.stage();
        if f.fuel > 0 {
            practice = Some("heat");
        }
        let rack = f.kitchen.rack();
        let (weather, speed) = climate(h, l, pos);
        let mut remove = false;
        msg = if f.groups > 0 {
            if id.is_empty() && sneak {
                pickup = Some(bundling::bundle(k.bundle, f.groups)?);
                f.groups = 0;
                remove = true;
                tr("action.civilization.bundle.taken")
            } else if id.is_empty() {
                output = Some((k.wood, 8));
                f.groups -= 1;
                remove = f.groups == 0;
                return_cord = remove;
                if remove {
                    tr("action.civilization.bundle.empty")
                } else {
                    Text::translate("action.civilization.bundle.left", vec![number(f.groups)])
                }
            } else if id == WOOD && e.click.stack?.count() == 8 && f.groups < bundling::MAX {
                consume = 8;
                f.groups += 1;
                Text::translate("action.civilization.bundle.stacks", vec![number(f.groups)])
            } else {
                Text::translate("action.civilization.bundle.hint", vec![number(f.groups)])
            }
        } else if let Some(action) = f.cook(
            k,
            id,
            std::array::from_fn(|i| (e.click.hit.point[i] - pos[i] as f64) as f32),
            sneak,
            id == "civilization:pine_cone" && l.with_random(h, |rng| rng.next_int() & 1 != 0)?,
        ) {
            consume = action.consume;
            cooked_by = action.cooked_by;
            pickup = action.pickup;
            if pickup.as_ref().is_some_and(|s| {
                Some(s.item()) == crate::forage::cooked_key("civilization:pine_cone")
            }) {
                output = Some((k.cone, 1));
            }
            action.message
        } else if f.fuel > 0
            && !f.banked
            && let Some(product) = crate::paleo::heat(id, sneak)
        {
            if product == "civilization:burning_stick" && ember::wet(h, p, l) {
                tr("action.civilization.hearth.wet")
            } else {
                consume = 1;
                pickup = Some(crate::paleo::heated(h, l, product)?);
                cooked_by = Some("process");
                Text::translate(
                    "action.civilization.process",
                    vec![crate::lang::item_name(product)],
                )
            }
        } else if f.fuel > 0 && !f.banked && id == crate::forage::STICK {
            consume = 1;
            pickup = Some(crate::forage::harden(e.click.stack?)?);
            tr("action.civilization.hearth.hardened")
        } else if f.fuel > 0 && ember_end.is_none() && matches!(id, PUNK | AMADOU) {
            if ember::wet(h, p, l) {
                tr("action.civilization.hearth.wet")
            } else {
                let (stack, seconds) = ember::kindle(e.click.stack?, l.game_time(h)?, id)?;
                pickup = Some(stack);
                practice = Some("carry");
                consume = 1;
                Text::translate("action.civilization.hearth.carry", vec![number(seconds)])
            }
        } else if f.fuel > 0 {
            let top_up = match id {
                WOOD => UNIT,
                cooking::CONE => UNIT / 7,
                _ => 0,
            };
            if top_up > 0 && f.fuel <= 8 * UNIT - top_up {
                f.fuel += top_up;
                if id == WOOD {
                    f.heat = f.heat.min(HOT);
                }
                consume = 1;
            }
            if id.is_empty() && sneak && f.heat >= HOT {
                f.banked = !f.banked;
                if f.banked {
                    practice = Some("bank");
                }
            }
            f.status(weather)
        } else if f.residual > 0 {
            Text::translate(
                "action.civilization.hearth.hot_ash",
                vec![number((f.residual + 19) / 20)],
            )
        } else if f.ash > 0 && !f.kitchen.empty() {
            tr("action.civilization.hearth.clear")
        } else if f.ash > 0 {
            output = Some((k.ash, f.ash));
            practice = Some("cool");
            remove = true;
            f.ash = 0;
            tr("action.civilization.hearth.ash")
        } else if id == crate::paleo::lighting::TORCH && crate::paleo::flame(h, l, e.click.stack?) {
            if speed == 0 {
                tr(weather)
            } else if f.light(HOT - EMBER_WARMUP) {
                practice = Some("borrow");
                Text::translate(
                    "action.civilization.hearth.lit",
                    vec![number(EMBER_WARMUP / 20)],
                )
            } else {
                tr("action.civilization.hearth.need_wood")
            }
        } else if let Some(end) = ember_end {
            if end <= l.game_time(h)? || ember::wet(h, p, l) {
                consume = 1;
                if matches!(id, FLUFF | NEST) {
                    output = Some((k.ash, 1));
                }
                tr("action.civilization.hearth.out")
            } else if matches!(id, FLUFF | NEST) && f.tinder == Tinder::None {
                tr("action.civilization.hearth.need_tinder")
            } else if speed == 0 {
                tr(weather)
            } else if let Some(ticks) = f.light_from_ember(id) {
                practice = Some(if matches!(id, PUNK | AMADOU) {
                    "borrow"
                } else {
                    "heat"
                });
                consume = 1;
                Text::translate("action.civilization.hearth.lit", vec![number(ticks / 20)])
            } else {
                tr("action.civilization.hearth.need_wood")
            }
        } else if id == WOOD && f.wood < 8 {
            let n = if sneak {
                e.click.stack?.count() as i32
            } else {
                1
            };
            consume = n.min(8 - f.wood);
            f.wood += consume;
            Text::translate(
                "action.civilization.hearth.fuel",
                vec![number(f.wood), tr(weather)],
            )
        } else if matches!(id, NEST | FLUFF | PUNK | AMADOU)
            && f.tinder == Tinder::None
            && (1..=8).contains(&f.wood)
        {
            f.tinder = match id {
                FLUFF => Tinder::Fluff,
                PUNK => Tinder::Punk,
                AMADOU => Tinder::Amadou,
                _ => Tinder::Nest,
            };
            consume = 1;
            let hint = if f.tinder.sparks() {
                "action.civilization.hearth.tinder"
            } else {
                "action.civilization.hearth.nest"
            };
            Text::translate(hint, vec![tr(weather)])
        } else if id == BARK && f.tinder != Tinder::None && !f.bark {
            f.bark = true;
            consume = 1;
            tr("action.civilization.hearth.bark")
        } else if id == bow::BOW {
            Text::translate(
                "action.civilization.hearth.drill",
                vec![number(bow::TICKS / 20)],
            )
        } else if id == "civilization:pyrite" && f.tinder != Tinder::None {
            if speed == 0 {
                tr(weather)
            } else if !f.tinder.sparks() {
                tr("action.civilization.hearth.no_sparks")
            } else if !living
                .hand_item(h, Hand::Off)
                .is_some_and(|s| s.item().id(h) == "minecraft:flint")
            {
                tr("action.civilization.hearth.pyrite")
            } else {
                return strike::begin(h, p, pos);
            }
        } else if id.is_empty() && sneak {
            if f.bark {
                output = Some((k.bark, 1));
                f.bark = false;
            } else if let Some(key) = f.tinder.key(k) {
                output = Some((key, 1));
                f.tinder = Tinder::None;
                f.strike_progress = 0;
            } else {
                output = Some((k.wood, f.wood.min(8)));
                f.wood = (f.wood - 8).max(0);
                remove = f.wood == 0;
            }
            tr("action.civilization.hearth.returned")
        } else {
            Text::translate(
                "action.civilization.hearth.hint",
                vec![number(f.wood), tr(weather)],
            )
        };
        be.replace_data(h, f.save()).ok()?;
        if remove {
            l.remove_block(h, pos, false);
        } else {
            if rack != f.kitchen.rack() {
                let _ = h.set_block_property(pos, "rack", &f.kitchen.rack().to_string());
            }
            if before != f.stage() {
                if before == "unlit" && f.stage() == "small" {
                    pioneer(h, p, l);
                }
                let _ = h.set_block_property(pos, "stage", f.stage());
            }
            if consume > 0 || pickup.is_some() {
                h.block_entity_sync(pos);
            }
        }
    }
    if !creative {
        if consume > 0 {
            let _ =
                living.set_hand_item(h, Hand::Main, e.click.stack?.clone().shrink(consume as u32));
        }
        if wear {
            let _ = living.hurt_and_break(h, EquipmentSlot::MainHand, 1);
        }
    }
    if let Some(action) = practice {
        crate::journal::practice(h, p, action);
    }
    if let Some(stack) = &pickup {
        let product = stack.item().id(h);
        if product == crate::forage::HARD || cooked_by.is_some() {
            crate::journal::result(h, p, &product, cooked_by);
        }
    }
    if let Some(stack) = pickup
        && p.give_stack(h, stack.clone()).is_err()
    {
        let _ = l.pop_resource(h, pos, stack);
    }
    if return_cord {
        let cord = ItemStack::of(k.cord);
        if p.give_stack(h, cord.clone()).is_err() {
            let _ = l.pop_resource(h, pos, cord);
        }
    }
    if let Some((key, mut n)) = output {
        let cap = 8;
        while n > 0 {
            let stack = ItemStack::new(key, n.min(cap) as u32)?;
            if p.give_stack(h, stack.clone()).is_err() {
                let _ = l.pop_resource(h, pos, stack);
            }
            n -= cap;
        }
    }
    let _ = p.action_bar(h, msg);
    Some(())
}

fn pioneer(h: &mut dyn ServerHost, p: PlayerRef, l: LevelRef) {
    if l.dimension().id(h).as_deref() == Some("minecraft:overworld")
        && l.day_time(h).is_some_and(|t| (0..12000).contains(&t))
    {
        p.award_advancement(
            h,
            &Identifier::parse("civilization:fire_pioneer").unwrap(),
            Some("early"),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn lit(n: i32) -> Fire {
        let mut f = Fire {
            wood: n,
            tinder: Tinder::Nest,
            ..Default::default()
        };
        assert_eq!(f.light_from_ember(NEST), Some(HOT));
        assert_eq!(f.stage(), "small");
        assert_eq!(f.wood, 0);
        assert_eq!(f.tinder, Tinder::None);
        f
    }

    #[test]
    fn fire_status_localizes_the_weather_and_formats_heat_once() {
        let mut f = lit(BASE_WOOD);
        f.heat = HOT;
        f.banked = true;
        let status = f.status("action.civilization.climate.open");
        for code in ["zh_cn", "en_us"] {
            let lang = crate::lang::tests::Language::load(code);
            let text = status.render(&lang);
            for key in ["hearth.banked", "climate.open", "hearth.unbank"] {
                let part = tr(&format!("action.civilization.{key}")).render(&lang);
                assert!(text.contains(&part), "{text}");
            }
            assert!(text.contains("100%") && text.contains("4200"), "{text}");
            assert_eq!(text.matches('%').count(), 1);
        }
    }

    #[test]
    fn fresh_hearth_burns_seven_minutes() {
        let mut f = lit(BASE_WOOD);
        for _ in 1..420 * 20 {
            f.tick(false);
        }
        assert_eq!(f.stage(), "coals");
        f.tick(false);
        assert_eq!(f.stage(), "hot_ash");
        for _ in 0..RESIDUAL {
            f.tick(false);
        }
        assert_eq!(f.stage(), "ash");
        assert_eq!(f.ash, 4);
    }
    #[test]
    fn prepared_hearth_needs_an_ember_for_friction_ignition() {
        let mut f = Fire {
            wood: 1,
            tinder: Tinder::Nest,
            ..Default::default()
        };
        for id in [bow::BOARD, bow::BOW, STICK] {
            assert_eq!(f.light_from_ember(id), None);
        }
        assert_eq!(f.stage(), "unlit");
        assert_eq!(f.tinder, Tinder::Nest);
        assert_eq!(f.light_from_ember(FLUFF), Some(HOT));
        assert_eq!(f.stage(), "small");
    }
    #[test]
    fn strike_tinder_routes_and_moisture() {
        for (tinder, strikes) in [
            (Tinder::None, None),
            (Tinder::Nest, None),
            (Tinder::Fluff, Some(10)),
            (Tinder::Punk, Some(5)),
            (Tinder::Amadou, Some(3)),
        ] {
            assert_eq!(tinder.sparks(), strikes.is_some());
            for (speed, bark) in [(2, false), (1, true)] {
                let mut f = Fire {
                    wood: 1,
                    tinder,
                    bark,
                    ..Default::default()
                };
                assert!(!f.strike(0));
                assert_eq!(f.strike_progress, 0);
                let Some(count) = strikes else {
                    assert!(!f.strike(4));
                    assert_eq!(f.strike_progress, 0);
                    continue;
                };
                for i in 1..=count {
                    f = Fire::read(&f.save());
                    assert_eq!(f.strike(speed), i == count);
                }
                assert_eq!(f.tinder, Tinder::None);
                assert!(!f.bark);
                assert_warmup(f, HOT);
            }
        }
    }

    fn assert_warmup(mut f: Fire, ticks: i32) {
        for i in 0..ticks {
            assert_eq!(f.stage(), "small");
            if i == ticks / 2 {
                f = Fire::read(&f.save());
            }
            f.tick(false);
        }
        assert_eq!(f.stage(), "roaring");
        assert_eq!(f.fuel, UNIT - ticks * 10);
    }

    #[test]
    fn warmup_depends_on_the_ember_not_the_hearth_tinder() {
        for (id, ticks) in [(NEST, 600), (FLUFF, 600), (PUNK, 100), (AMADOU, 100)] {
            for wood in [0, 9, 32] {
                let mut fire = Fire {
                    wood,
                    tinder: Tinder::Nest,
                    ..Default::default()
                };
                assert_eq!(fire.light_from_ember(id), None);
            }
            for tinder in [Tinder::None, Tinder::Nest, Tinder::Amadou] {
                let mut fire = Fire {
                    wood: 1,
                    tinder,
                    ..Default::default()
                };
                if tinder == Tinder::None && matches!(id, NEST | FLUFF) {
                    assert_eq!(fire.light_from_ember(id), None);
                    assert_eq!(fire.wood, 1);
                    continue;
                }
                assert_eq!(fire.light_from_ember(id), Some(ticks));
                assert_eq!(fire.light_from_ember(id), None);
                assert_warmup(fire, ticks);
            }
        }
    }
    #[test]
    fn burn_and_ash() {
        let mut f = lit(8);
        for i in 1..=8 * 105 * 20 {
            f.tick(false);
            assert_eq!(f.ash, i / (105 * 20));
        }
        assert_eq!(f.stage(), "hot_ash");
        f.tick(false);
        assert_eq!(f.ash, 8);
        let mut wet = lit(1);
        for _ in 0..525 {
            wet.tick(true);
        }
        assert_eq!(wet.stage(), "hot_ash");
    }
    #[test]
    fn bank_and_restore() {
        let mut f = lit(8);
        for _ in 1..HOT {
            f.tick(false);
        }
        assert_eq!(f.stage(), "small");
        f.tick(false);
        assert_eq!(f.stage(), "roaring");
        f.banked = true;
        f.dimension = "minecraft:overworld".into();
        for _ in 0..2 * 3600 * 20 {
            f.tick(false);
        }
        assert_eq!(f.stage(), "banked");
        let mut restored = Fire::read(&f.save());
        assert_eq!(restored, f);
        restored.banked = false;
        assert_eq!(restored.stage(), "roaring");
        assert_eq!(restored.fuel, 90 * 200);
    }
    #[test]
    fn pile_stages_round_trip() {
        for n in 1..=i32::from(bundling::MAX) {
            let f = Fire {
                groups: n as u8,
                ..Default::default()
            };
            let saved = Fire::read(&f.save());
            assert_eq!(saved.groups, n as u8);
            assert_eq!(saved.stage(), PILES[n as usize - 1]);
            let bands = pile_shapes(saved.stage());
            assert_eq!(bands[0][1], 0.);
            assert!(bands.windows(2).all(|pair| pair[0][4] == pair[1][1]));
        }
    }
    #[test]
    fn limits() {
        for name in [
            "oak_log",
            "stripped_birch_wood",
            "warped_stem",
            "crimson_hyphae",
            "bamboo_block",
        ] {
            assert_eq!(stack_limit(&format!("minecraft:{name}")), Some(1));
        }
        assert_eq!(stack_limit(STICK), Some(1));
        assert_eq!(stack_limit("minecraft:mushroom_stem"), None);
        assert_eq!(stack_limit("minecraft:oak_planks"), None);
    }
}

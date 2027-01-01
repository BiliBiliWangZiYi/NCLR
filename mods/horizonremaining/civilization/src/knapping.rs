//! Slice 2: Interactive rhythm/timing knapping (Candidate B).
//!
//! Players sneak + right-click a sturdy solid surface while holding a knappable rock
//! (`minecraft:flint`, `civilization:obsidian_shard`, `civilization:basalt_chunk`, or
//! `civilization:limestone_chunk`) to place a `civilization:knapping_core`.
//!
//! Flow:
//! 1. Empty-hand right-click (when `progress == 0`) cycles the target head shape.
//! 2. Right-click with a hammerstone (basalt chunk or quartzite pebble)
//!    opens a graphical timing screen driven by server snapshots.
//! 3. Clicks inside the window strike the core:
//!    - Sweet-spot center (40%): Perfect (+1 progress, +2 quality)
//!    - Sweet-spot edge (60%): Good (+1 progress, +1 quality)
//!    - Outside: Miss (+1 flaw; non-flake targets shatter cleanly with direct rock loss at max flaws)
//!    Hammerstones have a probabilistic consumption chance per valid strike.
//! 4. At `stage == 4`, right-click (or break) collects the finished head/flake with quality tier.
pub(crate) mod window;

use crate::lang::{item_name, number, tr};
use crate::rubble::HAMMERSTONES;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    Block, BlockEntityEvent, BlockEntityOnLoadEvent, BlockEntityPart, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockFace, BlockKey, BlockPart, BlockProperties,
    BlockShapes, BlockStateProperty, BlockUpdateFlags, BlocksEvent, CanSurviveEvent, Compound,
    Flow, Hand, Host, HostSide, InteractionResult, ItemKey, ItemStack, LevelHost, LevelSide,
    LivingRef, ParticleKey, ParticleOptions, PlayerDestroyedBlockEvent, PushReaction, Registrar,
    RightClickBlockEvent, ServerHost, SoundSource, SupportType, Tag, Text, TriState,
    UseItemOnEvent, UseWithoutItemEvent,
};

pub const KNAPPING_CORE_ID: &str = "civilization:knapping_core";

const MAX_SESSION_DISTANCE_SQ: f64 = 36.0; // 6 blocks
const SESSION_IDLE_LIMIT_TICKS: i32 = 160; // 8 seconds
const STRIKE_COOLDOWN_TICKS: i64 = 7; // 0.35 seconds
const FEEDBACK_DURATION_TICKS: i32 = 14; // 0.7 seconds

struct KnappingKeys {
    core_block: BlockKey,
    block_particle: ParticleKey,
    particle_blocks: [BlockKey; 4], // Flint, Obsidian, Basalt, Limestone
    raw_items: [ItemKey; 4],
    outputs: BTreeMap<(Material, Target), ItemKey>,
}

static KNAPPING_KEYS: OnceLock<KnappingKeys> = OnceLock::new();
type Session = ([i32; 3], i64);
static ACTIVE_KNAPPERS: Mutex<BTreeMap<u128, Session>> = Mutex::new(BTreeMap::new());

pub(crate) fn reset_sessions() {
    ACTIVE_KNAPPERS.lock().unwrap().clear();
}

pub fn is_player_knapping(uuid: u128) -> bool {
    ACTIVE_KNAPPERS.lock().unwrap().contains_key(&uuid)
}

fn in_reach(host: &dyn ServerHost, player: mod_api::PlayerRef, pos: [i32; 3]) -> bool {
    player.entity().position(host).is_some_and(|p| {
        let dx = p[0] - (f64::from(pos[0]) + 0.5);
        let dy = p[1] - (f64::from(pos[1]) + 0.25);
        let dz = p[2] - (f64::from(pos[2]) + 0.5);
        dx * dx + dy * dy + dz * dz <= MAX_SESSION_DISTANCE_SQ
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Material {
    Flint,
    Obsidian,
    Basalt,
    Limestone,
}

impl Material {
    fn index(self) -> usize {
        match self {
            Self::Flint => 0,
            Self::Obsidian => 1,
            Self::Basalt => 2,
            Self::Limestone => 3,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Flint => "flint",
            Self::Obsidian => "obsidian",
            Self::Basalt => "basalt",
            Self::Limestone => "limestone",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        match value {
            "flint" => Some(Self::Flint),
            "obsidian" => Some(Self::Obsidian),
            "basalt" => Some(Self::Basalt),
            "limestone" => Some(Self::Limestone),
            _ => None,
        }
    }

    fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "minecraft:flint" => Some(Self::Flint),
            "civilization:obsidian_shard" => Some(Self::Obsidian),
            "civilization:basalt_chunk" => Some(Self::Basalt),
            "civilization:limestone_chunk" => Some(Self::Limestone),
            _ => None,
        }
    }

    fn raw_item_id(self) -> &'static str {
        match self {
            Self::Flint => "minecraft:flint",
            Self::Obsidian => "civilization:obsidian_shard",
            Self::Basalt => "civilization:basalt_chunk",
            Self::Limestone => "civilization:limestone_chunk",
        }
    }

    fn particle_block_id(self) -> &'static str {
        match self {
            Self::Flint => "minecraft:gravel",
            Self::Obsidian => "minecraft:obsidian",
            Self::Basalt => "minecraft:basalt",
            Self::Limestone => "minecraft:calcite",
        }
    }

    fn allowed_targets(self) -> &'static [Target] {
        match self {
            Self::Flint | Self::Obsidian => &[
                Target::Flake,
                Target::Blade,
                Target::Spearhead,
                Target::AxeHead,
            ],
            Self::Basalt => &[Target::Flake, Target::AxeHead],
            Self::Limestone => &[Target::Flake],
        }
    }

    /// Triangle-wave cursor advance per tick (0..=1000 half-cycle).
    fn phase_step(self) -> i32 {
        match self {
            Self::Obsidian => 45,                 // ~1.1s per sweep
            Self::Flint => 38,                    // ~1.3s per sweep
            Self::Basalt | Self::Limestone => 33, // ~1.5s per sweep
        }
    }

    fn max_flaws(self) -> i32 {
        match self {
            Self::Obsidian => 2,
            Self::Flint => 3,
            Self::Basalt => 4,
            Self::Limestone => 4,
        }
    }

    const ALL: [Self; 4] = [Self::Flint, Self::Obsidian, Self::Basalt, Self::Limestone];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    Flake,
    Blade,
    Spearhead,
    AxeHead,
}

impl Target {
    fn as_str(self) -> &'static str {
        match self {
            Self::Flake => "flake",
            Self::Blade => "blade",
            Self::Spearhead => "spearhead",
            Self::AxeHead => "axe_head",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        match value {
            "flake" => Some(Self::Flake),
            "blade" => Some(Self::Blade),
            "spearhead" => Some(Self::Spearhead),
            "axe_head" => Some(Self::AxeHead),
            _ => None,
        }
    }
}

const HAMMER_BREAK_PERCENT: u64 = 12;

fn hits_required(mat: Material, target: Target) -> i32 {
    match (mat, target) {
        (Material::Flint | Material::Obsidian, Target::Flake) => 2,
        (Material::Flint | Material::Obsidian, Target::Blade | Target::Spearhead) => 3,
        (Material::Flint | Material::Obsidian, Target::AxeHead) => 4,
        (Material::Basalt, Target::Flake) => 4,
        (Material::Basalt, Target::AxeHead) => 5,
        (Material::Limestone, Target::Flake) => 2,
        _ => 2,
    }
}

fn base_sweet_width(mat: Material, target: Target) -> i32 {
    // Out of 1000 (e.g. 240 = 24% of the gauge).
    match (mat, target) {
        (Material::Flint, Target::Flake) => 300,
        (Material::Flint, Target::Blade) => 260,
        (Material::Flint, Target::Spearhead) => 240,
        (Material::Flint, Target::AxeHead) => 220,
        (Material::Obsidian, Target::Flake) => 240,
        (Material::Obsidian, Target::Blade) => 200,
        (Material::Obsidian, Target::Spearhead) => 180,
        (Material::Obsidian, Target::AxeHead) => 160,
        (Material::Basalt, Target::Flake) => 360,
        (Material::Basalt, Target::AxeHead) => 300,
        (Material::Limestone, Target::Flake) => 380,
        _ => 260,
    }
}

fn output_item_id(mat: Material, target: Target) -> Option<&'static str> {
    match (mat, target) {
        (Material::Flint, Target::Flake) => Some("civilization:flint_flake"),
        (Material::Flint, Target::Blade) => Some("civilization:flint_blade"),
        (Material::Flint, Target::Spearhead) => Some("civilization:flint_spearhead"),
        (Material::Flint, Target::AxeHead) => Some("civilization:flint_axe_head"),
        (Material::Obsidian, Target::Flake) => Some("civilization:obsidian_flake"),
        (Material::Obsidian, Target::Blade) => Some("civilization:obsidian_blade"),
        (Material::Obsidian, Target::Spearhead) => Some("civilization:obsidian_spearhead"),
        (Material::Obsidian, Target::AxeHead) => Some("civilization:obsidian_axe_head"),
        (Material::Basalt, Target::Flake) => Some("civilization:basalt_flake"),
        (Material::Basalt, Target::AxeHead) => Some("civilization:basalt_axe_head"),
        (Material::Limestone, Target::Flake) => Some("civilization:limestone_flake"),
        _ => None,
    }
}

fn output_name(mat: Material, target: Target) -> Text {
    item_name(output_item_id(mat, target).unwrap_or_else(|| mat.raw_item_id()))
}

fn with_hammer_loss(message: Text, chipped: bool) -> Text {
    if chipped {
        message.append(tr("knapping.civilization.chipped"))
    } else {
        message
    }
}

pub(crate) fn material_name(id: &str) -> Option<&'static str> {
    Material::from_item_id(id).map(Material::as_str)
}

pub(crate) fn visual_stage(progress: i32, hits: i32) -> i32 {
    if progress >= hits {
        4
    } else if progress == 0 {
        0
    } else {
        ((progress * 3) / hits).clamp(1, 3)
    }
}

pub(crate) fn journal(mut add: impl FnMut(&'static str, &'static str, u32)) {
    for m in Material::ALL {
        for &t in m.allowed_targets() {
            if let Some(output) = output_item_id(m, t) {
                add(m.raw_item_id(), output, hits_required(m, t) as u32);
            }
        }
    }
}

pub(crate) fn recipe_hint(e: &mut mod_api::ItemTooltipEvent) {
    let Some(keys) = KNAPPING_KEYS.get() else {
        return;
    };
    let item = e.stack.item();
    if keys.raw_items.contains(&item) || keys.outputs.values().any(|&out| out == item) {
        e.lines.push((
            Text::translate("tooltip.civilization.knap", vec![]),
            0xffaaaaaa,
        ));
    }
}

fn base_flake_durability(mat: Material) -> i32 {
    match mat {
        Material::Flint => 16,
        Material::Obsidian => 10,
        Material::Basalt => 24,
        Material::Limestone => 8,
    }
}

#[derive(Clone, Copy, Debug)]
enum Quality {
    Crude,
    Standard,
    Keen,
}

impl Quality {
    fn from_score(score: i32, hits: i32, flaws: i32) -> Self {
        let hits = hits.max(1) as f32;
        let avg = (score as f32) / hits;
        if avg >= 1.6 && flaws == 0 {
            Self::Keen
        } else if avg >= 1.0 {
            Self::Standard
        } else {
            Self::Crude
        }
    }

    fn label(self) -> Text {
        tr(match self {
            Self::Crude => "knapping.civilization.quality.crude",
            Self::Standard => "knapping.civilization.quality.standard",
            Self::Keen => "knapping.civilization.quality.keen",
        })
    }

    fn title(self, mat: Material, target: Target) -> Text {
        Text::translate(
            "knapping.civilization.product",
            vec![self.label(), output_name(mat, target)],
        )
    }

    fn durability_multiplier(self) -> f32 {
        match self {
            Self::Crude => 0.75,
            Self::Standard => 1.0,
            Self::Keen => 1.25,
        }
    }
}

fn build_output_stack(
    host: &dyn Host,
    mat: Material,
    target: Target,
    score: i32,
    flaws: i32,
) -> Option<ItemStack> {
    let key = *KNAPPING_KEYS.get()?.outputs.get(&(mat, target))?;
    let mut stack = ItemStack::new(key, 1)?;
    let hits = hits_required(mat, target);
    let quality = Quality::from_score(score, hits, flaws);

    let title = quality.title(mat, target);
    let lore = vec![
        Text::translate("knapping.civilization.quality", vec![quality.label()]),
        Text::translate("knapping.civilization.defects", vec![number(flaws)]),
    ];
    let _ = stack.set_display(host, Some(&title), &lore);

    crate::paleo::haft::mark(&mut stack, quality.durability_multiplier());
    if target == Target::Flake {
        let adjusted = ((base_flake_durability(mat) as f32) * quality.durability_multiplier())
            .round()
            .max(4.0) as i32;
        if let Tag::Compound(patch) = Tag::compound([("minecraft:max_damage", Tag::Int(adjusted))])
        {
            let _ = stack.apply_components(&patch);
        }
    }
    Some(stack)
}

#[derive(Clone, Debug)]
struct CoreState {
    material: Material,
    target: Target,
    progress: i32,
    flaws: i32,
    quality: i32,
    sweet_center: i32,
    active_player: Option<u128>,
    phase: i32,
    phase_dir: i32,
    idle_ticks: i32,
    last_strike_tick: i64,
    feedback: String,
    feedback_ticks: i32,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            material: Material::Flint,
            target: Target::Flake,
            progress: 0,
            flaws: 0,
            quality: 0,
            sweet_center: 500,
            active_player: None,
            phase: 0,
            phase_dir: 1,
            idle_ticks: 0,
            last_strike_tick: -100,
            feedback: String::new(),
            feedback_ticks: 0,
        }
    }
}

impl CoreState {
    fn from_nbt(nbt: &Compound) -> Self {
        let mut s = Self::default();
        for (k, v) in nbt {
            match (k.to_string_lossy().as_str(), v) {
                ("material", Tag::String(val)) => {
                    if let Some(m) = Material::from_str(&val.to_string_lossy()) {
                        s.material = m;
                    }
                }
                ("target", Tag::String(val)) => {
                    if let Some(t) = Target::from_str(&val.to_string_lossy()) {
                        s.target = t;
                    }
                }
                ("progress", Tag::Int(val)) => s.progress = (*val).max(0),
                ("flaws", Tag::Int(val)) => s.flaws = (*val).max(0),
                ("quality", Tag::Int(val)) => s.quality = (*val).max(0),
                ("sweet_center", Tag::Int(val)) => s.sweet_center = (*val).clamp(200, 800),
                ("active_player", Tag::String(val)) => {
                    let raw = val.to_string_lossy();
                    s.active_player = raw.parse::<u128>().ok();
                }
                ("phase", Tag::Int(val)) => s.phase = (*val).clamp(0, 1000),
                ("phase_dir", Tag::Int(val)) => s.phase_dir = if *val < 0 { -1 } else { 1 },
                ("idle_ticks", Tag::Int(val)) => s.idle_ticks = (*val).max(0),
                ("last_strike_tick", Tag::Long(val)) => s.last_strike_tick = *val,
                ("feedback", Tag::String(val)) => s.feedback = val.to_string_lossy(),
                ("feedback_ticks", Tag::Int(val)) => s.feedback_ticks = (*val).max(0),
                _ => {}
            }
        }
        if !s.material.allowed_targets().contains(&s.target) {
            s.target = Target::Flake;
        }
        s
    }

    fn to_nbt(&self) -> Compound {
        let active_str = self
            .active_player
            .map(|u| u.to_string())
            .unwrap_or_default();
        let Tag::Compound(map) = Tag::compound([
            ("material", Tag::String(self.material.as_str().into())),
            ("target", Tag::String(self.target.as_str().into())),
            ("progress", Tag::Int(self.progress)),
            ("flaws", Tag::Int(self.flaws)),
            ("quality", Tag::Int(self.quality)),
            ("sweet_center", Tag::Int(self.sweet_center)),
            ("active_player", Tag::String(active_str.as_str().into())),
            ("phase", Tag::Int(self.phase)),
            ("phase_dir", Tag::Int(self.phase_dir)),
            ("idle_ticks", Tag::Int(self.idle_ticks)),
            ("last_strike_tick", Tag::Long(self.last_strike_tick)),
            ("feedback", Tag::String(self.feedback.as_str().into())),
            ("feedback_ticks", Tag::Int(self.feedback_ticks)),
        ]) else {
            unreachable!()
        };
        map
    }

    fn clear_session(&mut self) {
        if let Some(uuid) = self.active_player.take() {
            ACTIVE_KNAPPERS.lock().unwrap().remove(&uuid);
        }
        self.phase = 0;
        self.phase_dir = 1;
        self.idle_ticks = 0;
        self.feedback.clear();
        self.feedback_ticks = 0;
    }

    fn visual_stage(&self) -> i32 {
        visual_stage(self.progress, hits_required(self.material, self.target))
    }

    fn advance(&mut self) {
        let cursor = (self.cursor() + self.material.phase_step()) % 2000;
        self.phase = cursor.min(2000 - cursor);
        self.phase_dir = if cursor < 1000 { 1 } else { -1 };
    }

    fn cursor(&self) -> i32 {
        if self.phase_dir > 0 {
            self.phase
        } else {
            (2000 - self.phase) % 2000
        }
    }

    fn width(&self) -> i32 {
        base_sweet_width(self.material, self.target)
    }
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn next_sweet_center(pos: [i32; 3], tick: i64, progress: i32, flaws: i32) -> i32 {
    let seed = ((pos[0] as u64).wrapping_mul(0x9e37_79b1))
        ^ ((pos[1] as u64).wrapping_mul(0x85eb_ca77))
        ^ ((pos[2] as u64).wrapping_mul(0xc2b2_ae3d))
        ^ ((tick as u64).wrapping_mul(0x27d4_eb2f))
        ^ (((progress << 8) | flaws) as u64);
    220 + (mix64(seed) % 561) as i32
}

fn spawn_chip_particles(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    mat: Material,
    count: i32,
    speed: f64,
) {
    let Some(keys) = KNAPPING_KEYS.get() else {
        return;
    };
    let bkey = keys.particle_blocks[mat.index()];
    let state = host.block_state_default(bkey);
    let opts = ParticleOptions::simple(keys.block_particle);
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.28,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = level.send_particles(host, &opts, state, at, [0.18, 0.12, 0.18], speed, count);
}

fn core_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    values.insert(
        "0".to_owned(),
        vec![[0.1875, 0.0, 0.1875, 0.8125, 0.375, 0.8125]],
    );
    values.insert(
        "1".to_owned(),
        vec![[0.1875, 0.0, 0.25, 0.8125, 0.3125, 0.75]],
    );
    values.insert("2".to_owned(), vec![[0.25, 0.0, 0.25, 0.75, 0.25, 0.75]]);
    values.insert(
        "3".to_owned(),
        vec![[0.25, 0.0, 0.3125, 0.75, 0.1875, 0.6875]],
    );
    values.insert(
        "4".to_owned(),
        vec![[0.25, 0.0, 0.3125, 0.75, 0.125, 0.6875]],
    );
    BlockShapes {
        properties: vec!["stage".to_owned()],
        values,
        default: None,
    }
}

pub fn declare_blocks(event: &mut BlocksEvent<'_>) {
    let mut block = Block::new(KNAPPING_CORE_ID, "minecraft:moss_carpet").with_item(false);
    block.properties = BlockProperties {
        hardness: Some(0.3),
        explosion_resistance: Some(0.5),
        requires_tool: Some(false),
        map_color: Some(11),
        sounds: Some("minecraft:stone".to_owned()),
        push_reaction: Some(PushReaction::Popped),
        occludes: Some(false),
        replaceable: Some(false),
        ..BlockProperties::default()
    };
    block.state_properties.insert(
        "material".to_owned(),
        BlockStateProperty::Enum {
            values: vec![
                "flint".to_owned(),
                "obsidian".to_owned(),
                "basalt".to_owned(),
                "limestone".to_owned(),
            ],
        },
    );
    block.state_properties.insert(
        "stage".to_owned(),
        BlockStateProperty::Enum {
            values: vec![
                "0".to_owned(),
                "1".to_owned(),
                "2".to_owned(),
                "3".to_owned(),
                "4".to_owned(),
            ],
        },
    );
    block
        .default_state
        .insert("material".to_owned(), "flint".to_owned());
    block
        .default_state
        .insert("stage".to_owned(), "0".to_owned());
    block.shapes = Some(core_shapes());
    block.collision_shapes = Some(core_shapes());
    event.blocks.push(block);
}

#[derive(Clone, Copy)]
struct KnappingCoreBlockPart;

#[derive(Clone, Copy)]
struct KnappingCoreEntityPart;

fn collect_finished_head(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    state: &CoreState,
) -> InteractionResult {
    if let Some(stack) = build_output_stack(
        host,
        state.material,
        state.target,
        state.quality,
        state.flaws,
    ) {
        let q = Quality::from_score(
            state.quality,
            hits_required(state.material, state.target),
            state.flaws,
        );
        let msg = Text::translate(
            "knapping.civilization.collected",
            vec![q.title(state.material, state.target)],
        );
        if player.give_stack(host, stack.clone()).is_err() {
            let _ = level.spawn_item(
                host,
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.25,
                f64::from(pos[2]) + 0.5,
                stack,
                0,
            );
        }
        let _ = player.action_bar(host, msg);
    }
    let _ = level.remove_block(host, pos, false);
    let _ = level.play_sound(
        host,
        "minecraft:entity.item.pickup",
        [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.2,
            f64::from(pos[2]) + 0.5,
        ],
        SoundSource::Blocks,
        0.6,
        1.15,
    );
    let _ = LivingRef::new(player.entity()).swing(host, Hand::Main, true);
    InteractionResult::Success
}

fn handle_empty_or_collect(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    level: mod_api::LevelRef,
    pos: [i32; 3],
) -> InteractionResult {
    let Some(be) = host.block_entity(level, pos) else {
        return InteractionResult::Pass;
    };
    let mut state = be
        .data(host)
        .map(|d| CoreState::from_nbt(&d))
        .unwrap_or_default();

    if state.visual_stage() == 4 {
        return collect_finished_head(host, player, level, pos, &state);
    }

    if state.active_player.is_some() {
        return InteractionResult::Consume;
    }
    if state.progress == 0 {
        let targets = state.material.allowed_targets();
        let cur = targets.iter().position(|t| *t == state.target).unwrap_or(0);
        let next = targets[(cur + 1) % targets.len()];
        state.target = next;
        state.clear_session();
        let hits = hits_required(state.material, next);
        let _ = be.replace_data(host, state.to_nbt());
        let _ = level.play_sound(
            host,
            "minecraft:ui.button.click",
            [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.2,
                f64::from(pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            0.35,
            1.4,
        );
        let key = if targets.len() == 1 {
            "knapping.civilization.practice"
        } else {
            "knapping.civilization.target"
        };
        let hint = Text::translate(key, vec![output_name(state.material, next), number(hits)]);
        let _ = player.action_bar(host, hint);
        return InteractionResult::Success;
    }

    let _ = player.action_bar(host, tr("knapping.civilization.resume"));
    InteractionResult::Consume
}

#[mod_api::horizon_part]
impl BlockPart for KnappingCoreBlockPart {
    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        let below = [event.pos.x, event.pos.y - 1, event.pos.z];
        level.face_sturdy(below, BlockFace::Up, SupportType::Full)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let player = host.player(event.click.player)?;
        let level = player.level(host)?;
        Some(handle_empty_or_collect(
            host,
            player,
            level,
            event.click.pos,
        ))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.click.hand != Hand::Main {
            return None;
        }
        let Some(stack) = event.click.stack else {
            return None;
        };
        let player = host.player(event.click.player)?;
        let level = player.level(host)?;
        let pos = event.click.pos;
        let Some(be) = host.block_entity(level, pos) else {
            return None;
        };
        let mut core = be
            .data(host)
            .map(|d| CoreState::from_nbt(&d))
            .unwrap_or_default();

        if core.visual_stage() == 4 {
            return Some(collect_finished_head(host, player, level, pos, &core));
        }

        let held_id = stack.item().id(host);
        if held_id == "civilization:sandstone_chunk" {
            let _ = player.action_bar(host, tr("knapping.civilization.sandstone_hammer"));
            return Some(InteractionResult::Consume);
        }
        if held_id == "civilization:obsidian_shard" {
            let _ = player.action_bar(host, tr("knapping.civilization.obsidian_hammer"));
            return Some(InteractionResult::Consume);
        }
        if !HAMMERSTONES.contains(&held_id.as_str()) {
            let hint = if core.progress == 0 {
                "knapping.civilization.hint"
            } else {
                "knapping.civilization.resume"
            };
            let _ = player.action_bar(host, tr(hint));
            return Some(InteractionResult::Consume);
        }

        let uuid = player.uuid();
        if let Some(owner) = core.active_player {
            if owner != uuid {
                let _ = player.action_bar(host, tr("knapping.civilization.busy"));
                return Some(InteractionResult::Consume);
            }
        }

        let now = level.game_time(host).unwrap_or(0);

        if core.active_player.is_some() || is_player_knapping(uuid) {
            return Some(InteractionResult::Consume);
        }
        core.active_player = Some(uuid);
        core.phase = 0;
        core.phase_dir = 1;
        core.idle_ticks = 0;
        core.last_strike_tick = now;
        core.feedback.clear();
        core.feedback_ticks = 0;
        if be.replace_data(host, core.to_nbt()).is_ok() {
            ACTIVE_KNAPPERS.lock().unwrap().insert(uuid, (pos, now));
            if !window::sync(host, player, &core, window::Action::Open) {
                core.clear_session();
                let _ = be.replace_data(host, core.to_nbt());
                let _ = player.action_bar(host, tr("knapping.civilization.unavailable"));
            }
        }
        Some(InteractionResult::Success)
    }
}

// Accept the visible cursor only within a small latency budget. The server
// owns the wave, sweet spot, held item and cooldown.
fn judged_phase(cursor: i32, reported: i32, step: i32) -> i32 {
    let v = reported.rem_euclid(2000);
    let offset = (v - cursor + 1000).rem_euclid(2000) - 1000;
    let sample = if (-3 * step..=step).contains(&offset) {
        v
    } else {
        cursor
    };
    sample.min(2000 - sample)
}

fn strike(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    pos: [i32; 3],
    cursor: Option<i32>,
) -> Option<()> {
    let level = player.level(host)?;
    if !in_reach(host, player, pos) || level.block(host, pos)? != KNAPPING_KEYS.get()?.core_block {
        return None;
    }
    let be = host.block_entity(level, pos)?;
    let mut core = CoreState::from_nbt(&be.data(host)?);
    if core.active_player != Some(player.uuid()) {
        return None;
    }
    let Some(cursor) = cursor else {
        core.clear_session();
        let _ = be.replace_data(host, core.to_nbt());
        return None;
    };
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    if !HAMMERSTONES.contains(&stack.item().id(host).as_str()) {
        return None;
    }
    let now = level.game_time(host)?;
    // Ignore rapid accidental double taps during cooldown.
    if now - core.last_strike_tick < STRIKE_COOLDOWN_TICKS {
        return None;
    }
    core.last_strike_tick = now;
    core.idle_ticks = 0;

    let living = LivingRef::new(player.entity());
    let _ = living.swing(host, Hand::Main, true);

    let width = core.width();
    let dist =
        (judged_phase(core.cursor(), cursor, core.material.phase_step()) - core.sweet_center).abs();
    let center_half = width * 2 / 10; // Center 40% of sweet spot
    let outer_half = width / 2;

    let sound_pitch;
    let chip_count;
    let mut chipped = false;

    if dist <= center_half {
        core.progress += 1;
        core.quality += 2;
        core.feedback = "perfect".to_owned();
        sound_pitch = 1.65_f32;
        chip_count = 10;
    } else if dist <= outer_half {
        core.progress += 1;
        core.quality += 1;
        core.feedback = "hit".to_owned();
        sound_pitch = 1.25_f32;
        chip_count = 7;
    } else {
        core.flaws += 1;
        core.feedback = "miss".to_owned();
        sound_pitch = 0.55_f32;
        chip_count = 4;
    }
    core.feedback_ticks = FEEDBACK_DURATION_TICKS;

    // Probabilistic hammerstone consumption (survival only).
    let is_creative = player.is_creative(host).unwrap_or(false);
    if !is_creative {
        let roll = mix64(
            (now as u64)
                ^ ((pos[0] as u64).wrapping_mul(31))
                ^ ((pos[2] as u64).wrapping_mul(97))
                ^ ((core.progress * 17 + core.flaws * 53) as u64),
        ) % 100;
        if roll < HAMMER_BREAK_PERCENT {
            let next_stack = stack.clone().shrink(1);
            let _ = living.set_hand_item(host, Hand::Main, next_stack);
            chipped = true;
        }
    }

    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.2,
        f64::from(pos[2]) + 0.5,
    ];

    // Shatter check (flake is protected for new players; non-flake loses the rock directly).
    if core.target != Target::Flake && core.flaws >= core.material.max_flaws() {
        window::sync(host, player, &core, window::Action::Close);
        core.clear_session();
        spawn_chip_particles(host, level, pos, core.material, 18, 0.14);
        let _ = level.play_sound(
            host,
            "minecraft:block.glass.break",
            center,
            SoundSource::Blocks,
            0.7,
            0.7,
        );
        let _ = level.play_sound(
            host,
            "minecraft:block.stone.break",
            center,
            SoundSource::Blocks,
            0.8,
            0.65,
        );
        let _ = level.remove_block(host, pos, false);
        let message = Text::translate(
            "knapping.civilization.shattered",
            vec![output_name(core.material, core.target)],
        );
        let _ = player.action_bar(host, with_hammer_loss(message, chipped));
        return Some(());
    }

    spawn_chip_particles(host, level, pos, core.material, chip_count, 0.08);
    let _ = level.play_sound(
        host,
        "minecraft:block.stone.hit",
        center,
        SoundSource::Blocks,
        0.7,
        sound_pitch,
    );

    let hits = hits_required(core.material, core.target);
    if core.progress >= hits {
        window::sync(host, player, &core, window::Action::Close);
        core.clear_session();
        let _ = be.replace_data(host, core.to_nbt());
        let _ = host.set_block_property(pos, "stage", "4");
        let _ = level.play_sound(
            host,
            "minecraft:block.amethyst_block.chime",
            center,
            SoundSource::Blocks,
            0.7,
            1.35,
        );
        if let Some(id) = output_item_id(core.material, core.target) {
            crate::journal::master(host, player, id);
        }
        let q = Quality::from_score(core.quality, hits, core.flaws);
        let message = Text::translate(
            "knapping.civilization.finished",
            vec![q.title(core.material, core.target)],
        );
        let _ = player.action_bar(host, with_hammer_loss(message, chipped));
        return Some(());
    }

    // Shift sweet spot after each successful hit so rhythm stays engaging.
    if dist <= outer_half {
        core.sweet_center = next_sweet_center(pos, now, core.progress, core.flaws);
        let next_stage = core.visual_stage().to_string();
        let _ = host.set_block_property(pos, "stage", &next_stage);
    }
    // Keep the string field in saves and snapshots, but send only outcome codes.
    if chipped {
        core.feedback.push_str(".chipped");
    }
    let _ = be.replace_data(host, core.to_nbt());
    window::sync(host, player, &core, window::Action::Update);
    Some(())
}

#[mod_api::horizon_part]
impl BlockPart for KnappingCoreEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for KnappingCoreEntityPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        if event.block == KNAPPING_CORE_ID {
            Some(CoreState::default().to_nbt())
        } else {
            None
        }
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == KNAPPING_CORE_ID {
            event.ticks = true;
        }
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        if let Some(uuid) = CoreState::from_nbt(&event.entity.nbt).active_player {
            ACTIVE_KNAPPERS.lock().unwrap().remove(&uuid);
        }
    }

    fn on_chunk_unloaded(&self, host: HostSide<'_>, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        if matches!(host, HostSide::Server(_)) {
            if let Some(uuid) = CoreState::from_nbt(&event.entity.nbt).active_player {
                ACTIVE_KNAPPERS.lock().unwrap().remove(&uuid);
            }
        }
    }

    fn block_entity_on_load(&self, mut host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        let HostSide::Server(server) = host.reborrow() else {
            return;
        };
        let Some(data) = event.entity.data(server) else {
            return;
        };
        let mut core = CoreState::from_nbt(&data);
        if core.active_player.is_some() {
            core.active_player = None; // A saved session may belong to another world load.
            core.clear_session();
            let _ = event.entity.replace_data(server, core.to_nbt());
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if event.entity.id() != KNAPPING_CORE_ID {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let mut core = CoreState::from_nbt(&event.entity.nbt);
        let Some(uuid) = core.active_player else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };

        let Some(player) = host.player(uuid) else {
            core.clear_session();
            event.entity.nbt = core.to_nbt();
            return;
        };

        let pos = event.pos;
        let too_far =
            !in_reach(host, player, pos) || player.level(host) != host.level(host.dimension());
        let held = LivingRef::new(player.entity()).hand_item(host, Hand::Main);
        let has_hammer = held.is_some_and(|s| HAMMERSTONES.contains(&s.item().id(host).as_str()));

        core.idle_ticks += 1;
        if too_far || !has_hammer || core.idle_ticks >= SESSION_IDLE_LIMIT_TICKS {
            window::sync(host, player, &core, window::Action::Close);
            core.clear_session();
            event.entity.nbt = core.to_nbt();
            let _ = player.action_bar(host, tr("knapping.civilization.paused"));
            return;
        }

        core.advance();

        if core.feedback_ticks > 0 {
            core.feedback_ticks -= 1;
        }

        if core.idle_ticks % 5 == 0 {
            window::sync(host, player, &core, window::Action::Update);
        }

        event.entity.nbt = core.to_nbt();
    }
}

pub fn on_right_click_block(host: &mut HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    let server = match host.reborrow() {
        HostSide::Server(server) => server,
        HostSide::Client(client) => {
            // Both hammers are placeable. The core handles the click on the
            // server, so don't predict placing a block and shrinking the stack.
            if let Some(level) = client.client_session().client_level()
                && let Some(keys) = KNAPPING_KEYS.get()
                && level.block(client, event.click.pos) == Some(keys.core_block)
            {
                *event.use_item = TriState::False;
            }
            return Flow::Continue;
        }
    };
    let Some(player) = server.player(event.click.player) else {
        return Flow::Continue;
    };
    if !player.entity().is_shift_key_down(server).unwrap_or(false) {
        return Flow::Continue;
    }

    let held_id = stack.item().id(server);
    if held_id == "civilization:sandstone_chunk" {
        let _ = player.action_bar(server, tr("knapping.civilization.sandstone_core"));
        *event.use_block = TriState::False;
        *event.use_item = TriState::False;
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    let Some(mat) = Material::from_item_id(&held_id) else {
        return Flow::Continue;
    };

    let Some(level) = player.level(server) else {
        return Flow::Continue;
    };
    // Avoid nesting knapping cores when shift-clicking an existing one.
    if level
        .block_state(server, event.click.pos)
        .is_some_and(|s| s.block().id(server) == KNAPPING_CORE_ID)
    {
        return Flow::Continue;
    }

    let face = event.click.hit.face;
    let target_pos = [
        event.click.pos[0] + face[0],
        event.click.pos[1] + face[1],
        event.click.pos[2] + face[2],
    ];
    let below = [target_pos[0], target_pos[1] - 1, target_pos[2]];
    let is_target_air = level
        .block_state(server, target_pos)
        .is_some_and(|s| s.block().id(server) == "minecraft:air");
    let sturdy_below = level
        .block_face_sturdy(server, below, BlockFace::Up, SupportType::Full)
        .unwrap_or(false);
    if !is_target_air || !sturdy_below {
        let _ = player.action_bar(server, tr("knapping.civilization.ground"));
        return Flow::Continue;
    }

    let Some(keys) = KNAPPING_KEYS.get() else {
        return Flow::Continue;
    };
    let Some(default_state) = server.block_state_default(keys.core_block) else {
        return Flow::Continue;
    };
    if level
        .set_block(server, target_pos, default_state, BlockUpdateFlags::CLIENTS)
        .is_err()
    {
        return Flow::Continue;
    }
    let _ = server.set_block_property(target_pos, "material", mat.as_str());
    let _ = server.set_block_property(target_pos, "stage", "0");

    let initial = CoreState {
        material: mat,
        target: Target::Flake,
        ..CoreState::default()
    };
    if let Some(be) = server.block_entity(level, target_pos) {
        let _ = be.replace_data(server, initial.to_nbt());
    }

    let living = LivingRef::new(player.entity());
    if !player.is_creative(server).unwrap_or(false) {
        let next_stack = stack.clone().shrink(1);
        let _ = living.set_hand_item(server, Hand::Main, next_stack);
    }

    let _ = level.play_sound(
        server,
        "minecraft:block.stone.place",
        [
            f64::from(target_pos[0]) + 0.5,
            f64::from(target_pos[1]) + 0.2,
            f64::from(target_pos[2]) + 0.5,
        ],
        SoundSource::Blocks,
        0.7,
        1.0,
    );
    let _ = living.swing(server, Hand::Main, true);
    let _ = player.action_bar(
        server,
        Text::translate(
            "knapping.civilization.placed",
            vec![output_name(mat, Target::Flake)],
        ),
    );

    *event.use_block = TriState::False;
    *event.use_item = TriState::False;
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

pub fn on_player_destroyed_block(host: &mut dyn ServerHost, event: &mut PlayerDestroyedBlockEvent) {
    if event.state.block().id(host) != KNAPPING_CORE_ID {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    if player.is_creative(host).unwrap_or(false) {
        return;
    }
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(nbt) = event.block_entity.as_ref() else {
        return;
    };
    let Some(keys) = KNAPPING_KEYS.get() else {
        return;
    };
    let core = CoreState::from_nbt(nbt);
    let pos = event.pos;

    let drop = if core.visual_stage() == 4 {
        build_output_stack(host, core.material, core.target, core.quality, core.flaws)
    } else if core.progress == 0 {
        ItemStack::new(keys.raw_items[core.material.index()], 1)
    } else {
        None
    };

    if let Some(stack) = drop {
        let _ = level.spawn_item(
            host,
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.25,
            f64::from(pos[2]) + 0.5,
            stack,
            0,
        );
    }
}

pub fn register(r: &mut dyn Registrar) {
    window::register(r);
    let core_block = r.block_key(KNAPPING_CORE_ID);
    r.block_part(core_block, KnappingCoreBlockPart);

    let be_key = r
        .block_entity_type(KNAPPING_CORE_ID)
        .blocks(&[KNAPPING_CORE_ID])
        .build();
    let _ = r.block_entity_part(&be_key, KnappingCoreEntityPart);

    let block_particle = r.particle_key("minecraft:block");
    let particle_blocks = [
        r.block_key(Material::Flint.particle_block_id()),
        r.block_key(Material::Obsidian.particle_block_id()),
        r.block_key(Material::Basalt.particle_block_id()),
        r.block_key(Material::Limestone.particle_block_id()),
    ];
    let raw_items = [
        r.item_key(Material::Flint.raw_item_id()),
        r.item_key(Material::Obsidian.raw_item_id()),
        r.item_key(Material::Basalt.raw_item_id()),
        r.item_key(Material::Limestone.raw_item_id()),
    ];
    let mut outputs = BTreeMap::new();
    for mat in Material::ALL {
        for &target in mat.allowed_targets() {
            if let Some(id) = output_item_id(mat, target) {
                outputs.insert((mat, target), r.item_key(id));
            }
        }
    }
    let _ = KNAPPING_KEYS.set(KnappingKeys {
        core_block,
        block_particle,
        particle_blocks,
        raw_items,
        outputs,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_preserves_speed_across_turns_and_save_load() {
        for material in Material::ALL {
            let mut core = CoreState {
                material,
                ..Default::default()
            };
            for tick in 1..=200 {
                core.advance();
                core = CoreState::from_nbt(&core.to_nbt());
                assert_eq!(core.cursor(), tick * material.phase_step() % 2000);
            }
        }
    }

    #[test]
    fn compensation_is_bounded_even_at_turns_and_wrap() {
        assert_eq!(judged_phase(15, 1980, 38), 20);
        assert_eq!(judged_phase(1030, 990, 38), 990);
        assert_eq!(judged_phase(1030, 530, 38), 970);
        assert_eq!(judged_phase(500, 539, 38), 500);
        assert_eq!(judged_phase(500, 386, 38), 386);
        assert_eq!(judged_phase(500, 385, 38), 500);
    }

    #[test]
    fn pause_preserves_work() {
        let mut core = CoreState {
            progress: 1,
            quality: 2,
            flaws: 1,
            phase: 880,
            ..Default::default()
        };
        core.clear_session();
        let saved = CoreState::from_nbt(&core.to_nbt());
        assert_eq!(
            (saved.progress, saved.quality, saved.flaws, saved.cursor()),
            (1, 2, 1, 0)
        );
    }
}

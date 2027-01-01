use mod_api::*;
use plates::MOD_ID;
use rekkit_hooks::Game;
use std::collections::BTreeSet;
use std::sync::Mutex;

const POWERED_PROP: &str = "powered";
const HOLD_TICKS: i32 = 20;
const SIGNAL_ON: i32 = 15;
const BOUNDS_MIN: [f64; 3] = [0.125, 0.0, 0.125];
const BOUNDS_MAX: [f64; 3] = [0.875, 0.25, 0.875];
const SOUND_PRESS: &str = "minecraft:block.stone_pressure_plate.click_on";
const SOUND_RELEASE: &str = "minecraft:block.stone_pressure_plate.click_off";
const FENCE_TAG: &str = "minecraft:fences";
const REDSTONE_TAB: &str = "minecraft:redstone_blocks";

type Coords = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriggerFilter {
    PlayersOnly,
    NonBatMobs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlateSpec {
    block_name: &'static str,
    filter: TriggerFilter,
    muted: bool,
}

const PLATE_SPECS: [PlateSpec; 8] = [
    PlateSpec { block_name: "obsidian_pressure_plate", filter: TriggerFilter::PlayersOnly, muted: false },
    PlateSpec { block_name: "shrouded_obsidian_pressure_plate", filter: TriggerFilter::PlayersOnly, muted: false },
    PlateSpec { block_name: "silent_obsidian_pressure_plate", filter: TriggerFilter::PlayersOnly, muted: true },
    PlateSpec { block_name: "shrouded_silent_obsidian_pressure_plate", filter: TriggerFilter::PlayersOnly, muted: true },
    PlateSpec { block_name: "mossy_pressure_plate", filter: TriggerFilter::NonBatMobs, muted: false },
    PlateSpec { block_name: "shrouded_mossy_pressure_plate", filter: TriggerFilter::NonBatMobs, muted: false },
    PlateSpec { block_name: "silent_mossy_pressure_plate", filter: TriggerFilter::NonBatMobs, muted: true },
    PlateSpec { block_name: "shrouded_silent_mossy_pressure_plate", filter: TriggerFilter::NonBatMobs, muted: true },
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PendingAction {
    Recheck,
    NotifyBelow,
}

static PENDING_ACTIONS: Mutex<BTreeSet<(String, Coords, PendingAction)>> = Mutex::new(BTreeSet::new());

fn find_plate(full_id: &str) -> Option<&'static PlateSpec> {
    let suffix = full_id.strip_prefix(MOD_ID)?.strip_prefix(':')?;
    PLATE_SPECS.iter().find(|spec| spec.block_name == suffix)
}

fn entity_matches_filter(filter: TriggerFilter, entity_id: &str, is_mob: bool) -> bool {
    match filter {
        TriggerFilter::PlayersOnly => entity_id == "minecraft:player",
        TriggerFilter::NonBatMobs => is_mob && entity_id != "minecraft:player" && entity_id != "minecraft:bat",
    }
}

fn detection_bounds(pos: Coords) -> ([f64; 3], [f64; 3]) {
    let min = [
        f64::from(pos[0]) + BOUNDS_MIN[0],
        f64::from(pos[1]) + BOUNDS_MIN[1],
        f64::from(pos[2]) + BOUNDS_MIN[2],
    ];
    let max = [
        f64::from(pos[0]) + BOUNDS_MAX[0],
        f64::from(pos[1]) + BOUNDS_MAX[1],
        f64::from(pos[2]) + BOUNDS_MAX[2],
    ];
    (min, max)
}

fn enqueue_action(dimension: &str, pos: BlockPos, action: PendingAction) {
    if let Ok(mut queue) = PENDING_ACTIONS.lock() {
        queue.insert((dimension.to_string(), [pos.x, pos.y, pos.z], action));
    }
}

pub fn stopped() {
    if let Ok(mut queue) = PENDING_ACTIONS.lock() {
        queue.clear();
    }
}

fn has_valid_occupant(game: &Game, pos: Coords, filter: TriggerFilter) -> bool {
    let (min, max) = detection_bounds(pos);
    let entities = game.level.entities_in(&*game.host, min, max).unwrap_or_default();
    entities.into_iter().any(|entity| {
        let Some(kind) = entity.kind(&*game.host) else {
            return false;
        };
        let is_mob = game.host.mob(entity).is_some();
        entity_matches_filter(filter, &kind.id(&*game.host), is_mob)
    })
}

fn sync_plate_state(game: &mut Game, pos: Coords) {
    let Some(spec) = find_plate(&game.native_block(pos)) else {
        return;
    };
    let was_powered = game.native_block_property(pos, POWERED_PROP).as_deref() == Some("true");
    let now_powered = has_valid_occupant(game, pos, spec.filter);
    if was_powered == now_powered {
        return;
    }
    let next_val = if now_powered { "true" } else { "false" };
    game.native_set_block_property(pos, POWERED_PROP, next_val);
    game.native_update_signal_neighbors(pos);
    game.native_update_signal_neighbors([pos[0], pos[1] - 1, pos[2]]);
    if !spec.muted {
        let sound = if now_powered { SOUND_PRESS } else { SOUND_RELEASE };
        let origin = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.1, f64::from(pos[2]) + 0.5];
        game.play_sound(sound, origin, 1.0, 1.0);
    }
}

pub fn tick(host: &mut dyn ServerHost) {
    let batch = PENDING_ACTIONS
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default();
    for (dimension, pos, action) in batch {
        let Some(level) = host.level(&dimension) else {
            continue;
        };
        let mut game = Game::at(host, level);
        match action {
            PendingAction::Recheck => sync_plate_state(&mut game, pos),
            PendingAction::NotifyBelow => game.native_update_signal_neighbors([pos[0], pos[1] - 1, pos[2]]),
        }
    }
}

fn schedule_release_check(level: &mut dyn LevelWriteHost, state: BlockState, pos: BlockPos) {
    if level.state_property(state, POWERED_PROP) == Some("true") {
        level.schedule_block_tick([pos.x, pos.y, pos.z], state.block(), HOLD_TICKS);
    }
}

struct PressurePlateBehavior;

pub fn register(registrar: &mut dyn Registrar) {
    for spec in PLATE_SPECS {
        let block_key = registrar.block_key(&format!("{MOD_ID}:{}", spec.block_name));
        registrar.block_part(block_key, PressurePlateBehavior);
    }
}

pub fn edit_creative_mode_tab_contents(
    host: &mut dyn ClientHost,
    event: &mut BuildCreativeModeTabContentsEvent<'_>,
) {
    if event.tab != REDSTONE_TAB {
        return;
    }
    for spec in PLATE_SPECS {
        let full_id = format!("{MOD_ID}:{}", spec.block_name);
        if let Ok(ident) = Identifier::parse(&full_id)
            && let Some(key) = host.item_key(&ident)
        {
            event.items.push(ItemStack::of(key));
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for PressurePlateBehavior {
    fn entity_inside(&self, level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if !level.is_client_side() && level.state_property(event.state, POWERED_PROP) != Some("true") {
            enqueue_action(event.dimension, event.pos, PendingAction::Recheck);
        }
    }

    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        schedule_release_check(level, event.state, event.pos);
        Flow::Continue
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        schedule_release_check(level, event.state, event.pos);
        enqueue_action(event.dimension.key().id(), event.pos, PendingAction::Recheck);
        Flow::Cancel
    }

    fn random_tick(&self, _: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        enqueue_action(event.dimension.key().id(), event.pos, PendingAction::Recheck);
        Flow::Cancel
    }

    fn is_signal_source(&self, _: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let active = level.state_property(event.state, POWERED_PROP) == Some("true");
        event.signal = if active && (!event.direct || event.face == Direction::Down) {
            SIGNAL_ON
        } else {
            0
        };
    }

    fn affect_neighbors_after_removal(
        &self,
        level: &dyn LevelHost,
        event: &mut AffectNeighborsAfterRemovalEvent<'_>,
    ) {
        if level.state_property(event.state, POWERED_PROP) == Some("true") {
            event.updates.push(NeighbourUpdate::Neighbours);
            enqueue_action(event.dimension.key().id(), event.pos, PendingAction::NotifyBelow);
        }
    }

    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        let below = [event.pos.x, event.pos.y - 1, event.pos.z];
        let support = level.block_state(below)?;
        let is_fence = level.block_in_tag(support.block(), FENCE_TAG) == Some(true);
        Some(is_fence || level.face_sturdy(below, BlockFace::Up, SupportType::Rigid)?)
    }
}

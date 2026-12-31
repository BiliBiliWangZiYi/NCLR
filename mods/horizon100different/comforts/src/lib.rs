//! Comforts — the one `impl Hooks` at the crate root: a sleeping bag that sleeps
//! through the night and never becomes the player's respawn point.
//!
//! The retired `.hnmod` named ten stamped hooks and one `content_root` target. In the SDK
//! package each is one method here, and the content half is simply `assets/` + `data/`:
//!
//! | Retired injection (pin `1d63e0a5`) | SDK 0.2 |
//! |---|---|
//! | `embedded-content` (`content_root` HEAD, the AE2 write-out) | **gone**: one flat `.hmod` carries the content |
//! | `register-configs` / `config-loading` / `config-reloading` / `config-unloading` | `Hooks::register_configs` / `config_loading` / `config_reloading` / `config_unloading` |
//! | `can-player-sleep` | `Hooks::can_player_sleep` |
//! | `bed-enter` | `Hooks::player_bed_enter` |
//! | `bed-leave` | `Hooks::player_bed_leave` |
//! | `deep-sleep` | `Hooks::player_deep_sleep` |
//! | `spawn-point` (`player_spawn_point_set`, with a `cause`) | `Hooks::player_set_spawn` (no cause; the block at `pos` answers it) |
//! | `sleep-finished` (`sleep_finished_time` v1, wrote `new_time`) | `Hooks::sleep_finished_time` v2 (`ClockAdjustment::Absolute`) |
//!
//! The rules and every number live in [`runtime`], the pure engine tested by
//! `cargo test` without the game; this file only reads the game, calls
//! `runtime`, and writes the result back.
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use mod_api::{
    self, BlockMetadata, BlockPart, BlockState, BlockUpdateFlags, CanContinueSleepingEvent,
    CanPlayerSleepEvent, ClockAdjustment, Config as ModConfig, ConfigFile, ConfigKind,
    ConfigLoadingEvent, ConfigReloadingEvent, ConfigUnloadingEvent, Flow, GameMode, Hand, Hooks,
    Host, HostBlockStates, HostSide, InteractionResult, LevelTicksHost, PlayerBedEnterEvent,
    PlayerBedLeaveEvent, PlayerDeepSleepEvent, PlayerDestroyedBlockEvent, PlayerSetSpawnEvent,
    RegisterConfigsEvent, Registrar, RegistrationContext, ServerHost, SleepFinishedTimeEvent,
    SleepProblem, SoundSource, StatType, Text, UpdateShapeEvent, UseItemOnBlockEvent, UsePhase,
};
use runtime::{Config, TimeUse};

pub mod runtime;

/// Upstream breaks the bag only after this long asleep (`ComfortsEvents.onWakeUp`,
/// `timeSlept > 500`).
const BREAK_AFTER_TICKS: i64 = 500;

/// The vanilla custom stat the phantom timer reads (`ServerStatsCounter`,
/// `minecraft:time_since_rest`).
const TIME_SINCE_REST: &str = "minecraft:time_since_rest";

/// The stats category upstream's `Stats.CUSTOM` uses.
const CUSTOM_STAT: StatType = StatType::Custom;

/// How the sleep hook answers vanilla's problem (`runtime::SleepCheck` plus
/// `restrictSleeping`), as the hook's `problem` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    /// Leave whatever vanilla (and earlier mods) decided.
    Keep,
    /// Clear vanilla's problem: the config lets this sleep happen anyway.
    Clear,
    /// Refuse with vanilla's "not possible now" message.
    Now,
    /// Refuse without vanilla's message, and tell the sleeper they are not sleepy.
    NotSleepy,
}

/// One player's sleep in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sleeper {
    /// The level the bag is in (`minecraft:overworld`).
    dimension: String,
    /// The clock time the player lay down at.
    started: i64,
    /// Whether this sleep skips the day (a hammock, or `DAY`/`DAY_OR_NIGHT`).
    day_sleeping: bool,
    /// The time since rest before the game resets it, when
    /// `sleepingBagsStopPhantoms` is off.
    phantom_before: Option<i32>,
}

/// One player's sleep state: the sleep in progress and the clock time another sleep is
/// refused until. Upstream keeps this in a player capability; the port keeps it for the
/// session, because the SDK's saved player data is not needed for a timer that resets on
/// restart (recorded in the notes).
#[derive(Default)]
struct PlayerSleep {
    sleeper: Option<Sleeper>,
    tired_until: i64,
}

/// The rope block a hammock hangs from (`HammockItem.useOn` clicks it).
const ROPE_ID: &str = "comforts:rope_and_nail";

/// The sixteen hammock colours; the block ids are `<colour>_hammock_bed`.
const HAMMOCK_COLOURS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

#[derive(Default)]
struct Mod {
    config: Mutex<Option<Config>>,
    players: Mutex<BTreeMap<u128, PlayerSleep>>,
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// The server config `config/comforts-server.toml`, written from upstream's defaults
    /// when the file is missing (a world's `serverconfig/` copy wins).
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(ModConfig::new(
            runtime::MOD_ID,
            ConfigKind::Server,
            runtime::DEFAULT_CONFIG,
        ));
    }

    /// The file was read: keep the parsed rules.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.read_config(event.config);
    }

    /// The file changed on disk: apply it without a restart.
    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.read_config(event.config);
    }

    /// The server stopped: drop the rules and the sleepers of that world.
    fn config_unloading(&self, _host: &mut dyn ServerHost, event: &mut ConfigUnloadingEvent<'_>) {
        self.drop_config(event.config);
    }

    /// Attach the block parts: the rope drops its own `supporting` claim when
    /// the hammock half beside it goes away, and a hammock half whose
    /// supporting rope left the world breaks itself. The ladder template
    /// already carries the rope's wall placement and its real `waterlogged`.
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let rope = registrar.block_key(ROPE_ID);
        registrar.block_part(rope, RopePart);
        for colour in HAMMOCK_COLOURS {
            let id = format!("comforts:{colour}_hammock_bed");
            let key = registrar.block_key(&id);
            registrar.block_part(key, HammockPart);
        }
    }

    /// A hammock or rope click (`HammockItem.useOn`, `RopeAndNailBlock`'s
    /// placement): a rope mounts on wall faces only, so a floor/ceiling rope
    /// click is refused here on both sides; a hammock click needs a partnered
    /// rope pair, and any other click with one in hand is refused and the
    /// stack kept; a partnered click writes both halves between the ropes,
    /// consumes one, and marks both ropes supporting.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        if event.phase != UsePhase::ItemBeforeBlock {
            return Flow::Continue;
        }
        let click = event.click;
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        let (item, server, client) = match host {
            HostSide::Server(host) => (stack.item().id(&*host), Some(host), None),
            HostSide::Client(host) => (stack.item().id(&*host), None, Some(host)),
        };
        // The rope mounts on wall faces only (`RopeAndNailBlock.getStateForPlacement`
        // returns null for a floor or ceiling click; the ladder template enforces the
        // same). The port refuses the vertical click here on both sides as well, so
        // the stack is kept before any prediction: measured in 0.2.4 (run
        // 49902557938: one rope gone, no rope placed).
        if refused_rope_click(&item, click.hit.face) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        let Some(host) = server else {
            // The click still reaches the server (`interaction_prediction` sends
            // the packet whatever the client answers), so a hammock click the
            // server will refuse only cancels the client's prediction here: the
            // predicted vanilla bed placement would shrink the stack the server
            // never changes (measured in 0.2.8, run 50283956029: one hammock
            // gone from the client after a refused missing-partner click).
            if let Some(client) = client
                && runtime::is_hammock_item(&item)
            {
                let dimension = click.dimension.key().id().to_owned();
                if hammock_verdict(&*client, &dimension, click.pos).is_err() {
                    *event.cancellation_result = InteractionResult::Fail;
                    return Flow::Cancel;
                }
            }
            return Flow::Continue;
        };
        if !runtime::is_hammock_item(&item) {
            return Flow::Continue;
        }
        match place_hammock(host, click, &item) {
            Ok(()) => {
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            Err(message) => {
                if let Some(player) = host.player(click.player) {
                    let _ = player.action_bar(host, Text::translate(message, Vec::new()));
                }
                // Claim the click (Success): a Fail here falls through to the
                // clicked block's own use (the rope used to be a lever, whose
                // use toggles `powered` - run 49734322504).
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
        }
    }

    /// A half or a rope was destroyed: release the ropes' support, and a
    /// supporting rope pulled out drops the hammock it held
    /// (`HammockBlock.playerWillDestroy`, `RopeAndNailBlock.playerWillDestroy`).
    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        on_block_destroyed(host, event.pos, event.state);
    }

    /// The bag's time window (`ComfortsEvents.checkTime`) decides whether vanilla's
    /// refusal stands, and `restrictSleeping` may refuse a player who just slept.
    fn can_player_sleep(&self, host: &mut dyn ServerHost, event: &mut CanPlayerSleepEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let Some(block) = level.block(host, event.pos) else {
            return;
        };
        let block_id = block.id(host);
        if !runtime::is_sleeping_bed(&block_id) {
            return;
        }
        let hammock = runtime::is_hammock_bed(&block_id);
        let Some(now) = level.day_time(host) else {
            return;
        };
        let tired_until = self.tired_until(event.player);
        match problem_after(
            &self.config(),
            hammock,
            event.problem.as_deref(),
            now,
            tired_until,
        ) {
            Problem::Keep => {}
            Problem::Clear => *event.problem = None,
            Problem::Now => *event.problem = Some("not_possible_now".to_owned()),
            Problem::NotSleepy => {
                *event.problem = Some("other_problem".to_owned());
                if let Some(player) = host.player(event.player) {
                    let _ = player.action_bar(
                        host,
                        Text::translate("capability.comforts.not_sleepy", Vec::new()),
                    );
                }
            }
        }
    }

    /// The guest sleep tick re-asks every tick whether a sleeper may go on
    /// sleeping (`guest_sleep_tick` re-evaluates vanilla's daytime problem).
    /// A bag the config allows the hour for must answer `Some(true)` or the
    /// sleeper is woken the next tick — at this pin a DAY-configured daytime
    /// sleep otherwise starts (`can_player_sleep` clears) and instantly wakes.
    fn can_continue_sleeping(
        &self,
        host: &mut dyn ServerHost,
        event: &mut CanContinueSleepingEvent<'_>,
    ) -> Option<bool> {
        if event.kind != "minecraft:player" {
            return None;
        }
        let level = host.level(host.dimension())?;
        let block = level.block(host, event.pos)?;
        let block_id = block.id(host);
        if !runtime::is_sleeping_bed(&block_id) {
            return None;
        }
        let hammock = runtime::is_hammock_bed(&block_id);
        let now = level.day_time(host)?;
        let tired_until = self.tired_until(event.entity);
        continue_after(&self.config(), hammock, event.problem, now, tired_until)
    }

    /// The checks passed and the player is entering the bag: remember the sleeper. Never
    /// cancels a sleep the config allowed.
    fn player_bed_enter(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerBedEnterEvent<'_>,
    ) -> Flow {
        let Some(level) = host.level(host.dimension()) else {
            return Flow::Continue;
        };
        let Some(block) = level.block(host, event.pos) else {
            return Flow::Continue;
        };
        let block_id = block.id(host);
        if !runtime::is_sleeping_bed(&block_id) {
            return Flow::Continue;
        }
        let hammock = runtime::is_hammock_bed(&block_id);
        let Some(started) = level.day_time(host) else {
            return Flow::Continue;
        };
        let config = self.config();
        // `canRest` by block class: hammocks read their own stop-phantoms key.
        let stop_phantoms = if hammock {
            config.hammocks_stop_phantoms
        } else {
            config.sleeping_bags_stop_phantoms
        };
        let phantom_before = if stop_phantoms {
            None
        } else {
            host.player(event.player)
                .and_then(|player| player.stat(host, CUSTOM_STAT, TIME_SINCE_REST))
        };
        self.begin_sleep(
            event.player,
            &config,
            hammock,
            host.dimension(),
            started,
            phantom_before,
        );
        Flow::Continue
    }

    /// 100 ticks asleep: the game has reset the time since rest, so put the pre-sleep
    /// value back when `sleepingBagsStopPhantoms` is off. Exact to a tick.
    fn player_deep_sleep(&self, host: &mut dyn ServerHost, event: &mut PlayerDeepSleepEvent<'_>) {
        let Some(before) = self.take_phantom_before(event.player) else {
            return;
        };
        let Some(player) = host.player(event.player) else {
            return;
        };
        let Some(current) = player.stat(host, CUSTOM_STAT, TIME_SINCE_REST) else {
            return;
        };
        let delta = deep_delta(before, current);
        if delta != 0 {
            let _ = player.award_stat(host, CUSTOM_STAT, TIME_SINCE_REST, delta);
        }
    }

    /// The sleeper woke: the bag may break (`sleepingBagBreakChance`), and a phantom-rest
    /// value that was not restored at deep sleep is restored now.
    fn player_bed_leave(&self, host: &mut dyn ServerHost, event: &mut PlayerBedLeaveEvent<'_>) {
        let Some(sleeper) = self.take_sleeper(event.player) else {
            return;
        };
        let Some(level) = host.level(&sleeper.dimension) else {
            return;
        };
        let Some(now) = level.day_time(host) else {
            return;
        };
        let config = self.config();
        let slept = now.saturating_sub(sleeper.started);
        if slept > 0 {
            self.set_tired_until(
                event.player,
                runtime::tired_until_after(now, slept, config.rest_multiplier),
            );
        }
        // The block at the leave: the bag's own arm needs it still there; the
        // phantom restore below does not (a bed-gone wake names an air head).
        let block_id = level.block(host, event.pos).map(|block| block.id(host));
        let duties = wake_duties(block_id.as_deref(), sleeper.phantom_before);
        // `onWakeUp`'s wake effects and break roll are inside its
        // SleepingBagBlock arm only: a hammock sleeper is tired afterwards, but
        // a hammock gets no effects and never breaks.
        let mut broke = false;
        if duties.bag && !duties.hammock {
            if slept > BREAK_AFTER_TICKS {
                apply_wake_effects(host, event.player, &config);
            }
            let luck = player_luck(host, event.player);
            if should_break(&config, slept, luck, level_roll(host, level)) {
                break_bag(host, level, event.pos);
                if let Some(player) = host.player(event.player) {
                    let _ = player.action_bar(
                        host,
                        Text::translate("block.comforts.sleeping_bag.broke", Vec::new()),
                    );
                }
                broke = true;
            }
        }
        if !broke && let Some(before) = duties.restore {
            // Woke before deep sleep, so the value was never put back: restore it now
            // (the ticks slept are lost from the counter, under a thousand). This is
            // not the bag's arm: a bed-gone wake reaches it too.
            if let Some(player) = host.player(event.player)
                && let Some(current) = player.stat(host, CUSTOM_STAT, TIME_SINCE_REST)
            {
                let delta = leave_delta(before, current);
                if delta != 0 {
                    let _ = player.award_stat(host, CUSTOM_STAT, TIME_SINCE_REST, delta);
                }
            }
        }
    }

    /// A respawn point is about to be set: a sleeping bag never becomes one
    /// (`ComfortsEvents.canSetSpawn`). The retired hook named the `bed` cause; this one
    /// names the position, and the block there answers whether it was a bag.
    fn player_set_spawn(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerSetSpawnEvent<'_>,
    ) -> Flow {
        let Some(pos) = event.pos else {
            return Flow::Continue;
        };
        let Some(level) = host.level(event.dimension) else {
            return Flow::Continue;
        };
        let Some(block) = level.block(host, pos) else {
            return Flow::Continue;
        };
        if runtime::is_sleeping_bed(&block.id(host)) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Enough players slept: a sleeping-bag sleeper gets upstream's day/night wake
    /// offsets (`ComfortsEvents.getWakeTime`). Sleeps in vanilla beds are left alone, and
    /// contract version 2 asks for a [`ClockAdjustment`] rather than a written time.
    fn sleep_finished_time(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut SleepFinishedTimeEvent<'_>,
    ) -> Flow {
        let Some(day_sleeping) = self.day_sleeping_in(event.dimension) else {
            return Flow::Continue;
        };
        let target = wake_target(&self.config(), day_sleeping, event.current, event.new_time);
        *event.adjustment = ClockAdjustment::Absolute(target);
        Flow::Continue
    }
}

impl Mod {
    /// The current rules, or upstream's defaults before the file is read.
    fn config(&self) -> Config {
        self.config
            .lock()
            .expect("comforts config lock poisoned")
            .clone()
            .unwrap_or_default()
    }

    fn players(&self) -> MutexGuard<'_, BTreeMap<u128, PlayerSleep>> {
        self.players.lock().expect("comforts sleep lock poisoned")
    }

    /// A config file was read: only this mod's own server config replaces the rules.
    fn read_config(&self, config: &ConfigFile) {
        self.read_config_text(&config.mod_id, config.kind, &config.text);
    }

    /// The file's name, kind and text, so the matching rule is testable without
    /// building a non-exhaustive [`ConfigFile`].
    fn read_config_text(&self, mod_id: &str, kind: ConfigKind, text: &str) {
        if mod_id != runtime::MOD_ID || kind != ConfigKind::Server {
            return;
        }
        *self.config.lock().expect("comforts config lock poisoned") =
            Some(runtime::parse_config(text));
    }

    /// The server dropped its config: back to the defaults, with no sleeper left over
    /// from that world.
    fn drop_config(&self, config: &ConfigFile) {
        self.drop_config_of(&config.mod_id, config.kind);
    }

    /// The matching rule for [`Self::drop_config`], testable for the same reason as
    /// [`Self::read_config_text`].
    fn drop_config_of(&self, mod_id: &str, kind: ConfigKind) {
        if mod_id != runtime::MOD_ID || kind != ConfigKind::Server {
            return;
        }
        *self.config.lock().expect("comforts config lock poisoned") = None;
        self.players().clear();
    }

    fn begin_sleep(
        &self,
        player: u128,
        config: &Config,
        hammock: bool,
        dimension: &str,
        started: i64,
        phantom_before: Option<i32>,
    ) {
        let use_ = if hammock {
            config.hammock_use
        } else {
            config.sleeping_bag_use
        };
        let sleeper = Sleeper {
            dimension: dimension.to_owned(),
            started,
            day_sleeping: matches!(use_, TimeUse::Day | TimeUse::DayOrNight),
            phantom_before,
        };
        self.players().entry(player).or_default().sleeper = Some(sleeper);
    }

    fn take_sleeper(&self, player: u128) -> Option<Sleeper> {
        self.players()
            .get_mut(&player)
            .and_then(|record| record.sleeper.take())
    }

    fn take_phantom_before(&self, player: u128) -> Option<i32> {
        self.players()
            .get_mut(&player)
            .and_then(|record| record.sleeper.as_mut())
            .and_then(|sleeper| sleeper.phantom_before.take())
    }

    fn set_tired_until(&self, player: u128, tired: i64) {
        self.players().entry(player).or_default().tired_until = tired;
    }

    fn tired_until(&self, player: u128) -> i64 {
        self.players()
            .get(&player)
            .map_or(0, |record| record.tired_until)
    }

    /// Whether a sleeper of ours is in `dimension`, and whether their sleep skips the
    /// day. Upstream asks every sleeper's block; the dimension is what the wake time
    /// names.
    fn day_sleeping_in(&self, dimension: &str) -> Option<bool> {
        self.players()
            .values()
            .find_map(|record| match &record.sleeper {
                Some(sleeper) if sleeper.dimension == dimension => Some(sleeper.day_sleeping),
                _ => None,
            })
    }
}
/// The foot's position from the head and the bed's `facing` (the pin's own
/// `bed_forward` rule: `facing` points foot → head).
fn foot_pos(head: [i32; 3], facing: Option<&str>) -> [i32; 3] {
    let offset = match facing {
        Some("south") => [0, 0, 1],
        Some("west") => [-1, 0, 0],
        Some("east") => [1, 0, 0],
        _ => [0, 0, -1],
    };
    [
        head[0] - offset[0],
        head[1] - offset[1],
        head[2] - offset[2],
    ]
}

/// The hook's answer for a sleep attempt (`ComfortsEvents.checkTime`, then
/// `restrictSleeping`). A problem vanilla already found is never replaced by the
/// restriction: upstream only refuses a sleeper vanilla would have let in.
fn problem_after(
    config: &Config,
    hammock: bool,
    vanilla: Option<&str>,
    now: i64,
    tired_until: i64,
) -> Problem {
    let (problem, allowed) =
        match runtime::block_time_check(config, hammock, now.rem_euclid(24_000)) {
            runtime::SleepCheck::Allow => (None, true),
            runtime::SleepCheck::Deny => return Problem::Now,
            runtime::SleepCheck::Default => (vanilla.map(str::to_owned), false),
        };
    if problem.is_none() && !runtime::may_sleep(config.restrict_sleeping, tired_until, now) {
        return Problem::NotSleepy;
    }
    if allowed {
        Problem::Clear
    } else {
        Problem::Keep
    }
}

/// The continue-sleeping answer for a sleeper in one of this port's bags: the
/// same rule as [`problem_after`], mapped onto the replace hook's
/// `Option<bool>` (`None` keeps vanilla's `problem.is_none()` meaning).
fn continue_after(
    config: &Config,
    hammock: bool,
    problem: Option<SleepProblem>,
    now: i64,
    tired_until: i64,
) -> Option<bool> {
    let vanilla = match problem {
        Some(SleepProblem::NotPossibleNow) => Some("not_possible_now"),
        Some(SleepProblem::NotPossibleHere) => Some("not_possible_here"),
        _ => None,
    };
    match problem_after(config, hammock, vanilla, now, tired_until) {
        Problem::Clear => Some(true),
        Problem::Keep => None,
        Problem::Now | Problem::NotSleepy => Some(false),
    }
}

/// The break rule: upstream's `timeSlept > 500` gate, the luck-adjusted chance and the
/// roll. A level whose random cannot be read never breaks the bag rather than always
/// breaking it (a missing roll is not a roll of zero).
fn should_break(config: &Config, slept: i64, luck: Option<f64>, roll: Option<f64>) -> bool {
    slept > BREAK_AFTER_TICKS
        && roll.is_some_and(|roll| {
            runtime::break_roll(
                runtime::break_chance_percent(
                    config.sleeping_bag_break_chance,
                    config.sleeping_bag_break_chance_luck_multiplier,
                    luck.unwrap_or(0.0),
                ),
                roll,
            )
        })
}

/// Upstream's `onWakeUp` effects: every configured `sleepingBagEffects` entry is
/// resolved and given to the sleeper (duration x 20 ticks, power - 1). An unknown
/// effect id is skipped, as upstream's registry lookup answers null.
fn apply_wake_effects(host: &mut dyn ServerHost, player_id: u128, config: &Config) {
    if config.sleeping_bag_effects.is_empty() {
        return;
    }
    let Some(player) = host.player(player_id) else {
        return;
    };
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    for effect in &config.sleeping_bag_effects {
        let Some(key) = host.effect_key(&effect.id) else {
            continue;
        };
        let instance = mod_api::ActiveEffect::new(
            key,
            effect.duration_ticks,
            effect.amplifier,
            false,
            true,
            true,
        );
        let _ = living.add_effect(host, &instance);
    }
}

/// A player's luck attribute (`Attributes.LUCK`), which upstream multiplies by
/// `sleepingBagBreakChanceLuckMultiplier`. `None` reads as no luck in the break rule.
fn player_luck(host: &mut dyn ServerHost, player_id: u128) -> Option<f64> {
    let player = host.player(player_id)?;
    let living = host.living(player.entity())?;
    let facts: &dyn Host = &*host;
    living.attribute_value(facts, "minecraft:luck")
}

/// The correction that puts the pre-sleep phantom timer back: the pin resets
/// `time_since_rest` when the sleep starts (`try_sleep`) and counts it only
/// while out of bed, so at deep sleep the counter is whatever the reset left -
/// the whole gap to the value read before the sleep is restored.
fn deep_delta(before: i32, current: i32) -> i32 {
    before.saturating_sub(current)
}

/// The correction for a sleeper who woke before deep sleep: the game reset the timer and
/// never put it back, so the whole gap is restored (the ticks slept are lost).
fn leave_delta(before: i32, current: i32) -> i32 {
    before.saturating_sub(current)
}

/// What a wake owes, read from the block at the leave position and the sleeper's
/// record: the bag's own arm (wake effects, the break roll) only while the bag is
/// still there, and the phantom restore for any recorded value. The restore is
/// deliberately not the bag's arm: the pin wakes a sleeper whose bed disappeared
/// (`tick_sleep` -> `wake_up`) and names the head, which is air by then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WakeDuties {
    /// The block at the wake is one of the port's sleeping bags.
    bag: bool,
    /// ... and it is a hammock (no break, no wake effects).
    hammock: bool,
    /// The pre-sleep phantom value still owed (deep sleep takes it otherwise).
    restore: Option<i32>,
}

fn wake_duties(block_id: Option<&str>, phantom_before: Option<i32>) -> WakeDuties {
    WakeDuties {
        bag: block_id.is_some_and(runtime::is_sleeping_bed),
        hammock: block_id.is_some_and(runtime::is_hammock_bed),
        restore: phantom_before,
    }
}

/// The clock time everyone wakes at, from the sleeper's kind of sleep and the level's own
/// clock (`runtime::wake_time` with `is_day` read at the wake).
fn wake_target(config: &Config, day_sleeping: bool, current: i64, new_time: i64) -> i64 {
    runtime::wake_time(
        config,
        day_sleeping,
        runtime::is_day(current),
        current,
        new_time,
    )
}

/// A draw from the level's own random stream, stored back so vanilla's later draws move
/// as a Java mod's would (`Level.random`).
fn level_roll(host: &mut dyn ServerHost, level: mod_api::LevelRef) -> Option<f64> {
    use mod_api::RandomSource;

    let mut random = level.random(host)?;
    let roll = random.next_double();
    let _ = level.set_random(host, random);
    Some(roll)
}

/// Both halves of the bag are removed without drops (`ComfortsEvents.onWakeUp`), with
/// wool's break sound.
fn break_bag(host: &mut dyn ServerHost, level: mod_api::LevelRef, head: [i32; 3]) {
    let Some(air) = host.block_state_id("minecraft:air") else {
        return;
    };
    let facing = level.block_property(host, head, "facing");
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    for pos in [head, foot_pos(head, facing.as_deref())] {
        let ours = level
            .block(host, pos)
            .is_some_and(|block| runtime::is_sleeping_bed(&block.id(host)));
        if ours {
            let _ = level.set_block(host, pos, air, flags);
        }
    }
    let center = [
        f64::from(head[0]) + 0.5,
        f64::from(head[1]) + 0.5,
        f64::from(head[2]) + 0.5,
    ];
    level.play_sound(
        host,
        "minecraft:block.wool.break",
        center,
        SoundSource::Blocks,
        1.0,
        1.0,
    );
}

/// The hammock blocks' part: a half whose supporting rope went away breaks
/// itself, whatever removed the rope (a wall popping under the rope, a piston,
/// an explosion), because that removal never reaches the player destroy hook.
/// Upstream's `RopeAndNailBlock.canSurvive` calls `dropHammock` on the same
/// path; returning air here makes the level break the half with its drops.
struct HammockPart;

#[mod_api::horizon_part]
impl BlockPart for HammockPart {
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let neighbour_pos = [
            event.neighbour_pos.x,
            event.neighbour_pos.y,
            event.neighbour_pos.z,
        ];
        let part = level.state_property(event.state, "part")?;
        let facing = level.state_property(event.state, "facing")?;
        let neighbour_is_rope = level.state_block(event.neighbour) == Some(ROPE_ID);
        if !runtime::rope_support_gone(pos, part, facing, neighbour_pos, neighbour_is_rope) {
            return None;
        }
        level.block_state_id("minecraft:air")
    }
}

/// The rope's part: upstream's `SUPPORTING` is a real block property here, and
/// a shape update may write the block's own new state (the level is otherwise
/// read-only in this hook). When the hammock half beside a supporting rope goes
/// away, the rope drops its own claim, so a rope that is left standing never
/// claims a hammock it no longer holds.
struct RopePart;

#[mod_api::horizon_part]
impl BlockPart for RopePart {
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let supporting = level.state_property(event.state, "supporting") == Some("true");
        if !supporting {
            return None;
        }
        let facing = level.state_property(event.state, "facing")?;
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let changed = [
            event.neighbour_pos.x,
            event.neighbour_pos.y,
            event.neighbour_pos.z,
        ];
        let half = |cell: [i32; 3]| {
            level
                .block_state(cell)
                .and_then(|state| level.state_block(state))
                .is_some_and(runtime::is_hammock_bed)
        };
        let (foot, head) = runtime::hammock_cells(pos, facing)?;
        if !runtime::support_clears(supporting, pos, facing, changed, half(foot), half(head)) {
            return None;
        }
        level.state_with_property(event.state, "supporting", "false")
    }
}

/// The refusal messages upstream shows for a hammock click, by case
/// (`HammockItem.useOn`): not a rope, no partner rope, no space.
const NO_ROPE: &str = "block.comforts.hammock.no_rope";
const MISSING_ROPE: &str = "block.comforts.hammock.missing_rope";
const NO_SPACE: &str = "block.comforts.hammock.no_space";

/// Blocks a hammock half may replace (`canBeReplaced` in upstream's
/// `getStateForPlacement` covers air, fluids and plants; the port accepts
/// the common ones and refuses everything solid).
fn replaceable(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:snow"
    )
}

/// Whether this click is a rope refused before placement: the rope mounts on
/// wall faces only (`RopeAndNailBlock.getStateForPlacement` returns null for a
/// floor or ceiling click), so the click does nothing and keeps the stack.
fn refused_rope_click(item: &str, face: [i32; 3]) -> bool {
    item == ROPE_ID && runtime::is_vertical_face(face)
}

/// Whether a rope state's `supporting` property claims a hung hammock
/// (upstream's `RopeAndNailBlock.isSupporting`).
fn claimed_support(property: Option<String>) -> bool {
    property.as_deref() == Some("true")
}

/// Whether the block at `pos` is one of the port's hammock halves.
fn hammock_half(level: mod_api::LevelRef, host: &dyn Host, pos: [i32; 3]) -> bool {
    level
        .block(host, pos)
        .is_some_and(|block| runtime::is_hammock_bed(&block.id(host)))
}

/// Drop a rope's `supporting` claim when a rope still stands at `pos`: the
/// rope's own shape update clears what it can see, and this covers the destroy
/// hook, where the supporting block is about to leave the world.
fn release_support(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
    let is_rope = level
        .block(host, pos)
        .is_some_and(|block| block.id(host) == ROPE_ID);
    if is_rope {
        host.set_block_property(pos, "supporting", "false");
    }
}

/// The hammock's state with this facing and bed part, from its default, for
/// the colour that was clicked (`hammock_id` is the held item's id, which is
/// the placed block's id).
fn hammock_state(
    host: &mut dyn ServerHost,
    hammock_id: &str,
    facing: &str,
    part: &str,
) -> Option<BlockState> {
    let facts: &dyn Host = &*host;
    let states = facts.block_states();
    let default = host.block_state_id(hammock_id)?;
    let faced = default.with(&states, "facing", facing).ok()?;
    faced.with(&states, "part", part).ok()
}

/// One hammock from the clicking player's stack (a creative player keeps
/// theirs, as upstream's `consume` does nothing there).
fn consume_one(host: &mut dyn ServerHost, player_id: u128, hand: Hand, hammock_id: &str) {
    let Some(player) = host.player(player_id) else {
        return;
    };
    if player.game_mode(host) == Some(GameMode::Creative) {
        return;
    }
    let Some(slots) = player.inventory_slots(host) else {
        return;
    };
    let selected = if hand == Hand::Main {
        player
            .selected_slot(host)
            .and_then(|slot| u32::try_from(slot).ok())
    } else {
        None
    };
    let found = slots.into_iter().find(|(at, held)| {
        held.item().id(&*host) == hammock_id
            && selected.is_none_or(|slot| *at == slot || hand != Hand::Main)
    });
    let Some((slot, held)) = found else {
        return;
    };
    match held.shrink(1) {
        Some(rest) => {
            let _ = player.set_inventory_slot(host, slot, Some(rest));
        }
        None => {
            let _ = player.set_inventory_slot(host, slot, None);
        }
    }
}

/// Where a hammock click would hang: the two bed cells, the partner rope and
/// the clicked rope's facing. The read-only half of `HammockItem.useOn`.
struct Hang {
    facing: String,
    foot: [i32; 3],
    head: [i32; 3],
    partner: [i32; 3],
}

/// Whether a hammock half may replace the block at `pos`.
fn replaceable_at(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    level
        .block(host, pos)
        .map(|block| replaceable(&block.id(host)))
        .unwrap_or(false)
}

/// The hammock click's read-only verdict, upstream's checks in its order
/// (`HammockItem.useOn`): the clicked block is a rope, the partner rope stands
/// three cells along, the pair is partnered and neither claims a hammock, and
/// both cells may be replaced. `Err` is upstream's refusal message.
///
/// Shared by both sides: the client must refuse before predicting (the
/// predicted bed placement would shrink the stack the server never changes),
/// the server is the side that writes.
fn hammock_verdict(host: &dyn Host, dimension: &str, pos: [i32; 3]) -> Result<Hang, &'static str> {
    let Some(level) = host.level(dimension) else {
        return Err(NO_ROPE);
    };
    let clicked_id = level
        .block(host, pos)
        .map(|block| block.id(host))
        .unwrap_or_default();
    if clicked_id != ROPE_ID {
        return Err(NO_ROPE);
    }
    let Some(facing) = level.block_property(host, pos, "facing") else {
        return Err(NO_ROPE);
    };
    let (Some(foot), Some(head), Some(partner)) = (
        runtime::hammock_cells(pos, &facing).map(|(foot, _)| foot),
        runtime::hammock_cells(pos, &facing).map(|(_, head)| head),
        runtime::partner_pos(pos, &facing),
    ) else {
        return Err(NO_ROPE);
    };
    let partner_id = level
        .block(host, partner)
        .map(|block| block.id(host))
        .unwrap_or_default();
    if partner_id != ROPE_ID {
        return Err(MISSING_ROPE);
    }
    let partner_facing = level
        .block_property(host, partner, "facing")
        .unwrap_or_default();
    let foot_half = hammock_half(level, host, foot);
    let head_half = hammock_half(level, host, head);
    let supporting_a = runtime::support_holds(
        claimed_support(level.block_property(host, pos, "supporting")),
        foot_half,
        head_half,
    );
    let supporting_b = runtime::support_holds(
        claimed_support(level.block_property(host, partner, "supporting")),
        foot_half,
        head_half,
    );
    if !runtime::ropes_partner(&facing, &partner_facing, supporting_a, supporting_b) {
        return Err(if supporting_a || supporting_b {
            NO_SPACE
        } else {
            MISSING_ROPE
        });
    }
    if !replaceable_at(host, level, foot) || !replaceable_at(host, level, head) {
        return Err(NO_SPACE);
    }
    Ok(Hang {
        facing,
        foot,
        head,
        partner,
    })
}

/// `HammockItem.useOn` against a clicked rope: the verdict, then place,
/// consume, mark support. Every other outcome is upstream's refusal message
/// and no placement.
fn place_hammock(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
    hammock_id: &str,
) -> Result<(), &'static str> {
    let dimension = click.dimension.key().id().to_owned();
    let Hang {
        facing,
        foot,
        head,
        partner,
    } = hammock_verdict(host, &dimension, click.pos)?;
    let (Some(foot_state), Some(head_state)) = (
        hammock_state(host, hammock_id, &facing, "foot"),
        hammock_state(host, hammock_id, &facing, "head"),
    ) else {
        return Err(NO_SPACE);
    };
    let Some(level) = host.level(&dimension) else {
        return Err(NO_ROPE);
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, foot, foot_state, flags).is_err() {
        return Err(NO_SPACE);
    }
    if level.set_block(host, head, head_state, flags).is_err() {
        if let Some(air) = host.block_state_id("minecraft:air") {
            let _ = level.set_block(host, foot, air, flags);
        }
        return Err(NO_SPACE);
    }
    consume_one(host, click.player, click.hand, hammock_id);
    host.set_block_property(click.pos, "supporting", "true");
    host.set_block_property(partner, "supporting", "true");
    Ok(())
}

/// The destroy side of the support rule: a broken hammock half releases
/// both ropes; a broken supporting rope drops the hammock it held (its
/// halves are set to air without drops — upstream drops the head's loot,
/// recorded as a deviation).
fn on_block_destroyed(host: &mut dyn ServerHost, pos: [i32; 3], state: BlockState) {
    let dimension = host.dimension().to_owned();
    let Some(level) = host.level(&dimension) else {
        return;
    };
    let facts: &dyn Host = &*host;
    let states = facts.block_states();
    let Ok(block_id) = states.name(state.block()) else {
        return;
    };
    let block_id = block_id.to_owned();
    let property = |name: &str| {
        state
            .property(&states, name)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    if runtime::is_hammock_bed(&block_id) {
        let (Some(part), Some(facing)) = (property("part"), property("facing")) else {
            return;
        };
        if let Some((first, second)) = runtime::rope_ends(pos, &part, &facing) {
            release_support(host, level, first);
            release_support(host, level, second);
        }
    } else if block_id == ROPE_ID && claimed_support(property("supporting")) {
        let Some(facing) = property("facing") else {
            return;
        };
        if let Some(partner) = runtime::partner_pos(pos, &facing) {
            release_support(host, level, partner);
        }
        let (Some(air), Some((foot, head))) = (
            host.block_state_id("minecraft:air"),
            runtime::hammock_cells(pos, &facing),
        ) else {
            return;
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for cell in [foot, head] {
            let ours = level
                .block(host, cell)
                .is_some_and(|block| runtime::is_hammock_bed(&block.id(host)));
            if ours {
                let _ = level.set_block(host, cell, air, flags);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foot_is_one_step_back_from_the_head() {
        assert_eq!(foot_pos([3, 64, 5], Some("south")), [3, 64, 4]);
        assert_eq!(foot_pos([3, 64, 5], Some("east")), [2, 64, 5]);
        assert_eq!(foot_pos([3, 64, 5], Some("north")), [3, 64, 6]);
        assert_eq!(foot_pos([3, 64, 5], None), [3, 64, 6]);
    }

    #[test]
    fn the_glue_reads_only_its_own_server_file() {
        let module = Mod::default();
        module.read_config_text(
            "other",
            ConfigKind::Server,
            "sleepingBagBreakChance = 100\n",
        );
        assert_eq!(
            module.config(),
            Config::default(),
            "another mod's file is ignored"
        );
        module.read_config_text(
            "comforts",
            ConfigKind::Server,
            "sleepingBagBreakChance = 40\nrestrictSleeping = true\n",
        );
        assert_eq!(module.config().sleeping_bag_break_chance, 40.0);
        assert!(module.config().restrict_sleeping);
        module.drop_config_of("comforts", ConfigKind::Server);
        assert_eq!(module.config(), Config::default());
    }

    #[test]
    fn a_sleeper_is_recorded_with_the_configs_day_sleep() {
        let module = Mod::default();
        let night = Config::default();
        module.begin_sleep(7, &night, false, "minecraft:overworld", 18_000, None);
        let sleeper = module.take_sleeper(7).expect("recorded");
        assert_eq!(sleeper.dimension, "minecraft:overworld");
        assert_eq!(sleeper.started, 18_000);
        assert!(!sleeper.day_sleeping);
        assert!(module.take_sleeper(7).is_none(), "taken once");

        let day = Config {
            sleeping_bag_use: TimeUse::Day,
            ..Config::default()
        };
        module.begin_sleep(7, &day, false, "minecraft:overworld", 6_000, Some(1_200));
        assert_eq!(
            module.day_sleeping_in("minecraft:overworld"),
            Some(true),
            "a DAY sleeper skips the day"
        );
        let sleeper = module.take_sleeper(7).expect("recorded");
        assert!(sleeper.day_sleeping);
        assert_eq!(sleeper.phantom_before, Some(1_200));
        assert_eq!(
            module.day_sleeping_in("minecraft:overworld"),
            None,
            "the record was taken"
        );
    }

    #[test]
    fn the_deep_sleep_restores_the_pre_sleep_value() {
        assert_eq!(deep_delta(1_000, 1_900), -900);
        assert_eq!(deep_delta(1_000, 100), 900);
        assert_eq!(deep_delta(0, 190_000), -190_000);
    }

    #[test]
    fn the_early_wake_restores_what_it_can() {
        assert_eq!(leave_delta(1_000, 1_900), -900);
        assert_eq!(leave_delta(1_000, 1_000), 0);
    }

    #[test]
    fn the_bag_breaks_only_after_the_long_sleep_and_by_chance() {
        let sure = Config {
            sleeping_bag_break_chance: 100.0,
            ..Config::default()
        };
        let never = Config::default();
        assert!(should_break(&sure, 501, None, Some(0.5)));
        assert!(
            !should_break(&sure, 500, None, Some(0.5)),
            "upstream's gate is strictly over 500"
        );
        assert!(!should_break(&never, 5_000, None, Some(0.5)));
        assert!(
            !should_break(&sure, 5_000, None, None),
            "no level random, no break"
        );
        let lucky = Config {
            sleeping_bag_break_chance: 100.0,
            sleeping_bag_break_chance_luck_multiplier: 1.0,
            ..Config::default()
        };
        assert!(
            !should_break(&lucky, 5_000, Some(1.0), Some(0.0)),
            "luck 1 with multiplier 1 cancels the 100% chance"
        );
        assert!(
            should_break(&lucky, 5_000, Some(-1.0), Some(0.999)),
            "negative luck raises it past certainty"
        );
        assert!(
            should_break(&sure, 5_000, Some(1.0), Some(0.5)),
            "luck without a multiplier changes nothing"
        );
    }

    #[test]
    fn the_spawn_problem_maps_the_config_onto_the_hook() {
        let none = Config {
            sleeping_bag_use: TimeUse::None,
            ..Config::default()
        };
        assert_eq!(problem_after(&none, false, None, 18_000, 0), Problem::Now);
        let night = Config::default();
        assert_eq!(
            problem_after(&night, false, Some("not_safe"), 18_000, 0),
            Problem::Keep
        );
        assert_eq!(problem_after(&night, false, None, 18_000, 0), Problem::Keep);
        let day = Config {
            sleeping_bag_use: TimeUse::Day,
            ..Config::default()
        };
        assert_eq!(
            problem_after(&day, false, Some("not_possible_now"), 6_000, 0),
            Problem::Clear,
            "an allowed day sleep clears what vanilla refused"
        );
        assert_eq!(
            problem_after(&day, false, Some("not_safe"), 6_000, 0),
            Problem::Clear,
            "upstream clears any problem it allows, the monster check included"
        );
        let day_restrict = Config {
            sleeping_bag_use: TimeUse::Day,
            restrict_sleeping: true,
            ..Config::default()
        };
        assert_eq!(
            problem_after(
                &day_restrict,
                false,
                Some("not_possible_now"),
                6_000,
                30_000
            ),
            Problem::NotSleepy,
            "restrictSleeping applies after the window allows the sleep"
        );
        let restrict = Config {
            restrict_sleeping: true,
            ..Config::default()
        };
        assert_eq!(
            problem_after(&restrict, false, None, 18_000, 30_000),
            Problem::NotSleepy
        );
        assert_eq!(
            problem_after(&restrict, false, None, 18_000, 18_000),
            Problem::Keep
        );
        assert_eq!(
            problem_after(&restrict, false, Some("not_safe"), 18_000, 30_000),
            Problem::Keep,
            "a vanilla problem is not replaced by the restriction"
        );
    }

    #[test]
    fn a_day_sleeper_may_continue_only_while_the_config_allows_the_hour() {
        // The guest sleep tick re-asks every tick: a DAY-configured bag must
        // answer Some(true) at noon or the sleeper is woken the next tick,
        // and Some(false) outside its window.
        let day = Config {
            sleeping_bag_use: TimeUse::Day,
            ..Config::default()
        };
        assert_eq!(
            continue_after(&day, false, Some(SleepProblem::NotPossibleNow), 6_000, 0),
            Some(true),
            "a DAY bag at noon continues despite vanilla's daytime problem"
        );
        assert_eq!(
            continue_after(&day, false, Some(SleepProblem::NotPossibleNow), 18_000, 0),
            Some(false),
            "a DAY bag at night wakes the sleeper"
        );
        let night = Config::default();
        assert_eq!(
            continue_after(&night, false, None, 18_000, 0),
            None,
            "no problem: no answer (vanilla continues)"
        );
        assert_eq!(
            continue_after(&night, false, Some(SleepProblem::NotPossibleNow), 6_000, 0),
            None,
            "NIGHT keeps vanilla's problem: no answer, vanilla wakes"
        );
        assert_eq!(
            continue_after(
                &night,
                false,
                Some(SleepProblem::NotPossibleHere),
                18_000,
                0
            ),
            None,
            "a gone bed at night: Keep defers (no answer, and a present problem wakes)"
        );
    }

    #[test]
    fn a_hammock_at_the_defaults_allows_noon_and_refuses_night() {
        let config = Config::default();
        assert_eq!(
            problem_after(&config, true, Some("not_possible_now"), 6_000, 0),
            Problem::Clear,
            "hammockUse=DAY grants the noon sleep vanilla refuses"
        );
        assert_eq!(
            problem_after(&config, true, None, 18_000, 0),
            Problem::Now,
            "hammockUse=DAY refuses the night sleep"
        );
        assert_eq!(
            continue_after(&config, true, Some(SleepProblem::NotPossibleNow), 6_000, 0),
            Some(true),
            "a hammock sleeper may continue at noon"
        );
        assert_eq!(
            continue_after(&config, true, Some(SleepProblem::NotPossibleNow), 18_000, 0),
            Some(false),
            "a hammock sleeper wakes at night"
        );
    }

    #[test]
    fn a_hammock_sleeper_is_a_day_sleeper_at_the_defaults() {
        let module = Mod::default();
        module.begin_sleep(
            7,
            &Config::default(),
            true,
            "minecraft:overworld",
            6_000,
            None,
        );
        assert_eq!(
            module.day_sleeping_in("minecraft:overworld"),
            Some(true),
            "hammockUse=DAY: the wake skips to the dusk"
        );
    }

    #[test]
    fn a_rope_state_claims_support_only_when_the_property_says_true() {
        assert!(claimed_support(Some("true".to_owned())));
        assert!(!claimed_support(Some("false".to_owned())));
        assert!(
            !claimed_support(None),
            "a rope without the property does not claim"
        );
    }

    #[test]
    fn the_hammock_cells_are_the_replaceable_ones() {
        assert!(replaceable("minecraft:air"));
        assert!(replaceable("minecraft:water"));
        assert!(!replaceable("minecraft:stone"));
        assert!(!replaceable(ROPE_ID));
        assert!(!replaceable("comforts:red_hammock_bed"));
    }

    #[test]
    fn a_vertical_rope_click_is_refused_and_a_wall_click_is_not() {
        assert!(refused_rope_click(ROPE_ID, [0, 1, 0]), "the top face");
        assert!(refused_rope_click(ROPE_ID, [0, -1, 0]), "the bottom face");
        assert!(!refused_rope_click(ROPE_ID, [1, 0, 0]));
        assert!(!refused_rope_click(ROPE_ID, [0, 0, -1]));
        assert!(
            !refused_rope_click("comforts:white_hammock_bed", [0, 1, 0]),
            "the hammock keeps its own placement path"
        );
    }

    #[test]
    fn the_wake_target_follows_the_sleepers_kind_of_sleep() {
        let config = Config::default();
        assert_eq!(wake_target(&config, false, 18_000, 24_000), 24_000);
        assert_eq!(wake_target(&config, true, 6_000, 11_999), 11_999);
        let later = Config {
            day_wake_time_offset: 500,
            ..Config::default()
        };
        assert_eq!(wake_target(&later, false, 18_000, 24_000), 24_500);
    }

    /// The deep-sleep correction puts the pre-sleep phantom timer back
    /// exactly: the pin resets `time_since_rest` when the sleep starts
    /// (`try_sleep`) and counts nothing while the player sleeps, so at deep
    /// sleep the counter is whatever the reset left - not 100 - and the
    /// correction is the gap to the value read before the sleep.
    #[test]
    fn the_deep_sleep_restore_puts_the_pre_sleep_value_back() {
        let cases: [(i32, i32); 5] = [(1_000, 0), (1_000, 100), (37, 0), (0, 0), (i32::MAX, 0)];
        for (before, current) in cases {
            let restored = current.saturating_add(deep_delta(before, current));
            assert_eq!(restored, before, "before {before}, current {current}");
        }
    }

    /// An early wake restores the phantom timer even when the bag is gone:
    /// the pin wakes a sleeper whose bed disappeared (`tick_sleep` ->
    /// `wake_up`) and names the head, which is air by then - so the restore
    /// must not sit behind the bag's own block check. The bag's own arm
    /// (wake effects, the break roll) still needs the bag.
    #[test]
    fn a_wake_restores_the_phantom_timer_even_when_the_bag_is_gone() {
        let gone = wake_duties(Some("minecraft:air"), Some(312));
        assert_eq!(gone.restore, Some(312), "a gone bag still restores");
        assert!(!gone.bag, "but there is no bag arm");
        let there = wake_duties(Some("comforts:sleeping_bed"), Some(312));
        assert_eq!(there.restore, Some(312));
        assert!(there.bag && !there.hammock);
        assert!(wake_duties(Some("comforts:white_hammock_bed"), None).hammock);
        assert_eq!(
            wake_duties(None, Some(7)).restore,
            Some(7),
            "no block at the wake, still restored"
        );
        assert_eq!(
            wake_duties(None, None).restore,
            None,
            "deep sleep consumed the value"
        );
    }
}

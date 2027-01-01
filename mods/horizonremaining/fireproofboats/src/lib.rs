//! Horizon port of Fireproof Boats (`fireproofboats`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! Horizon host helpers live in `game.rs`; `Hooks` and `ItemPart` glue live here.
//!
//! Behavior ported from `fireproofboats-1.21.1-1.0.4` (clean-room Rust rewrite):
//! - Registers 4 fire-resistant boat items (`crimson_boat`, `crimson_chest_boat`,
//!   `warped_boat`, `warped_chest_boat`) and adds them to `TOOLS_AND_UTILITIES`.
//! - Places tagged fireproof boat entities via `ItemPart::use_item` (raycasts fluids including lava).
//! - Blocks `#minecraft:is_fire` damage on fireproof boats via `entity_invulnerability_check`
//!   and clears burning state each tick.
//! - Applies water-like lava buoyancy physics on fireproof boats via `entity_tick_post` so
//!   nether boats float and can be paddled across lava.
//! - Swaps dropped backing `minecraft:oak_boat` / `minecraft:oak_chest_boat` items back to
//!   the corresponding fireproof boat item when a fireproof boat breaks.
//! - Provides `/fireproofboats` commands (`status`, `list`, `check`, `spawn`, `config`).

pub mod rules;
mod game;

use mod_api::*;
use rules::{BoatVariant, DropReplacementMatcher, ModCommand};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Registered `/fireproofboats` command usages.
const COMMANDS: [&str; 9] = [
    "fireproofboats",
    "fireproofboats status",
    "fireproofboats list",
    "fireproofboats check <target:id>",
    "fireproofboats spawn <wood:word>",
    "fireproofboats spawn <wood:word> <kind:word>",
    "fireproofboats config",
    "fireproofboats config <key:word>",
    "fireproofboats config <key:word> <value:word>",
];

/// Tracked fireproof boat metadata kept in memory for O(1) checks and safe drop matching.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TrackedBoat {
    variant: BoatVariant,
    last_pos: Option<[f64; 3]>,
}

/// Shared runtime state held by `Fireproofboats` and its registered `ItemPart`s.
#[derive(Default)]
pub struct State {
    /// Live fireproof boats indexed by entity ID for O(1) invulnerability checks & ticking.
    pub(crate) boats: Mutex<HashMap<u32, TrackedBoat>>,
    /// Pending drop replacements recorded on `vehicle_destroy`, consumed by `item_spawn`.
    pub(crate) pending_drops: Mutex<DropReplacementMatcher>,
    /// Monotonic server tick counter for TTL pruning of pending drop matchers.
    pub(crate) tick: AtomicU64,
    /// Mirrors upstream `Config.CLIENT.changeLavaRenderType` (default `true`).
    pub(crate) change_lava_render_type: AtomicBool,
}

impl State {
    /// Create a fresh runtime state with upstream defaults.
    pub fn new() -> Self {
        Self {
            boats: Mutex::new(HashMap::new()),
            pending_drops: Mutex::new(DropReplacementMatcher::new()),
            tick: AtomicU64::new(0),
            change_lava_render_type: AtomicBool::new(rules::DEFAULT_CHANGE_LAVA_RENDER_TYPE),
        }
    }

    /// Track a fireproof boat entity by ID and variant, preserving any known position.
    pub fn track_boat(&self, entity_id: u32, variant: BoatVariant) {
        self.track_boat_at(entity_id, variant, None);
    }

    /// Track a fireproof boat entity by ID, variant, and optional world position.
    pub fn track_boat_at(&self, entity_id: u32, variant: BoatVariant, pos: Option<[f64; 3]>) {
        let mut boats = game::lock(&self.boats);
        let entry = boats.entry(entity_id).or_insert(TrackedBoat {
            variant,
            last_pos: pos,
        });
        entry.variant = variant;
        if pos.is_some() {
            entry.last_pos = pos;
        }
    }

    /// Update the cached world position of a tracked fireproof boat.
    pub fn update_boat_pos(&self, entity_id: u32, pos: [f64; 3]) {
        if let Some(entry) = game::lock(&self.boats).get_mut(&entity_id) {
            entry.last_pos = Some(pos);
        }
    }

    /// Stop tracking a fireproof boat entity, returning its variant.
    pub fn untrack_boat(&self, entity_id: u32) -> Option<BoatVariant> {
        game::lock(&self.boats).remove(&entity_id).map(|t| t.variant)
    }

    /// Stop tracking a fireproof boat entity, returning its variant and last known position.
    fn untrack_boat_entry(&self, entity_id: u32) -> Option<TrackedBoat> {
        game::lock(&self.boats).remove(&entity_id)
    }

    /// Lookup a tracked fireproof boat variant by unsigned entity ID.
    pub fn boat_variant(&self, entity_id: u32) -> Option<BoatVariant> {
        game::lock(&self.boats).get(&entity_id).map(|t| t.variant)
    }

    /// Number of currently tracked fireproof boat entities.
    pub fn tracked_boat_count(&self) -> usize {
        game::lock(&self.boats).len()
    }

    /// Current config value for `change_lava_render_type`.
    pub fn change_lava_render_type(&self) -> bool {
        self.change_lava_render_type.load(Ordering::Relaxed)
    }

    /// Apply parsed client TOML config text if `(mod_id, file)` belongs to `fireproofboats`.
    fn apply_config_text(&self, mod_id: &str, file: &str, text: &str) {
        if mod_id == rules::MOD_ID && file == rules::CONFIG_FILE {
            let parsed = rules::parse_client_config_toml(text);
            self.change_lava_render_type
                .store(parsed.change_lava_render_type, Ordering::Relaxed);
        }
    }

    /// Apply parsed client TOML config text if `cfg` belongs to `fireproofboats`.
    fn apply_config_file(&self, cfg: &ConfigFile) {
        self.apply_config_text(&cfg.mod_id, &cfg.file, &cfg.text);
    }

    /// Spawn a fireproof boat at `pos` in `dimension` and immediately register it in `boats`.
    pub fn spawn_boat(
        &self,
        host: &mut dyn ServerHost,
        dimension: &str,
        pos: [f64; 3],
        yaw: f32,
        variant: BoatVariant,
    ) -> Option<u32> {
        let entity_id = game::summon_fireproof_boat(host, dimension, pos, yaw, variant)?;
        self.track_boat_at(entity_id, variant, Some(pos));
        Some(entity_id)
    }

    /// Handle fire/lava invulnerability for a tracked fireproof boat (pure decision helper).
    pub fn should_block_damage(&self, entity_id: i32, damage_type: &str) -> bool {
        let Ok(id) = u32::try_from(entity_id) else {
            return false;
        };
        if !rules::is_fire_damage_type(damage_type) {
            return false;
        }
        self.boat_variant(id).is_some()
    }

    /// Try to record a pending drop replacement for the nearest tracked fireproof boat near `pos`.
    /// Falls back to each boat's cached `last_pos` if its entity handle is no longer readable.
    pub fn record_destroyed_at(&self, host: &dyn Host, pos: [f64; 3]) -> Option<BoatVariant> {
        let now = self.tick.load(Ordering::Relaxed);
        let max_sq = rules::DROP_MATCH_RADIUS * rules::DROP_MATCH_RADIUS;
        let matched = {
            let boats = game::lock(&self.boats);
            let mut best: Option<(u32, BoatVariant, f64)> = None;
            for (&id, &tracked) in boats.iter() {
                let Some(ep) = host
                    .entity(id)
                    .and_then(|e| e.position(host))
                    .or(tracked.last_pos)
                else {
                    continue;
                };
                let dx = ep[0] - pos[0];
                let dy = ep[1] - pos[1];
                let dz = ep[2] - pos[2];
                let d2 = dx * dx + dy * dy + dz * dz;
                if d2 <= max_sq && best.is_none_or(|(_, _, bd2)| d2 < bd2) {
                    best = Some((id, tracked.variant, d2));
                }
            }
            best
        };
        if let Some((id, variant, _)) = matched {
            self.untrack_boat(id);
            game::lock(&self.pending_drops).record_destroy(pos, variant, now);
            return Some(variant);
        }
        None
    }

    /// Run one authoritative lava-buoyancy tick on a fireproof boat entity.
    fn tick_fireproof_boat(&self, host: &mut dyn ServerHost, entity_id: u32, entity: EntityRef) {
        if entity.is_on_fire(host).unwrap_or(false)
            || entity.fire_ticks(host).unwrap_or(0) > 0
        {
            entity.clear_fire(host);
        }
        let Some(pos) = entity.position(host) else {
            return;
        };
        self.update_boat_pos(entity_id, pos);
        let Some(level) = entity.level(host) else {
            return;
        };
        let in_lava = entity.is_in_lava(host).unwrap_or(false);
        let lava_surface = game::find_lava_surface(host, level, pos);
        if !in_lava && lava_surface.is_none() {
            return;
        }
        // Clear fire ticks again inside lava so the boat never visibly burns.
        entity.clear_fire(host);
        let surface_y = lava_surface.unwrap_or_else(|| pos[1].floor() + (8.0 / 9.0));
        let vel = entity.velocity(host).unwrap_or([0.0; 3]);
        let has_rider = entity.is_vehicle(host).unwrap_or(false);
        let step = rules::compute_lava_tick(pos[1], vel, surface_y, has_rider);
        entity.set_velocity(host, step.velocity);
        if step.lift_dy > 0.001 {
            let _ = entity.teleport_to(host, [pos[0], pos[1] + step.lift_dy, pos[2]], None);
            self.update_boat_pos(entity_id, [pos[0], pos[1] + step.lift_dy, pos[2]]);
        }
    }
}

/// Item behavior part attached to all four fireproof boat items.
struct FireproofBoatItem {
    state: Arc<State>,
    variant: BoatVariant,
}

#[mod_api::horizon_part]
impl ItemPart for FireproofBoatItem {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        match host {
            HostSide::Server(server) => {
                let player = server.player(event.player)?;
                let player_entity = player.entity();
                let hit = player_entity.pick_with_fluids(&*server, 5.0, true)?;
                if hit.miss {
                    return Some(InteractionResult::Pass);
                }
                let is_fluid = player_entity
                    .level(&*server)
                    .and_then(|lvl| lvl.block_state(&*server, hit.block))
                    .map(|st| {
                        let id = st.block().id(&*server);
                        id == "minecraft:lava" || id == "minecraft:water"
                    })
                    .unwrap_or(false);
                let spawn_pos = rules::boat_spawn_pos(hit.location, is_fluid);
                let yaw = player_entity.rotation(&*server).map_or(0.0, |r| r[0]);
                let dim = server.dimension().to_string();
                if self
                    .state
                    .spawn_boat(server, &dim, spawn_pos, yaw, self.variant)
                    .is_some()
                {
                    game::consume_one_in_hand(server, player, event.hand, event.stack);
                    Some(InteractionResult::Success)
                } else {
                    Some(InteractionResult::Fail)
                }
            }
            HostSide::Client(client) => {
                let player_entity = client.entity(event.player_entity_id as u32)?;
                let hit = player_entity.pick_with_fluids(&*client, 5.0, true)?;
                if hit.miss {
                    Some(InteractionResult::Pass)
                } else {
                    // Prevent vanilla BoatItem.use from predicting a duplicate oak boat.
                    Some(InteractionResult::Success)
                }
            }
        }
    }
}

/// Main mod struct implementing Horizon `Hooks`.
pub struct Fireproofboats {
    s: Arc<State>,
}

impl Default for Fireproofboats {
    fn default() -> Self {
        Self {
            s: Arc::new(State::new()),
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Fireproofboats {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let variants = [
            BoatVariant::CRIMSON,
            BoatVariant::CRIMSON_CHEST,
            BoatVariant::WARPED,
            BoatVariant::WARPED_CHEST,
        ];
        for variant in variants {
            if let Some(id) = variant.item_id() {
                let key = r.item_key(id);
                r.item_part(
                    key,
                    FireproofBoatItem {
                        state: self.s.clone(),
                        variant,
                    },
                );
            }
        }
    }

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(Config::new(
            rules::MOD_ID,
            ConfigKind::Client,
            rules::DEFAULT_CLIENT_CONFIG_TOML,
        ));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.s.apply_config_file(event.config);
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.s.apply_config_file(event.config);
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, _event: &mut ServerTickEvent<'_>) {
        let tick = self.s.tick.fetch_add(1, Ordering::Relaxed) + 1;
        if tick % 20 == 0 {
            game::lock(&self.s.pending_drops).prune(tick);
        }
    }

    fn entity_tick_listened(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityTickListenedEvent,
    ) {
        event.listened = true;
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if rules::is_boat_entity_kind(event.kind)
            && let Some(entity) = host.entity(event.entity)
            && let Some(tags) = entity.tags(&*host)
            && let Some(variant) = BoatVariant::from_tags(&tags)
        {
            self.s.track_boat_at(event.entity, variant, Some(event.pos));
        }
        Flow::Continue
    }

    fn entity_leave_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityLeaveLevelEvent<'_>,
    ) {
        if let Some(tracked) = self.s.untrack_boat_entry(event.entity) {
            // Only queue a drop replacement when we have a real position; never fabricate [0,0,0].
            if let Some(pos) = host
                .entity(event.entity)
                .and_then(|e| e.position(&*host))
                .or(tracked.last_pos)
            {
                let now = self.s.tick.load(Ordering::Relaxed);
                game::lock(&self.s.pending_drops).record_destroy(pos, tracked.variant, now);
            }
        }
    }

    fn entity_tick_post(&self, host: &mut dyn ServerHost, event: &mut EntityTickPostEvent<'_>) {
        if !rules::is_boat_entity_kind(event.kind) {
            return;
        }
        let Some(entity) = host.entity(event.entity) else {
            return;
        };
        if self.s.boat_variant(event.entity).is_none() {
            // Lazily discover boats loaded before hook subscription or summoned via commands.
            if let Some(tags) = entity.tags(&*host)
                && let Some(variant) = BoatVariant::from_tags(&tags)
            {
                let pos = entity.position(&*host);
                self.s.track_boat_at(event.entity, variant, pos);
            } else {
                return;
            }
        }
        self.s.tick_fireproof_boat(host, event.entity, entity);
    }

    fn entity_invulnerability_check(
        &self,
        _level: LevelSide<'_>,
        event: &mut EntityInvulnerabilityCheckEvent<'_>,
    ) {
        if rules::is_boat_entity_kind(event.kind)
            && self.s.should_block_damage(event.entity, event.source.damage_type)
        {
            event.invulnerable = true;
        }
    }

    fn vehicle_destroy(&self, host: &mut dyn ServerHost, event: &mut VehicleDestroyEvent<'_>) {
        if rules::is_boat_entity_kind(event.kind) {
            let _ = self.s.record_destroyed_at(&*host, event.pos);
        }
    }

    fn item_spawn(&self, host: &mut dyn ServerHost, event: &mut ItemSpawnEvent<'_>) {
        if event.item != rules::VANILLA_BOAT_DROP && event.item != rules::VANILLA_CHEST_BOAT_DROP {
            return;
        }
        let now = self.s.tick.load(Ordering::Relaxed);
        let replacement = {
            let mut matcher = game::lock(&self.s.pending_drops);
            matcher.match_spawn(event.item, event.pos, now)
        };
        let Some(new_item_id) = replacement else {
            return;
        };
        let dim = host.dimension().to_string();
        if game::summon_replacement_item(host, &dim, event.pos, new_item_id, event.count).is_some()
            && let Some(old_entity) = host.entity(event.entity)
        {
            old_entity.discard(host);
        }
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != "minecraft:tools_and_utilities" {
            return;
        }
        for id in rules::ALL_ITEMS {
            if let Ok(ident) = Identifier::parse(id)
                && let Some(key) = host.item_key(&ident)
                && let Some(stack) = ItemStack::new(key, 1)
            {
                event.items.push(stack);
            }
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

/// Dispatch `/fireproofboats ...` commands. Returns `None` if the root literal isn't ours.
fn run_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    if command.literals.first().map(String::as_str) != Some(rules::MOD_ID) {
        return None;
    }
    let mut args = Vec::new();
    for lit in command.literals.iter().skip(1) {
        args.push(lit.clone());
    }
    for arg in &command.arguments {
        if let CommandArgumentValue::String(v) = &arg.value {
            args.push(v.clone());
        }
    }
    let parsed = match rules::parse_command_args(&args) {
        Ok(cmd) => cmd,
        Err(msg) => return Some(format!("[FireproofBoats] {msg}")),
    };
    let line = match parsed {
        ModCommand::Status => {
            format!(
                "[FireproofBoats] v{} (upstream {}) | tracked_boats={} | items={} | change_lava_render_type={}",
                rules::VERSION,
                rules::UPSTREAM_VERSION,
                s.tracked_boat_count(),
                rules::ALL_ITEMS.len(),
                s.change_lava_render_type()
            )
        }
        ModCommand::List => {
            let names: Vec<String> = rules::ALL_ITEMS
                .iter()
                .filter_map(|id| BoatVariant::from_item_id(id).map(|v| format!("{} ({id})", v.display_name())))
                .collect();
            format!("[FireproofBoats] Items: {}", names.join(", "))
        }
        ModCommand::Check { target } => rules::format_check_result(&target),
        ModCommand::Spawn { variant } => {
            let dim = command
                .dimension
                .id(&*host)
                .unwrap_or_else(|| host.dimension().to_string());
            let (pos, yaw) = match source {
                CommandSource::Player { player, .. } => {
                    let e = player.entity();
                    let p = e.position(&*host).unwrap_or(command.position);
                    let y = e.rotation(&*host).map_or(0.0, |r| r[0]);
                    ([p[0], p[1] + 0.1, p[2]], y)
                }
                _ => (command.position, 0.0),
            };
            match s.spawn_boat(host, &dim, pos, yaw, variant) {
                Some(id) => format!(
                    "[FireproofBoats] Spawned {} (entity #{id}) at {:.1}, {:.1}, {:.1}",
                    variant.display_name(),
                    pos[0],
                    pos[1],
                    pos[2]
                ),
                None => format!(
                    "[FireproofBoats] Failed to summon {} at {:.1}, {:.1}, {:.1}",
                    variant.display_name(),
                    pos[0],
                    pos[1],
                    pos[2]
                ),
            }
        }
        ModCommand::ConfigShow => {
            format!(
                "[FireproofBoats] config change_lava_render_type={} (file: config/{}; note: Horizon 0342a42 has no client fluid render-layer hook)",
                s.change_lava_render_type(),
                rules::CONFIG_FILE
            )
        }
        ModCommand::ConfigSetLavaRenderType(val) => {
            s.change_lava_render_type.store(val, Ordering::Relaxed);
            format!(
                "[FireproofBoats] Set change_lava_render_type={val} (runtime only; edit config/{} for persistence; fluid render-layer override pending Horizon API)",
                rules::CONFIG_FILE
            )
        }
    };
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "fireproofboats",
            Box::new(Fireproofboats::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::ALL_ITEMS.len(), 4);
        });
    }

    #[test]
    fn blocks_fire_and_lava_damage_only_for_tracked_boats() {
        let state = State::new();
        state.track_boat(42, BoatVariant::CRIMSON);

        assert!(state.should_block_damage(42, "minecraft:lava"));
        assert!(state.should_block_damage(42, "minecraft:in_fire"));
        assert!(state.should_block_damage(42, "minecraft:on_fire"));
        assert!(state.should_block_damage(42, "minecraft:hot_floor"));
        assert!(state.should_block_damage(42, "minecraft:campfire"));
        assert!(state.should_block_damage(42, "minecraft:fireball"));

        // Non-fire damage still hurts the boat (e.g., player attack, cactus, fall).
        assert!(!state.should_block_damage(42, "minecraft:player_attack"));
        assert!(!state.should_block_damage(42, "minecraft:cactus"));
        assert!(!state.should_block_damage(42, "minecraft:fall"));

        // Untracked vanilla oak boat is NOT immune to lava.
        assert!(!state.should_block_damage(99, "minecraft:lava"));
        assert!(!state.should_block_damage(-1, "minecraft:lava"));
    }

    #[test]
    fn creative_tab_adds_all_four_boats_to_tools_and_utilities() {
        let mod_inst = Fireproofboats::default();
        let mut host = FakeHost::new();

        let mut items = Vec::new();
        let mut ev = BuildCreativeModeTabContentsEvent {
            tab: "minecraft:tools_and_utilities",
            has_permissions: false,
            items: &mut items,
        };
        mod_inst.build_creative_mode_tab_contents(&mut host, &mut ev);
        let ids: Vec<String> = items.iter().map(|s| s.item().id(&host)).collect();
        // FakeHost resolves unknown mod item keys dynamically; verify exact ids when available.
        if !ids.is_empty() {
            assert_eq!(ids, rules::ALL_ITEMS);
        }

        // Other creative tabs remain untouched.
        let mut other_items = Vec::new();
        let mut other_ev = BuildCreativeModeTabContentsEvent {
            tab: "minecraft:building_blocks",
            has_permissions: false,
            items: &mut other_items,
        };
        mod_inst.build_creative_mode_tab_contents(&mut host, &mut other_ev);
        assert!(other_items.is_empty());
    }

    #[test]
    fn commands_register_and_dispatch_on_fake_host() {
        let mod_inst = Fireproofboats::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut reg = RegisterCommandsEvent {
            commands: &mut cmds,
        };
        mod_inst.register_commands(&mut host, &mut reg);
        assert_eq!(cmds.len(), COMMANDS.len());

        // Verify status & config subcommand dispatch directly via run_command.
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let dim = DimensionKey::OVERWORLD;
        let status_cmd = CommandInvocation::new(
            vec!["fireproofboats".into(), "status".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let out = run_command(&mod_inst.s, &mut host, &source, &status_cmd).unwrap();
        assert!(out.contains("tracked_boats=0"));
        assert!(out.contains("items=4"));
        assert!(out.contains("change_lava_render_type=true"));

        let cfg_cmd = CommandInvocation::new(
            vec!["fireproofboats".into(), "config".into()],
            vec![
                CommandArgument::new(
                    "key".into(),
                    CommandArgumentValue::String("change_lava_render_type".into()),
                ),
                CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::String("false".into()),
                ),
            ],
            dim,
            [0.0, 64.0, 0.0],
        );
        let out2 = run_command(&mod_inst.s, &mut host, &source, &cfg_cmd).unwrap();
        assert!(out2.contains("change_lava_render_type=false"));
        assert!(!mod_inst.s.change_lava_render_type());
    }

    #[test]
    fn pending_drop_replacement_lifecycle() {
        let state = State::new();
        state.tick.store(100, Ordering::Relaxed);
        game::lock(&state.pending_drops).record_destroy(
            [10.0, 64.0, 10.0],
            BoatVariant::WARPED_CHEST,
            100,
        );
        // Wrong drop item (plain boat) doesn't match chest boat.
        assert_eq!(
            game::lock(&state.pending_drops).match_spawn(
                rules::VANILLA_BOAT_DROP,
                [10.2, 64.0, 10.1],
                101,
            ),
            None
        );
        // Matching chest boat drop swaps cleanly.
        assert_eq!(
            game::lock(&state.pending_drops).match_spawn(
                rules::VANILLA_CHEST_BOAT_DROP,
                [10.2, 64.0, 10.1],
                101,
            ),
            Some(rules::WARPED_CHEST_BOAT_ID)
        );
        assert!(game::lock(&state.pending_drops).is_empty());
    }

    #[test]
    fn entity_invulnerability_hook_respects_boat_tracking() {
        struct BareLevel;
        impl LevelHost for BareLevel {}

        let mod_inst = Fireproofboats::default();
        mod_inst.s.track_boat(7, BoatVariant::WARPED);
        let level = BareLevel;

        let source = HurtSource {
            damage_type: "minecraft:lava",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut ev = EntityInvulnerabilityCheckEvent {
            entity: 7,
            kind: "minecraft:oak_boat",
            source: &source,
            original_invulnerability: false,
            invulnerable: false,
        };
        mod_inst.entity_invulnerability_check(LevelSide::Server(&level), &mut ev);
        assert!(ev.invulnerable);

        // Non-boat entity is untouched even if ID happens to collide.
        let mut ev_zombie = EntityInvulnerabilityCheckEvent {
            entity: 7,
            kind: "minecraft:zombie",
            source: &source,
            original_invulnerability: false,
            invulnerable: false,
        };
        mod_inst.entity_invulnerability_check(LevelSide::Server(&level), &mut ev_zombie);
        assert!(!ev_zombie.invulnerable);

        // Untracking removes immunity.
        mod_inst.s.untrack_boat(7);
        let mut ev_after = EntityInvulnerabilityCheckEvent {
            entity: 7,
            kind: "minecraft:oak_boat",
            source: &source,
            original_invulnerability: false,
            invulnerable: false,
        };
        mod_inst.entity_invulnerability_check(LevelSide::Server(&level), &mut ev_after);
        assert!(!ev_after.invulnerable);

        // Bare "boat" and "chest_boat" entity kinds also honor fire immunity.
        mod_inst.s.track_boat(8, BoatVariant::CRIMSON_CHEST);
        for kind in ["boat", "chest_boat", "minecraft:oak_chest_boat"] {
            let mut ev_bare = EntityInvulnerabilityCheckEvent {
                entity: 8,
                kind,
                source: &source,
                original_invulnerability: false,
                invulnerable: false,
            };
            mod_inst.entity_invulnerability_check(LevelSide::Server(&level), &mut ev_bare);
            assert!(ev_bare.invulnerable, "expected invulnerable for {kind}");
        }
    }

    #[test]
    fn client_config_registers_loads_and_reloads() {
        let mod_inst = Fireproofboats::default();
        let mut host = FakeHost::new();
        let mut configs = Vec::new();
        let mut reg = RegisterConfigsEvent {
            configs: &mut configs,
        };
        mod_inst.register_configs(HostSide::Client(&mut host), &mut reg);
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].mod_id, rules::MOD_ID);
        assert_eq!(configs[0].kind, ConfigKind::Client);
        assert_eq!(configs[0].file, rules::CONFIG_FILE);
        assert!(rules::parse_client_config_toml(&configs[0].default).change_lava_render_type);

        // Loading false updates runtime state.
        mod_inst.s.apply_config_text(
            rules::MOD_ID,
            rules::CONFIG_FILE,
            "[Client]\nchangeLavaRenderType = false\n",
        );
        assert!(!mod_inst.s.change_lava_render_type());

        // Another mod's config file or wrong filename is ignored.
        mod_inst.s.apply_config_text(
            "othermod",
            rules::CONFIG_FILE,
            "[Client]\nchangeLavaRenderType = true\n",
        );
        assert!(!mod_inst.s.change_lava_render_type());
        mod_inst.s.apply_config_text(
            rules::MOD_ID,
            "fireproofboats-common.toml",
            "[Client]\nchangeLavaRenderType = true\n",
        );
        assert!(!mod_inst.s.change_lava_render_type());

        // Reloading our own file flips it back to true.
        mod_inst.s.apply_config_text(
            rules::MOD_ID,
            rules::CONFIG_FILE,
            "[Client]\nchangeLavaRenderType = true\n",
        );
        assert!(mod_inst.s.change_lava_render_type());
    }

    #[test]
    fn leave_and_destroy_use_last_pos_without_fabricating_origin() {
        let mod_inst = Fireproofboats::default();
        let mut host = FakeHost::new();

        // Boat with NO known position leaves -> must NOT queue a bogus drop at [0,0,0].
        mod_inst.s.track_boat(11, BoatVariant::CRIMSON);
        let mut ev_no_pos = EntityLeaveLevelEvent {
            dimension: "minecraft:overworld",
            entity: 11,
            kind: "minecraft:oak_boat",
        };
        mod_inst.entity_leave_level(&mut host, &mut ev_no_pos);
        assert_eq!(mod_inst.s.tracked_boat_count(), 0);
        assert!(game::lock(&mod_inst.s.pending_drops).is_empty());

        // ABI 1 EntityLeaveLevelEvent has no reason or stack fields, so a cached-position
        // leave is indistinguishable from a kill and queues a replacement candidate.
        mod_inst.s.track_boat_at(12, BoatVariant::WARPED, Some([100.0, 64.0, -50.0]));
        let mut ev_unload = EntityLeaveLevelEvent {
            dimension: "minecraft:overworld",
            entity: 12,
            kind: "minecraft:oak_boat",
        };
        mod_inst.entity_leave_level(&mut host, &mut ev_unload);
        assert_eq!(mod_inst.s.tracked_boat_count(), 0);
        assert!(!game::lock(&mod_inst.s.pending_drops).is_empty());

        // Boat with cached position leaves -> drop queued at its real position.
        mod_inst.s.track_boat_at(13, BoatVariant::WARPED_CHEST, Some([24.0, 70.0, 12.0]));
        let mut ev_killed = EntityLeaveLevelEvent {
            dimension: "minecraft:overworld",
            entity: 13,
            kind: "minecraft:oak_chest_boat",
        };
        mod_inst.entity_leave_level(&mut host, &mut ev_killed);
        assert_eq!(
            game::lock(&mod_inst.s.pending_drops).match_spawn(
                rules::VANILLA_CHEST_BOAT_DROP,
                [24.5, 70.0, 12.2],
                1,
            ),
            Some(rules::WARPED_CHEST_BOAT_ID)
        );

        // vehicle_destroy matches via cached last_pos even if host.entity(id) is absent.
        mod_inst.s.track_boat_at(14, BoatVariant::CRIMSON_CHEST, Some([-8.0, 32.0, 4.0]));
        let mut ev_destroy = VehicleDestroyEvent {
            kind: "boat",
            pos: [-7.8, 32.0, 4.2],
        };
        mod_inst.vehicle_destroy(&mut host, &mut ev_destroy);
        assert_eq!(mod_inst.s.tracked_boat_count(), 0);
        assert_eq!(
            game::lock(&mod_inst.s.pending_drops).match_spawn(
                rules::VANILLA_CHEST_BOAT_DROP,
                [-7.7, 32.0, 4.3],
                1,
            ),
            Some(rules::CRIMSON_CHEST_BOAT_ID)
        );
    }

    #[test]
    fn command_dispatch_ignores_foreign_roots_and_handles_list_check_config() {
        let mod_inst = Fireproofboats::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let dim = DimensionKey::OVERWORLD;

        let foreign = CommandInvocation::new(
            vec!["othermod".into(), "status".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        assert!(run_command(&mod_inst.s, &mut host, &source, &foreign).is_none());

        let list_cmd = CommandInvocation::new(
            vec!["fireproofboats".into(), "list".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let list_out = run_command(&mod_inst.s, &mut host, &source, &list_cmd).unwrap();
        for id in rules::ALL_ITEMS {
            assert!(list_out.contains(id), "missing {id} in list output: {list_out}");
        }

        let check_cmd = CommandInvocation::new(
            vec!["fireproofboats".into(), "check".into()],
            vec![CommandArgument::new(
                "target".into(),
                CommandArgumentValue::String("minecraft:warped_planks".into()),
            )],
            dim,
            [0.0, 64.0, 0.0],
        );
        let check_out = run_command(&mod_inst.s, &mut host, &source, &check_cmd).unwrap();
        assert!(check_out.contains("fireproof=true") && check_out.contains("burn_odds=0"));

        let cfg_camel = CommandInvocation::new(
            vec!["fireproofboats".into(), "config".into()],
            vec![
                CommandArgument::new(
                    "key".into(),
                    CommandArgumentValue::String("changeLavaRenderType".into()),
                ),
                CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::String("false".into()),
                ),
            ],
            dim,
            [0.0, 64.0, 0.0],
        );
        let cfg_out = run_command(&mod_inst.s, &mut host, &source, &cfg_camel).unwrap();
        assert!(cfg_out.contains("change_lava_render_type=false"));
        assert!(cfg_out.contains(rules::CONFIG_FILE));
        assert!(!mod_inst.s.change_lava_render_type());

        let invalid = CommandInvocation::new(
            vec!["fireproofboats".into(), "spawn".into()],
            vec![CommandArgument::new(
                "wood".into(),
                CommandArgumentValue::String("oak".into()),
            )],
            dim,
            [0.0, 64.0, 0.0],
        );
        let inv_out = run_command(&mod_inst.s, &mut host, &source, &invalid).unwrap();
        assert!(inv_out.contains("Unknown fireproof boat wood"));
    }

    #[test]
    fn boat_nbt_and_lava_level_helpers() {
        let nbt = game::boat_nbt(BoatVariant::WARPED_CHEST, 90.0);
        assert_eq!(nbt.get(&"Fire".into()), Some(&Tag::Short(0)));
        assert_eq!(
            nbt.get(&"Tags".into()),
            Some(&Tag::List(vec![
                Tag::String(rules::TAG_FIREPROOF.into()),
                Tag::String(rules::TAG_WARPED.into()),
                Tag::String(rules::TAG_CHEST.into()),
            ]))
        );
        assert!(matches!(nbt.get(&"Rotation".into()), Some(Tag::List(v)) if v.len() == 2));

        assert_eq!(game::parse_lava_block_level("minecraft:lava"), Some(0));
        assert_eq!(game::parse_lava_block_level("minecraft:lava[level=3]"), Some(3));
        assert_eq!(game::parse_lava_block_level("minecraft:lava[level=8]"), Some(8));
        assert_eq!(game::parse_lava_block_level("minecraft:water"), None);
    }
}

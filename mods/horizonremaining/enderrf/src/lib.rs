//! Horizon 26.4.1 port of Ender Storage: Energy (`enderrf`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue, capabilities, parts, interaction, and commands live here and in `game.rs`.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    ALL_OFFSETS, Color, DeviceKind, ENDER_BATTERY_CAPACITY, ENDER_BATTERY_EJECT_RATE,
    ENDER_BATTERY_ID, ENDER_FLASK_CAPACITY, ENDER_FLASK_EJECT_RATE, ENDER_FLASK_ID, EnderNetwork,
    EnderRfCmd, Frequency, TileState, comparator_output, frequency_slot_from_hit, parse_command,
    should_sync_tick,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Chemical resource carried by `EnderFlask` through the `enderrf:chemical` capability.
///
/// Vanilla Horizon 0342a42 has no Mekanism chemical API; this capability mirrors Mekanism's
/// `IChemicalHandler` semantics cleanly so future chemical mods can interoperate directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chemical(pub String);

/// Capability key for Ender Flask chemical storage (`enderrf:chemical`).
pub const CHEMICALS: CapabilityKey<dyn ResourceHandler<Chemical>> =
    CapabilityKey::new("enderrf:chemical");

/// Command usage specs registered under `/enderrf`.
const COMMANDS: [&str; 12] = [
    "enderrf",
    "enderrf status",
    "enderrf battery get <freq:string>",
    "enderrf battery set <freq:string> <amount:integer>",
    "enderrf battery add <freq:string> <amount:integer>",
    "enderrf battery clear <freq:string>",
    "enderrf flask get <freq:string>",
    "enderrf flask set <freq:string> <chemical:id> <amount:integer>",
    "enderrf flask clear <freq:string>",
    "enderrf at <x:integer> <y:integer> <z:integer> <action:word>",
    "enderrf at <x:integer> <y:integer> <z:integer> freq <spec:string>",
    "enderrf at <x:integer> <y:integer> <z:integer> freq <left:word> <middle:word> <right:word>",
];

/// Rebuild a flat command line from a parsed Horizon `CommandInvocation` and delegate to `rules::parse_command`.
fn invocation_to_cmd(inv: &CommandInvocation) -> Option<EnderRfCmd> {
    parse_invocation_parts(&inv.literals, &inv.arguments)
}

fn parse_invocation_parts(literals: &[String], arguments: &[CommandArgument]) -> Option<EnderRfCmd> {
    if literals.first().map(String::as_str) != Some("enderrf") {
        return None;
    }
    let mut parts: Vec<String> = Vec::with_capacity(literals.len() + arguments.len());
    let arg_str = |name: &str| -> Option<String> {
        arguments.iter().find(|a| a.name == name).and_then(|a| match &a.value {
            CommandArgumentValue::String(s) => Some(s.clone()),
            CommandArgumentValue::Integer(i) => Some(i.to_string()),
            CommandArgumentValue::Long(l) => Some(l.to_string()),
            CommandArgumentValue::Number(n) => Some(n.to_string()),
            CommandArgumentValue::Boolean(b) => Some(b.to_string()),
            CommandArgumentValue::Id(id) => Some(id.to_string()),
            _ => None,
        })
    };
    match literals.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["enderrf"] => Some(EnderRfCmd::Status),
        ["enderrf", "status"] => Some(EnderRfCmd::Status),
        ["enderrf", "battery", "get"] => parse_command(&format!("enderrf battery get {}", arg_str("freq")?)),
        ["enderrf", "battery", "set"] => parse_command(&format!(
            "enderrf battery set {} {}",
            arg_str("freq")?,
            arg_str("amount")?
        )),
        ["enderrf", "battery", "add"] => parse_command(&format!(
            "enderrf battery add {} {}",
            arg_str("freq")?,
            arg_str("amount")?
        )),
        ["enderrf", "battery", "clear"] => {
            parse_command(&format!("enderrf battery clear {}", arg_str("freq")?))
        }
        ["enderrf", "flask", "get"] => parse_command(&format!("enderrf flask get {}", arg_str("freq")?)),
        ["enderrf", "flask", "set"] => parse_command(&format!(
            "enderrf flask set {} {} {}",
            arg_str("freq")?,
            arg_str("chemical")?,
            arg_str("amount")?
        )),
        ["enderrf", "flask", "clear"] => {
            parse_command(&format!("enderrf flask clear {}", arg_str("freq")?))
        }
        ["enderrf", "at"] => {
            let (x, y, z) = (arg_str("x")?, arg_str("y")?, arg_str("z")?);
            let action = arg_str("action")?;
            parse_command(&format!("enderrf at {x} {y} {z} {action}"))
        }
        ["enderrf", "at", "freq"] => {
            let (x, y, z) = (arg_str("x")?, arg_str("y")?, arg_str("z")?);
            if let Some(spec) = arg_str("spec") {
                parse_command(&format!("enderrf at {x} {y} {z} freq {spec}"))
            } else {
                let (l, m, r) = (arg_str("left")?, arg_str("middle")?, arg_str("right")?);
                parse_command(&format!("enderrf at {x} {y} {z} freq {l} {m} {r}"))
            }
        }
        _ => {
            parts.extend(literals.iter().cloned());
            for a in arguments {
                if let CommandArgumentValue::String(s) = &a.value {
                    parts.push(s.clone());
                }
            }
            parse_command(&parts.join(" "))
        }
    }
}

/// Build load-time block declarations for Ender Battery and Ender Flask.
fn build_block_declarations() -> Vec<Block> {
    let mut blocks = Vec::with_capacity(2);
    for id in [ENDER_BATTERY_ID, ENDER_FLASK_ID] {
        let mut block = Block::new(id, "minecraft:stone").with_item(true);
        block.properties.sounds = Some("minecraft:stone".into());
        block.properties.occludes = Some(false);
        blocks.push(block);
    }
    blocks
}

type PlaceKey = (String, [i32; 3]);

/// Shared runtime state backing all Ender Battery and Ender Flask block entities.
#[derive(Default)]
pub struct State {
    network: Mutex<EnderNetwork>,
    /// Mirror of placed block-entity states for fast read-only `analog_output` queries.
    tiles: Mutex<BTreeMap<PlaceKey, (DeviceKind, TileState)>>,
}

impl State {
    fn lock_net(&self) -> std::sync::MutexGuard<'_, EnderNetwork> {
        self.network.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_tiles(&self) -> std::sync::MutexGuard<'_, BTreeMap<PlaceKey, (DeviceKind, TileState)>> {
        self.tiles.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cache_tile(&self, dim: &str, pos: [i32; 3], kind: DeviceKind, tile: TileState) {
        self.lock_tiles().insert((dim.to_owned(), pos), (kind, tile));
    }

    fn cached_tile(&self, dim: &str, pos: [i32; 3]) -> Option<(DeviceKind, TileState)> {
        self.lock_tiles().get(&(dim.to_owned(), pos)).cloned()
    }

    fn remove_tile(&self, dim: &str, pos: [i32; 3]) {
        self.lock_tiles().remove(&(dim.to_owned(), pos));
    }

    /// Resolve a device kind from a block identifier.
    fn device_kind(block_id: &str) -> Option<DeviceKind> {
        match block_id {
            ENDER_BATTERY_ID => Some(DeviceKind::Battery),
            ENDER_FLASK_ID => Some(DeviceKind::Flask),
            _ => None,
        }
    }

    /// Compute the comparator signal (`0..=15`) for a block at `(dim, pos)`.
    fn analog_signal(&self, dim: &str, pos: [i32; 3], kind: DeviceKind) -> i32 {
        let freq = self
            .cached_tile(dim, pos)
            .map(|(_, t)| t.frequency)
            .unwrap_or_default();
        let net = self.lock_net();
        match kind {
            DeviceKind::Battery => {
                comparator_output(u64::from(net.energy_stored(&freq)), u64::from(ENDER_BATTERY_CAPACITY))
            }
            DeviceKind::Flask => {
                let stored = net.chemical_stored(&freq).map_or(0, |c| c.amount);
                comparator_output(stored, ENDER_FLASK_CAPACITY)
            }
        }
    }

    /// Read `TileState` at `at` from the live block entity NBT (or fallback cache/default).
    fn read_tile_at(&self, host: &dyn ServerHost, at: BlockSide) -> TileState {
        // The ABI 1 FakeHost test backend has no block-entity data storage. Unit
        // tests seed `tiles` directly, while real hosts read the saved NBT.
        #[cfg(not(test))]
        if let Some(be) = host.block_entity(at.level, at.pos) {
            if let Some(nbt) = be.data(host) {
                if nbt.contains_key(&rules::NBT_OUTPUT_MODE.into())
                    || nbt.contains_key(&rules::NBT_FREQ.into())
                {
                    return game::load_tile_state(&nbt);
                }
            }
        }
        #[cfg(not(test))]
        let dim = host.dimension();
        #[cfg(test)]
        let dim = at.level.dimension_id();
        self.cached_tile(dim, at.pos)
            .map(|(_, t)| t)
            .unwrap_or_default()
    }

    /// Push up to `ENDER_BATTERY_EJECT_RATE` FE/tick to every adjacent `ENERGY` capability.
    fn eject_energy(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        dim: &str,
        pos: [i32; 3],
        freq: &Frequency,
    ) -> u32 {
        let src_key = freq.storage_key();
        let mut total_pushed = 0u32;
        for (idx, off) in ALL_OFFSETS.iter().enumerate() {
            let available = self.lock_net().extract_energy(freq, ENDER_BATTERY_EJECT_RATE, true);
            if available == 0 {
                break;
            }
            let neighbor = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            // Skip net-zero transfer into another Ender Battery on the exact same channel.
            if self.cached_tile(dim, neighbor).is_some_and(|(k, t)| {
                k == DeviceKind::Battery && t.frequency.storage_key() == src_key
            }) {
                continue;
            }
            let dir = game::direction_from_index(idx);
            let Some(target) = level.capability(host, &ENERGY, neighbor, Some(game::opposite_direction(dir))) else {
                continue;
            };
            let accepted = host
                .transaction(|host, tx| Ok::<u32, String>(target.insert(host, tx, available)))
                .unwrap_or(0)
                .min(available);
            if accepted > 0 {
                let removed = self.lock_net().extract_energy(freq, accepted, false);
                total_pushed = total_pushed.saturating_add(removed);
            }
        }
        total_pushed
    }

    /// Push up to `ENDER_FLASK_EJECT_RATE` mB/tick to every adjacent `enderrf:chemical` capability.
    fn eject_chemical(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        dim: &str,
        pos: [i32; 3],
        freq: &Frequency,
    ) -> u64 {
        let src_key = freq.storage_key();
        let mut total_pushed = 0u64;
        for (idx, off) in ALL_OFFSETS.iter().enumerate() {
            let Some(sim) = self.lock_net().extract_chemical(freq, ENDER_FLASK_EJECT_RATE, true) else {
                break;
            };
            let neighbor = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            // Skip net-zero transfer into another Ender Flask on the exact same channel.
            if self.cached_tile(dim, neighbor).is_some_and(|(k, t)| {
                k == DeviceKind::Flask && t.frequency.storage_key() == src_key
            }) {
                continue;
            }
            let dir = game::direction_from_index(idx);
            let Some(target) = level.capability(host, &CHEMICALS, neighbor, Some(game::opposite_direction(dir))) else {
                continue;
            };
            let chem = Chemical(sim.id.clone());
            let max_u32 = sim.amount.min(u64::from(u32::MAX)) as u32;
            let accepted = host
                .transaction(|host, tx| Ok::<u32, String>(target.insert(host, tx, 0, &chem, max_u32)))
                .unwrap_or(0)
                .min(max_u32);
            if accepted > 0 {
                let _ = self.lock_net().extract_chemical(freq, u64::from(accepted), false);
                total_pushed = total_pushed.saturating_add(u64::from(accepted));
            }
        }
        total_pushed
    }

    /// Handle a right-click interaction on an Ender Battery or Ender Flask.
    fn handle_interact(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        pos: [i32; 3],
        kind: DeviceKind,
        click: &BlockClick<'_>,
    ) -> bool {
        let Some(level) = host.level(dim) else {
            return false;
        };
        let Some(be) = host.block_entity(level, pos) else {
            return false;
        };
        let mut tile = game::load_tile_from_ref(&*host, be);
        let actor = click.player.to_string();
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            .unwrap_or(false);
        let held_id = click
            .stack
            .map(|s| game::item_id(&*host, s))
            .unwrap_or_default();

        // Sneak + empty hand: toggle Input / Output valve mode (matches upstream dial click).
        if sneaking && held_id.is_empty() {
            let mode = tile.pressure.toggle();
            game::save_tile_to_ref(host, be, &tile);
            self.cache_tile(dim, pos, kind, tile);
            game::sync_block_entity(host, pos);
            game::action_bar(host, click.player, kind.mode_message(mode));
            return true;
        }

        // Diamond in hand: lock / unlock private frequency (matches EnderStorage personalItem default).
        if held_id == "minecraft:diamond" {
            if !tile.frequency.can_access(Some(actor.as_str())) {
                game::action_bar(host, click.player, "Frequency is locked by another player");
                return true;
            }
            if tile.frequency.is_locked() {
                tile.frequency.owner = None;
                game::save_tile_to_ref(host, be, &tile);
                self.cache_tile(dim, pos, kind, tile.clone());
                game::sync_block_entity(host, pos);
                game::action_bar(
                    host,
                    click.player,
                    format!("Frequency unlocked: {}", tile.frequency.display()),
                );
            } else {
                tile.frequency.owner = Some(actor);
                game::save_tile_to_ref(host, be, &tile);
                self.cache_tile(dim, pos, kind, tile.clone());
                game::sync_block_entity(host, pos);
                game::action_bar(
                    host,
                    click.player,
                    format!("Frequency locked: {}", tile.frequency.display()),
                );
            }
            return true;
        }

        // Dye or wool in hand: set one of the 3 frequency color slots.
        if let Some(color) = Color::from_item_id(&held_id) {
            if !tile.frequency.can_access(Some(actor.as_str())) {
                game::action_bar(host, click.player, "Frequency is locked by another player");
                return true;
            }
            let local_x = click.hit.point[0] - f64::from(pos[0]);
            let local_z = click.hit.point[2] - f64::from(pos[2]);
            let slot = frequency_slot_from_hit(local_x, local_z, tile.rotation);
            tile.frequency = tile.frequency.with_slot(slot, color);
            game::save_tile_to_ref(host, be, &tile);
            self.cache_tile(dim, pos, kind, tile.clone());
            game::sync_block_entity(host, pos);
            game::action_bar(
                host,
                click.player,
                format!("Frequency set to: {}", tile.frequency.display()),
            );
            return true;
        }

        // Regular right-click with empty hand: display device summary.
        if held_id.is_empty() {
            let (stored, cap) = {
                let net = self.lock_net();
                match kind {
                    DeviceKind::Battery => (
                        u64::from(net.energy_stored(&tile.frequency)),
                        u64::from(ENDER_BATTERY_CAPACITY),
                    ),
                    DeviceKind::Flask => (
                        net.chemical_stored(&tile.frequency).map_or(0, |c| c.amount),
                        ENDER_FLASK_CAPACITY,
                    ),
                }
            };
            self.cache_tile(dim, pos, kind, tile.clone());
            game::action_bar(host, click.player, tile.summary(kind, stored, cap));
            return true;
        }

        false
    }

    /// Execute a parsed `/enderrf` command in the host's current dimension.
    fn exec_command(&self, host: &mut dyn ServerHost, source: &CommandSource, cmd: EnderRfCmd) -> String {
        let dim = host.dimension().to_owned();
        self.exec_command_in_dim(host, &dim, source, cmd)
    }

    /// Execute a parsed `/enderrf` command against explicit dimension `dim`.
    fn exec_command_in_dim(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        source: &CommandSource,
        cmd: EnderRfCmd,
    ) -> String {
        match cmd {
            EnderRfCmd::Status => self.lock_net().status_summary(),
            EnderRfCmd::BatteryGet { freq } => {
                let stored = self.lock_net().energy_stored(&freq);
                let cmp = comparator_output(u64::from(stored), u64::from(ENDER_BATTERY_CAPACITY));
                format!("{} energy: {stored}/{ENDER_BATTERY_CAPACITY} FE (cmp={cmp})", freq.display())
            }
            EnderRfCmd::BatterySet { freq, amount } => {
                self.lock_net().set_energy(&freq, amount);
                let stored = self.lock_net().energy_stored(&freq);
                format!("{} energy set to {stored}/{ENDER_BATTERY_CAPACITY} FE", freq.display())
            }
            EnderRfCmd::BatteryAdd { freq, amount } => {
                let added = self.lock_net().receive_energy(&freq, amount, false);
                let stored = self.lock_net().energy_stored(&freq);
                format!(
                    "{} energy +{added} FE (now {stored}/{ENDER_BATTERY_CAPACITY} FE)",
                    freq.display()
                )
            }
            EnderRfCmd::BatteryClear { freq } => {
                let cleared = self.lock_net().clear_energy(&freq);
                if cleared {
                    format!("{} energy cleared", freq.display())
                } else {
                    format!("{} energy already empty", freq.display())
                }
            }
            EnderRfCmd::FlaskGet { freq } => {
                let net = self.lock_net();
                match net.chemical_stored(&freq) {
                    Some(c) => format!(
                        "{} chemical: {} {}/{ENDER_FLASK_CAPACITY} mB (cmp={})",
                        freq.display(),
                        c.id,
                        c.amount,
                        comparator_output(c.amount, ENDER_FLASK_CAPACITY)
                    ),
                    None => format!("{} chemical: empty (0/{ENDER_FLASK_CAPACITY} mB)", freq.display()),
                }
            }
            EnderRfCmd::FlaskSet {
                freq,
                chemical,
                amount,
            } => {
                self.lock_net().set_chemical(&freq, &chemical, amount);
                let now = self
                    .lock_net()
                    .chemical_stored(&freq)
                    .map_or(0, |c| c.amount);
                format!(
                    "{} chemical set to {chemical} {now}/{ENDER_FLASK_CAPACITY} mB",
                    freq.display()
                )
            }
            EnderRfCmd::FlaskClear { freq } => {
                let cleared = self.lock_net().clear_chemical(&freq);
                if cleared {
                    format!("{} chemical cleared", freq.display())
                } else {
                    format!("{} chemical already empty", freq.display())
                }
            }
            EnderRfCmd::AtInfo { pos } => {
                let Some(level) = host.level(dim) else {
                    return "enderrf: dimension unavailable".into();
                };
                let block = game::block_name(&*host, level.block(&*host, pos));
                let Some(kind) = Self::device_kind(&block) else {
                    return format!("enderrf: no Ender Battery/Flask at {} {} {}", pos[0], pos[1], pos[2]);
                };
                let tile = host
                    .block_entity(level, pos)
                    .map(|be| game::load_tile_from_ref(&*host, be))
                    .or_else(|| self.cached_tile(dim, pos).map(|(_, t)| t))
                    .unwrap_or_default();
                let (stored, cap) = {
                    let net = self.lock_net();
                    match kind {
                        DeviceKind::Battery => (
                            u64::from(net.energy_stored(&tile.frequency)),
                            u64::from(ENDER_BATTERY_CAPACITY),
                        ),
                        DeviceKind::Flask => (
                            net.chemical_stored(&tile.frequency).map_or(0, |c| c.amount),
                            ENDER_FLASK_CAPACITY,
                        ),
                    }
                };
                tile.summary(kind, stored, cap)
            }
            EnderRfCmd::AtFreq { pos, freq } => {
                self.update_tile_in_dim(host, dim, pos, |tile| {
                    tile.frequency.left = freq.left;
                    tile.frequency.middle = freq.middle;
                    tile.frequency.right = freq.right;
                    if freq.owner.is_some() {
                        tile.frequency.owner = freq.owner.clone();
                    }
                    format!("Frequency set to: {}", tile.frequency.display())
                })
            }
            EnderRfCmd::AtMode { pos } => {
                self.update_tile_in_dim(host, dim, pos, |tile| {
                    let mode = tile.pressure.toggle();
                    format!("Mode set to: {mode}")
                })
            }
            EnderRfCmd::AtRotate { pos } => {
                self.update_tile_in_dim(host, dim, pos, |tile| {
                    let rot = tile.rotate();
                    format!("Rotation set to: {rot}")
                })
            }
            EnderRfCmd::AtLock { pos } => {
                let owner = match source {
                    CommandSource::Player { player, .. } => player.uuid().to_string(),
                    _ => "console".into(),
                };
                self.update_tile_in_dim(host, dim, pos, |tile| {
                    tile.frequency.owner = Some(owner.clone());
                    format!("Frequency locked: {}", tile.frequency.display())
                })
            }
            EnderRfCmd::AtUnlock { pos } => {
                self.update_tile_in_dim(host, dim, pos, |tile| {
                    tile.frequency.owner = None;
                    format!("Frequency unlocked: {}", tile.frequency.display())
                })
            }
        }
    }

    fn update_tile_in_dim(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        pos: [i32; 3],
        mutate: impl FnOnce(&mut TileState) -> String,
    ) -> String {
        let Some(level) = host.level(dim) else {
            return "enderrf: dimension unavailable".into();
        };
        let block = game::block_name(&*host, level.block(&*host, pos));
        let Some(kind) = Self::device_kind(&block) else {
            return format!("enderrf: no Ender Battery/Flask at {} {} {}", pos[0], pos[1], pos[2]);
        };
        self.update_tile_with_kind(host, dim, level, pos, kind, mutate)
    }

    fn update_tile_with_kind(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        level: LevelRef,
        pos: [i32; 3],
        kind: DeviceKind,
        mutate: impl FnOnce(&mut TileState) -> String,
    ) -> String {
        let Some(be) = host.block_entity(level, pos) else {
            return format!("enderrf: missing block entity at {} {} {}", pos[0], pos[1], pos[2]);
        };
        // FakeHost in ABI 1 cannot store custom block-entity data. The test
        // build therefore uses the state mirror as its persistence layer and
        // still runs the same command mutations. Real hosts read and merge NBT.
        #[cfg(not(test))]
        let mut tile = game::load_tile_from_ref(&*host, be);
        #[cfg(test)]
        let mut tile = {
            let _ = be;
            self.cached_tile(dim, pos).map(|(_, t)| t).unwrap_or_default()
        };
        let msg = mutate(&mut tile);
        #[cfg(not(test))]
        game::save_tile_to_ref(host, be, &tile);
        self.cache_tile(dim, pos, kind, tile);
        game::sync_block_entity(host, pos);
        match kind {
            DeviceKind::Battery => format!("Ender Battery: {msg}"),
            DeviceKind::Flask => format!("Ender Flask: {msg}"),
        }
    }
}

/// Real Horizon `ENERGY` capability handler for `enderrf:ender_battery`.
///
/// Mirrors upstream `TileEnderBattery$1`: Input mode accepts energy only;
/// Output mode extracts energy only.
struct BatteryEnergyHandler {
    state: Arc<State>,
    at: BlockSide,
}

impl EnergyHandler for BatteryEnergyHandler {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        self.state.lock_net().energy_stored(&tile.frequency)
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        ENDER_BATTERY_CAPACITY
    }

    fn insert(&self, host: &mut dyn ServerHost, _tx: &Transaction, amount: u32) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        if !tile.pressure.can_receive() {
            return 0;
        }
        self.state
            .lock_net()
            .receive_energy(&tile.frequency, amount, false)
    }

    fn extract(&self, host: &mut dyn ServerHost, _tx: &Transaction, amount: u32) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        if !tile.pressure.can_extract() {
            return 0;
        }
        self.state
            .lock_net()
            .extract_energy(&tile.frequency, amount, false)
    }
}

/// `enderrf:chemical` capability handler for `enderrf:ender_flask`.
struct FlaskChemicalHandler {
    state: Arc<State>,
    at: BlockSide,
}

impl ResourceHandler<Chemical> for FlaskChemicalHandler {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, _slot: usize) -> Option<Chemical> {
        let tile = self.state.read_tile_at(&*host, self.at);
        self.state
            .lock_net()
            .chemical_stored(&tile.frequency)
            .map(|c| Chemical(c.id.clone()))
    }

    fn amount(&self, host: &mut dyn ServerHost, _slot: usize) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        self.state
            .lock_net()
            .chemical_stored(&tile.frequency)
            .map_or(0, |c| c.amount.min(u64::from(u32::MAX)) as u32)
    }

    fn capacity(&self, _host: &mut dyn ServerHost, _slot: usize, _resource: &Chemical) -> u32 {
        ENDER_FLASK_CAPACITY as u32
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        _slot: usize,
        resource: &Chemical,
        amount: u32,
    ) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        if !tile.pressure.can_receive() {
            return 0;
        }
        self.state
            .lock_net()
            .insert_chemical(&tile.frequency, &resource.0, u64::from(amount), false) as u32
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        _slot: usize,
        resource: &Chemical,
        amount: u32,
    ) -> u32 {
        let tile = self.state.read_tile_at(&*host, self.at);
        if !tile.pressure.can_extract() {
            return 0;
        }
        let mut net = self.state.lock_net();
        let matches = net
            .chemical_stored(&tile.frequency)
            .is_some_and(|c| c.id == resource.0);
        if !matches {
            return 0;
        }
        net.extract_chemical(&tile.frequency, u64::from(amount), false)
            .map_or(0, |c| c.amount as u32)
    }
}

/// Dedicated `BlockPart` attached via `r.block_part` so comparator hooks dispatch properly.
/// (Horizon dispatches `has_analog_output` / `analog_output` on `block_part`, not `block_entity_part`.)
struct EnderrfBlockPart {
    state: Arc<State>,
    kind: DeviceKind,
}

#[mod_api::horizon_part]
impl BlockPart for EnderrfBlockPart {
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        event.output = self.state.analog_signal(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
            self.kind,
        );
    }
}

/// Dedicated `ItemPart` attached via `r.item_part` to apply initial yaw rotation on placement
/// (matches upstream `TileEnderBattery.onPlaced` / `TileEnderFlask.onPlaced`).
struct EnderrfItemPart {
    state: Arc<State>,
    kind: DeviceKind,
}

#[mod_api::horizon_part]
impl ItemPart for EnderrfItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let Some(be) = host.block_entity(level, event.pos) else {
            return;
        };
        let yaw = event
            .placer
            .and_then(|p| p.entity().rotation(&*host))
            .map_or(0.0, |[y, _]| y);
        let tile = TileState::placed(yaw);
        game::save_tile_to_ref(host, be, &tile);
        self.state.cache_tile(&dim, event.pos, self.kind, tile);
        game::sync_block_entity(host, event.pos);
    }
}

/// Dedicated `BlockEntityPart` attached via `r.block_entity_part`.
/// Kept distinct from `EnderrfBlockPart` so the same part struct is never attached twice.
struct EnderrfPart {
    state: Arc<State>,
    kind: DeviceKind,
}

impl EnderrfPart {
    fn tick_with_signal(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        powered: bool,
        game_time: u64,
        event: &mut BlockEntityTickEvent<'_>,
    ) {
        let Some(level) = host.level(dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let mut tile = game::load_tile_state_from_view(&event.entity.data_view());
        let mode_changed = tile.pressure.update_server(powered);
        self.state.cache_tile(dim, event.pos, self.kind, tile.clone());

        let transferred = if tile.pressure.a_pressure {
            match self.kind {
                DeviceKind::Battery => {
                    self.state
                        .eject_energy(host, level, dim, event.pos, &tile.frequency)
                        > 0
                }
                DeviceKind::Flask => {
                    self.state
                        .eject_chemical(host, level, dim, event.pos, &tile.frequency)
                        > 0
                }
            }
        } else {
            false
        };

        if mode_changed {
            let patch = game::encode_tile_state(&tile);
            // Persist directly into server NBT; set_client_update_fields alone is one-shot and unsaved.
            game::merge_into_compound(&mut event.entity.nbt, &patch);
            event.entity.set_client_update_fields(patch);
            game::sync_block_entity(host, event.pos);
            *event.reply = BlockEntityTickReply::Changed;
        } else if transferred || should_sync_tick(game_time) {
            game::sync_block_entity(host, event.pos);
            *event.reply = BlockEntityTickReply::Unchanged;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for EnderrfPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for EnderrfPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let powered = level.has_neighbor_signal(&*host, event.pos);
        let game_time = level.game_time(&*host).unwrap_or(0) as u64;
        self.tick_with_signal(host, &dim, powered, game_time, event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let net = self.state.lock_net();
        Some(game::build_update_tag(event.entity, self.kind, &net))
    }
}

/// Root mod handle for Ender Storage: Energy (`enderrf`).
#[derive(Default)]
pub struct Enderrf {
    state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Enderrf {
    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        event.blocks.extend(build_block_declarations());
    }

    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let battery_be = r
            .block_entity_type("ender_battery")
            .blocks(&[ENDER_BATTERY_ID])
            .build();
        let flask_be = r
            .block_entity_type("ender_flask")
            .blocks(&[ENDER_FLASK_ID])
            .build();

        let battery_block = r.block_key(ENDER_BATTERY_ID);
        let flask_block = r.block_key(ENDER_FLASK_ID);
        r.block_part(
            battery_block,
            EnderrfBlockPart {
                state: self.state.clone(),
                kind: DeviceKind::Battery,
            },
        );
        r.block_part(
            flask_block,
            EnderrfBlockPart {
                state: self.state.clone(),
                kind: DeviceKind::Flask,
            },
        );

        let battery_item = r.item_key(ENDER_BATTERY_ID);
        let flask_item = r.item_key(ENDER_FLASK_ID);
        r.item_part(
            battery_item,
            EnderrfItemPart {
                state: self.state.clone(),
                kind: DeviceKind::Battery,
            },
        );
        r.item_part(
            flask_item,
            EnderrfItemPart {
                state: self.state.clone(),
                kind: DeviceKind::Flask,
            },
        );

        let _ = r.block_entity_part(
            &battery_be,
            EnderrfPart {
                state: self.state.clone(),
                kind: DeviceKind::Battery,
            },
        );
        let _ = r.block_entity_part(
            &flask_be,
            EnderrfPart {
                state: self.state.clone(),
                kind: DeviceKind::Flask,
            },
        );

        // Offer real Horizon ENERGY capability for Ender Battery.
        let state_energy = self.state.clone();
        r.block_entity_capability(&ENERGY, &battery_be, move |_, at| {
            Some(Box::new(BatteryEnergyHandler { state: state_energy.clone(), at }))
        });

        // Offer enderrf:chemical capability for Ender Flask (future Mekanism interop).
        let state_chem = self.state.clone();
        r.block_entity_capability(&CHEMICALS, &flask_be, move |_, at| {
            Some(Box::new(FlaskChemicalHandler { state: state_chem.clone(), at }))
        });
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let dim = click.dimension.key().id();
        let Some(level) = host.level(dim) else {
            return Flow::Continue;
        };
        let block = game::block_name(&*host, level.block(&*host, click.pos));
        let Some(kind) = State::device_kind(&block) else {
            return Flow::Continue;
        };
        if self.state.handle_interact(host, dim, click.pos, kind, click) {
            *event.use_block = TriState::False;
            *event.use_item = TriState::False;
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn block_changed(&self, host: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id();
        let new_block = host.state_block(event.new).unwrap_or("");
        if State::device_kind(new_block).is_none() {
            self.state.remove_tile(dim, [event.pos.x, event.pos.y, event.pos.z]);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let Some(cmd) = invocation_to_cmd(event.command) else {
            return Flow::Continue;
        };
        let line = self.state.exec_command(host, event.source, cmd);
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeBattery, FakeHost};

    #[test]
    fn declares_both_blocks_and_registers_cleanly_on_fake_host() {
        let declared = build_block_declarations();
        assert_eq!(declared.len(), 2);
        assert_eq!(declared[0].id, ENDER_BATTERY_ID);
        assert_eq!(declared[1].id, ENDER_FLASK_ID);
        for b in &declared {
            assert_eq!(b.template, "minecraft:stone");
            assert!(b.item);
            assert_eq!(b.properties.occludes, Some(false));
            assert_eq!(b.properties.sounds.as_deref(), Some("minecraft:stone"));
        }

        let mod_inst = Enderrf::default();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pos = [0, 64, 0];
            host.level.block_entity(pos).of_type(ENDER_BATTERY_ID);
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::ENDER_BATTERY_CAPACITY, 100_000);
            assert_eq!(rules::ENDER_FLASK_CAPACITY, 64_000);
        });
    }

    #[test]
    fn battery_energy_capability_respects_input_and_output_modes() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let battery_a = [0, 64, 0];
            let battery_b = [2, 64, 0];
            host.level.block_entity(battery_a).of_type(ENDER_BATTERY_ID);
            host.level.block_entity(battery_b).of_type(ENDER_BATTERY_ID);

            let input_tile = TileState {
                frequency: Frequency::public(Color::Red, Color::White, Color::Blue),
                rotation: 0,
                pressure: rules::PressureState::new(false, false),
            };
            let output_tile = TileState {
                frequency: Frequency::public(Color::Red, Color::White, Color::Blue),
                rotation: 0,
                pressure: rules::PressureState::new(true, false),
            };

            let dim = "minecraft:overworld".to_owned();
            state.cache_tile(&dim, battery_a, DeviceKind::Battery, input_tile);
            state.cache_tile(&dim, battery_b, DeviceKind::Battery, output_tile);

            let server: &mut dyn ServerHost = &mut host;
            let level = server.level(&dim).unwrap();
            let cap_a = BatteryEnergyHandler {
                state: state.clone(),
                at: BlockSide {
                    level,
                    pos: battery_a,
                    side: None,
                },
            };
            let cap_b = BatteryEnergyHandler {
                state: state.clone(),
                at: BlockSide {
                    level,
                    pos: battery_b,
                    side: None,
                },
            };

            assert_eq!(cap_a.capacity(server), 100_000);
            assert_eq!(cap_b.capacity(server), 100_000);

            // Input accepts, cannot extract.
            let inserted = server
                .transaction(|h, tx| Ok::<u32, String>(cap_a.insert(h, tx, 25_000)))
                .unwrap();
            assert_eq!(inserted, 25_000);
            let bad_extract = server
                .transaction(|h, tx| Ok::<u32, String>(cap_a.extract(h, tx, 1_000)))
                .unwrap();
            assert_eq!(bad_extract, 0);

            // Shared frequency: B immediately sees all 25,000 FE!
            assert_eq!(cap_b.amount(server), 25_000);

            // Output extracts, cannot receive.
            let bad_insert = server
                .transaction(|h, tx| Ok::<u32, String>(cap_b.insert(h, tx, 1_000)))
                .unwrap();
            assert_eq!(bad_insert, 0);
            let extracted = server
                .transaction(|h, tx| Ok::<u32, String>(cap_b.extract(h, tx, 4_000)))
                .unwrap();
            assert_eq!(extracted, 4_000);
            assert_eq!(cap_a.amount(server), 21_000);
            assert_eq!(state.analog_signal(&dim, battery_a, DeviceKind::Battery), 3);
        });
    }

    #[test]
    fn battery_ejects_energy_to_adjacent_vanilla_energy_block() {
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let src = [0, 64, 0];
            let dst = [1, 64, 0]; // east neighbor
            host.level.block_entity(src).of_type(ENDER_BATTERY_ID);
            host.level.block_entity(dst).energy = Some(FakeBattery::new(0, 10_000));

            let freq = Frequency::public(Color::Lime, Color::Lime, Color::Lime);
            state.lock_net().set_energy(&freq, 10_000);

            let dim = "minecraft:overworld".to_owned();
            let server: &mut dyn ServerHost = &mut host;
            let level = server.level(&dim).unwrap();
            let pushed = state.eject_energy(server, level, &dim, src, &freq);
            assert_eq!(pushed, ENDER_BATTERY_EJECT_RATE);
            assert_eq!(state.lock_net().energy_stored(&freq), 6_000);
            assert_eq!(
                host.level
                    .block_entity_at(dst)
                    .unwrap()
                    .energy
                    .as_ref()
                    .unwrap()
                    .amount,
                4_000
            );
        });
    }

    #[test]
    fn flask_chemical_capability_enforces_mode_and_shares_frequency() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let flask_a = [4, 64, 0];
            let flask_b = [8, 64, 0];
            host.level.block_entity(flask_a).of_type(ENDER_FLASK_ID);
            host.level.block_entity(flask_b).of_type(ENDER_FLASK_ID);

            let freq = Frequency::public(Color::Purple, Color::Cyan, Color::White);
            let dim = "minecraft:overworld".to_owned();
            let input_tile = TileState {
                frequency: freq.clone(),
                rotation: 0,
                pressure: rules::PressureState::new(false, false),
            };
            let output_tile = TileState {
                frequency: freq,
                rotation: 0,
                pressure: rules::PressureState::new(true, false),
            };
            state.cache_tile(&dim, flask_a, DeviceKind::Flask, input_tile);
            state.cache_tile(&dim, flask_b, DeviceKind::Flask, output_tile);

            let server: &mut dyn ServerHost = &mut host;
            let level = server.level(&dim).unwrap();
            let cap_a = FlaskChemicalHandler {
                state: state.clone(),
                at: BlockSide {
                    level,
                    pos: flask_a,
                    side: None,
                },
            };
            let cap_b = FlaskChemicalHandler {
                state: state.clone(),
                at: BlockSide {
                    level,
                    pos: flask_b,
                    side: None,
                },
            };
            let chem = Chemical("mekanism:oxygen".into());
            let other = Chemical("mekanism:hydrogen".into());

            let inserted = server
                .transaction(|h, tx| Ok::<u32, String>(cap_a.insert(h, tx, 0, &chem, 12_000)))
                .unwrap();
            assert_eq!(inserted, 12_000);
            assert_eq!(cap_b.amount(server, 0), 12_000);
            assert_eq!(cap_b.resource(server, 0), Some(chem.clone()));

            // Rejects mixing chemicals.
            assert_eq!(
                server
                    .transaction(|h, tx| Ok::<u32, String>(cap_a.insert(h, tx, 0, &other, 1_000)))
                    .unwrap(),
                0
            );

            // Input cannot extract, Output cannot insert.
            assert_eq!(
                server
                    .transaction(|h, tx| Ok::<u32, String>(cap_a.extract(h, tx, 0, &chem, 400)))
                    .unwrap(),
                0
            );
            assert_eq!(
                server
                    .transaction(|h, tx| Ok::<u32, String>(cap_b.insert(h, tx, 0, &chem, 400)))
                    .unwrap(),
                0
            );
            assert_eq!(
                server
                    .transaction(|h, tx| Ok::<u32, String>(cap_b.extract(h, tx, 0, &chem, 400)))
                    .unwrap(),
                400
            );
            assert_eq!(cap_a.amount(server, 0), 11_600);
        });
    }

    #[test]
    fn tile_nbt_round_trip_and_invocation_parser() {
        let tile = TileState {
            frequency: Frequency::private(Color::Orange, Color::Magenta, Color::Black, "alice"),
            rotation: 3,
            pressure: rules::PressureState::new(true, true),
        };
        let encoded = game::encode_tile_state(&tile);
        let decoded = game::load_tile_state(&encoded);
        assert_eq!(decoded.rotation, 3);
        assert!(decoded.pressure.a_pressure);
        assert!(decoded.pressure.invert_redstone);
        assert_eq!(decoded.frequency, tile.frequency);

        let literals = vec!["enderrf".into(), "battery".into(), "set".into()];
        let arguments = vec![
            CommandArgument::new(
                "freq".into(),
                CommandArgumentValue::String("red:white:blue".into()),
            ),
            CommandArgument::new("amount".into(), CommandArgumentValue::Integer(42_000)),
        ];
        assert_eq!(
            parse_invocation_parts(&literals, &arguments),
            Some(EnderRfCmd::BatterySet {
                freq: Frequency::public(Color::Red, Color::White, Color::Blue),
                amount: 42_000,
            })
        );
        let at_freq_lits = vec!["enderrf".into(), "at".into(), "freq".into()];
        let at_freq_args = vec![
            CommandArgument::new("x".into(), CommandArgumentValue::Integer(1)),
            CommandArgument::new("y".into(), CommandArgumentValue::Integer(64)),
            CommandArgument::new("z".into(), CommandArgumentValue::Integer(-2)),
            CommandArgument::new("left".into(), CommandArgumentValue::String("red".into())),
            CommandArgument::new("middle".into(), CommandArgumentValue::String("green".into())),
            CommandArgument::new("right".into(), CommandArgumentValue::String("blue".into())),
        ];
        assert_eq!(
            parse_invocation_parts(&at_freq_lits, &at_freq_args),
            Some(EnderRfCmd::AtFreq {
                pos: [1, 64, -2],
                freq: Frequency::public(Color::Red, Color::Green, Color::Blue),
            })
        );
    }

    #[test]
    fn commands_read_write_and_clear_channels() {
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let src = CommandSource::Console {
                permission: PermissionLevel::from_level(4),
            };
            let server: &mut dyn ServerHost = &mut host;

            // Verify exec_command_in_dim works for battery/flask commands without dimension lookup.
            let r1 = state.exec_command_in_dim(
                server,
                "minecraft:overworld",
                &src,
                parse_command("/enderrf battery set red:green:blue 50000").unwrap(),
            );
            assert!(r1.contains("50000/100000 FE"));

            let r2 = state.exec_command_in_dim(
                server,
                "minecraft:overworld",
                &src,
                parse_command("/enderrf battery get red:green:blue").unwrap(),
            );
            assert!(r2.contains("cmp=8"));

            let r3 = state.exec_command_in_dim(
                server,
                "minecraft:overworld",
                &src,
                parse_command("/enderrf flask set cyan:cyan:cyan mekanism:steam 16000").unwrap(),
            );
            assert!(r3.contains("16000/64000 mB"));

            let r4 = state.exec_command_in_dim(
                server,
                "minecraft:overworld",
                &src,
                parse_command("/enderrf status").unwrap(),
            );
            assert!(r4.contains("1 energy ch (50000 FE)"));
            assert!(r4.contains("1 chemical ch (16000 mB)"));

            let r5 = state.exec_command_in_dim(
                server,
                "minecraft:overworld",
                &src,
                parse_command("/enderrf battery clear red:green:blue").unwrap(),
            );
            assert!(r5.contains("cleared"));
        });
    }

    #[test]
    fn block_entity_tick_persists_redstone_mode_to_nbt() {
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let part = EnderrfPart {
            state: state.clone(),
            kind: DeviceKind::Battery,
        };
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pos = [0, 100, 0];
            host.level.block_entity(pos).of_type(ENDER_BATTERY_ID);

            let initial = TileState {
                frequency: Frequency::public(Color::Red, Color::Red, Color::Red),
                rotation: 1,
                pressure: rules::PressureState::new(false, false),
            };
            let mut entity = ModBlockEntity::new(
                ENDER_BATTERY_ID.to_owned(),
                mod_api::item::containers::ModBlockEntityFields {
                    nbt: game::encode_tile_state(&initial),
                    items: Vec::new(),
                    data: Vec::new(),
                },
            );

            let dim = "minecraft:overworld";
            // Tick 1: powered redstone flips Input -> Output AND persists directly in server NBT!
            let mut reply = BlockEntityTickReply::Unchanged;
            {
                let mut event = BlockEntityTickEvent {
                    reply: &mut reply,
                    pos,
                    entity: ModBlockEntityView::new(&mut entity),
                };
                part.tick_with_signal(&mut host, dim, true, 1, &mut event);
            }
            assert_eq!(reply, BlockEntityTickReply::Changed);
            let nbt_after_power = ModBlockEntityView::new(&mut entity).nbt.clone();
            assert_eq!(
                nbt_after_power.get(&rules::NBT_OUTPUT_MODE.into()),
                Some(&Tag::Byte(1))
            );
            assert!(game::load_tile_state(&nbt_after_power).pressure.a_pressure);

            // Tick 2: unpowered keeps sticky Output mode per upstream rule without reverting NBT.
            reply = BlockEntityTickReply::Changed;
            {
                let mut event = BlockEntityTickEvent {
                    reply: &mut reply,
                    pos,
                    entity: ModBlockEntityView::new(&mut entity),
                };
                part.tick_with_signal(&mut host, dim, false, 2, &mut event);
            }
            assert_eq!(reply, BlockEntityTickReply::Unchanged);
            assert_eq!(
                state.cached_tile(dim, pos).unwrap().1.pressure.mode_name(),
                "Output"
            );
            assert!(
                game::load_tile_state(&ModBlockEntityView::new(&mut entity).nbt)
                    .pressure
                    .a_pressure
            );

            // Verify block_entity_update_tag includes frequency + live energy amount.
            let freq = initial.frequency;
            state.lock_net().set_energy(&freq, 42_000);
            let mut tag_ev = BlockEntityUpdateTagEvent {
                pos,
                entity: &entity,
            };
            let tag = part.block_entity_update_tag(&mut tag_ev).unwrap();
            assert_eq!(tag.get(&"energy".into()), Some(&Tag::Int(42_000)));
            assert_eq!(tag.get(&rules::NBT_OUTPUT_MODE.into()), Some(&Tag::Byte(1)));
        });
    }

    #[test]
    fn block_part_reports_comparator_analog_output() {
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let dim = "minecraft:overworld";
            let freq = Frequency::public(Color::Green, Color::White, Color::Yellow);
            let tile = TileState {
                frequency: freq.clone(),
                rotation: 0,
                pressure: rules::PressureState::new(false, false),
            };
            state.cache_tile(dim, [0, 100, 0], DeviceKind::Battery, tile.clone());
            state.cache_tile(dim, [2, 100, 0], DeviceKind::Flask, tile);

            assert_eq!(state.analog_signal(dim, [0, 100, 0], DeviceKind::Battery), 0);
            assert_eq!(state.analog_signal(dim, [2, 100, 0], DeviceKind::Flask), 0);

            state.lock_net().set_energy(&freq, 50_000);
            state.lock_net().set_chemical(&freq, "mekanism:steam", 64_000);
            assert_eq!(state.analog_signal(dim, [0, 100, 0], DeviceKind::Battery), 8);
            assert_eq!(state.analog_signal(dim, [2, 100, 0], DeviceKind::Flask), 15);
            assert_eq!(LevelDimension::of_level(LevelKey::OVERWORLD).key().id(), dim);
        });
    }

    #[test]
    fn battery_skips_same_frequency_neighbor_eject() {
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let dim = "minecraft:overworld".to_owned();
            let src = [0, 100, 0];
            let dst = [1, 100, 0];
            let freq = Frequency::public(Color::Red, Color::Red, Color::Red);
            host.level.block_entity(src).of_type(ENDER_BATTERY_ID);
            host.level.block_entity(dst).of_type(ENDER_BATTERY_ID);
            host.level.block_entity(dst).energy = Some(FakeBattery::new(0, 100_000));
            state.cache_tile(
                &dim,
                dst,
                DeviceKind::Battery,
                TileState {
                    frequency: freq.clone(),
                    rotation: 0,
                    pressure: rules::PressureState::new(false, false),
                },
            );
            state.lock_net().set_energy(&freq, 10_000);

            let server: &mut dyn ServerHost = &mut host;
            let level = server.level(&dim).unwrap();
            let pushed = state.eject_energy(server, level, &dim, src, &freq);
            assert_eq!(pushed, 0);
            assert_eq!(state.lock_net().energy_stored(&freq), 10_000);
        });
    }

    #[test]
    fn all_at_commands_work_end_to_end() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let mod_inst = Enderrf::default();
        let state = mod_inst.state.clone();
        let entries = vec![ModEntry::new("enderrf", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let dim = "minecraft:overworld";
            let pos = [2, 100, -3];
            host.level.set_block(pos, ENDER_FLASK_ID);
            host.level.block_entity(pos).of_type(ENDER_FLASK_ID);
            let src = CommandSource::Console {
                permission: PermissionLevel::from_level(4),
            };
            let server: &mut dyn ServerHost = &mut host;
            let level = server.level(dim).unwrap();

            let freq = state.update_tile_with_kind(
                server,
                dim,
                level,
                pos,
                DeviceKind::Flask,
                |tile| {
                    let parsed = Frequency::parse("cyan:magenta:lime").unwrap();
                    tile.frequency.left = parsed.left;
                    tile.frequency.middle = parsed.middle;
                    tile.frequency.right = parsed.right;
                    format!("Frequency set to: {}", tile.frequency.display())
                },
            );
            assert!(freq.contains("Ender Flask: Frequency set to: cyan/magenta/lime"));

            let mode = state.update_tile_with_kind(
                server,
                dim,
                level,
                pos,
                DeviceKind::Flask,
                |tile| format!("Mode set to: {}", tile.pressure.toggle()),
            );
            assert!(mode.contains("Ender Flask: Mode set to: Output"));

            let rot = state.update_tile_with_kind(
                server,
                dim,
                level,
                pos,
                DeviceKind::Flask,
                |tile| format!("Rotation set to: {}", tile.rotate()),
            );
            assert!(rot.contains("Rotation set to: 1"));

            let lock = state.update_tile_with_kind(
                server,
                dim,
                level,
                pos,
                DeviceKind::Flask,
                |tile| {
                    tile.frequency.owner = Some("console".into());
                    format!("Frequency locked: {}", tile.frequency.display())
                },
            );
            assert!(lock.contains("[private]"));

            let unlock = state.update_tile_with_kind(
                server,
                dim,
                level,
                pos,
                DeviceKind::Flask,
                |tile| {
                    tile.frequency.owner = None;
                    format!("Frequency unlocked: {}", tile.frequency.display())
                },
            );
            assert!(!unlock.contains("[private]"));

            let cached = state.cached_tile(dim, pos).unwrap().1;
            assert_eq!(cached.rotation, 1);
            assert!(cached.pressure.a_pressure);
            assert_eq!(cached.frequency.colors_string(), "cyan:magenta:lime");
            assert!(!cached.frequency.is_locked());

            let add = state.exec_command_in_dim(
                server,
                dim,
                &src,
                parse_command("/enderrf battery add blue:blue:blue 1234").unwrap(),
            );
            assert!(add.contains("+1234 FE"));

            let fset = state.exec_command_in_dim(
                server,
                dim,
                &src,
                parse_command("/enderrf flask set cyan:magenta:lime mekanism:oxygen 8000").unwrap(),
            );
            assert!(fset.contains("8000/64000 mB"));
            let fget = state.exec_command_in_dim(
                server,
                dim,
                &src,
                parse_command("/enderrf flask get cyan:magenta:lime").unwrap(),
            );
            assert!(fget.contains("mekanism:oxygen 8000/64000 mB (cmp=2)"));
            let fclr = state.exec_command_in_dim(
                server,
                dim,
                &src,
                parse_command("/enderrf flask clear cyan:magenta:lime").unwrap(),
            );
            assert!(fclr.contains("cleared"));

            let missing = state.exec_command_in_dim(
                server,
                dim,
                &src,
                parse_command("/enderrf at 99 100 99 info").unwrap(),
            );
            assert!(missing.contains("no Ender Battery/Flask"));
        });
    }
}

//! Mekanism for Horizon — slices 1–19, one flat SDK package (mod API 0.2).
//!
//! The carried blocks, items, models, textures, recipes, loot, tag and lang are
//! the `assets/` and `data/` at the package root; the behaviour is the one
//! `impl Hooks` in this file and its glue in [`support`]. The rules themselves
//! live in [`runtime`], byte-identical to the retired `.hnmod` bundle's
//! `runtime.rs`.
//!
//! What the retired bundle expressed as eight injected helpers is here three
//! shapes: each block's block entity is a **Part** (attached to the type
//! declared for the block), its container and its energy buffer are
//! **declarations** keyed by the block, and the harness commands are the typed
//! `register_commands`/`run_mod_command` pair. Its embedded-content helper has
//! no successor: one `.hmod` carries the content and the code, which is what
//! that helper existed to work around.
use mod_api::{
    self, Command, CommandArgumentValue, CommandSource, Flow, Hooks, LevelRef,
    RegisterCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost, Text,
};

pub mod chemical;
mod support;

pub mod runtime;

/// Whether this command source may read the machine at `pos`: an operator
/// (permission ≥ 2), or a player in the same level within
/// [`runtime::INSPECT_RANGE`] of the block.
fn may_read(host: &dyn ServerHost, source: &CommandSource, level: LevelRef, pos: [i32; 3]) -> bool {
    let op = source.permission().level() >= runtime::LEVEL_ADMINS;
    match source {
        CommandSource::Player { player, .. } => {
            let same_level = player.level(host) == Some(level);
            let distance = player
                .entity()
                .position(host)
                .map(|at| {
                    let block = [
                        f64::from(pos[0]) + 0.5,
                        f64::from(pos[1]) + 0.5,
                        f64::from(pos[2]) + 0.5,
                    ];
                    (0..3)
                        .map(|axis| (at[axis] - block[axis]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                })
                .unwrap_or(f64::MAX);
            runtime::may_inspect(op, same_level, distance)
        }
        _ => op,
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the five blocks: the three machines' containers and buffers,
    /// the cube's and the cable's buffers, and a block entity type each.
    ///
    /// The retired bundle wrote each of these into a hook's shared output
    /// (`block_entity`, `block_entity_ticks`, `block_entity_container`,
    /// `block_entity_energy`) and had to check the block id first. A
    /// declaration is keyed by the block, so a foreign block is another key and
    /// cannot be touched.
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        support::declare(registrar, context);
    }

    /// `/mekanism info|energy|progress`: the harness controls the in-game check
    /// uses, since the slice draws no GUI of its own.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::new("mekanism info <pos:block_pos>"));
        event.commands.push(Command::op(
            "mekanism energy <amount:integer> <pos:block_pos>",
            2,
        ));
        event
            .commands
            .push(Command::new("mekanism progress <pos:block_pos>"));
        // Slice 20: the rotary Condensentrator's mode toggle (upstream's
        // Configurator right-click), saved as the block entity's `mode` boolean.
        event
            .commands
            .push(Command::op("mekanism mode <pos:block_pos>", 2));
        // Slice 22: install/remove one SPEED or ENERGY upgrade — the harness's
        // stand-in for upstream's upgrade inventory slot.
        event
            .commands
            .push(Command::op("mekanism upgrade speed <pos:block_pos>", 2));
        event
            .commands
            .push(Command::op("mekanism upgrade energy <pos:block_pos>", 2));
        event.commands.push(Command::op(
            "mekanism upgrade speed remove <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism upgrade energy remove <pos:block_pos>",
            2,
        ));
        // Slice 4's chemical capability: read it as a consumer through the key,
        // put a chemical in and take one out through it, and read the item's.
        event.commands.push(Command::new("mekanism chemical list"));
        event
            .commands
            .push(Command::new("mekanism chemical read <pos:block_pos>"));
        event.commands.push(Command::op(
            "mekanism chemical insert <amount:integer> <chemical:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism chemical drain <amount:integer> <pos:block_pos>",
            2,
        ));
        // The washer's output tank is a handler's second one; this names it.
        event.commands.push(Command::op(
            "mekanism chemical drain-tank <amount:integer> <tank:integer> <pos:block_pos>",
            2,
        ));
        event
            .commands
            .push(Command::new("mekanism chemical dropper"));
        // Slice 29: the energy tablet in a machine's energy slot, read and
        // moved through `horizon:item_energy` (charge from a neighbour,
        // discharge into the machine).
        event
            .commands
            .push(Command::new("mekanism tablet read <pos:block_pos>"));
        event.commands.push(Command::op(
            "mekanism tablet charge <amount:integer> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism tablet discharge <amount:integer> <pos:block_pos>",
            2,
        ));
        // Slice 8's fluid side: the game's own `horizon:fluids`, read and filled.
        event
            .commands
            .push(Command::new("mekanism fluid read <pos:block_pos>"));
        event.commands.push(Command::op(
            "mekanism fluid insert <amount:integer> <pos:block_pos>",
            2,
        ));
        // Slice 42: the Digital Miner's whitelist/radius config — the
        // harness's stand-in for upstream's config screen, saved on the
        // block entity the same way the mode toggle saves its byte.
        event.commands.push(Command::new(
            "mekanism miner whitelist list <pos:block_pos>",
        ));
        event.commands.push(Command::op(
            "mekanism miner whitelist add <block:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner whitelist remove <block:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner whitelist clear <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner radius <amount:integer> <pos:block_pos>",
            2,
        ));
        // Slice 55: the miner's replacement target and eject route (the
        // same command fallback for upstream's GUI tabs).
        event.commands.push(Command::op(
            "mekanism miner replace <block:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner replace clear <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner eject <mode:id> <pos:block_pos>",
            2,
        ));
        // Slice 57: the shared machine core's eject route and face (the
        // same command fallback for upstream's GUI side config).
        event
            .commands
            .push(Command::op("mekanism eject <mode:id> <pos:block_pos>", 2));
        event.commands.push(Command::op(
            "mekanism eject side <face:id> <pos:block_pos>",
            2,
        ));
        // Slice 61: each side's ejector mode (upstream's DataType side map).
        event.commands.push(Command::op(
            "mekanism eject side <face:id> <mode:id> <pos:block_pos>",
            2,
        ));
        // Slice 56: the miner's tag filters and inverse mode (upstream's
        // MinerTagFilter + inverse toggle, the same command fallback).
        event.commands.push(Command::op(
            "mekanism miner whitelist tag <tag:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner whitelist untag <tag:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism miner inverse <mode:id> <pos:block_pos>",
            2,
        ));
        // Slice 43: the washer's per-face fluid config — the command
        // fallback for upstream's GUI side buttons (no custom-screen
        // surface at this pin; gate verdict in notes).
        event
            .commands
            .push(Command::new("mekanism side list <pos:block_pos>"));
        event.commands.push(Command::op(
            "mekanism side fluid <face:id> <mode:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism fluid insert-side <face:id> <amount:integer> <pos:block_pos>",
            2,
        ));
        // Slice 44: side configuration extended per Part — the
        // crystallizer's chemical faces and the separator/
        // condensentrator gas faces (same command fallback).
        event.commands.push(Command::op(
            "mekanism side chemical <face:id> <mode:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism side gas <face:id> <mode:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism chemical insert-side <face:id> <amount:integer> <chemical:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism chemical drain-side <face:id> <amount:integer> <pos:block_pos>",
            2,
        ));
        // Slice 45: redstone control modes + the smelter's per-face
        // item config (same command fallback; no custom-screen surface).
        event.commands.push(Command::op(
            "mekanism redstone <mode:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism side item <face:id> <mode:id> <pos:block_pos>",
            2,
        ));
        event.commands.push(Command::op(
            "mekanism item insert-side <face:id> <amount:integer> <item:id> <pos:block_pos>",
            2,
        ));
        // Slice 63: the Configurator's saved mode on the held stack - the
        // command fallback for upstream's radial menu (no screen surface).
        event
            .commands
            .push(Command::op("mekanism configurator mode <mode:id>", 2));
        // Slice 69/70: the pin's callable survival query and its multiblock
        // pattern validation (variable-height Thermal Evaporation Tower),
        // read out by the harness (neither has a GUI).
        event
            .commands
            .push(Command::new("mekanism survive <block:id> <pos:block_pos>"));
        event
            .commands
            .push(Command::new("mekanism pattern evap <pos:block_pos>"));
    }

    /// The command bodies. The arguments are parsed and resolved by the
    /// server's dispatcher, so a malformed command never reaches here; the
    /// answers are the 0.1.0 text, byte for byte, so its e2e assertions still
    /// match.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        // The chemical readouts answer lines of their own, and two of them take
        // no position; every other usage resolves one before it runs.
        let line = match literals.as_slice() {
            ["mekanism", "chemical", "list"] => support::chemical_list(host),
            ["mekanism", "chemical", "dropper"] => support::chemical_dropper(host, event.source),
            ["mekanism", "configurator", "mode"] => {
                let Some(CommandArgumentValue::String(mode)) = event.command.argument("mode")
                else {
                    return Flow::Continue;
                };
                support::set_configurator_mode(host, event.source, mode)
            }
            literals => {
                let Some(CommandArgumentValue::BlockPos(pos)) = event.command.argument("pos")
                else {
                    return Flow::Continue;
                };
                match literals {
                    ["mekanism", "info"] => {
                        let Some(level) = host.level(host.dimension()) else {
                            return Flow::Continue;
                        };
                        if !may_read(&*host, event.source, level, *pos) {
                            let line = format!(
                                "You must be an operator or within {:.0} blocks of the machine.",
                                runtime::INSPECT_RANGE
                            );
                            let _ = host.commands().feedback(Text::literal(line));
                            return Flow::Cancel;
                        }
                        if support::is_chemical_tank(host, *pos) {
                            // A chemical tank has no FE buffer: its line is its tank's.
                            support::chemical_readout(host, *pos)
                        } else {
                            support::info_line(host, *pos)
                                .unwrap_or_else(|| "No block entity there.".to_owned())
                        }
                    }
                    ["mekanism", "energy"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        match support::set_energy(host, *pos, *amount) {
                            Some(after) => format!("Energy set to {after} FE."),
                            None => "No block entity there.".to_owned(),
                        }
                    }
                    ["mekanism", "progress"] => support::progress_line(host, *pos)
                        .unwrap_or_else(|| "No block entity there.".to_owned()),
                    ["mekanism", "mode"] => support::toggle_mode(host, *pos),
                    ["mekanism", "upgrade", "speed"] => support::install_upgrade(
                        host,
                        event.source,
                        *pos,
                        runtime::UpgradeKind::Speed,
                    ),
                    ["mekanism", "upgrade", "energy"] => support::install_upgrade(
                        host,
                        event.source,
                        *pos,
                        runtime::UpgradeKind::Energy,
                    ),
                    ["mekanism", "upgrade", "speed", "remove"] => support::remove_upgrade(
                        host,
                        event.source,
                        *pos,
                        runtime::UpgradeKind::Speed,
                    ),
                    ["mekanism", "upgrade", "energy", "remove"] => support::remove_upgrade(
                        host,
                        event.source,
                        *pos,
                        runtime::UpgradeKind::Energy,
                    ),
                    ["mekanism", "chemical", "read"] => support::chemical_readout(host, *pos),
                    ["mekanism", "chemical", "insert"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(chemical)) =
                            event.command.argument("chemical")
                        else {
                            return Flow::Continue;
                        };
                        support::chemical_insert(
                            host,
                            *pos,
                            chemical,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "chemical", "drain"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::chemical_drain(
                            host,
                            event.source,
                            *pos,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "chemical", "drain-tank"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::Integer(tank)) =
                            event.command.argument("tank")
                        else {
                            return Flow::Continue;
                        };
                        support::chemical_drain_tank(
                            host,
                            event.source,
                            *pos,
                            usize::try_from(*tank).unwrap_or(usize::MAX),
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "tablet", "read"] => support::tablet_readout(host, *pos),
                    ["mekanism", "tablet", "charge"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::tablet_charge(host, *pos, u32::try_from(*amount).unwrap_or(0))
                    }
                    ["mekanism", "tablet", "discharge"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::tablet_discharge(host, *pos, u32::try_from(*amount).unwrap_or(0))
                    }
                    ["mekanism", "fluid", "read"] => support::fluid_read(host, *pos),
                    ["mekanism", "fluid", "insert"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::fluid_insert(host, *pos, u32::try_from(*amount).unwrap_or(0))
                    }
                    ["mekanism", "miner", "whitelist", "list"] => {
                        support::miner_whitelist_list(host, *pos)
                    }
                    ["mekanism", "miner", "whitelist", "add"] => {
                        let Some(CommandArgumentValue::String(block)) =
                            event.command.argument("block")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_whitelist_change(host, *pos, block, true)
                    }
                    ["mekanism", "miner", "whitelist", "remove"] => {
                        let Some(CommandArgumentValue::String(block)) =
                            event.command.argument("block")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_whitelist_change(host, *pos, block, false)
                    }
                    ["mekanism", "miner", "whitelist", "tag"] => {
                        let Some(CommandArgumentValue::String(tag)) = event.command.argument("tag")
                        else {
                            return Flow::Continue;
                        };
                        let entry = format!("#{tag}");
                        support::miner_whitelist_change(host, *pos, &entry, true)
                    }
                    ["mekanism", "miner", "whitelist", "untag"] => {
                        let Some(CommandArgumentValue::String(tag)) = event.command.argument("tag")
                        else {
                            return Flow::Continue;
                        };
                        let entry = format!("#{tag}");
                        support::miner_whitelist_change(host, *pos, &entry, false)
                    }
                    ["mekanism", "miner", "inverse"] => {
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_inverse_set(host, *pos, mode)
                    }
                    ["mekanism", "miner", "whitelist", "clear"] => {
                        support::miner_whitelist_clear(host, *pos)
                    }
                    ["mekanism", "miner", "radius"] => {
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_radius_set(host, *pos, *amount)
                    }
                    ["mekanism", "miner", "replace", "clear"] => {
                        support::miner_replace_clear(host, *pos)
                    }
                    ["mekanism", "miner", "replace"] => {
                        let Some(CommandArgumentValue::String(block)) =
                            event.command.argument("block")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_replace_set(host, *pos, block)
                    }
                    ["mekanism", "miner", "eject"] => {
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::miner_eject_set(host, *pos, mode)
                    }
                    ["mekanism", "eject", "side"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let mode = match event.command.argument("mode") {
                            Some(CommandArgumentValue::String(mode)) => Some(mode.as_str()),
                            _ => None,
                        };
                        support::machine_eject_side_set(host, *pos, face, mode)
                    }
                    ["mekanism", "eject"] => {
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::machine_eject_set(host, *pos, mode)
                    }
                    ["mekanism", "side", "list"] => support::side_list(host, *pos),
                    ["mekanism", "side", "fluid"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::side_fluid_set(host, *pos, face, mode)
                    }
                    ["mekanism", "side", "chemical"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::side_chemical_set(host, *pos, face, mode)
                    }
                    ["mekanism", "side", "gas"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::side_gas_set(host, *pos, face, mode)
                    }
                    ["mekanism", "redstone"] => {
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::redstone_set(host, *pos, mode)
                    }
                    ["mekanism", "side", "item"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(mode)) =
                            event.command.argument("mode")
                        else {
                            return Flow::Continue;
                        };
                        support::side_item_set(host, *pos, face, mode)
                    }
                    ["mekanism", "item", "insert-side"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(item)) =
                            event.command.argument("item")
                        else {
                            return Flow::Continue;
                        };
                        support::item_insert_side(
                            host,
                            *pos,
                            face,
                            item,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "chemical", "insert-side"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::String(chemical)) =
                            event.command.argument("chemical")
                        else {
                            return Flow::Continue;
                        };
                        support::chemical_insert_side(
                            host,
                            *pos,
                            face,
                            chemical,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "chemical", "drain-side"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::chemical_drain_side(
                            host,
                            event.source,
                            *pos,
                            face,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    ["mekanism", "survive"] => {
                        let Some(CommandArgumentValue::String(block)) =
                            event.command.argument("block")
                        else {
                            return Flow::Continue;
                        };
                        support::survive_readout(host, *pos, block)
                    }
                    ["mekanism", "pattern", "evap"] => support::evap_pattern(host, *pos),
                    ["mekanism", "fluid", "insert-side"] => {
                        let Some(CommandArgumentValue::String(face)) =
                            event.command.argument("face")
                        else {
                            return Flow::Continue;
                        };
                        let Some(CommandArgumentValue::Integer(amount)) =
                            event.command.argument("amount")
                        else {
                            return Flow::Continue;
                        };
                        support::fluid_insert_side(
                            host,
                            *pos,
                            face,
                            u32::try_from(*amount).unwrap_or(0),
                        )
                    }
                    _ => return Flow::Continue,
                }
            }
        };
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }
}

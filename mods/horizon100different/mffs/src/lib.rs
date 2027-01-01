//! Horizon port of Modular Force Field System (`mffs`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon host glue lives in `game.rs`, `items.rs`, `machines.rs`, and here.

pub mod rules;
mod game;
mod items;
mod machines;

use game::{lock, tell};
use mod_api::*;
use rules::{
    FieldPermission, FrequencyGrid, InterdictionAction, MachineKind, ProjectorMode, ProjectorState,
    SAFE_FIELD_POINT_CAP,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Shared runtime state across Hooks and Parts.
#[derive(Default)]
pub struct State {
    pub grid: Mutex<FrequencyGrid>,
    pub machines: Mutex<machines::MachineStore>,
    pub tick_counter: AtomicU64,
}

#[derive(Default)]
pub struct Mffs {
    s: Arc<State>,
}

const COMMANDS: &[&str] = &[
    "mffs status",
    "mffs calc <mode:id> <scale:integer>",
    "mffs freq random",
    "mffs config",
];

fn run_command_parts(
    state: &State,
    _host: &mut dyn ServerHost,
    words: &[&str],
    mode_arg: Option<&str>,
    scale_arg: Option<i32>,
) -> Option<String> {
    if words.first().copied() != Some("mffs") {
        return None;
    }
    match words.get(1).copied() {
        Some("status") | None => {
            let (devices, active, fields) = lock(&state.grid).summary();
            Some(format!(
                "[MFFS] devices={devices} active={active} projected_field_blocks={fields}"
            ))
        }
        Some("calc") => {
            let mode_str = mode_arg.unwrap_or("cube");
            let mode_bare = mode_str.strip_prefix("minecraft:").unwrap_or(mode_str);
            let scale = scale_arg.unwrap_or(4).clamp(1, 32);
            let Some(mode) = ProjectorMode::parse(mode_bare) else {
                return Some(format!(
                    "[MFFS] Unknown projector mode '{mode_str}'. Expected cube/sphere/tube/pyramid/cylinder/custom."
                ));
            };
            let p = ProjectorState {
                mode,
                scale,
                positive_scale: [scale, scale, scale],
                negative_scale: [scale, scale, scale],
                ..ProjectorState::default()
            };
            let pts = p.calculate_field_positions([0, 0, 0], SAFE_FIELD_POINT_CAP);
            let cost = p.fortron_cost(pts.len());
            let amp = ProjectorState::amplifier(pts.len());
            Some(format!(
                "[MFFS] mode={} scale={} blocks={} amplifier={:.0} fortron_cost={} mB/cycle speed={} blocks/t",
                mode.as_str(),
                scale,
                pts.len(),
                amp,
                cost,
                p.projection_speed()
            ))
        }
        Some("freq") if words.get(2).copied() == Some("random") => {
            let seed = state.tick_counter.fetch_add(1, Ordering::Relaxed).wrapping_add(0x4D46_4653);
            let freq = rules::generate_frequency(seed);
            Some(format!("[MFFS] Generated frequency: #{freq}"))
        }
        Some("config") => {
            let cfg = lock(&state.grid).config.clone();
            Some(format!(
                "[MFFS] fe_per_fortron={} fortron_per_tick={} speed_bonus={} catalyst_mult={:.1}x burn_time={} max_custom_scale={}",
                cfg.coercion_fe_per_fortron,
                cfg.coercion_fortron_per_tick,
                cfg.coercion_fortron_per_tick_speed_module,
                cfg.catalyst_multiplier,
                cfg.catalyst_burn_time,
                cfg.max_custom_mode_scale
            ))
        }
        Some(other) => Some(format!(
            "[MFFS] Unknown subcommand '{other}'. Try: status, calc, freq random, config"
        )),
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    let mode_arg = match command.argument("mode") {
        Some(CommandArgumentValue::String(s)) => Some(s.as_str()),
        _ => None,
    };
    let scale_arg = match command.argument("scale") {
        Some(CommandArgumentValue::Integer(n)) => Some(*n),
        _ => None,
    };
    run_command_parts(state, host, &words, mode_arg, scale_arg)
}

#[mod_api::horizon_mod]
impl Hooks for Mffs {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.s;

        // Register each machine BlockEntityType and attach ONLY r.block_entity_part (BlockEntityPart: BlockPart).
        let be_coercion = r
            .block_entity_type("coercion_deriver")
            .blocks(&["mffs:coercion_deriver"])
            .build();
        let be_capacitor = r
            .block_entity_type("fortron_capacitor")
            .blocks(&["mffs:fortron_capacitor"])
            .build();
        let be_projector = r
            .block_entity_type("projector")
            .blocks(&["mffs:projector"])
            .build();
        let be_biometric = r
            .block_entity_type("biometric_identifier")
            .blocks(&["mffs:biometric_identifier"])
            .build();
        let be_interdiction = r
            .block_entity_type("interdiction_matrix")
            .blocks(&["mffs:interdiction_matrix"])
            .build();

        let _ = r.block_entity_part(&be_coercion, machines::CoercionDeriverPart(s.clone()));
        let _ = r.block_entity_part(&be_capacitor, machines::FortronCapacitorPart(s.clone()));
        let _ = r.block_entity_part(&be_projector, machines::ProjectorPart(s.clone()));
        let _ = r.block_entity_part(&be_biometric, machines::BiometricIdentifierPart(s.clone()));
        let _ = r.block_entity_part(&be_interdiction, machines::InterdictionMatrixPart(s.clone()));

        // Force Field block has no block entity -> attach BlockPart directly.
        let ff_key = r.block_key("mffs:force_field");
        r.block_part(ff_key, machines::ForceFieldPart(s.clone()));

        // Interactive cards and custom mode items.
        let freq_key = r.item_key("mffs:frequency_card");
        r.item_part(freq_key, items::FrequencyCardPart(s.clone()));
        let id_key = r.item_key("mffs:id_card");
        r.item_part(id_key, items::IdCardPart);
        let remote_key = r.item_key("mffs:remote_controller");
        r.item_part(remote_key, items::RemoteControllerPart(s.clone()));
        let custom_key = r.item_key("mffs:custom_mode");
        r.item_part(custom_key, items::CustomModePart);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;

        // Protect non-MFFS blocks if an Interdiction Matrix enforces BLOCK_ACCESS.
        let block_id = host
            .level(dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        if MachineKind::from_block_id(block_id).is_none()
            && !machines::check_player_permission(&self.s, host, dim, pos, click.player, FieldPermission::UseBlocks)
        {
            tell(host, click.player, "[MFFS] Access denied by Interdiction Matrix.");
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        if let Some(player) = host.players().acting_player()
            && !machines::check_player_permission(&self.s, host, &dim, pos, player.uuid(), FieldPermission::PlaceBlocks)
        {
            tell(host, player.uuid(), "[MFFS] Block breaking denied by Interdiction Matrix.");
            return Flow::Cancel;
        }
        let block_id = host
            .level(&dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        if block_id == "mffs:projector" {
            machines::clear_projector_field(&self.s, host, &dim, pos);
        }
        if MachineKind::from_block_id(block_id).is_some() {
            lock(&self.s.grid).remove_device(&dim, pos);
            lock(&self.s.machines).remove(&dim, pos);
        }
        Flow::Continue
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let Some(placer) = event.placer else {
            return Flow::Continue;
        };
        let Some(uuid) = host
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.entity() == placer)
            .map(PlayerRef::uuid)
        else {
            return Flow::Continue;
        };
        let dim = host.dimension();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if !machines::check_player_permission(&self.s, host, dim, pos, uuid, FieldPermission::PlaceBlocks) {
            tell(host, uuid, "[MFFS] Block placement denied by Interdiction Matrix.");
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn explosion_detonate(&self, _host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        let dim = event.dimension;
        let grid = lock(&self.s.grid);
        if grid.fields.is_empty() {
            return;
        }
        event.blocks.retain(|p| !grid.is_protected_field(dim, *p));
    }

    fn finalize_spawn(&self, _host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        let pos = [
            event.pos[0].floor() as i32,
            event.pos[1].floor() as i32,
            event.pos[2].floor() as i32,
        ];
        if lock(&self.s.grid).is_block_spawn_prevented(event.dimension, pos) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let tick = self.s.tick_counter.fetch_add(1, Ordering::Relaxed);
        if tick % 10 != 0 {
            return;
        }
        // Periodic Interdiction Matrix player scan (matches MFFS getTicks() % 10 == 0).
        let matrices: Vec<(String, rules::Pos, rules::InterdictionState)> = lock(&self.s.grid)
            .interdictions
            .iter()
            .filter(|(_, s)| s.active)
            .map(|((d, p), s)| (d.clone(), *p, s.clone()))
            .collect();
        if matrices.is_empty() {
            return;
        }
        let players: Vec<(u128, bool, [i32; 3], String)> = host
            .players()
            .server_players()
            .into_iter()
            .filter_map(|p| {
                let pos_f = p.entity().position(&*host)?;
                let pos = [
                    pos_f[0].floor() as i32,
                    pos_f[1].floor() as i32,
                    pos_f[2].floor() as i32,
                ];
                let creative = p.is_creative(&*host) == Some(true);
                let dim = host.dimension().to_string();
                Some((p.uuid(), creative, pos, dim))
            })
            .collect();
        let cfg = lock(&self.s.grid).config.clone();
        for (dim, mpos, istate) in matrices {
            for (uuid, creative, ppos, pdim) in &players {
                if pdim != &dim {
                    continue;
                }
                let bypass_def = machines::check_player_permission(
                    &self.s,
                    host,
                    &dim,
                    *ppos,
                    *uuid,
                    FieldPermission::BypassDefense,
                );
                let bypass_conf = machines::check_player_permission(
                    &self.s,
                    host,
                    &dim,
                    *ppos,
                    *uuid,
                    FieldPermission::BypassConfiscation,
                );
                match istate.evaluate_player(
                    mpos,
                    *ppos,
                    bypass_def,
                    bypass_conf,
                    *creative,
                    &cfg,
                ) {
                    InterdictionAction::Warn => {
                        tell(host, *uuid, "[MFFS] WARNING: You are entering a protected Interdiction zone!");
                    }
                    InterdictionAction::ShockAndKill => {
                        tell(host, *uuid, "[MFFS] Security violation! Lethal interdiction active.");
                        if let Some(p) = host.player(*uuid) {
                            let _ = p.entity().hurt(host, "mffs:field_shock", 20.0, None, None);
                        }
                    }
                    InterdictionAction::Confiscate => {
                        tell(host, *uuid, "[MFFS] Unauthorized items detected by Interdiction Matrix.");
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("mffs", Box::new(Mffs::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_inst = Mffs::default();

            let status = run_command_parts(&mod_inst.s, &mut host, &["mffs", "status"], None, None).unwrap();
            assert!(status.contains("devices=0"));
            assert!(status.contains("projected_field_blocks=0"));

            let calc = run_command_parts(&mod_inst.s, &mut host, &["mffs", "calc"], Some("cube"), Some(2)).unwrap();
            assert!(calc.contains("blocks=98"));
            assert!(calc.contains("mode=cube"));

            let cfg = run_command_parts(&mod_inst.s, &mut host, &["mffs", "config"], None, None).unwrap();
            assert!(cfg.contains("fe_per_fortron=400"));

            let freq = run_command_parts(&mod_inst.s, &mut host, &["mffs", "freq", "random"], None, None).unwrap();
            assert!(freq.contains('#'));
        });
    }

    #[test]
    fn explosion_and_spawn_hooks_protect_mffs_state() {
        let entries = vec![ModEntry::new("mffs", Box::new(Mffs::default()))];
        testing::with_mods(entries.into(), || {
            let m = Mffs::default();
            {
                let mut g = lock(&m.s.grid);
                g.fields.insert(
                    ("minecraft:overworld".into(), [1, 64, 1]),
                    rules::ProjectedFieldMeta {
                        dimension: "minecraft:overworld".into(),
                        projector_pos: [0, 64, 0],
                        frequency: 9,
                        shock_damage: 2.0,
                        glow: false,
                        reinforced: true,
                    },
                );
                assert!(g.is_protected_field("minecraft:overworld", [1, 64, 1]));
                assert!(!g.is_protected_field("minecraft:overworld", [2, 64, 2]));
            }
            let mut im = rules::InterdictionState::default();
            im.active = true;
            im.modules.add(rules::ModuleType::Scale, 8);
            im.modules.add(rules::ModuleType::AntiSpawn, 1);
            lock(&m.s.grid)
                .interdictions
                .insert(("minecraft:overworld".into(), [0, 64, 0]), im);
            assert!(lock(&m.s.grid).is_block_spawn_prevented("minecraft:overworld", [4, 64, 4]));
            assert!(!lock(&m.s.grid).is_block_spawn_prevented("minecraft:overworld", [20, 64, 20]));
        });
    }
}

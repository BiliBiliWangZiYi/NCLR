//! Horizon port of Oritech-Sable Compat (`oritechsablecompat`).
//!
//! Pure domain rules, constants, math, and state machines live in `rules.rs`
//! (zero Horizon types); Horizon host glue lives here and in `game.rs`.

pub mod rules;
mod game;

use std::sync::Mutex;

use mod_api::*;
use rules::{
    Aabb, BlockPos, CompatRegistry, NukePrimePlan, Pose3d, SubLevelPlot, Vec3,
    compute_keyframe_sound_params, plan_nuke_prime, target_energy_needed,
};

/// Registered Horizon commands exposed by `oritechsablecompat`.
pub const COMMANDS: [&str; 9] = [
    "oritechsablecompat status",
    "oritechsablecompat plot add <id:id> <min_x:integer> <min_y:integer> <min_z:integer> <max_x:integer> <max_y:integer> <max_z:integer> <dx:integer> <dy:integer> <dz:integer>",
    "oritechsablecompat plot remove <id:id>",
    "oritechsablecompat plot list",
    "oritechsablecompat plot clear",
    "oritechsablecompat project <x:number> <y:number> <z:number>",
    "oritechsablecompat laser_energy <base:integer> <hardness:number> <exponent:number> <efficiency:number> <fast:boolean>",
    "oritechsablecompat sound_params <dist:number> <speed:number> <base_vol:number> <base_pitch:number> <vol_mult:number>",
    "oritechsablecompat nuke_plan <x:integer> <y:integer> <z:integer> <boring:boolean>",
];

#[derive(Default)]
struct CompatState {
    registry: CompatRegistry,
    /// Guard against recursive sound re-projection.
    reprojecting_sound: bool,
    /// Guard against recursive explosion re-projection.
    reprojecting_explosion: bool,
    /// Last projected sound position recorded by `play_level_sound_at_position`.
    last_projected_sound: Option<(String, [f64; 3])>,
    /// Last projected explosion position recorded by `explosion_start`.
    last_projected_explosion: Option<(String, [f64; 3])>,
}

struct ReentryGuard<'a> {
    state: &'a Mutex<CompatState>,
    sound: bool,
}

impl Drop for ReentryGuard<'_> {
    fn drop(&mut self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.sound {
            st.reprojecting_sound = false;
        } else {
            st.reprojecting_explosion = false;
        }
    }
}

/// Oritech-Sable Compat Horizon native mod entry point.
#[derive(Default)]
pub struct Oritechsablecompat {
    state: Mutex<CompatState>,
}

impl Oritechsablecompat {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, CompatState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn execute_command(&self, cmd: &CommandInvocation) -> Option<String> {
        let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&rules::MOD_ID) {
            return None;
        }

        let mut st = self.lock_state();

        let msg = match words.as_slice() {
            ["oritechsablecompat", "status"] => {
                st.registry.counters.commands_run += 1;
                let c = st.registry.counters;
                format!(
                    "oritechsablecompat active: plots={} cmds={} sounds={}/{} explosions={}/{}",
                    st.registry.len(),
                    c.commands_run,
                    c.sounds_projected,
                    c.sounds_checked,
                    c.explosions_projected,
                    c.explosions_checked
                )
            }
            ["oritechsablecompat", "plot", "add"] => {
                let Some(id) = game::arg_str(cmd, "id") else {
                    return Some("missing <id:id> argument".to_owned());
                };
                if !rules::is_valid_id(&id) {
                    return Some(format!("invalid plot id: {id}"));
                }
                let (Some(min_x), Some(min_y), Some(min_z)) = (
                    game::arg_i32(cmd, "min_x"),
                    game::arg_i32(cmd, "min_y"),
                    game::arg_i32(cmd, "min_z"),
                ) else {
                    return Some("invalid plot min bounds".to_owned());
                };
                let (Some(max_x), Some(max_y), Some(max_z)) = (
                    game::arg_i32(cmd, "max_x"),
                    game::arg_i32(cmd, "max_y"),
                    game::arg_i32(cmd, "max_z"),
                ) else {
                    return Some("invalid plot max bounds".to_owned());
                };
                let (Some(dx), Some(dy), Some(dz)) = (
                    game::arg_i32(cmd, "dx"),
                    game::arg_i32(cmd, "dy"),
                    game::arg_i32(cmd, "dz"),
                ) else {
                    return Some("invalid plot offset".to_owned());
                };
                st.registry.counters.commands_run += 1;
                let lo = Vec3::new(
                    min_x.min(max_x) as f64,
                    min_y.min(max_y) as f64,
                    min_z.min(max_z) as f64,
                );
                let hi = Vec3::new(
                    min_x.max(max_x) as f64,
                    min_y.max(max_y) as f64,
                    min_z.max(max_z) as f64,
                );
                let plot = SubLevelPlot {
                    id: id.clone(),
                    bounds: Aabb::new(lo, hi),
                    pose: Pose3d::translation(dx as f64, dy as f64, dz as f64),
                };
                st.registry.register(plot);
                format!(
                    "plot added {id} bounds=({:.0},{:.0},{:.0})..({:.0},{:.0},{:.0}) offset=({dx},{dy},{dz})",
                    lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
                )
            }
            ["oritechsablecompat", "plot", "remove"] => {
                let Some(id) = game::arg_str(cmd, "id") else {
                    return Some("missing <id:id> argument".to_owned());
                };
                st.registry.counters.commands_run += 1;
                if st.registry.remove(&id).is_some() {
                    format!("plot removed {id}")
                } else {
                    format!("plot not found {id}")
                }
            }
            ["oritechsablecompat", "plot", "list"] => {
                st.registry.counters.commands_run += 1;
                if st.registry.is_empty() {
                    "plots: none".to_owned()
                } else {
                    let names: Vec<&str> = st.registry.iter().map(|p| p.id.as_str()).collect();
                    format!("plots ({}): {}", names.len(), names.join(", "))
                }
            }
            ["oritechsablecompat", "plot", "clear"] => {
                st.registry.counters.commands_run += 1;
                let n = st.registry.clear();
                st.last_projected_sound = None;
                st.last_projected_explosion = None;
                format!("plots cleared: {n}")
            }
            ["oritechsablecompat", "project"] => {
                let (Some(x), Some(y), Some(z)) = (
                    game::arg_f64(cmd, "x"),
                    game::arg_f64(cmd, "y"),
                    game::arg_f64(cmd, "z"),
                ) else {
                    return Some("invalid coordinates".to_owned());
                };
                st.registry.counters.commands_run += 1;
                let local = Vec3::new(x, y, z);
                match st.registry.project_out(local) {
                    Some((id, world)) => {
                        format!(
                            "projected via {id}: ({:.2}, {:.2}, {:.2})",
                            world.x, world.y, world.z
                        )
                    }
                    None => format!("world space (no plot): ({x:.2}, {y:.2}, {z:.2})"),
                }
            }
            ["oritechsablecompat", "laser_energy"] => {
                let (Some(base), Some(hardness), Some(exponent), Some(efficiency), Some(fast)) = (
                    game::arg_i32(cmd, "base"),
                    game::arg_f64(cmd, "hardness"),
                    game::arg_f64(cmd, "exponent"),
                    game::arg_f64(cmd, "efficiency"),
                    game::arg_bool(cmd, "fast"),
                ) else {
                    return Some("invalid laser_energy arguments".to_owned());
                };
                st.registry.counters.commands_run += 1;
                let energy = target_energy_needed(
                    base,
                    hardness as f32,
                    exponent,
                    efficiency as f32,
                    fast,
                );
                format!("laser_energy={energy} fast={fast}")
            }
            ["oritechsablecompat", "sound_params"] => {
                let (Some(dist), Some(speed), Some(base_vol), Some(base_pitch), Some(vol_mult)) = (
                    game::arg_f64(cmd, "dist"),
                    game::arg_f64(cmd, "speed"),
                    game::arg_f64(cmd, "base_vol"),
                    game::arg_f64(cmd, "base_pitch"),
                    game::arg_f64(cmd, "vol_mult"),
                ) else {
                    return Some("invalid sound_params arguments".to_owned());
                };
                st.registry.counters.commands_run += 1;
                match compute_keyframe_sound_params(
                    Vec3::ZERO,
                    Vec3::new(dist, 0.0, 0.0),
                    None,
                    speed as f32,
                    base_vol as f32,
                    base_pitch as f32,
                    vol_mult,
                    0.0,
                    0.0,
                ) {
                    Some(p) => format!(
                        "sound_params atten={:.3} vol={:.3} pitch={:.3}",
                        p.attenuation, p.volume, p.pitch
                    ),
                    None => format!("sound_params muted (dist={dist:.2} > 25.0)"),
                }
            }
            ["oritechsablecompat", "nuke_plan"] => {
                let (Some(x), Some(y), Some(z), Some(boring)) = (
                    game::arg_i32(cmd, "x"),
                    game::arg_i32(cmd, "y"),
                    game::arg_i32(cmd, "z"),
                    game::arg_bool(cmd, "boring"),
                ) else {
                    return Some("invalid nuke_plan arguments".to_owned());
                };
                st.registry.counters.commands_run += 1;
                let local = BlockPos::new(x, y, z);
                let pose = st
                    .registry
                    .containing(local.center())
                    .map(|p| p.pose)
                    .unwrap_or(Pose3d::IDENTITY);
                match plan_nuke_prime(boring, local, pose) {
                    NukePrimePlan::BoringNuke {
                        explode_world_pos,
                        power,
                        fire,
                        sound_id,
                        ..
                    } => format!(
                        "nuke_plan boring pos=({:.1},{:.1},{:.1}) power={power:.1} fire={fire} sound={sound_id}",
                        explode_world_pos.x, explode_world_pos.y, explode_world_pos.z
                    ),
                    NukePrimePlan::ReactorExplosion {
                        local_place_pos,
                        block_id,
                        sound_id,
                    } => format!(
                        "nuke_plan reactor block={block_id} at=({},{},{}) sound={sound_id}",
                        local_place_pos.x, local_place_pos.y, local_place_pos.z
                    ),
                }
            }
            _ => return None,
        };

        Some(msg)
    }
}

#[mod_api::horizon_mod]
impl Hooks for Oritechsablecompat {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Upstream oritechsablecompat registers zero blocks, items, or entities.
    }

    fn server_starting(&self, _host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        // Mirrors OritechSableCompatMod#onServerStarting.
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
        match self.execute_command(event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn play_level_sound_at_position(
        &self,
        host: HostSide,
        event: &mut PlayLevelSoundAtPositionEvent<'_>,
    ) -> Flow {
        let projected = {
            let mut st = self.lock_state();
            if st.reprojecting_sound {
                return Flow::Continue;
            }
            st.registry.counters.sounds_checked += 1;
            let pos = Vec3::new(event.position[0], event.position[1], event.position[2]);
            let Some(plot) = st.registry.containing(pos) else {
                return Flow::Continue;
            };
            if plot.pose.is_identity_translation() {
                return Flow::Continue;
            }
            let world = plot.pose.transform_position(pos);
            let plot_id = plot.id.clone();
            st.registry.counters.sounds_projected += 1;
            st.last_projected_sound = Some((plot_id, [world.x, world.y, world.z]));
            st.reprojecting_sound = matches!(host, HostSide::Server(_));
            [world.x, world.y, world.z]
        };

        // On the authoritative server we can cancel the unprojected sound and
        // replay it at the projected world position via LevelRef::play_sound.
        // On the client side, PlayLevelSoundAtPositionEvent::position is
        // immutable and LevelRef::play_sound is server-only (see STATUS.json["gaps"]).
        if let HostSide::Server(server_host) = host {
            let _guard = ReentryGuard {
                state: &self.state,
                sound: true,
            };
            let sound_id = event.sound.to_string();
            let source = *event.source;
            let replayed = event.level.play_sound(
                server_host,
                &sound_id,
                projected,
                source,
                event.volume,
                event.pitch,
            );
            if replayed {
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn explosion_prime(&self, _host: &mut dyn ServerHost, event: &mut ExplosionPrimeEvent) {
        let mut st = self.lock_state();
        let pos = Vec3::new(event.center[0], event.center[1], event.center[2]);
        let Some(plot) = st.registry.containing(pos) else {
            return;
        };
        if plot.pose.is_identity_translation() {
            return;
        }
        let world = plot.pose.transform_position(pos);
        let plot_id = plot.id.clone();
        st.last_projected_explosion = Some((plot_id, [world.x, world.y, world.z]));
    }

    fn explosion_start(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionStartEvent<'_>,
    ) -> Flow {
        let projected = {
            let mut st = self.lock_state();
            if st.reprojecting_explosion {
                return Flow::Continue;
            }
            st.registry.counters.explosions_checked += 1;
            let center = Vec3::new(
                event.explosion.center[0],
                event.explosion.center[1],
                event.explosion.center[2],
            );
            let Some(plot) = st.registry.containing(center) else {
                return Flow::Continue;
            };
            if plot.pose.is_identity_translation() {
                return Flow::Continue;
            }
            let world = plot.pose.transform_position(center);
            let plot_id = plot.id.clone();
            st.registry.counters.explosions_projected += 1;
            st.last_projected_explosion = Some((plot_id, [world.x, world.y, world.z]));
            st.reprojecting_explosion = true;
            Some([world.x, world.y, world.z])
        };

        let Some(world_center) = projected else {
            return Flow::Continue;
        };

        let _guard = ReentryGuard {
            state: &self.state,
            sound: false,
        };
        let interaction = game::to_explosion_interaction(event.explosion.interaction);
        let exploded = host.level(event.explosion.dimension).is_some_and(|level| {
            level
                .explode(
                    host,
                    None,
                    world_center,
                    event.explosion.radius,
                    event.explosion.fire,
                    interaction,
                    ExplosionSettings::default(),
                )
                .is_ok()
        });

        if exploded {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn invoke(mod_impl: &Oritechsablecompat, host: &mut FakeHost, literals: &[&str], args: Vec<CommandArgument>) -> String {
        let cmd = CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let mut ev = RunModCommandEvent {
            source: &source,
            command: &cmd,
            cancelled: false,
        };
        let before = host.commands.feedback.len();
        let flow = mod_impl.run_mod_command(host, &mut ev);
        assert!(matches!(flow, Flow::Cancel));
        assert_eq!(host.commands.feedback.len(), before + 1);
        format!("{:?}", host.commands.feedback.last().unwrap())
    }

    #[test]
    fn registers_all_commands_on_fake_host() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut ev = RegisterCommandsEvent {
                commands: &mut commands,
            };
            let m = Oritechsablecompat::default();
            m.register_commands(&mut host, &mut ev);
            assert_eq!(commands.len(), COMMANDS.len());
            assert!(rules::is_valid_id("oritechsablecompat"));
        });
    }

    #[test]
    fn plot_lifecycle_and_projection_commands() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Oritechsablecompat::default();

            let s0 = invoke(&m, &mut host, &["oritechsablecompat", "status"], vec![]);
            assert!(s0.contains("plots=0"));

            let add = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "add"],
                vec![
                    CommandArgument::new("id".into(), CommandArgumentValue::String("osc:ship_a".into())),
                    CommandArgument::new("min_x".into(), CommandArgumentValue::Integer(1000)),
                    CommandArgument::new("min_y".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("min_z".into(), CommandArgumentValue::Integer(1000)),
                    CommandArgument::new("max_x".into(), CommandArgumentValue::Integer(1100)),
                    CommandArgument::new("max_y".into(), CommandArgumentValue::Integer(100)),
                    CommandArgument::new("max_z".into(), CommandArgumentValue::Integer(1100)),
                    CommandArgument::new("dx".into(), CommandArgumentValue::Integer(-900)),
                    CommandArgument::new("dy".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("dz".into(), CommandArgumentValue::Integer(-950)),
                ],
            );
            assert!(add.contains("osc:ship_a"));

            let proj = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "project"],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Number(1020.5)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Number(64.0)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Number(1050.0)),
                ],
            );
            assert!(proj.contains("120.50"));
            assert!(proj.contains("74.00"));
            assert!(proj.contains("100.00"));

            let list = invoke(&m, &mut host, &["oritechsablecompat", "plot", "list"], vec![]);
            assert!(list.contains("osc:ship_a"));

            let rm = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "remove"],
                vec![CommandArgument::new("id".into(), CommandArgumentValue::String("osc:ship_a".into()))],
            );
            assert!(rm.contains("removed"));

            let cleared = invoke(&m, &mut host, &["oritechsablecompat", "plot", "clear"], vec![]);
            assert!(cleared.contains("plots cleared: 0"));
        });
    }

    #[test]
    fn formula_commands_return_upstream_values() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Oritechsablecompat::default();

            let le = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "laser_energy"],
                vec![
                    CommandArgument::new("base".into(), CommandArgumentValue::Integer(1000)),
                    CommandArgument::new("hardness".into(), CommandArgumentValue::Number(2.0)),
                    CommandArgument::new("exponent".into(), CommandArgumentValue::Number(2.0)),
                    CommandArgument::new("efficiency".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("fast".into(), CommandArgumentValue::Boolean(true)),
                ],
            );
            assert!(le.contains("laser_energy=500"));

            let sp = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "sound_params"],
                vec![
                    CommandArgument::new("dist".into(), CommandArgumentValue::Number(8.0)),
                    CommandArgument::new("speed".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("base_vol".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("base_pitch".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("vol_mult".into(), CommandArgumentValue::Number(1.0)),
                ],
            );
            assert!(sp.contains("atten=0.500"));
            assert!(sp.contains("vol=0.250"));

            let muted = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "sound_params"],
                vec![
                    CommandArgument::new("dist".into(), CommandArgumentValue::Number(30.0)),
                    CommandArgument::new("speed".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("base_vol".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("base_pitch".into(), CommandArgumentValue::Number(1.0)),
                    CommandArgument::new("vol_mult".into(), CommandArgumentValue::Number(1.0)),
                ],
            );
            assert!(muted.contains("muted"));

            let np = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "nuke_plan"],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(20)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(30)),
                    CommandArgument::new("boring".into(), CommandArgumentValue::Boolean(true)),
                ],
            );
            assert!(np.contains("boring"));
            assert!(np.contains("power=3.0"));
        });
    }

    #[test]
    fn sound_and_explosion_hooks_detect_registered_plots() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _world =
                mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let m = Oritechsablecompat::default();

            m.lock_state().registry.register(SubLevelPlot {
                id: "osc:deck".into(),
                bounds: Aabb::new(Vec3::new(500.0, 0.0, 500.0), Vec3::new(600.0, 100.0, 600.0)),
                pose: Pose3d::translation(-400.0, 20.0, -450.0),
            });

            // Sound inside plot is counted, projected, cancelled, and replayed at world pos on server.
            let mut sound_id = Identifier::parse("minecraft:block.stone.hit").unwrap();
            let mut source = SoundSource::Blocks;
            let mut sev = PlayLevelSoundAtPositionEvent {
                level: host.level.level(),
                position: [510.0, 50.0, 520.0],
                sound: &mut sound_id,
                source: &mut source,
                volume: 1.0,
                pitch: 1.0,
                original_volume: 1.0,
                original_pitch: 1.0,
                cancelled: false,
            };
            let flow = m.play_level_sound_at_position(HostSide::Server(&mut host), &mut sev);
            assert!(matches!(flow, Flow::Cancel));
            assert_eq!(host.sounds.len(), 1);
            assert_eq!(host.sounds[0].sound, "minecraft:block.stone.hit");
            assert_eq!(host.sounds[0].at, [110.0, 70.0, 70.0]);

            {
                let st = m.lock_state();
                assert_eq!(st.registry.counters.sounds_checked, 1);
                assert_eq!(st.registry.counters.sounds_projected, 1);
                assert_eq!(
                    st.last_projected_sound,
                    Some(("osc:deck".to_owned(), [110.0, 70.0, 70.0]))
                );
                assert!(!st.reprojecting_sound);
            }

            // Recursion guard passes through re-emitted sounds untouched.
            m.lock_state().reprojecting_sound = true;
            let mut sev_re = PlayLevelSoundAtPositionEvent {
                level: host.level.level(),
                position: [510.0, 50.0, 520.0],
                sound: &mut sound_id,
                source: &mut source,
                volume: 1.0,
                pitch: 1.0,
                original_volume: 1.0,
                original_pitch: 1.0,
                cancelled: false,
            };
            assert!(matches!(
                m.play_level_sound_at_position(HostSide::Server(&mut host), &mut sev_re),
                Flow::Continue
            ));
            m.lock_state().reprojecting_sound = false;
            assert_eq!(host.sounds.len(), 1);

            // Sound outside plot continues untouched.
            let mut sev_out = PlayLevelSoundAtPositionEvent {
                level: host.level.level(),
                position: [0.0, 64.0, 0.0],
                sound: &mut sound_id,
                source: &mut source,
                volume: 1.0,
                pitch: 1.0,
                original_volume: 1.0,
                original_pitch: 1.0,
                cancelled: false,
            };
            assert!(matches!(
                m.play_level_sound_at_position(HostSide::Server(&mut host), &mut sev_out),
                Flow::Continue
            ));
            assert_eq!(host.sounds.len(), 1);

            // Explosion outside plot continues untouched.
            let outside: ExplosionStart<'_> = mod_api::__private::built::ExplosionStart {
                dimension: "minecraft:overworld",
                center: [0.0, 64.0, 0.0],
                radius: 4.0,
                fire: false,
                interaction: BlockInteraction::Destroy,
                damage_type: "minecraft:explosion",
                source: None,
                owner: None,
            }
            .into();
            let mut e_out = ExplosionStartEvent {
                explosion: &outside,
                cancelled: false,
            };
            assert!(matches!(m.explosion_start(&mut host, &mut e_out), Flow::Continue));
            assert_eq!(m.lock_state().registry.counters.explosions_projected, 0);

            // Explosion inside plot records projected world center and dispatches level.explode.
            // Note: Horizon 0342a42's FakeHost does not implement BackendMut::level_explode,
            // so we also verify ReentryGuard resets cleanly across the FakeHost unwind.
            let inside: ExplosionStart<'_> = mod_api::__private::built::ExplosionStart {
                dimension: "minecraft:overworld",
                center: [505.0, 10.0, 515.0],
                radius: 3.0,
                fire: true,
                interaction: BlockInteraction::DestroyWithDecay,
                damage_type: "minecraft:explosion",
                source: None,
                owner: None,
            }
            .into();
            let mut e_in = ExplosionStartEvent {
                explosion: &inside,
                cancelled: false,
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                m.explosion_start(&mut host, &mut e_in)
            }));
            if let Err(payload) = result {
                let msg = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("");
                assert!(
                    msg.contains("level_explode"),
                    "unexpected panic in explosion_start: {msg}"
                );
            }
            let st = m.lock_state();
            assert_eq!(st.registry.counters.explosions_projected, 1);
            assert_eq!(
                st.last_projected_explosion,
                Some(("osc:deck".to_owned(), [105.0, 30.0, 65.0]))
            );
            assert!(!st.reprojecting_explosion);
        });
    }

    #[test]
    fn id_argument_variant_and_edge_cases() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Oritechsablecompat::default();

            // Unknown subcommand returns Flow::Continue and does not bump commands_run.
            let bad_cmd = CommandInvocation::new(
                vec!["oritechsablecompat".into(), "bogus".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let source = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let mut bad_ev = RunModCommandEvent {
                source: &source,
                command: &bad_cmd,
                cancelled: false,
            };
            assert!(matches!(m.run_mod_command(&mut host, &mut bad_ev), Flow::Continue));
            assert_eq!(m.lock_state().registry.counters.commands_run, 0);

            // plot list when empty.
            let empty_list = invoke(&m, &mut host, &["oritechsablecompat", "plot", "list"], vec![]);
            assert!(empty_list.contains("plots: none"));

            // Invalid plot ID is rejected without registering.
            let bad_id = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "add"],
                vec![
                    CommandArgument::new("id".into(), CommandArgumentValue::String("Bad ID!".into())),
                    CommandArgument::new("min_x".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("min_y".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("min_z".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("max_x".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("max_y".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("max_z".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("dx".into(), CommandArgumentValue::Integer(5)),
                    CommandArgument::new("dy".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("dz".into(), CommandArgumentValue::Integer(0)),
                ],
            );
            assert!(bad_id.contains("invalid plot id"));
            assert!(m.lock_state().registry.is_empty());

            // CommandArgumentValue::Id works for both add and remove, and reversed bounds normalize.
            let ident = Identifier::parse("osc:id_ship").unwrap();
            let add_id = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "add"],
                vec![
                    CommandArgument::new("id".into(), CommandArgumentValue::Id(ident.clone())),
                    CommandArgument::new("min_x".into(), CommandArgumentValue::Integer(200)),
                    CommandArgument::new("min_y".into(), CommandArgumentValue::Integer(10)),
                    CommandArgument::new("min_z".into(), CommandArgumentValue::Integer(300)),
                    CommandArgument::new("max_x".into(), CommandArgumentValue::Integer(100)),
                    CommandArgument::new("max_y".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("max_z".into(), CommandArgumentValue::Integer(200)),
                    CommandArgument::new("dx".into(), CommandArgumentValue::Integer(-50)),
                    CommandArgument::new("dy".into(), CommandArgumentValue::Integer(5)),
                    CommandArgument::new("dz".into(), CommandArgumentValue::Integer(-100)),
                ],
            );
            assert!(add_id.contains("osc:id_ship"));
            assert!(add_id.contains("(100,0,200)..(200,10,300)"));

            // Integer literals passed to <x:number> work defensively.
            let proj_int = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "project"],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(150)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(5)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(250)),
                ],
            );
            assert!(proj_int.contains("100.00, 10.00, 150.00"));

            // Reactor nuke_plan includes sound id and block id.
            let reactor = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "nuke_plan"],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(150)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(5)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(250)),
                    CommandArgument::new("boring".into(), CommandArgumentValue::Boolean(false)),
                ],
            );
            assert!(reactor.contains("oritech:reactor_explosion_medium"));
            assert!(reactor.contains("minecraft:entity.tnt.primed"));

            let rm_id = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "remove"],
                vec![CommandArgument::new("id".into(), CommandArgumentValue::Id(ident))],
            );
            assert!(rm_id.contains("plot removed osc:id_ship"));

            let rm_miss = invoke(
                &m,
                &mut host,
                &["oritechsablecompat", "plot", "remove"],
                vec![CommandArgument::new("id".into(), CommandArgumentValue::String("osc:nope".into()))],
            );
            assert!(rm_miss.contains("plot not found osc:nope"));
        });
    }

    #[test]
    fn identity_plot_and_client_sound_behave_safely() {
        let entries = vec![ModEntry::new(
            "oritechsablecompat",
            Box::new(Oritechsablecompat::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _world =
                mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let m = Oritechsablecompat::default();

            m.lock_state().registry.register(SubLevelPlot {
                id: "osc:identity".into(),
                bounds: Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(50.0, 50.0, 50.0)),
                pose: Pose3d::IDENTITY,
            });
            m.lock_state().registry.register(SubLevelPlot {
                id: "osc:moved".into(),
                bounds: Aabb::new(Vec3::new(100.0, 0.0, 100.0), Vec3::new(150.0, 50.0, 150.0)),
                pose: Pose3d::translation(10.0, 20.0, 30.0),
            });

            // Identity plot skips sound replay and explosion_prime recording.
            let mut sound_id = Identifier::parse("minecraft:block.stone.hit").unwrap();
            let mut source = SoundSource::Blocks;
            let mut sev_id = PlayLevelSoundAtPositionEvent {
                level: host.level.level(),
                position: [5.0, 5.0, 5.0],
                sound: &mut sound_id,
                source: &mut source,
                volume: 1.0,
                pitch: 1.0,
                original_volume: 1.0,
                original_pitch: 1.0,
                cancelled: false,
            };
            assert!(matches!(
                m.play_level_sound_at_position(HostSide::Server(&mut host), &mut sev_id),
                Flow::Continue
            ));
            assert_eq!(host.sounds.len(), 0);
            assert_eq!(m.lock_state().registry.counters.sounds_projected, 0);

            let mut ep_id = ExplosionPrimeEvent {
                center: [5.0, 5.0, 5.0],
                radius: 4.0,
            };
            m.explosion_prime(&mut host, &mut ep_id);
            assert_eq!(m.lock_state().last_projected_explosion, None);

            // Moved plot records explosion_prime projection.
            let mut ep_mv = ExplosionPrimeEvent {
                center: [105.0, 5.0, 110.0],
                radius: 4.0,
            };
            m.explosion_prime(&mut host, &mut ep_mv);
            assert_eq!(
                m.lock_state().last_projected_explosion,
                Some(("osc:moved".to_owned(), [115.0, 25.0, 140.0]))
            );

            // Client-side sound inside moved plot records projection and continues safely.
            let mut sev_client = PlayLevelSoundAtPositionEvent {
                level: host.level.level(),
                position: [110.0, 10.0, 120.0],
                sound: &mut sound_id,
                source: &mut source,
                volume: 1.0,
                pitch: 1.0,
                original_volume: 1.0,
                original_pitch: 1.0,
                cancelled: false,
            };
            assert!(matches!(
                m.play_level_sound_at_position(HostSide::Client(&mut host), &mut sev_client),
                Flow::Continue
            ));
            assert_eq!(host.sounds.len(), 0);
            let st = m.lock_state();
            assert_eq!(st.registry.counters.sounds_projected, 1);
            assert_eq!(
                st.last_projected_sound,
                Some(("osc:moved".to_owned(), [120.0, 30.0, 150.0]))
            );
            assert!(!st.reprojecting_sound);
        });
    }
}

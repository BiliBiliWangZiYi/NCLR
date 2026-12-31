//! Horizon port of Mystical Automation (`mysticalautomation`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Machine block entity, container, energy, menu, and screen glue live in `machines.rs`.

pub mod rules;
mod game;
mod machines;
mod optional_data;

use machines::{FARMER_RECIPE_TYPE, MachineMenuPart, MachinePart, Machines};
use mod_api::*;
use rules::{MachineConfig, MachineKind};
use std::sync::Arc;

const COMMANDS: [&str; 5] = [
    "mysticalautomation status",
    "mysticalautomation recipes",
    "mysticalautomation machines",
    "mysticalautomation config",
    "mysticalautomation info <machine:word>",
];

#[derive(Default)]
pub struct Mysticalautomation {
    machines: Arc<Machines>,
}

impl Mysticalautomation {
    fn apply_config(&self, mod_id: &str, file: &str, text: &str) {
        if mod_id == rules::MOD_ID && file == MachineConfig::FILE_NAME {
            self.machines.set_config(MachineConfig::parse_toml(text));
        }
    }

    fn handle_command(
        &self,
        host: &dyn ServerHost,
        cmd: &str,
    ) -> Option<String> {
        let trimmed = cmd.trim().trim_start_matches('/');
        let args = trimmed.strip_prefix("mysticalautomation")?.trim();
        let mut parts = args.split_whitespace();
        let sub = parts.next().unwrap_or("status");
        match sub {
            "status" => {
                let (total, vanilla) = self.machines.farmer_recipe_summary(host);
                let (has_ma, has_madd) = self.machines.optional_deps();
                Some(format!(
                    "Mystical Automation: {} machines registered, {} farmer recipes loaded ({} vanilla-ready), deps: ma={has_ma}, madd={has_madd}",
                    MachineKind::ALL.len(),
                    total,
                    vanilla
                ))
            }
            "recipes" => {
                let (total, vanilla) = self.machines.farmer_recipe_summary(host);
                let mut seeds: Vec<String> = self
                    .machines
                    .farmer_recipes(host)
                    .iter()
                    .filter_map(|r| r.seeds.first().cloned())
                    .filter(|s| s.starts_with("minecraft:"))
                    .collect();
                seeds.sort();
                seeds.dedup();
                Some(format!(
                    "Farmer recipes: {total} total ({vanilla} vanilla): {}",
                    if seeds.is_empty() {
                        "none".to_string()
                    } else {
                        seeds.join(", ")
                    }
                ))
            }
            "machines" => {
                let cfg = self.machines.config();
                let list: Vec<String> = MachineKind::ALL
                    .iter()
                    .map(|k| {
                        let state = if cfg.is_enabled(*k) { "on" } else { "off" };
                        format!(
                            "{} ({}t, {} FE/t, {})",
                            k.path(),
                            k.base_operation_time(),
                            k.base_fuel_usage(),
                            state
                        )
                    })
                    .collect();
                Some(format!("Machines: {}", list.join(", ")))
            }
            "config" => Some(self.machines.config().summary()),
            "info" => {
                let Some(name) = parts.next() else {
                    return Some("Usage: /mysticalautomation info <machine>".to_string());
                };
                let Some(kind) = MachineKind::parse(name) else {
                    return Some(format!("Unknown machine: {name}"));
                };
                let enabled = self.machines.is_enabled(kind);
                Some(format!(
                    "{}: enabled={enabled}, op_time={}t, usage={} FE/t, cap={} FE, slots={}, fuel_slot={}, outputs={:?}, upgrade_slot={}",
                    kind.id(),
                    kind.base_operation_time(),
                    kind.base_fuel_usage(),
                    kind.fuel_capacity(rules::UpgradeTier::None),
                    kind.slot_count(),
                    kind.fuel_slot(),
                    kind.output_slots(),
                    kind.upgrade_slot()
                ))
            }
            _ => Some("Usage: /mysticalautomation <status|recipes|machines|config|info <machine>>".to_string()),
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mysticalautomation {
    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let has_ma = ctx.mods().get("mysticalagriculture").is_some();
        let has_madd = ctx.mods().get("mysticalagradditions").is_some();
        self.machines.set_optional_deps(has_ma, has_madd);

        r.register_recipe_type(FARMER_RECIPE_TYPE);
        r.register_raw_recipe_serializer(FARMER_RECIPE_TYPE, FARMER_RECIPE_TYPE);

        for kind in MachineKind::ALL {
            let block_id = kind.id();
            let be_key = r.block_entity_type(kind.path()).blocks(&[block_id]).build();
            let _ = r.block_entity_part(
                &be_key,
                MachinePart {
                    kind,
                    state: self.machines.clone(),
                },
            );

            let block_key = r.block_key(block_id);
            r.block_container(&block_key, machines::container(kind));
            r.block_energy(&block_key, machines::energy_buffer());
            r.menu_part(block_id, MachineMenuPart { kind });
        }
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let (has_ma, has_madd) = self.machines.optional_deps();
        event
            .files
            .extend(machines::optional_data_pack_files(has_ma, has_madd));
    }

    fn register_configs(&self, _side: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(
            Config::new(
                rules::MOD_ID,
                ConfigKind::Common,
                &MachineConfig::default_toml(),
            )
            .file(MachineConfig::FILE_NAME),
        );
    }

    fn config_loading(&self, _side: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.apply_config(&event.config.mod_id, &event.config.file, &event.config.text);
    }

    fn config_reloading(&self, _side: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.apply_config(&event.config.mod_id, &event.config.file, &event.config.text);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let mut tokens = event.command.literals.clone();
        for arg in &event.command.arguments {
            if let CommandArgumentValue::String(s) = &arg.value {
                tokens.push(s.clone());
            }
        }
        let cmd_line = tokens.join(" ");
        let Some(msg) = self.handle_command(host, &cmd_line) else {
            return Flow::Continue;
        };
        let _ = host.commands().feedback(Text::literal(msg));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_seven_machines_on_fake_host() {
        let entries = vec![ModEntry::new(
            "mysticalautomation",
            Box::new(Mysticalautomation::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            let mod_ref = Mysticalautomation::default();
            // Verify command tree registration.
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            mod_ref.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMANDS.len());

            let machines_msg = mod_ref.handle_command(&host, "mysticalautomation machines");
            for kind in MachineKind::ALL {
                assert!(
                    machines_msg.as_deref().is_some_and(|s| s.contains(kind.path())),
                    "missing machine {} in {machines_msg:?}",
                    kind.path()
                );
            }
            let usage_msg = mod_ref.handle_command(&host, "mysticalautomation unknown");
            assert!(
                usage_msg.as_deref().is_some_and(|s| s.contains("Usage:")),
                "unexpected usage output: {usage_msg:?}"
            );
            let cfg_msg = mod_ref.handle_command(&host, "mysticalautomation config");
            assert!(
                cfg_msg.as_deref().is_some_and(|s| s.contains("farmer=on")),
                "unexpected config output: {cfg_msg:?}"
            );
            let info_msg = mod_ref.handle_command(&host, "mysticalautomation info farmer");
            assert!(
                info_msg.as_deref().is_some_and(|s| s.contains("op_time=800t")),
                "unexpected info output: {info_msg:?}"
            );
            let bad_info = mod_ref.handle_command(&host, "mysticalautomation info bogus");
            assert!(
                bad_info.as_deref().is_some_and(|s| s.contains("Unknown machine")),
                "unexpected unknown machine output: {bad_info:?}"
            );
            assert_eq!(mod_ref.handle_command(&host, "say hi"), None);
        });
    }

    #[test]
    fn optional_recipes_gate_on_dependencies_and_parse_as_json() {
        let none = machines::optional_data_pack_files(false, false);
        assert!(none.is_empty());

        let ma_only = machines::optional_data_pack_files(true, false);
        assert_eq!(ma_only.len(), 13);

        let both = machines::optional_data_pack_files(true, true);
        assert_eq!(both.len(), 14);
        let mut expected_keys = rules::optional_recipe_keys(true, true);
        let mut actual_keys: Vec<&str> = both.iter().map(|(k, _)| k.as_str()).collect();
        expected_keys.sort();
        actual_keys.sort();
        assert_eq!(actual_keys, expected_keys);

        for (key, bytes) in &both {
            assert!(!key.ends_with(".json"), "overlay key must omit .json: {key}");
            let parsed: serde_json::Value =
                serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("bad JSON in {key}: {e}"));
            assert!(parsed.get("type").is_some(), "missing type in {key}");
        }
    }

    #[test]
    fn config_hooks_register_and_apply_machine_flags() {
        let m = Mysticalautomation::default();
        let mut fake = FakeHost::new();
        let mut configs = Vec::new();
        let mut ev = RegisterConfigsEvent {
            configs: &mut configs,
        };
        m.register_configs(HostSide::Server(&mut fake), &mut ev);
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].mod_id, rules::MOD_ID);
        assert_eq!(configs[0].file, MachineConfig::FILE_NAME);
        assert!(m.machines.is_enabled(MachineKind::Farmer));

        let mut loaded = MachineConfig::default();
        loaded.set_enabled(MachineKind::Farmer, false);
        loaded.farmer_dynamic_mystical_agriculture_recipes = false;
        m.apply_config(rules::MOD_ID, MachineConfig::FILE_NAME, &loaded.to_toml());
        assert!(!m.machines.is_enabled(MachineKind::Farmer));
        assert!(!m.machines.config().farmer_dynamic_mystical_agriculture_recipes);
        assert!(m.machines.is_enabled(MachineKind::Infuser));
        let info = m.handle_command(&fake, "mysticalautomation info farmer");
        assert!(info.as_deref().is_some_and(|s| s.contains("enabled=false")));

        let mut reload_cfg = MachineConfig::default();
        reload_cfg.set_enabled(MachineKind::Farmer, true);
        m.apply_config(
            rules::MOD_ID,
            MachineConfig::FILE_NAME,
            &reload_cfg.to_toml(),
        );
        assert!(m.machines.is_enabled(MachineKind::Farmer));
        // Wrong file / mod_id ignored.
        m.apply_config("other_mod", MachineConfig::FILE_NAME, &loaded.to_toml());
        assert!(m.machines.is_enabled(MachineKind::Farmer));
    }

    #[test]
    fn energy_nbt_helpers_read_legacy_and_write_upstream_key() {
        let mut nbt = Compound::new();
        nbt.insert("energy".into(), Tag::Int(1234));
        assert_eq!(game::read_energy_nbt(&nbt), 1234);

        game::write_energy_nbt(&mut nbt, 5678);
        assert_eq!(game::read_energy_nbt(&nbt), 5678);
        assert_eq!(game::nbt_int(&nbt, "Energy"), 5678);

        assert_eq!(game::nbt_int_or(&nbt, "LastScanIndex", -1), -1);
    }

    #[test]
    fn data_pack_files_respects_optional_deps() {
        let m = Mysticalautomation::default();
        let mut host = FakeHost::new();
        let mut files = Vec::new();
        m.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert!(files.is_empty());

        m.machines.set_optional_deps(true, false);
        m.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert_eq!(files.len(), 13);

        files.clear();
        m.machines.set_optional_deps(true, true);
        m.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert_eq!(files.len(), 14);
    }

    #[test]
    fn commands_use_valid_typed_placeholders() {
        for cmd in COMMANDS {
            for tok in cmd.split_whitespace() {
                if tok.starts_with('<') || tok.starts_with('[') {
                    assert!(
                        tok.starts_with('<') && tok.ends_with('>') && tok.contains(':'),
                        "invalid COMMANDS placeholder {tok} in `{cmd}`"
                    );
                }
            }
        }
    }

    #[test]
    fn containers_and_energy_buffers_match_machine_specs() {
        for kind in MachineKind::ALL {
            let c = machines::container(kind);
            assert_eq!(c.slots, kind.slot_count());
            assert_eq!(c.outputs, kind.output_slots());
            assert_eq!(c.menu.as_deref(), Some(kind.id()));
            // Down face exposes outputs; upgrade slot is never exposed to hoppers.
            assert_eq!(c.faces[0], kind.output_slots());
            for face in &c.faces {
                assert!(!face.contains(&kind.upgrade_slot()));
            }
            let screen = machines::machine_screen(kind);
            assert_eq!(screen.slots.len(), kind.slot_count());
            assert!(screen.slots.iter().all(Option::is_some));
        }

        let buf = machines::energy_buffer();
        assert_eq!(buf.capacity, rules::BASE_FUEL_CAPACITY);
        assert_eq!(buf.max_insert, rules::MAX_ENERGY_RECEIVE);
        assert_eq!(buf.max_extract, 0);
        assert!(buf.insert_faces.iter().all(|&b| b));
    }

    #[test]
    fn farmer_recipe_parser_handles_single_and_array_soil() {
        let host = FakeHost::new();
        let wheat = serde_json::json!({
            "type": "mysticalautomation:farmer",
            "seeds": {"item": "minecraft:wheat_seeds"},
            "soil": {"item": "minecraft:farmland"},
            "stages": 7,
            "results": [
                {"item": {"id": "minecraft:wheat", "count": 1}, "chance": 1.0}
            ]
        });
        let parsed = machines::parse_farmer_recipe(&host, &wheat).expect("wheat parses");
        assert_eq!(parsed.stages, 7);
        assert!(parsed.matches("minecraft:wheat_seeds", "minecraft:farmland", None));

        let cane = serde_json::json!({
            "type": "mysticalautomation:farmer",
            "seeds": {"item": "minecraft:sugar_cane"},
            "soil": [{"item": "minecraft:dirt"}, {"item": "minecraft:sand"}],
            "stages": 7,
            "results": [
                {"item": {"id": "minecraft:sugar_cane", "count": 1}, "chance": 1.0}
            ]
        });
        let parsed_cane = machines::parse_farmer_recipe(&host, &cane).expect("cane parses");
        assert!(parsed_cane.matches("minecraft:sugar_cane", "minecraft:dirt", None));
        assert!(parsed_cane.matches("minecraft:sugar_cane", "minecraft:sand", None));
        assert!(!parsed_cane.matches("minecraft:sugar_cane", "minecraft:gravel", None));
    }
}

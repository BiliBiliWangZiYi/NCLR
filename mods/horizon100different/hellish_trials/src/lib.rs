//! Horizon port of Hellish Trials (`hellish_trials`).
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. Standalone clean-room Rust port with zero `[[jar]]` layers.
//! Pure rules live in `rules.rs` (zero Horizon types); 1.21.1 -> 26.4.1 loot normalization lives
//! in `loot_compat.rs`; in-memory block entity NBT normalization lives in `nbt_compat.rs`;
//! Horizon host glue lives here and in `game.rs`.

pub mod game;
pub mod loot_compat;
pub mod nbt_compat;
pub mod rules;

use mod_api::*;
use std::sync::Arc;

/// Native Horizon hook implementation for Hellish Trials.
#[derive(Default)]
pub struct HellishTrials {
    state: Arc<game::RuntimeState>,
}

impl HellishTrials {
    /// Read-only access to the runtime telemetry snapshot.
    pub fn snapshot(&self) -> game::StatusSnapshot {
        self.state.snapshot()
    }
}

#[mod_api::horizon_mod]
impl Hooks for HellishTrials {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in game::COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let is_scan = event.command.literals.len() == 2
            && event.command.literals[0] == rules::MOD_ID
            && event.command.literals[1] == "scan";
        let line = if is_scan {
            game::scan_command(host, &self.state, event.command)
        } else {
            let Some(reply) = game::handle_command(&self.state, event.command) else {
                return Flow::Continue;
            };
            reply
        };
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }

    fn loot_table_load(&self, _ctx: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        if !rules::is_hellish_trials_loot_table(event.id) {
            return;
        }
        let stats = loot_compat::upgrade_loot_table(event.table);
        self.state.on_loot_table_load(stats.changed());
    }

    fn container_loot_filled(&self, _host: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_>) {
        if rules::is_hellish_trials_loot_table(&event.context.table) {
            self.state.on_container_fill();
        }
    }

    fn level_load(&self, _host: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        self.state.on_level_load(event.dimension);
    }

    fn level_unload(&self, _host: &mut dyn ServerHost, event: &mut LevelUnloadEvent<'_>) {
        self.state.on_level_unload(event.dimension);
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        if rules::is_nether_dimension(event.dimension) {
            self.state.queue_chunk(event.dimension, event.chunk);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            game::drain_pending(host, &self.state);
        }
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if let HostSide::Server(server) = host
            && let Some(level) = server.level(event.click.dimension.key().id())
        {
            let _ = game::upgrade_block_entity_at(
                server,
                &self.state,
                level,
                event.click.pos,
                Some("minecraft:vault"),
            );
        }
        Flow::Continue
    }

    fn vault_change_state(&self, host: &mut dyn ServerHost, event: &mut VaultChangeStateEvent<'_>) {
        self.state.on_vault_state_change();
        if let Some(level) = host.level(event.dimension) {
            let _ = game::upgrade_block_entity_at(
                host,
                &self.state,
                level,
                event.pos,
                Some("minecraft:vault"),
            );
        }
    }

    fn vault_loot(&self, _host: &mut dyn ServerHost, _event: &mut VaultLootEvent<'_>) {
        self.state.on_vault_loot();
    }

    fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        if event.reason != SpawnReason::TrialSpawner {
            return Flow::Continue;
        }
        let Some(SpawnSource::Block(spawner_pos)) = event.spawner else {
            return Flow::Continue;
        };
        let pos = [spawner_pos.x, spawner_pos.y, spawner_pos.z];
        let Some(level) = host.level(event.dimension) else {
            return Flow::Continue;
        };
        let Some(be) = host.block_entity(level, pos) else {
            return Flow::Continue;
        };
        let Some(data) = be.data(host) else {
            return Flow::Continue;
        };
        if !nbt_compat::is_hellish_trials_spawner(&data) {
            return Flow::Continue;
        }
        // Queue in-place NBT upgrade for the end of this server tick.
        self.state.queue_position(event.dimension, pos);

        // Apply any legacy `minecraft:generic.*` attribute base values immediately so even the
        // very first spawned mob gets exact Hellish Trials stats before NBT rewrite completes.
        let mut applied = false;
        let attrs = nbt_compat::extract_legacy_attributes(&data, false, event.kind);
        for (modern_id, base) in attrs {
            if let Ok(ident) = Identifier::parse(modern_id)
                && event.edits.set_attribute_base(event.mob, &ident, base).is_ok()
            {
                applied = true;
            }
        }
        if applied {
            self.state.on_spawner_mob_patched();
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn command_info_and_subcommands_produce_expected_output() {
        let state = game::RuntimeState::default();
        state.on_level_load("minecraft:overworld");
        state.on_level_load("minecraft:the_nether");
        state.on_loot_table_load(true);
        state.on_container_fill();
        state.on_spawner_upgraded();
        state.on_vault_upgraded();
        state.on_vault_state_change();
        state.on_vault_loot();
        state.on_spawner_mob_patched();

        let dim = DimensionKey::OVERWORLD;
        let inv = |lits: &[&str]| {
            CommandInvocation::new(
                lits.iter().map(|s| (*s).to_owned()).collect(),
                Vec::new(),
                dim,
                [0.0, 64.0, 0.0],
            )
        };

        let info = game::handle_command(&state, &inv(&["hellish_trials", "info"])).unwrap();
        assert!(info.contains("hellish_trials:nether_trial"));
        assert!(info.contains("spacing=45"));
        assert!(info.contains("separation=25"));
        assert!(info.contains("salt=666888666"));
        assert!(info.contains("templates=47"));
        assert!(info.contains("44 pooled + 3 unref"));

        let status = game::handle_command(&state, &inv(&["hellish_trials", "status"])).unwrap();
        assert!(status.contains("nether_loaded=true"));
        assert!(status.contains("dims=2"));
        assert!(status.contains("loot_seen=1"));
        assert!(status.contains("loot_upgraded=1"));
        assert!(status.contains("fills=1"));
        assert!(status.contains("spawner_upg=1"));
        assert!(status.contains("vault_upg=1"));
        assert!(status.contains("vault_states=1"));
        assert!(status.contains("vault_loots=1"));
        assert!(status.contains("mobs_patched=1"));

        let pools = game::handle_command(&state, &inv(&["hellish_trials", "pools"])).unwrap();
        assert!(pools.contains("[6]"));
        assert!(pools.contains("nether_trial_chambers(29e/80w)"));

        let spawners = game::handle_command(&state, &inv(&["hellish_trials", "spawners"])).unwrap();
        assert!(spawners.contains("[8]"));
        assert!(spawners.contains("wither_skeleton"));
        assert!(spawners.contains("breeze"));
        assert!(spawners.contains("size=2"));
        assert!(spawners.contains("no_drop"));

        let vaults = game::handle_command(&state, &inv(&["hellish_trials", "vaults"])).unwrap();
        assert!(vaults.contains("Nether Trial Key"));
        assert!(vaults.contains("Nether Trial Ominous Key"));

        let loot = game::handle_command(&state, &inv(&["hellish_trials", "loot"])).unwrap();
        assert!(loot.contains("[9]"));
        assert!(loot.contains("nether_trial_vault_ominous"));

        let compat = game::handle_command(&state, &inv(&["hellish_trials", "compat"])).unwrap();
        assert!(compat.contains("dv=3955->26.4.1"));
        assert!(compat.contains("bridged=5/5"));

        // Non-owned command returns None.
        assert!(game::handle_command(&state, &inv(&["other_mod", "info"])).is_none());
    }

    #[test]
    fn command_region_handles_negative_chunks() {
        let state = game::RuntimeState::default();
        let dim = DimensionKey::NETHER;
        let cmd = CommandInvocation::new(
            vec!["hellish_trials".to_owned(), "region".to_owned()],
            vec![
                CommandArgument::new("chunk_x".to_owned(), CommandArgumentValue::Integer(-1)),
                CommandArgument::new("chunk_z".to_owned(), CommandArgumentValue::Integer(45)),
            ],
            dim,
            [0.0, 10.0, 0.0],
        );
        let reply = game::handle_command(&state, &cmd).unwrap();
        assert!(reply.contains("region=(-1,1)"));
        assert!(reply.contains("spacing=45 sep=25 salt=666888666"));
    }

    #[test]
    fn loot_compat_upgrades_1_21_1_spawner_key_and_untyped_pot_counts() {
        let mut table = json!({
            "type": "minecraft:chest",
            "pools": [
                {
                    "rolls": { "min": 1, "max": 2 },
                    "entries": [
                        {
                            "type": "item",
                            "weight": 1,
                            "name": "minecraft:trial_key",
                            "conditions": [
                                { "condition": "minecraft:random_chance", "chance": 0.5 }
                            ],
                            "functions": [
                                {
                                    "function": "minecraft:set_components",
                                    "components": { "minecraft:fire_resistant": {} }
                                },
                                {
                                    "function": "set_name",
                                    "name": [{ "color": "red", "bold": true, "italic": false, "text": "Nether Trial Key" }]
                                },
                                {
                                    "function": "minecraft:set_count",
                                    "count": { "min": 1, "max": 2 }
                                }
                            ]
                        },
                        {
                            "type": "minecraft:item",
                            "name": "minecraft:arrow",
                            "conditions": [],
                            "functions": []
                        }
                    ]
                }
            ]
        });

        let stats = loot_compat::upgrade_loot_table(&mut table);
        assert!(stats.changed());
        assert_eq!(stats.entry_types_qualified, 1);
        assert_eq!(stats.functions_converted, 3);
        assert_eq!(stats.components_upgraded, 1);
        assert_eq!(stats.empty_arrays_removed, 2);
        assert_eq!(stats.providers_typed, 2);
        assert_eq!(stats.names_normalized, 2);

        assert_eq!(table["pools"][0]["rolls"]["type"], "minecraft:uniform");
        let entry0 = &table["pools"][0]["entries"][0];
        assert_eq!(entry0["type"], "minecraft:item");
        assert!(entry0.get("conditions").is_none());
        assert!(entry0.get("functions").is_none());
        assert_eq!(entry0["condition"]["type"], "minecraft:random_chance");
        assert_eq!(entry0["modifier"][0]["type"], "minecraft:set_components");
        assert_eq!(
            entry0["modifier"][0]["components"]["minecraft:damage_resistant"]["types"],
            "#minecraft:is_fire"
        );
        assert!(entry0["modifier"][0]["components"].get("minecraft:fire_resistant").is_none());
        assert_eq!(entry0["modifier"][1]["type"], "minecraft:set_name");
        assert_eq!(entry0["modifier"][1]["target"], "custom_name");
        assert_eq!(entry0["modifier"][1]["name"]["text"], "Nether Trial Key");
        assert_eq!(entry0["modifier"][1]["name"]["color"], "red");
        assert_eq!(entry0["modifier"][2]["count"]["type"], "minecraft:uniform");

        let entry1 = &table["pools"][0]["entries"][1];
        assert!(entry1.get("conditions").is_none());
        assert!(entry1.get("functions").is_none());
    }

    #[test]
    fn loot_compat_wraps_multiple_conditions_and_renames_block_state_property() {
        let mut table = json!({
            "pools": [{
                "rolls": 1,
                "conditions": [
                    { "condition": "minecraft:random_chance", "chance": 0.25 },
                    { "condition": "minecraft:block_state_property", "block": "minecraft:oak_door", "properties": { "half": "lower" } }
                ],
                "entries": [{ "type": "empty" }]
            }]
        });
        let stats = loot_compat::upgrade_loot_table(&mut table);
        assert!(stats.changed());
        let cond = &table["pools"][0]["condition"];
        assert_eq!(cond["type"], "minecraft:all_of");
        assert_eq!(cond["terms"][0]["type"], "minecraft:random_chance");
        assert_eq!(cond["terms"][1]["type"], "minecraft:match_block");
        assert_eq!(cond["terms"][1]["blocks"], "minecraft:oak_door");
        assert_eq!(cond["terms"][1]["state"]["half"], "lower");
        assert_eq!(table["pools"][0]["entries"][0]["type"], "minecraft:empty");
    }

    #[test]
    fn nbt_compat_upgrades_spawner_attributes_equipment_and_enchantments() {
        let mut spawner = Compound::new();
        spawner.insert("id".into(), Tag::String("minecraft:trial_spawner".into()));
        let mut entity = Compound::new();
        entity.insert("id".into(), Tag::String("minecraft:skeleton".into()));
        entity.insert(
            "attributes".into(),
            Tag::List(vec![
                Tag::compound([
                    ("id", Tag::String("minecraft:generic.max_health".into())),
                    ("base", Tag::Double(18.0f64.to_bits())),
                ]),
                Tag::compound([
                    ("id", Tag::String("minecraft:generic.scale".into())),
                    ("base", Tag::Double(1.0f64.to_bits())),
                ]),
            ]),
        );
        let bow = Tag::compound([
            ("id", Tag::String("minecraft:bow".into())),
            ("count", Tag::Int(1)),
            (
                "components",
                Tag::compound([(
                    "minecraft:enchantments",
                    Tag::compound([("levels", Tag::compound([("minecraft:power", Tag::Int(6))]))]),
                )]),
            ),
        ]);
        entity.insert("HandItems".into(), Tag::List(vec![bow, Tag::Compound(Compound::new())]));
        entity.insert(
            "HandDropChances".into(),
            Tag::List(vec![Tag::Float(0.0f32.to_bits()), Tag::Float(0.085f32.to_bits())]),
        );
        let boots = Tag::compound([
            ("id", Tag::String("minecraft:leather_boots".into())),
            ("count", Tag::Int(1)),
        ]);
        entity.insert(
            "ArmorItems".into(),
            Tag::List(vec![
                boots,
                Tag::Compound(Compound::new()),
                Tag::Compound(Compound::new()),
                Tag::Compound(Compound::new()),
            ]),
        );
        entity.insert(
            "ArmorDropChances".into(),
            Tag::List(vec![
                Tag::Float(0.0f32.to_bits()),
                Tag::Float(0.0f32.to_bits()),
                Tag::Float(0.0f32.to_bits()),
                Tag::Float(0.085f32.to_bits()),
            ]),
        );
        let normal_cfg = Tag::compound([
            (
                "loot_tables_to_eject",
                Tag::List(vec![Tag::compound([
                    ("data", Tag::String("hellish_trials:spawners/nether_trial/nether_trial_normal".into())),
                    ("weight", Tag::Int(1)),
                ])]),
            ),
            (
                "spawn_potentials",
                Tag::List(vec![Tag::compound([(
                    "data",
                    Tag::compound([("entity", Tag::Compound(entity))]),
                )])]),
            ),
        ]);
        spawner.insert("normal_config".into(), normal_cfg);

        assert!(nbt_compat::is_hellish_trials_spawner(&spawner));
        let legacy_attrs = nbt_compat::extract_legacy_attributes(&spawner, false, "minecraft:skeleton");
        assert_eq!(legacy_attrs.len(), 2);
        assert_eq!(legacy_attrs[0].0, "minecraft:max_health");

        let stats = nbt_compat::upgrade_trial_spawner_nbt(&mut spawner);
        assert!(stats.changed());
        assert_eq!(stats.attributes_renamed, 2);
        assert_eq!(stats.equipment_migrated, 1);
        assert_eq!(stats.drop_chances_migrated, 1);
        assert_eq!(stats.enchantments_flattened, 1);

        // Idempotent on second run.
        let second = nbt_compat::upgrade_trial_spawner_nbt(&mut spawner);
        assert!(!second.changed());
    }

    #[test]
    fn nbt_compat_upgrades_and_repairs_vault_key_and_ignores_vanilla() {
        let mut vault = Compound::new();
        vault.insert("id".into(), Tag::String("minecraft:vault".into()));
        vault.insert(
            "config".into(),
            Tag::compound([
                ("loot_table", Tag::String("hellish_trials:chests/nether_trial/nether_trial_vault_ominous".into())),
                (
                    "key_item",
                    Tag::compound([
                        ("id", Tag::String("minecraft:ominous_trial_key".into())),
                        ("count", Tag::Int(1)),
                        (
                            "components",
                            Tag::compound([
                                ("minecraft:fire_resistant", Tag::Compound(Compound::new())),
                                (
                                    "minecraft:custom_name",
                                    Tag::String(
                                        r#"{"bold":true,"color":"aqua","italic":false,"text":"Nether Trial Ominous Key"}"#.into(),
                                    ),
                                ),
                            ]),
                        ),
                    ]),
                ),
            ]),
        );

        assert!(nbt_compat::is_hellish_trials_vault(&vault));
        let stats = nbt_compat::upgrade_vault_nbt(&mut vault);
        assert!(stats.changed());
        assert_eq!(stats.components_upgraded, 1);
        assert_eq!(stats.custom_names_converted, 1);
        assert_eq!(stats.canonical_key_repaired, 0);
        // Idempotent on second run.
        assert!(!nbt_compat::upgrade_vault_nbt(&mut vault).changed());

        // If 1.21.1 components were stripped by loader, canonical repair restores them.
        let mut stripped = Compound::new();
        stripped.insert(
            "config".into(),
            Tag::compound([(
                "loot_table",
                Tag::String("hellish_trials:chests/nether_trial/nether_trial_vault_normal".into()),
            )]),
        );
        let repaired = nbt_compat::upgrade_vault_nbt(&mut stripped);
        assert_eq!(repaired.canonical_key_repaired, 1);
        assert!(!nbt_compat::upgrade_vault_nbt(&mut stripped).changed());

        // Vanilla vault is never touched.
        let mut vanilla = Compound::new();
        vanilla.insert(
            "config".into(),
            Tag::compound([(
                "loot_table",
                Tag::String("minecraft:chests/trial_chambers/reward".into()),
            )]),
        );
        assert!(!nbt_compat::is_hellish_trials_vault(&vanilla));
        assert!(!nbt_compat::upgrade_vault_nbt(&mut vanilla).changed());
    }

    #[test]
    fn runtime_state_tracks_level_and_pending_queues() {
        let state = game::RuntimeState::default();
        assert!(!state.snapshot().nether_loaded);
        state.on_level_load("minecraft:the_nether");
        assert!(state.snapshot().nether_loaded);
        state.queue_chunk("minecraft:the_nether", [1, -2]);
        state.queue_chunk("minecraft:the_nether", [1, -2]); // deduplicated
        state.queue_position("minecraft:the_nether", [10, 20, 30]);
        assert_eq!(state.snapshot().pending_chunks, 1);
        assert_eq!(state.snapshot().pending_positions, 1);
        let (chunks, positions) = state.take_pending(4, 4);
        assert_eq!(chunks.len(), 1);
        assert_eq!(positions.len(), 1);
        assert_eq!(state.snapshot().pending_chunks, 0);
        state.on_level_unload("minecraft:the_nether");
        assert!(!state.snapshot().nether_loaded);
    }
}

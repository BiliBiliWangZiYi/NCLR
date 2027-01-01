//! Horizon port of Ars Unification (`ars_unification`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); cross-mod JSON recipe
//! parsing lives in `parser.rs`; Horizon host glue lives in `game.rs` and here.
//!
//! Upstream `ars_unification` has zero blocks, zero items, and zero entities. It:
//! - registers two custom recipe types (`ars_unification:cut`, `ars_unification:press`),
//! - runs 16 cross-mod recipe unification processors over loaded mods' recipes,
//! - maintains adaptive FIFO caches for Crush, Cut, and Flatten/Press glyphs, and
//! - patches Ars Nouveau / Not Enough Glyphs effects via Java Mixins (documented gap
//!   in Horizon 0342a42 because no spell-effect mixin hook exists yet).

pub mod rules;
mod game;
mod parser;

use game::ModState;
use mod_api::*;
use std::sync::Mutex;

#[derive(Default)]
pub struct ArsUnification {
    state: Mutex<ModState>,
}

#[mod_api::horizon_mod]
impl Hooks for ArsUnification {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        r.register_recipe_type("cut");
        r.register_raw_recipe_serializer("cut", rules::CUT_RECIPE_TYPE);
        r.register_recipe_type("press");
        r.register_raw_recipe_serializer("press", rules::PRESS_RECIPE_TYPE);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in game::COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match game::handle_command(host, &self.state, event.command) {
            None => Flow::Continue,
            Some(line) => {
                game::feedback(host, line);
                Flow::Cancel
            }
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        let _ = game::run_unification(host, &self.state);
    }

    fn datapack_sync(&self, _host: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        game::append_synced_recipe_types(event.recipe_types);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut DataPackFilesEvent<'_>,
    ) {
        // Mirrors GenericRecipeCache.onDatapackReload: invalidate caches on pack reload.
        game::on_data_pack_reload(&self.state);
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            game::on_server_tick_end(&self.state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;
    use mod_api::testing::{self, FakeHost};
    use rules::{ProcessorKind, UnificationKind};

    fn run_cmd(mod_inst: &ArsUnification, literals: &[&str], args: Vec<CommandArgument>) -> String {
        let host = FakeHost::new();
        let inv = CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        game::handle_command(&host, &mod_inst.state, &inv).expect("expected mod command response")
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "ars_unification",
            Box::new(ArsUnification::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("ars_unification"));
        });
    }

    #[test]
    fn registers_cut_and_press_recipe_types() {
        let entries = || {
            vec![ModEntry::new(
                "ars_unification",
                Box::new(ArsUnification::default()),
            )]
        };
        testing::with_mods(entries().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&entries())
                .expect("ars_unification register() should succeed with cut and press recipe types");
            let mod_inst = ArsUnification::default();
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            mod_inst.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), game::COMMANDS.len());
        });
    }

    #[test]
    fn datapack_sync_publishes_cut_and_press_types() {
        let mut recipe_types = vec!["minecraft:crafting".to_owned()];
        game::append_synced_recipe_types(&mut recipe_types);
        game::append_synced_recipe_types(&mut recipe_types); // idempotent
        assert_eq!(
            recipe_types,
            vec![
                "minecraft:crafting".to_owned(),
                "ars_unification:cut".to_owned(),
                "ars_unification:press".to_owned(),
            ]
        );
    }

    #[test]
    fn status_and_processors_commands_report_real_counts() {
        let mod_inst = ArsUnification::default();
        let status = run_cmd(&mod_inst, &["ars_unification", "status"], vec![]);
        assert!(status.contains("16 processors"), "unexpected status: {status}");
        assert!(status.contains("13 enabled"), "unexpected status: {status}");
        assert!(status.contains("occultism_tier=1"), "unexpected status: {status}");

        let procs = run_cmd(&mod_inst, &["ars_unification", "processors"], vec![]);
        assert!(procs.contains("integrateddynamics.squeezer [crush] prio=120"));
        assert!(procs.contains("ae2.inscriber.circuit_printing [press] prio=200"));
        assert!(procs.contains("oritech.fragment_forge [crush] prio=-1 (disabled"));
    }

    #[test]
    fn processor_priority_tier_and_exceptions_update_state() {
        let mod_inst = ArsUnification::default();
        let msg = run_cmd(
            &mod_inst,
            &["ars_unification", "processor"],
            vec![
                CommandArgument::new(
                    "key".to_owned(),
                    CommandArgumentValue::String("mekanism.crusher".to_owned()),
                ),
                CommandArgument::new("priority".to_owned(), CommandArgumentValue::Integer(-1)),
            ],
        );
        assert!(
            msg.contains("mekanism.crusher priority set to -1 (disabled)"),
            "got: {msg}"
        );

        let status = run_cmd(&mod_inst, &["ars_unification", "status"], vec![]);
        assert!(
            status.contains("12 enabled"),
            "expected 12 enabled after disabling 1: {status}"
        );

        let bad = run_cmd(
            &mod_inst,
            &["ars_unification", "processor"],
            vec![
                CommandArgument::new(
                    "key".to_owned(),
                    CommandArgumentValue::String("nonexistent.proc".to_owned()),
                ),
                CommandArgument::new("priority".to_owned(), CommandArgumentValue::Integer(50)),
            ],
        );
        assert!(bad.contains("unknown processor"), "got: {bad}");

        let tier_msg = run_cmd(
            &mod_inst,
            &["ars_unification", "tier"],
            vec![CommandArgument::new(
                "tier".to_owned(),
                CommandArgumentValue::Integer(4),
            )],
        );
        assert!(tier_msg.contains("set to 4 (multiplier=4.0x)"), "got: {tier_msg}");

        let exc_msg = run_cmd(
            &mod_inst,
            &["ars_unification", "exclude"],
            vec![CommandArgument::new(
                "pattern".to_owned(),
                CommandArgumentValue::String("mekanism:crushing/diamond.*".to_owned()),
            )],
        );
        assert!(exc_msg.contains("total=1"), "got: {exc_msg}");

        let list_msg = run_cmd(&mod_inst, &["ars_unification", "exceptions"], vec![]);
        assert!(list_msg.contains("mekanism:crushing/diamond.*"), "got: {list_msg}");
    }

    #[test]
    fn preview_unify_recipes_and_lookup_commands() {
        let mod_inst = ArsUnification::default();
        let msg = run_cmd(
            &mod_inst,
            &["ars_unification", "preview"],
            vec![
                CommandArgument::new(
                    "kind".to_owned(),
                    CommandArgumentValue::String("cut".to_owned()),
                ),
                CommandArgument::new("aoe".to_owned(), CommandArgumentValue::Number(1.0)),
                CommandArgument::new("pierce".to_owned(), CommandArgumentValue::Integer(2)),
            ],
        );
        // 4 + 4*1 + 4*2 = 16, focus doubled = 32, radius = 2.0
        assert!(msg.contains("max_items=16"), "got: {msg}");
        assert!(msg.contains("focus_doubled=32"), "got: {msg}");
        assert!(msg.contains("search_radius=2.0"), "got: {msg}");

        let unify_msg = game::run_unification_from_source(
            &mod_inst.state,
            &std::collections::BTreeSet::new(),
            &std::collections::BTreeSet::new(),
            |_| Vec::new(),
            |_| Vec::new(),
        );
        assert!(unify_msg.contains("emitted=0"), "got: {unify_msg}");
        assert!(unify_msg.contains("scanned=0"), "got: {unify_msg}");

        let lookup_miss = run_cmd(
            &mod_inst,
            &["ars_unification", "lookup"],
            vec![
                CommandArgument::new(
                    "kind".to_owned(),
                    CommandArgumentValue::String("cut".to_owned()),
                ),
                CommandArgument::new(
                    "item".to_owned(),
                    CommandArgumentValue::String("minecraft:oak_log".to_owned()),
                ),
            ],
        );
        assert!(lookup_miss.contains("miss (cached"), "got: {lookup_miss}");

        let lookup_cached = run_cmd(
            &mod_inst,
            &["ars_unification", "lookup"],
            vec![
                CommandArgument::new(
                    "kind".to_owned(),
                    CommandArgumentValue::String("cut".to_owned()),
                ),
                CommandArgument::new(
                    "item".to_owned(),
                    CommandArgumentValue::String("minecraft:oak_log".to_owned()),
                ),
            ],
        );
        assert!(lookup_cached.contains("hits=1, misses=1"), "got: {lookup_cached}");

        let recipes_msg = run_cmd(&mod_inst, &["ars_unification", "recipes"], vec![]);
        assert!(recipes_msg.contains("ars_unification recipes: 0"), "got: {recipes_msg}");
    }

    #[test]
    fn cache_clear_and_reload_hook_reset_caches() {
        let mod_inst = ArsUnification::default();
        {
            let mut guard = mod_inst.state.lock().unwrap();
            let _ = guard.cut_cache.lookup("minecraft:oak_log", &[]);
            assert_eq!(guard.cut_cache.len(), 1);
        }
        let mut host = FakeHost::new();
        let mut files = Vec::new();
        let mut ev = DataPackFilesEvent { files: &mut files };
        mod_inst.data_pack_files(&mut host, &mut ev);
        {
            let guard = mod_inst.state.lock().unwrap();
            assert_eq!(guard.cut_cache.len(), 0);
            assert_eq!(guard.reload_count, 1);
        }
        let clear_msg = run_cmd(&mod_inst, &["ars_unification", "cache", "clear"], vec![]);
        assert!(clear_msg.contains("cleared crush, cut and press caches"));
    }

    #[test]
    fn tick_end_advances_cache_congestion_window() {
        let mod_inst = ArsUnification::default();
        {
            let mut guard = mod_inst.state.lock().unwrap();
            for i in 0..9 {
                let _ = guard.cut_cache.lookup(&format!("minecraft:item_{i}"), &[]);
            }
        }
        game::on_server_tick_end(&mod_inst.state);
        let guard = mod_inst.state.lock().unwrap();
        assert_eq!(guard.cut_cache.ticks_above_size(), 1);
    }

    #[test]
    fn end_to_end_unification_pipeline_populates_recipes_and_cache() {
        use std::collections::BTreeSet;
        let mod_inst = ArsUnification::default();
        let loaded: BTreeSet<String> = ["occultism", "mekanism", "farmersdelight", "ae2", "not_enough_glyphs"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let types: BTreeSet<String> = [
            "ars_nouveau:crush",
            "occultism:crushing",
            "mekanism:crushing",
            "farmersdelight:cutting",
            "ae2:inscriber",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        let summary = game::run_unification_from_source(
            &mod_inst.state,
            &loaded,
            &types,
            |rtype| match rtype {
                "ars_nouveau:crush" => vec![(
                    "ars_nouveau:crush/cobble".to_owned(),
                    json!({"input": {"item": "minecraft:cobblestone"}}),
                )],
                "occultism:crushing" => vec![(
                    "occultism:crushing/iron_ore".to_owned(),
                    json!({
                        "ingredient": {"item": "minecraft:iron_ore"},
                        "result": {"id": "minecraft:raw_iron", "count": 1},
                        "min_tier": 1,
                        "max_tier": 4
                    }),
                )],
                "mekanism:crushing" => vec![
                    (
                        "mekanism:crushing/iron_ore".to_owned(),
                        json!({
                            "input": {"item": "minecraft:iron_ore", "count": 1},
                            "output": {"id": "mekanism:dust_iron", "count": 2}
                        }),
                    ),
                    (
                        "mekanism:crushing/cobblestone".to_owned(),
                        json!({
                            "input": {"item": "minecraft:cobblestone", "count": 1},
                            "output": {"id": "minecraft:gravel", "count": 1}
                        }),
                    ),
                ],
                "farmersdelight:cutting" => vec![(
                    "farmersdelight:cutting/oak_log".to_owned(),
                    json!({
                        "ingredients": [{"item": "minecraft:oak_log"}],
                        "result": [
                            {"item": {"id": "minecraft:stripped_oak_log", "count": 1}},
                            {"item": {"id": "farmersdelight:tree_bark", "count": 1}, "chance": 1.0}
                        ]
                    }),
                )],
                "ae2:inscriber" => vec![(
                    "ae2:inscriber/logic_print".to_owned(),
                    json!({
                        "mode": "inscribe",
                        "ingredients": {
                            "top": {"item": "ae2:logic_processor_press"},
                            "middle": {"item": "minecraft:gold_ingot"}
                        },
                        "result": {"id": "ae2:printed_logic_processor", "count": 1}
                    }),
                )],
                _ => Vec::new(),
            },
            |_| Vec::new(),
        );

        assert!(summary.contains("emitted=3"), "got: {summary}");
        assert!(summary.contains("crush=1, cut=1, press=1"), "got: {summary}");
        assert!(summary.contains("skipped_dup=2"), "got: {summary}");

        let hit = run_cmd(
            &mod_inst,
            &["ars_unification", "lookup"],
            vec![
                CommandArgument::new("kind".to_owned(), CommandArgumentValue::String("cut".to_owned())),
                CommandArgument::new("item".to_owned(), CommandArgumentValue::String("minecraft:oak_log".to_owned())),
            ],
        );
        assert!(hit.contains("hit -> ars_unification:cut/farmersdelight/cutting/oak_log"), "got: {hit}");

        let press_hit = run_cmd(
            &mod_inst,
            &["ars_unification", "lookup"],
            vec![
                CommandArgument::new("kind".to_owned(), CommandArgumentValue::String("press".to_owned())),
                CommandArgument::new("item".to_owned(), CommandArgumentValue::String("minecraft:gold_ingot".to_owned())),
            ],
        );
        assert!(press_hit.contains("hit -> ars_unification:press/ae2/inscriber/logic_print"), "got: {press_hit}");
    }

    #[test]
    fn parser_handles_all_upstream_processor_json_shapes() {
        // Occultism with tier bounds & ignore_crushing_multiplier
        let occ = parser::parse_source_recipe(
            ProcessorKind::OccultismCrusher,
            "occultism:crushing/diamond",
            &json!({
                "ingredient": {"item": "minecraft:diamond_ore"},
                "result": {"id": "minecraft:diamond_block", "count": 2},
                "min_tier": 1,
                "max_tier": 4,
                "ignore_crushing_multiplier": true
            }),
        )
        .unwrap();
        assert!(occ.meta.occultism_ignore_multiplier);
        assert_eq!(occ.outputs[0].count, 2);

        // MI Cutting Machine with lubricant ignored fluid
        let mi = parser::parse_source_recipe(
            ProcessorKind::ModernIndustrializationCuttingMachine,
            "modern_industrialization:cutting/iron_rod",
            &json!({
                "item_inputs": [{"item": "minecraft:iron_ingot", "amount": 1}],
                "fluid_inputs": [{"fluid": "modern_industrialization:lubricant", "amount": 10}],
                "item_outputs": [{"item": "modern_industrialization:iron_rod", "amount": 2}]
            }),
        )
        .unwrap();
        assert!(rules::source_recipe_allowed(&rules::Config::default(), &mi));

        // AE2 Inscriber circuit printing vs crush
        let ae2_press = parser::parse_source_recipe(
            ProcessorKind::Ae2InscriberCircuitPrinting,
            "ae2:inscriber/logic_print",
            &json!({
                "mode": "inscribe",
                "ingredients": {
                    "top": {"item": "ae2:logic_processor_press"},
                    "middle": {"item": "minecraft:gold_ingot"}
                },
                "result": {"id": "ae2:printed_logic_processor", "count": 1}
            }),
        )
        .unwrap();
        assert!(rules::source_recipe_allowed(
            &rules::Config::default(),
            &ae2_press
        ));

        // Farmer's Delight cutting board
        let fd = parser::parse_source_recipe(
            ProcessorKind::FarmersDelightCuttingBoard,
            "farmersdelight:cutting/oak_log",
            &json!({
                "ingredients": [{"item": "minecraft:oak_log"}],
                "result": [
                    {"item": {"id": "minecraft:stripped_oak_log", "count": 1}},
                    {"item": {"id": "farmersdelight:tree_bark", "count": 1}, "chance": 0.5}
                ]
            }),
        )
        .unwrap();
        assert_eq!(fd.outputs.len(), 2);
        assert_eq!(fd.outputs[1].chance, 0.5);

        // Mekanism sawmill
        let mek = parser::parse_source_recipe(
            ProcessorKind::MekanismSawmill,
            "mekanism:sawing/oak_log",
            &json!({
                "input": {"item": "minecraft:oak_log", "count": 1},
                "main_output": {"id": "minecraft:oak_planks", "count": 6},
                "secondary_output": {"id": "mekanism:sawdust", "count": 1},
                "secondary_chance": 0.25
            }),
        )
        .unwrap();
        assert_eq!(mek.outputs.len(), 2);
        assert_eq!(mek.outputs[0].count, 6);

        // Integrated Dynamics squeezer rejecting fluid output
        let id_fluid = parser::parse_source_recipe(
            ProcessorKind::IntegratedDynamicsSqueezer,
            "integrateddynamics:squeezer/menril",
            &json!({
                "input_item": {"item": "integrateddynamics:menril_log"},
                "output_items": [{"item": {"id": "integrateddynamics:crystalized_menril_chunk", "count": 2}}],
                "output_fluid": {"id": "integrateddynamics:menril_resin", "amount": 1000}
            }),
        )
        .unwrap();
        assert!(!rules::source_recipe_allowed(
            &rules::Config::default(),
            &id_fluid
        ));

        // Existing target recipe input extractor
        let existing = parser::extract_existing_inputs(&json!({
            "type": "ars_unification:cut",
            "input": [{"item": "minecraft:oak_log"}, {"item": "minecraft:spruce_log"}],
            "outputs": []
        }));
        assert_eq!(existing, vec!["minecraft:oak_log", "minecraft:spruce_log"]);
        assert_eq!(UnificationKind::Cut.unified_recipe_id("farmersdelight:cutting/oak_log"), "ars_unification:cut/farmersdelight/cutting/oak_log");
    }

    #[test]
    fn tag_expansion_and_id_commands_and_new_bytecode_checks() {
        use std::collections::BTreeSet;
        let mod_inst = ArsUnification::default();

        // New config/mechanical/exceptions clear commands.
        let cfg_msg = run_cmd(&mod_inst, &["ars_unification", "config"], vec![]);
        assert!(cfg_msg.contains("id_mechanical=true"), "got: {cfg_msg}");
        assert!(cfg_msg.contains("ae2_presses=8"), "got: {cfg_msg}");

        let mech_msg = run_cmd(
            &mod_inst,
            &["ars_unification", "mechanical"],
            vec![CommandArgument::new(
                "enabled".to_owned(),
                CommandArgumentValue::Boolean(false),
            )],
        );
        assert!(mech_msg.contains("recipe_type=integrateddynamics:squeezer"), "got: {mech_msg}");

        let _ = run_cmd(
            &mod_inst,
            &["ars_unification", "exclude"],
            vec![CommandArgument::new(
                "pattern".to_owned(),
                CommandArgumentValue::String("mekanism:crushing/test".to_owned()),
            )],
        );
        let cleared = run_cmd(&mod_inst, &["ars_unification", "exceptions", "clear"], vec![]);
        assert!(cleared.contains("cleared 1 exceptions"), "got: {cleared}");

        // Live #tag expansion in run_unification_from_source + existing-input dedup via tags.
        let loaded: BTreeSet<String> = ["mekanism", "farmersdelight", "immersiveengineering"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let types: BTreeSet<String> = [
            "ars_nouveau:crush",
            "mekanism:crushing",
            "farmersdelight:cutting",
            "immersiveengineering:sawmill",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        let summary = game::run_unification_from_source(
            &mod_inst.state,
            &loaded,
            &types,
            |rtype| match rtype {
                "ars_nouveau:crush" => vec![(
                    "ars_nouveau:crush/existing_tag".to_owned(),
                    json!({"input": "#c:stones"}),
                )],
                "mekanism:crushing" => vec![(
                    "mekanism:crushing/ingots".to_owned(),
                    json!({
                        "input": {"tag": "c:ingots/test"},
                        "output": {"id": "mekanism:dust_test", "count": 1}
                    }),
                ), (
                    "mekanism:crushing/stone_dup".to_owned(),
                    json!({
                        "input": {"item": "minecraft:stone"},
                        "output": {"id": "minecraft:gravel", "count": 1}
                    }),
                )],
                "farmersdelight:cutting" => vec![
                    // Multi-ingredient FD cutting recipe must be rejected (bytecode line 822).
                    (
                        "farmersdelight:cutting/invalid_two".to_owned(),
                        json!({
                            "ingredients": [{"item": "minecraft:oak_log"}, {"item": "minecraft:stick"}],
                            "result": [{"item": {"id": "minecraft:oak_planks", "count": 4}}]
                        }),
                    ),
                ],
                "immersiveengineering:sawmill" => vec![(
                    "immersiveengineering:sawmill/oak_log".to_owned(),
                    json!({
                        "input": {"tag": "minecraft:oak_logs"},
                        "result": {"id": "minecraft:oak_planks", "count": 6},
                        "secondaries": [{"output": {"id": "immersiveengineering:dust_wood", "count": 1}, "chance": 0.5}],
                        "strippingSecondaries": [{"id": "minecraft:oak_bark", "count": 1}]
                    }),
                )],
                _ => Vec::new(),
            },
            |tag| match tag {
                "c:stones" => vec!["minecraft:stone".to_owned()],
                "c:ingots/test" => vec!["mekanism:ingot_test".to_owned()],
                "minecraft:oak_logs" => vec!["minecraft:oak_log".to_owned()],
                _ => Vec::new(),
            },
        );
        assert!(summary.contains("emitted=2"), "got: {summary}");
        assert!(summary.contains("crush=1, cut=1, press=0"), "got: {summary}");
        assert!(summary.contains("skipped_dup=1"), "got: {summary}");

        // Verify CommandArgumentValue::Id works for both lookup and simulate.
        let id = Identifier::parse("mekanism:ingot_test").unwrap();
        let lookup_id = run_cmd(
            &mod_inst,
            &["ars_unification", "lookup"],
            vec![
                CommandArgument::new("kind".to_owned(), CommandArgumentValue::String("crush".to_owned())),
                CommandArgument::new("item".to_owned(), CommandArgumentValue::Id(id.clone())),
            ],
        );
        assert!(lookup_id.contains("hit -> ars_unification:crush/mekanism/crushing/ingots"), "got: {lookup_id}");

        let sim_msg = run_cmd(
            &mod_inst,
            &["ars_unification", "simulate"],
            vec![
                CommandArgument::new("kind".to_owned(), CommandArgumentValue::String("crush".to_owned())),
                CommandArgument::new("item".to_owned(), CommandArgumentValue::Id(id)),
                CommandArgument::new("count".to_owned(), CommandArgumentValue::Integer(3)),
            ],
        );
        assert!(sim_msg.contains("consumed=3"), "got: {sim_msg}");
        assert!(sim_msg.contains("mekanism:dust_testx3"), "got: {sim_msg}");

        // IE sawmill parsed strippingSecondaries as a third output.
        let guard = mod_inst.state.lock().unwrap();
        let ie = guard
            .unified_recipes
            .iter()
            .find(|r| r.processor == ProcessorKind::ImmersiveEngineeringSawmill)
            .expect("expected IE sawmill recipe");
        assert_eq!(ie.outputs.len(), 3);
        assert_eq!(ie.outputs[2].item_id, "minecraft:oak_bark");
    }

    #[test]
    fn parser_rejects_multi_ingredient_fd_and_ae2_bottom_press() {
        let fd_two = parser::parse_source_recipe(
            ProcessorKind::FarmersDelightCuttingBoard,
            "farmersdelight:cutting/bad",
            &json!({
                "ingredients": [{"item": "minecraft:a"}, {"item": "minecraft:b"}],
                "result": [{"item": {"id": "minecraft:c", "count": 1}}]
            }),
        );
        assert!(fd_two.is_none());

        let ae2_bottom = parser::parse_source_recipe(
            ProcessorKind::Ae2InscriberCircuitPrinting,
            "ae2:inscriber/bad_bottom",
            &json!({
                "mode": "inscribe",
                "ingredients": {
                    "top": {"item": "ae2:logic_processor_press"},
                    "middle": {"item": "minecraft:gold_ingot"},
                    "bottom": {"item": "minecraft:redstone"}
                },
                "result": {"id": "ae2:printed_logic_processor", "count": 1}
            }),
        )
        .unwrap();
        assert!(!rules::source_recipe_allowed(&rules::Config::default(), &ae2_bottom));

        // AE2 crush allows non-inscribe mode when top & bottom are empty (matches bytecode).
        let ae2_crush_press_mode = parser::parse_source_recipe(
            ProcessorKind::Ae2InscriberCrush,
            "ae2:inscriber/crush_mode",
            &json!({
                "mode": "press",
                "ingredients": {
                    "middle": {"item": "ae2:fluix_crystal"}
                },
                "result": {"id": "ae2:fluix_dust", "count": 1}
            }),
        )
        .unwrap();
        assert!(rules::source_recipe_allowed(&rules::Config::default(), &ae2_crush_press_mode));
    }
}

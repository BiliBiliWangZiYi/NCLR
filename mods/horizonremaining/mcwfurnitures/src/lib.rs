//! Horizon port of Macaw's Furniture (`mcwfurnitures`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives in `game.rs`
//! and here.

pub mod rules;
mod game;

use mod_api::*;

const COMMANDS: [&str; 2] = [
    "mcwfurnitures info",
    "mcwfurnitures lookup <id:id>",
];

#[derive(Default)]
pub struct Mcwfurnitures;

/// Combined `BlockEntityPart` (and `BlockPart`) for all 360 storage furniture blocks.
///
/// NOTE: `BlockEntityPart: BlockPart`, so we attach ONLY via `r.block_entity_part(&be, ...)`,
/// never also `r.block_part(block, ...)`.
struct StoragePart {
    sound: rules::StorageSound,
}

#[mod_api::horizon_part]
impl BlockPart for StoragePart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::compute_placement_state(level, event.state, event.context).map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        game::handle_update_shape(level, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::open_storage_block(
            host,
            event.click.player,
            event.click.pos,
            self.sound,
        ))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::open_storage_block(
            host,
            event.click.player,
            event.click.pos,
            self.sound,
        ))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for StoragePart {
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(game::storage_screen())
    }
}

/// Connecting + placement part for non-storage furniture (desks, tables, counters).
struct ConnectPart;

#[mod_api::horizon_part]
impl BlockPart for ConnectPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::compute_placement_state(level, event.state, event.context).map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        game::handle_update_shape(level, event)
    }
}

/// Sittable furniture part for chairs, stools, chaises, and couches (couches also connect).
struct SeatPart {
    seat_height: f64,
}

#[mod_api::horizon_part]
impl BlockPart for SeatPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::compute_placement_state(level, event.state, event.context).map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        game::handle_update_shape(level, event)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::seat_player(
            host,
            event.click.player,
            event.click.pos,
            self.seat_height,
        ))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::seat_player(
            host,
            event.click.player,
            event.click.pos,
            self.seat_height,
        ))
    }
}

/// Sink interaction part for all 20 kitchen sinks.
struct SinkPart {
    drip_particle: ParticleKey,
}

#[mod_api::horizon_part]
impl BlockPart for SinkPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::compute_placement_state(level, event.state, event.context).map(Some)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::use_sink(host, event.state, event.click, self.drip_particle))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(game::use_sink(host, event.state, event.click, self.drip_particle))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mcwfurnitures {
    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        for spec in rules::all_blocks() {
            event.blocks.push(game::build_block_decl(&spec));
        }
    }

    fn items(&self, _ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        for name in rules::CRAFTING_ITEMS {
            event.items.push(Item::new(
                format!("{}:{name}", rules::MOD_ID),
                "minecraft:stick",
            ));
        }
    }

    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let all = rules::all_blocks();

        // Separate storage blocks into cabinet-sound vs drawer-sound block entity types so
        // each plays its exact upstream open/close sound event.
        let mut cabinet_blocks = Vec::new();
        let mut drawer_blocks = Vec::new();
        for spec in &all {
            match spec.kind.storage {
                Some(rules::StorageSound::Cabinet) => cabinet_blocks.push(spec.id.as_str()),
                Some(rules::StorageSound::Drawer) => drawer_blocks.push(spec.id.as_str()),
                None => {}
            }
        }

        let cabinet_be = r
            .block_entity_type("furniture_cabinet_storage")
            .blocks(&cabinet_blocks)
            .build();
        let drawer_be = r
            .block_entity_type("furniture_drawer_storage")
            .blocks(&drawer_blocks)
            .build();
        let _ = r.block_entity_part(
            &cabinet_be,
            StoragePart {
                sound: rules::StorageSound::Cabinet,
            },
        );
        let _ = r.block_entity_part(
            &drawer_be,
            StoragePart {
                sound: rules::StorageSound::Drawer,
            },
        );

        let drip_particle = r.particle_key(rules::SINK_PARTICLE);
        let container_spec = game::storage_container();
        for spec in &all {
            let key = r.block_key(&spec.id);
            if spec.kind.storage.is_some() {
                r.block_container(&key, container_spec.clone());
            } else if spec.kind.is_sink {
                r.block_part(key, SinkPart { drip_particle });
            } else if let Some(seat_height) = spec.kind.seat_height {
                r.block_part(key, SeatPart { seat_height });
            } else {
                r.block_part(key, ConnectPart);
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&rules::MOD_ID) {
            return Flow::Continue;
        }
        let reply = match words.as_slice() {
            ["mcwfurnitures", "info"] => {
                let (blocks, items, storage, sittable, sinks) = rules::catalog_summary();
                format!(
                    "Macaw's Furniture: {blocks} blocks, {items} items ({storage} storage 27-slot, {sittable} sittable, {sinks} sinks)"
                )
            }
            ["mcwfurnitures", "lookup"] => {
                let target = match event.command.arguments.first().map(|a| &a.value) {
                    Some(CommandArgumentValue::Id(id)) => id.to_string(),
                    Some(CommandArgumentValue::String(s)) => s.clone(),
                    _ => String::new(),
                };
                match rules::kind_for_block_id(&target) {
                    Some(k) => format!(
                        "{target}: schema={:?} storage={:?} seat={:?} sink={}",
                        k.schema, k.storage, k.seat_height, k.is_sink
                    ),
                    None => format!("Unknown mcwfurnitures block: {target}"),
                }
            }
            _ => return Flow::Continue,
        };
        if let CommandSource::Player { player, .. } = event.source {
            game::tell(host, player.uuid(), reply);
        }
        Flow::Cancel
    }

    fn player_container_close(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerContainerCloseEvent<'_>,
    ) {
        if event.menu != game::STORAGE_MENU_ID {
            return;
        }
        let Some(pos) = event.pos else {
            return;
        };
        let dim = event.dimension.to_string();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let Some(state) = level.block_state(host, pos) else {
            return;
        };
        let Some(state_str) = host.block_state_string(state) else {
            return;
        };
        let block_id = state_str.split('[').next().unwrap_or("");
        if let Some(kind) = rules::kind_for_block_id(block_id)
            && let Some(sound) = kind.storage
        {
            let at = [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ];
            let _ = level.play_sound(host, sound.close_sound(), at, SoundSource::Blocks, 0.5, 1.0);
        }
    }

    fn entity_mount(&self, host: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
        if event.mounting || event.vehicle_kind != "minecraft:armor_stand" {
            return Flow::Continue;
        }
        if let Some(vehicle) = host.entity(event.vehicle)
            && vehicle
                .tags(host)
                .is_some_and(|tags| tags.iter().any(|t| t == game::SEAT_TAG))
        {
            let _ = vehicle.discard(host);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn declares_all_652_blocks_and_2_items() {
        let blocks: Vec<Block> = rules::all_blocks()
            .iter()
            .map(game::build_block_decl)
            .collect();
        assert_eq!(blocks.len(), 652);
        assert!(blocks.iter().all(|b| b.id.starts_with("mcwfurnitures:")));
        assert!(blocks.iter().all(|b| b.properties.hardness == Some(2.0)));
        assert!(blocks.iter().all(|b| b.properties.explosion_resistance == Some(2.3)));
        assert!(blocks.iter().all(|b| b.properties.occludes == Some(false)));
        // Ensure real block IDs are used for sounds (never sound-group names).
        assert!(blocks.iter().all(|b| {
            matches!(
                b.properties.sounds.as_deref(),
                Some("minecraft:oak_planks") | Some("minecraft:white_wool")
            )
        }));
        // Check representative schemas.
        let wardrobe = blocks.iter().find(|b| b.id == "mcwfurnitures:oak_wardrobe").unwrap();
        assert_eq!(wardrobe.state_properties.len(), 3);
        assert!(wardrobe.state_properties.contains_key("facing"));
        assert!(wardrobe.state_properties.contains_key("connection"));
        assert!(wardrobe.state_properties.contains_key("hinge"));
        let sink = blocks.iter().find(|b| b.id == "mcwfurnitures:stripped_cherry_kitchen_sink").unwrap();
        assert_eq!(sink.state_properties.len(), 2);
        assert!(sink.state_properties.contains_key("water"));
        let couch = blocks.iter().find(|b| b.id == "mcwfurnitures:pink_couch").unwrap();
        assert_eq!(couch.state_properties.len(), 2);
        assert!(couch.state_properties.contains_key("shape"));
        assert_eq!(couch.template, "minecraft:pink_wool");
        let stool = blocks.iter().find(|b| b.id == "mcwfurnitures:oak_stool_chair").unwrap();
        assert!(stool.state_properties.is_empty());
        assert_eq!(rules::CRAFTING_ITEMS, ["cabinet_door", "cabinet_drawer"]);
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("mcwfurnitures", Box::new(Mcwfurnitures::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let (blocks, items, storage, sittable, sinks) = rules::catalog_summary();
            assert_eq!(blocks, 652);
            assert_eq!(items, 654);
            assert_eq!(storage, 360);
            assert_eq!(sittable, 112);
            assert_eq!(sinks, 20);
        });
    }

    #[test]
    fn storage_screen_has_27_slots() {
        let s = game::storage_screen();
        assert_eq!(s.slots.len(), 27);
        assert!(s.slots.iter().all(Option::is_some));
        assert_eq!(s.slots[0].as_ref().unwrap().position, [8.0, 18.0]);
        assert_eq!(s.slots[8].as_ref().unwrap().position, [152.0, 18.0]);
        assert_eq!(s.slots[26].as_ref().unwrap().position, [152.0, 54.0]);
    }

    #[test]
    fn storage_container_exposes_all_27_slots_on_all_faces() {
        let c = game::storage_container();
        assert_eq!(c.slots, 27);
        assert_eq!(c.inputs.len(), 27);
        assert_eq!(c.outputs.len(), 27);
        assert!(c.faces.iter().all(|f| f.len() == 27));
        assert_eq!(c.menu.as_deref(), Some("mcwfurnitures:storage"));
    }

    #[test]
    fn commands_use_typed_id_arguments() {
        let m = Mcwfurnitures::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        m.register_commands(
            &mut host,
            &mut RegisterCommandsEvent {
                commands: &mut cmds,
            },
        );
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].usage, "mcwfurnitures info");
        assert_eq!(cmds[1].usage, "mcwfurnitures lookup <id:id>");
    }

    #[test]
    fn sink_and_seat_declarations_are_consistent() {
        let blocks: Vec<Block> = rules::all_blocks()
            .iter()
            .map(game::build_block_decl)
            .collect();
        let sinks: Vec<&Block> = blocks
            .iter()
            .filter(|b| b.id.ends_with("_kitchen_sink"))
            .collect();
        assert_eq!(sinks.len(), 20);
        assert!(sinks.iter().all(|b| b.state_properties.contains_key("water")));
        assert!(sinks.iter().all(|b| b.state_properties.contains_key("facing")));
        assert!(sinks.iter().all(|b| b.item));

        let couches: Vec<&Block> = blocks
            .iter()
            .filter(|b| b.id.ends_with("_couch"))
            .collect();
        assert_eq!(couches.len(), 16);
        assert!(couches.iter().all(|b| b.state_properties.contains_key("shape")));
        assert!(couches.iter().all(|b| b.template.ends_with("_wool")));

        let chaises: Vec<&Block> = blocks
            .iter()
            .filter(|b| b.id.ends_with("_chaise"))
            .collect();
        assert_eq!(chaises.len(), 16);
        assert!(chaises.iter().all(|b| b.state_properties.is_empty()));
        assert!(chaises.iter().all(|b| b.template.ends_with("_wool")));

        assert_eq!(
            rules::CRAFTING_ITEMS,
            ["cabinet_door", "cabinet_drawer"]
        );
    }

    #[test]
    fn all_schemas_match_expected_property_counts() {
        let mut counts = std::collections::BTreeMap::<String, usize>::new();
        for spec in rules::all_blocks() {
            let decl = game::build_block_decl(&spec);
            assert_eq!(decl.state_properties.len(), decl.default_state.len());
            for (k, v) in &decl.default_state {
                assert!(
                    decl.state_properties.contains_key(k),
                    "default key {k} missing from state_properties for {}",
                    decl.id
                );
                assert!(!v.is_empty());
            }
            let sig = decl
                .state_properties
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(",");
            *counts.entry(sig).or_insert(0) += 1;
        }
        assert_eq!(counts.get("").copied(), Some(36));
        assert_eq!(counts.get("connection").copied(), Some(20));
        assert_eq!(counts.get("connection,facing").copied(), Some(240));
        assert_eq!(counts.get("connection,facing,hinge").copied(), Some(60));
        assert_eq!(counts.get("east,north,south,west").copied(), Some(60));
        assert_eq!(counts.get("facing").copied(), Some(160));
        assert_eq!(counts.get("facing,hinge").copied(), Some(40));
        assert_eq!(counts.get("facing,shape").copied(), Some(16));
        assert_eq!(counts.get("facing,water").copied(), Some(20));
        assert_eq!(counts.values().sum::<usize>(), 652);
    }

    #[test]
    fn commands_dispatch_handles_info_lookup_and_ignores_other_mods() {
        let m = Mcwfurnitures::default();
        let mut host = FakeHost::new();
        let src = CommandSource::Console {
            permission: PermissionLevel::All,
        };
        let dim = DimensionKey::OVERWORLD;

        let info_cmd = CommandInvocation::new(
            vec!["mcwfurnitures".into(), "info".into()],
            vec![],
            dim.clone(),
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            m.run_mod_command(
                &mut host,
                &mut RunModCommandEvent {
                    source: &src,
                    command: &info_cmd,
                    cancelled: false,
                },
            ),
            Flow::Cancel
        );

        let lookup_id = CommandInvocation::new(
            vec!["mcwfurnitures".into(), "lookup".into()],
            vec![CommandArgument::new(
                "id".into(),
                CommandArgumentValue::Id(Identifier::parse("mcwfurnitures:oak_kitchen_sink").unwrap()),
            )],
            dim.clone(),
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            m.run_mod_command(
                &mut host,
                &mut RunModCommandEvent {
                    source: &src,
                    command: &lookup_id,
                    cancelled: false,
                },
            ),
            Flow::Cancel
        );

        let lookup_str = CommandInvocation::new(
            vec!["mcwfurnitures".into(), "lookup".into()],
            vec![CommandArgument::new(
                "id".into(),
                CommandArgumentValue::String("mcwfurnitures:light_gray_couch".into()),
            )],
            dim.clone(),
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            m.run_mod_command(
                &mut host,
                &mut RunModCommandEvent {
                    source: &src,
                    command: &lookup_str,
                    cancelled: false,
                },
            ),
            Flow::Cancel
        );

        let other = CommandInvocation::new(
            vec!["othermod".into(), "info".into()],
            vec![],
            dim,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            m.run_mod_command(
                &mut host,
                &mut RunModCommandEvent {
                    source: &src,
                    command: &other,
                    cancelled: false,
                },
            ),
            Flow::Continue
        );
    }
}

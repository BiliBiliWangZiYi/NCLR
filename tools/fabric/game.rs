//! Opt-in real Game + local Fabric server. The fixture drives only the server
//! console. All inventory actions go through the client's multiplayer methods.
use super::*;
use horizon_assets::item_model::DisplayContext;
use horizon_client::fabric_items::{ITEM, convert};
use horizon_client::menu::Input;
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

fn mark(stage: &str) {
    println!("\nFABRIC {stage}");
    std::io::stdout().flush().unwrap();
}

fn wait(game: &mut Game<'_>, label: &str, check: impl Fn(&Game<'_>) -> bool) {
    let start = Instant::now();
    loop {
        game.poll_before_client_tick().unwrap();
        assert!(game.remote.is_some(), "disconnected waiting for {label}");
        game.tick_client_load();
        if check(game) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(25),
            "timeout: {label}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn slot(g: &Game<'_>, item: &str, count: u32) -> Option<usize> {
    g.inventory.iter().position(|s| {
        s.as_ref()
            .is_some_and(|s| &*s.item == item && s.count as u32 == count)
    })
}

fn join(g: &mut Game<'_>, address: &str) {
    g.connect_remote_session(address, "horizonprobe", None, None, false, false, None)
        .unwrap();
    wait(g, "playable terrain", |g| {
        let Some(p) = g.player.as_ref() else {
            return false;
        };
        let (x, z) = (
            p.position.x.floor() as i32 >> 4,
            p.position.z.floor() as i32 >> 4,
        );
        g.remote
            .as_ref()
            .is_some_and(|r| r.logged_in && r.loaded_sent)
            && !g.remote_screen_up()
            && g.streaming.is_lit(x, z)
            && g.world.chunks.contains_key(&(x, z))
    });
    assert_eq!(g.remote.as_ref().unwrap().session.wire_protocol(), 777);
    // Complete the normal first input tick. SetHeldSlot can restore a
    // nonzero slot after login while the outgoing slot cache starts at 0.
    g.remote_handle_input();
}

#[test]
#[ignore = "requires private 26.3 assets and a local server, see tools/fabric"]
fn fabric_nugget_round_trip() {
    horizon_mod_package::mod_list::set_java_native_server(true);
    let root = PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").unwrap());
    let jar = std::fs::read(std::env::var_os("NCLR_NUGGET_JAR").unwrap()).unwrap();
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("horizon-mods");
    std::fs::create_dir(&dir).unwrap();
    let (_, bytes) = convert(&jar).unwrap();
    let pkg = dir.join("netherite-nuggets-1.7.0.hmod");
    std::fs::write(&pkg, &bytes).unwrap();
    let manifest = horizon_mod_package::Package::read(&pkg).unwrap().manifest;
    assert!(manifest.wasm.is_none() && manifest.native.is_none());
    assert_eq!(manifest.id, "netherite_nugget");
    mod_platform::testing::with_mods(Default::default(), || {
        let mut mods = crate::game::mods::ModsState::default();
        mods.select(home.path(), &[manifest.id].into());
        let overlay =
            crate::game::mods::content_overlay(&root, &mods, &home.path().join("jars")).unwrap();
        let path = "assets/netherite_nugget/textures/item/netherite_nugget.png";
        let png = overlay.root.source().read(path).unwrap();
        let mut original = zip::ZipArchive::new(std::io::Cursor::new(jar)).unwrap();
        let mut expected = Vec::new();
        std::io::copy(&mut original.by_name(path).unwrap(), &mut expected).unwrap();
        assert_eq!(png, expected);
        let ids = horizon_protocol::registry::Builtin::load(
            &overlay.root.prepared().join("registries.json"),
        )
        .unwrap();
        assert_eq!(ids.get("minecraft:item").unwrap().id(ITEM), Some(1658));
        mark("IMPORTED");
        crate::game::native_entity_refs::tests::with_resource_root(
            overlay.root,
            crate::game::execution_role::ExecutionRole::Client,
            |g| {
                let _phase =
                    mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
                for display in [
                    DisplayContext::Gui,
                    DisplayContext::Ground,
                    DisplayContext::FirstPersonRightHand,
                ] {
                    let baked = g
                        .pack
                        .item_renderer
                        .resolve_static(ITEM, display)
                        .expect("nugget model");
                    let layer = &baked.state.layers[0];
                    assert!(
                        layer.particle.contains("netherite_nugget"),
                        "{}",
                        layer.particle
                    );
                    assert!(!layer.extents.is_empty());
                }
                mark("MODELS");
                if std::env::var_os("NCLR_TEST_PORT").is_none() {
                    return;
                }
                let port = std::env::var("NCLR_TEST_PORT")
                    .unwrap()
                    .parse::<u16>()
                    .unwrap();
                let address = format!("127.0.0.1:{port}");
                g.settings.render_distance = 4;
                g.focused = true;
                join(g, &address);
                mark("JOINED");
                wait(g, "give", |g| slot(g, ITEM, 2).is_some());
                let index = slot(g, ITEM, 2).unwrap();
                assert!(index < 9);
                assert!(g.remote_quick_move_unpredicted(index));
                wait(g, "inventory move", |g| {
                    slot(g, ITEM, 2).is_some_and(|i| i >= 9)
                });
                let index = slot(g, ITEM, 2).unwrap();
                assert!(g.remote_quick_move_unpredicted(index));
                wait(g, "hotbar", |g| slot(g, ITEM, 2).is_some_and(|i| i < 9));
                g.selected = slot(g, ITEM, 2).unwrap();
                g.remote_drop(false);
                wait(g, "dropped entity", |g| {
                    g.dropped
                        .iter()
                        .any(|d| &*d.stack.item == ITEM && d.stack.count == 1)
                });
                mark("DROPPED");
                wait(g, "pickup", |g| {
                    slot(g, ITEM, 2).is_some() && !g.dropped.iter().any(|d| &*d.stack.item == ITEM)
                });
                mark("PICKED_UP");
                let ingot = "minecraft:netherite_ingot";
                wait(g, "ingot", |g| slot(g, ingot, 1).is_some());
                let i = slot(g, ingot, 1).unwrap();
                assert!(g.remote_menu_ops(&[
                    (Some(i), 0, Input::Pickup),
                    (Some(100), 0, Input::Pickup)
                ]));
                wait(g, "server crafting result", |g| {
                    g.remote
                        .as_ref()
                        .unwrap()
                        .craft_result
                        .as_ref()
                        .is_some_and(|s| &*s.item == ITEM && s.count == 9)
                });
                assert!(g.remote_quick_move_unpredicted(200));
                let eleven = |g: &Game<'_>| {
                    g.inventory
                        .iter()
                        .flatten()
                        .filter(|s| &*s.item == ITEM)
                        .map(|s| s.count as u32)
                        .sum::<u32>()
                        == 11
                };
                wait(g, "crafted 9", eleven);
                mark("CRAFTED");
                // Wait for the console's independent zero-count clear query.
                // Otherwise the disconnect can be processed before the query.
                wait(g, "server counted 11", |g| {
                    slot(g, "minecraft:stick", 1).is_some()
                });
                g.leave_server(None).unwrap();
                std::thread::sleep(Duration::from_secs(1));
                join(g, &address);
                wait(g, "persistent 11", eleven);
                mark("REJOINED");
                g.leave_server(None).unwrap();
            },
        );
    });
}

#[test]
#[ignore = "requires local Duck Mod 5.0.1 and 26.3 assets, see tools/fabric"]
fn fabric_duck_round_trip() {
    horizon_mod_package::mod_list::set_java_native_server(true);
    use horizon_client::fabric_items::{
        DUCK, DUCK_BABY, DUCK_COLD, DUCK_ITEMS, DUCK_MODEL, DUCK_TEXTURE,
    };
    use horizon_client::mobs::render;
    let root = PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").unwrap());
    let jar = std::fs::read(std::env::var_os("NCLR_DUCK_JAR").unwrap()).unwrap();
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("horizon-mods");
    std::fs::create_dir(&dir).unwrap();
    let (id, bytes) = convert(&jar).unwrap();
    assert_eq!(id, "duckmod");
    let pkg = dir.join("duckmod-5.0.1.hmod");
    std::fs::write(&pkg, bytes).unwrap();
    let manifest = horizon_mod_package::Package::read(&pkg).unwrap().manifest;
    assert!(manifest.wasm.is_none() && manifest.native.is_none());
    assert_eq!(manifest.id, id);
    mod_platform::testing::with_mods(Default::default(), || {
        let mut mods = crate::game::mods::ModsState::default();
        mods.select(home.path(), &[id].into());
        let overlay =
            crate::game::mods::content_overlay(&root, &mods, &home.path().join("jars")).unwrap();
        crate::game::mods::register_entity_types(&overlay.mods);
        // Same order and x offsets as the loopback server's summon commands.
        let expected = [
            (DUCK_MODEL, DUCK_TEXTURE, 192),
            (DUCK_BABY, "duckmod:entity/duck/duck_temperate_baby", 192),
            (DUCK_MODEL, "duckmod:entity/duck/duck_warm", 192),
            (DUCK_BABY, "duckmod:entity/duck/duck_warm_baby", 192),
            (DUCK_COLD, "duckmod:entity/duck/duck_cold", 240),
            (DUCK_BABY, "duckmod:entity/duck/duck_cold_baby", 192),
        ];
        let mut original = zip::ZipArchive::new(std::io::Cursor::new(jar)).unwrap();
        for (_, texture, _) in expected {
            let path = format!(
                "assets/duckmod/textures/{}.png",
                texture.strip_prefix("duckmod:").unwrap()
            );
            let mut png = Vec::new();
            std::io::copy(&mut original.by_name(&path).unwrap(), &mut png).unwrap();
            assert_eq!(overlay.root.source().read(&path).unwrap(), png);
        }
        let types: serde_json::Value = serde_json::from_slice(
            &std::fs::read(overlay.root.prepared().join("entity-types.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(types[DUCK]["model"], DUCK_MODEL);
        let model_rows: serde_json::Value = serde_json::from_slice(
            &overlay
                .root
                .source()
                .read("data/duckmod/horizon_entity_model/duck.json")
                .expect("static duck model rows"),
        )
        .unwrap();
        assert!(model_rows.get(DUCK_MODEL).is_some());
        assert!(model_rows.get(DUCK_BABY).is_some());
        assert!(model_rows.get(DUCK_COLD).is_some());
        let ids = horizon_protocol::registry::Builtin::load(
            &overlay.root.prepared().join("registries.json"),
        )
        .unwrap();
        for (i, (name, _)) in DUCK_ITEMS.iter().enumerate() {
            assert_eq!(
                ids.get("minecraft:item")
                    .unwrap()
                    .id(&format!("duckmod:{name}")),
                Some(1658 + i as i32)
            );
        }
        let types = ids.get("minecraft:entity_type").unwrap();
        assert_eq!(types.id(DUCK), Some(161));
        assert_eq!(types.id("duckmod:white_egg"), Some(162));
        mark("IMPORTED");
        crate::game::native_entity_refs::tests::with_resource_root(
            overlay.root,
            crate::game::execution_role::ExecutionRole::Client,
            |g| {
                let _phase =
                    mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
                for (name, _) in DUCK_ITEMS {
                    let item = format!("duckmod:{name}");
                    let model = g
                        .pack
                        .item_renderer
                        .resolve_static(&item, DisplayContext::Gui)
                        .unwrap();
                    let layer = &model.state.layers[0];
                    assert!(
                        layer.particle.contains(name) && !layer.extents.is_empty(),
                        "{item}: {}",
                        layer.particle
                    );
                }
                let kind = g.res.mob_types().get(DUCK).expect("duck type");
                assert!((kind.width - 0.4).abs() < 1e-5 && (kind.height - 0.7).abs() < 1e-5);
                assert_eq!(kind.texture, DUCK_TEXTURE);
                assert!(horizon_client::mobs::is_content_model(DUCK));
                assert!(kind.layer(DUCK_BABY).is_some() && kind.layer(DUCK_COLD).is_some());
                let model_parts: Vec<&str> = kind
                    .model
                    .children
                    .iter()
                    .map(|part| part.name.as_str())
                    .collect();
                assert_eq!(model_parts.len(), 6, "custom Duck model was not loaded");
                for name in [
                    "body",
                    "head",
                    "left_leg",
                    "right_leg",
                    "left_wing",
                    "right_wing",
                ] {
                    assert!(
                        model_parts.contains(&name),
                        "missing Duck model part {name}"
                    );
                }
                for (_, texture, _) in expected {
                    assert!(
                        g.gui.atlas.sprites.contains_key(texture),
                        "missing sprite: {texture}"
                    );
                }
                mark("MODELS");
                let Ok(port) = std::env::var("NCLR_TEST_PORT") else {
                    return;
                };
                let address = format!("127.0.0.1:{}", port.parse::<u16>().unwrap());
                g.settings.render_distance = 4;
                g.focused = true;
                join(g, &address);
                mark("JOINED");
                wait(g, "six items and all six ducks", |g| {
                    g.mobs
                        .iter()
                        .filter(|m| m.kind.id == DUCK && m.health == 4.)
                        .count()
                        >= 6
                        && DUCK_ITEMS
                            .iter()
                            .all(|(path, _)| slot(g, &format!("duckmod:{path}"), 1).is_some())
                });
                let p = g.player.as_ref().unwrap().position;
                let mut ducks = Vec::new();
                for (offset, (key, texture, count)) in expected.into_iter().enumerate() {
                    let m = g
                        .mobs
                        .iter()
                        .find(|m| {
                            m.kind.id == DUCK
                                && (m.position.z - p.z - 2.).abs() < 0.1
                                && (m.position.x - p.x - offset as f64).abs() < 0.1
                        })
                        .expect("duck at requested offset");
                    let (model, sprite) = render::body(m);
                    let mut vertices = Vec::new();
                    let lookup = |name: &str| {
                        g.gui
                            .atlas
                            .sprites
                            .get(name)
                            .map(|r| [r.u0, r.v0, r.u1, r.v1])
                    };
                    render::render(
                        m,
                        1.,
                        glam::DVec3::new(p.x, p.y, p.z),
                        &lookup,
                        240 | 240 << 8,
                        g.res.mob_data(),
                        &mut vertices,
                    );
                    println!(
                        "duck id={} baby={} variant={} model={model} vertices={} texture={sprite}",
                        m.id,
                        m.is_baby(),
                        m.extra.variant,
                        vertices.len()
                    );
                    assert_eq!(m.is_baby(), offset % 2 == 1);
                    assert_eq!(model, key);
                    assert_eq!(sprite, texture);
                    assert_eq!(vertices.len(), count);
                    ducks.push(m.id);
                }
                let id = ducks[0];
                g.selected = 8;
                assert!(g.inventory[g.selected].is_none());
                g.yaw = 0.;
                g.pitch = 32.;
                g.tick_hit.set(None);
                assert_eq!(
                    g.crosshair_entity(true).expect("duck under crosshair").id,
                    id as i32
                );
                g.remote_handle_input();
                g.clicks.miss_time = 0;
                g.hand_strength.ticker = 20;
                g.apply_touch_attack(false, true);
                g.remote_handle_input();
                wait(g, "server health update", |g| {
                    g.mobs
                        .iter()
                        .any(|m| m.id == id && m.health > 0. && m.health < 4.)
                });
                // The server applies its own attack cooldown. Compare its
                // actual floating-point result instead of predicting damage.
                let health = g.mobs.iter().find(|m| m.id == id).unwrap().health;
                mark(&format!("HIT {health}"));
                wait(g, "console verified health", |g| {
                    slot(g, "minecraft:stick", 1).is_some()
                });
                g.leave_server(None).unwrap();
                std::thread::sleep(Duration::from_secs(1));
                join(g, &address);
                wait(g, "wounded duck after reconnect", |g| {
                    g.mobs
                        .iter()
                        .any(|m| m.kind.id == DUCK && m.health == health)
                        && slot(g, "duckmod:raw_duck", 1).is_some()
                });
                mark("REJOINED");
                let previous: Vec<_> = g
                    .mobs
                    .iter()
                    .filter(|m| m.kind.id == DUCK)
                    .map(|m| m.id)
                    .collect();
                assert_eq!(g.selected, 8, "server restored empty hand");
                let egg = "duckmod:duck_spawn_egg";
                g.selected = slot(g, egg, 1).unwrap();
                assert!(g.selected < 9);
                g.yaw = 180.;
                g.pitch = 39.;
                g.tick_hit.set(None);
                g.use_delay = 0;
                g.click_mapping("key.use").unwrap();
                g.remote_handle_input();
                assert!(g.use_delay > 0, "use press reached the game");
                wait(g, "spawn egg consumed and new duck added", |g| {
                    !g.inventory.iter().flatten().any(|s| &*s.item == egg)
                        && g.mobs
                            .iter()
                            .any(|m| m.kind.id == DUCK && !previous.contains(&m.id))
                });
                mark("SPAWNED");
                wait(g, "server confirms the new duck", |g| {
                    slot(g, "minecraft:apple", 1).is_some()
                });
                g.leave_server(None).unwrap();
            },
        );
    });
}

#[test]
#[ignore = "requires both local sample JARs and an isolated process"]
fn fabric_profile_isolation() {
    use horizon_mod_package::{find, mod_list, selection};
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(mod_list::DIR);
    std::fs::create_dir(&dir).unwrap();
    let mut enabled = std::collections::BTreeSet::new();
    for (env, file) in [
        ("NCLR_DUCK_JAR", "renamed.hmod"),
        ("NCLR_NUGGET_JAR", "nuggets.hmod"),
    ] {
        let bytes = std::fs::read(std::env::var_os(env).unwrap()).unwrap();
        let (id, package) = convert(&bytes).unwrap();
        std::fs::write(dir.join(file), package).unwrap();
        enabled.insert(id);
    }
    // A normal package with the converter's usual filename remains available.
    let plain = dir.join("duckmod-5.0.1.hmod");
    std::fs::create_dir(&plain).unwrap();
    std::fs::write(
        plain.join("horizon-mod.toml"),
        "id='normal'\nname='Normal'\nversion='1.0'\napi='0.2'\ncapabilities=['registries']\n",
    )
    .unwrap();
    enabled.insert("normal".to_string());
    assert!(!mod_list::java_native_server());
    for server in [false, true, false] {
        mod_list::set_java_native_server(server);
        let paths = find(&dir);
        assert_eq!(paths.len(), if server { 3 } else { 1 });
        assert!(paths.contains(&plain));
        let snapshot = selection::StartupPackages::read(&paths);
        let ids: std::collections::BTreeSet<_> =
            selection::content_packages_with_snapshot(home.path(), &enabled, &[], Some(&snapshot))
                .map(|p| p.package.manifest.id.clone())
                .collect();
        assert_eq!(
            ids,
            if server {
                enabled.clone()
            } else {
                ["normal".to_owned()].into()
            }
        );
    }
}

#[test]
#[ignore = "requires local More Tools 1.10.1 + Fabric 26.3, see tools/fabric"]
fn fabric_moretools_round_trip() {
    use horizon_client::item_render::stack_view;
    horizon_mod_package::mod_list::set_java_native_server(true);
    let root = PathBuf::from(std::env::var_os("HORIZON_TEST_RESOURCES").unwrap());
    let jar = std::fs::read(std::env::var_os("NCLR_MORETOOLS_JAR").unwrap()).unwrap();
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("horizon-mods");
    std::fs::create_dir(&dir).unwrap();
    let (id, bytes) = convert(&jar).unwrap();
    assert_eq!(id, "moretools");
    std::fs::write(dir.join("moretools.hmod"), bytes).unwrap();
    let address = format!("127.0.0.1:{}", std::env::var("NCLR_TEST_PORT").unwrap());
    let model = |s: &ItemStack| {
        stack_view(s)
            .patch
            .get("minecraft:item_model")
            .and_then(|v| v.as_ref()?.as_str())
            .map(str::to_owned)
    };
    let hammer = "moretools:diamond_hammer";
    mod_platform::testing::with_mods(Default::default(), || {
        let mut mods = crate::game::mods::ModsState::default();
        mods.select(home.path(), &[id].into());
        let overlay =
            crate::game::mods::content_overlay(&root, &mods, &home.path().join("jars")).unwrap();
        assert!(
            overlay
                .root
                .source()
                .read("assets/moretools/items/diamond_hammer.json")
                .is_ok()
        );
        let ids = horizon_protocol::registry::Builtin::load(
            &overlay.root.prepared().join("registries.json"),
        )
        .unwrap();
        assert_eq!(ids.get("minecraft:item").unwrap().id(hammer), None);
        let tags: serde_json::Value = serde_json::from_slice(
            &std::fs::read(overlay.root.prepared().join("block-tags.json")).unwrap(),
        )
        .unwrap();
        assert!(tags.get("moretools:vein_hammer_applicable").is_none());
        mark("IMPORTED");
        crate::game::native_entity_refs::tests::with_resource_root(
            overlay.root,
            crate::game::execution_role::ExecutionRole::Client,
            |g| {
                let _phase =
                    mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
                g.settings.render_distance = 4;
                g.focused = true;
                let has_tab =
                    |g: &Game<'_>| g.creative_screen.polymer.icon("moretools:items").is_some();
                assert!(!has_tab(g));
                join(g, &address);
                assert!(g.remote.as_ref().unwrap().registries.polymer_tabs);
                mark("JOINED");
                wait(g, "Polymer creative tab", has_tab);
                assert!(g.creative);
                g.enter_creative_screen();
                let tab = g
                    .creative_screen
                    .tabs
                    .iter()
                    .find(|t| t.id == "moretools:items")
                    .unwrap();
                assert_eq!(g.creative_tab_title(tab), "More Tools");
                assert_eq!(tab.items.len(), 35);
                let page = tab.page;
                assert!(page > 0);
                g.creative_screen.set_page(page);
                assert_eq!(g.creative_screen.tab().id, "moretools:items");
                let icon = g.creative_screen.polymer.icon("moretools:items").unwrap();
                assert_eq!(model(icon).as_deref(), Some(hammer));
                let grid = g.creative_screen.items(&g.pack.names);
                let mut models = std::collections::HashSet::new();
                for stack in grid.iter() {
                    let id = model(stack).expect("Polymer item_model");
                    assert!(models.insert(id.clone()));
                    let path = id.strip_prefix("moretools:").unwrap();
                    assert!(stack.item.starts_with("minecraft:"));
                    assert!(stack.wire_patch().is_some());
                    for display in [DisplayContext::Gui, DisplayContext::FirstPersonRightHand] {
                        let state = g.resolve_item(stack, display, None, 0);
                        let layer = &state.layers[0];
                        assert!(
                            layer.particle.contains(&format!("mt_{path}")),
                            "{id}: {}",
                            layer.particle
                        );
                        assert!(!layer.extents.is_empty());
                    }
                }
                let search: std::collections::HashSet<_> = g
                    .creative_screen
                    .search_items()
                    .iter()
                    .filter_map(model)
                    .filter(|id| id.starts_with("moretools:"))
                    .collect();
                assert_eq!(search, models);
                assert_eq!(
                    g.creative_screen
                        .search_results("moretools:", &g.pack.names)
                        .len(),
                    35
                );
                assert_eq!(
                    g.creative_screen
                        .search_results(hammer, &g.pack.names)
                        .len(),
                    1
                );
                mark("MODELS");
                let index = grid
                    .iter()
                    .position(|s| model(s).as_deref() == Some(hammer))
                    .unwrap();
                assert_eq!(index, 5);
                let display = horizon_client::creative::Creative::DISPLAY + index;
                assert!(g.click_open_inventory(Some(display), 0, Input::Swap));
                let held = |g: &Game<'_>| {
                    g.inventory[0].as_ref().and_then(model).as_deref() == Some(hammer)
                };
                assert!(held(g));
                mark("TAKEN");
                wait(g, "server confirmed More Tools hammer", |g| {
                    slot(g, "minecraft:stick", 1).is_some()
                });
                g.leave_server(None).unwrap();
                assert!(!has_tab(g));
                assert!(
                    !g.creative_screen
                        .tabs
                        .iter()
                        .any(|t| t.id == "moretools:items")
                );
                assert!(
                    !g.creative_screen
                        .search_items()
                        .iter()
                        .any(|s| model(s).as_deref() == Some(hammer))
                );
                std::thread::sleep(Duration::from_secs(1));
                join(g, &address);
                wait(g, "persistent hammer and fresh tab", |g| {
                    held(g) && has_tab(g)
                });
                g.enter_creative_screen();
                assert_eq!(
                    g.creative_screen
                        .tabs
                        .iter()
                        .filter(|t| t.id == "moretools:items")
                        .count(),
                    1
                );
                mark("REJOINED");
                g.leave_server(None).unwrap();
            },
        );
    });
}

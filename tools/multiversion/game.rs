//! Opt-in local fixture. Uses the Game, LevelLoadTracker, input mappings
//! and packet hooks without creating a window or signing in to any account.
use super::*;
use std::io::Write;
use std::time::{Duration, Instant};

fn wait_until(game: &mut Game<'_>, label: &str, mut check: impl FnMut(&mut Game<'_>) -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(28) {
        game.poll_before_client_tick().unwrap();
        assert!(game.remote.is_some(), "disconnected waiting for {label}");
        game.tick_client_load();
        if check(game) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let r = game.remote.as_ref().unwrap();
    panic!(
        "waiting for {label}: protocol={}, login={}, sent={}, center={:?}, chunks={}, pos={:?}",
        r.session.wire_protocol(),
        r.logged_in,
        r.loaded_sent,
        r.chunk_center,
        game.world.chunks.len(),
        game.player.as_ref().map(|p| p.position)
    );
}

#[test]
#[ignore = "requires local vanilla.py engine fixture and prepared 26.3 test resources"]
fn terrain_and_touch_combat() {
    let port = std::env::var("NCLR_TEST_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let protocol = std::env::var("NCLR_TEST_PROTOCOL")
        .unwrap()
        .parse::<i32>()
        .unwrap();
    let classic = protocol <= 47;
    let packets = Arc::new(Mutex::new(Vec::new()));
    let triggered = Arc::new(Mutex::new(Vec::new()));
    let mods = vec![mod_api::ModEntry::new(
        "presses",
        Box::new(Heard {
            packets: packets.clone(),
            triggered: triggered.clone(),
            click_in_callback: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }),
    )]
    .into();
    mod_platform::testing::with_mods(mods, || {
        crate::game::native_entity_refs::tests::with_client_game(|game| {
            assert!(game.auth().is_none());
            game.settings.render_distance = 4;
            game.focused = true;
            let address = format!("127.0.0.1:{port}");
            let start = Instant::now();
            game.connect_remote_session(&address, "HorizonProbe", None, None, false, false, None)
                .unwrap();
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            wait_until(game, "lit playable column", |game| {
                let Some(player) = game.player.as_ref() else {
                    return false;
                };
                let x = player.position.x.floor() as i32;
                let z = player.position.z.floor() as i32;
                let (cx, cz) = (x >> 4, z >> 4);
                game.remote
                    .as_ref()
                    .is_some_and(|r| r.loaded_sent && r.logged_in)
                    && !game.remote_screen_up()
                    && game.streaming.is_lit(cx, cz)
                    && game.world.chunks.contains_key(&(cx, cz))
            });
            let joined = start.elapsed().as_millis();
            assert_eq!(
                game.remote.as_ref().unwrap().session.wire_protocol(),
                protocol
            );
            assert_eq!(game.remote_single_hand(), classic);
            let pos = game.player.as_ref().unwrap().position;
            let (x, y, z) = (
                pos.x.floor() as i32,
                pos.y.round() as i32 + 4,
                pos.z.floor() as i32,
            );
            println!("FIXTURE touch {x} {y} {z}");
            std::io::stdout().flush().unwrap();
            wait_until(game, "real sword, floor and target", |game| {
                if game.creative
                    || game
                        .player
                        .as_ref()
                        .is_none_or(|p| (p.position.y - f64::from(y)).abs() > 0.05)
                    || game.res.facts().is_air(game.world.block(x, y - 1, z))
                {
                    return false;
                }
                if let Some(i) = game.inventory.iter().take(9).position(|s| {
                    s.as_ref()
                        .is_some_and(|s| &*s.item == "minecraft:wooden_sword")
                }) {
                    game.selected = i;
                } else {
                    return false;
                }
                game.yaw = 0.;
                game.pitch = 27.;
                game.tick_hit.set(None);
                game.crosshair_entity(true).is_some()
            });
            game.remote_handle_input();
            game.clicks.miss_time = 0;
            game.hand_strength.ticker = 20;
            game.settings.attack_indicator = 1;
            assert_eq!(game.attack_indicator_setting(), if classic { 0 } else { 1 });
            assert_eq!(game.settings.attack_indicator, 1);
            let expected = if classic {
                ["minecraft:punch", "minecraft:attack"]
            } else {
                ["minecraft:attack", "minecraft:punch"]
            };
            let attacks = || {
                sent(&packets)
                    .into_iter()
                    .filter(|msg| matches!(msg.as_str(), "minecraft:punch" | "minecraft:attack"))
                    .collect::<Vec<_>>()
            };
            for _ in 0..2 {
                sent(&packets);
                game.apply_touch_attack(false, true);
                game.remote_handle_input();
                assert_eq!(attacks(), expected);
                assert_eq!(game.hand_strength.ticker, if classic { 20 } else { 0 });
            }
            game.touch.settings.experimental_pixel_touch = true;
            game.touch.settings.mode = horizon_client_render::touch::Mode::Crosshair;
            game.touch.settings.split_controls = true;
            game.touch.settings.attack_speed = 12;
            game.prepare_pixel_touch();
            assert!(!game.touch.hold_uses_item, "sword must not intercept a tap");
            game.touch.update(7, [0.5, 0.5], true, false);
            game.touch.update(7, [0.5, 0.5], false, true);
            game.capture_pixel_touch_tap();
            sent(&packets);
            game.remote_handle_input();
            assert_eq!(attacks(), expected, "pixel tap");
            // Emulate the first poll after the long-press threshold, at the
            // fastest repeat rate. A repeat may only happen on a later tick.
            let mut pad = horizon_client::gamepad::PadState::default();
            game.touch.holding = true;
            game.touch.holding_use = game.touch.hold_uses_item;
            game.touch.aim = Some([0.5, 0.5]);
            game.poll_pixel_touch(&mut pad);
            game.apply_touch_attack(true, false);
            sent(&packets);
            game.remote_handle_input();
            assert_eq!(attacks(), expected, "one attack at hold start");
            game.touch.holding = false;
            game.touch.aim = None;
            game.poll_pixel_touch(&mut pad);
            game.apply_touch_attack(false, false);
            game.touch.settings.experimental_pixel_touch = false;
            game.pitch = -75.;
            game.tick_hit.set(None);
            game.use_delay = 0;
            game.set_mapping_down("key.use", true).unwrap();
            game.remote_handle_input();
            assert_eq!(game.using.is_some(), classic, "sword blocking");
            if classic {
                assert_eq!(game.use_duration, 72_000);
            }
            sent(&packets);
            game.set_mapping_down("key.use", false).unwrap();
            game.remote_handle_input();
            assert!(game.using.is_none());
            assert_eq!(
                sent(&packets)
                    .iter()
                    .any(|s| s == "minecraft:player_action"),
                classic,
                "release"
            );
            println!(
                "ENGINE protocol={protocol} join_ms={joined} lit=true floor=true touch=2 tap=1 held=1 sword_guard={classic}"
            );
            game.remote.as_mut().unwrap().session.disconnect();
        })
    });
}

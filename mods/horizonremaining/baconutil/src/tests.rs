// Run with rustc --edition 2024 --test src/tests.rs
#[path = "camera.rs"]
pub mod camera;
#[path = "caves.rs"]
pub mod caves;
#[path = "clicker.rs"]
pub mod clicker;
#[path = "map_writer.rs"]
pub mod map_writer;
#[path = "settings.rs"]
pub mod settings;
#[path = "zoom.rs"]
pub mod zoom;

use settings::*;

fn load(text: &str) -> Option<(Prefs, Vec<Point>)> {
    let mut prefs = Prefs::default();
    let mut points = Vec::new();
    decode(text, &mut prefs, &mut points)?;
    Some((prefs, points))
}

#[test]
fn settings_survive_a_restart_but_running_actions_dont() {
    let (prefs, points) = load(concat!(
        "AntiPause true\n",
        "clicker Right 253\n",
        "AutoClick true\nPhoto true\nFreecam true\n",
        "point\tMy world\tminecraft:overworld\t-0.5\t64\t9.5\tHome base\n",
    ))
    .unwrap();
    assert!(prefs.on(AntiPause));
    assert!(!prefs.on(AutoClick) && !prefs.on(Freecam) && !prefs.on(Photo));
    assert_eq!(prefs.clicks.delay_ms, 253);
    assert_eq!(prefs.clicks.button, clicker::Button::Right);
    assert_eq!(points[0].world, "My world");
    let text = encode(&prefs, &points);
    let (restored, saved) = load(&text).unwrap();
    assert_eq!(encode(&restored, &saved), text);
}

#[test]
fn bad_waypoints_block_overwriting_the_file() {
    for invalid in [
        "point\tbroken",
        "point\tw\td\tNaN\t0\t0\tspot",
        "point\tw\td\t1\tinf\t0\tspot",
    ] {
        assert!(load(invalid).is_none());
    }
}

#[test]
fn legacy_display_and_invalid_numbers() {
    let (prefs, _) =
        load("BetterF3 true\ndisplay 1001111111\nview NaN NaN 200 99\npos 5 inf 0\nclicker Left 0")
            .unwrap();
    assert_eq!(prefs.layers, [true, false, false, true]);
    assert_eq!(prefs.fov, 0.);
    assert_eq!(prefs.zoom, zoom::DEFAULT);
    assert_eq!(prefs.map_position, Prefs::default().map_position);
    assert_eq!(prefs.clicks, clicker::Settings::default());
    assert!(prefs.color < COLORS.len());
    assert_eq!(prefs.radius, 10);
}

#[test]
fn waypoint_positions_use_block_coordinates() {
    let (_, mut points) = load("point\tw\tminecraft:overworld\t-0.1\t64.9\t15.9\tPoint 3").unwrap();
    assert_eq!(Point::next_label(&points), "Point 4");
    let point = &mut points[0];
    assert_eq!(point.coords(false).unwrap(), "-1 64 15");
    assert_eq!(point.coords(true).unwrap(), "-1 64 1");
    point.dim = "minecraft:the_nether".into();
    assert_eq!(point.coords(true).unwrap(), "-1 64 127");
    point.dim = "minecraft:the_end".into();
    assert!(point.coords(true).is_none());
}

#[test]
fn unique_key_ids_and_defaults() {
    let mut ids = std::collections::HashSet::from([MENU]);
    let prefs = Prefs::default();
    for &feature in ALL {
        assert!(ids.insert(feature.id()));
        assert_eq!(prefs.on(feature), feature.info().enabled_by_default);
    }
}

#[test]
fn key_mappings_preserve_defaults_and_unbound_keys() {
    assert_eq!(Freecam.key_mapping(), "key.keyboard.g");
    assert_eq!(Shulkers.key_mapping(), "key.keyboard.left.control");
    assert_eq!(AutoClick.key_mapping(), "key.keyboard.unknown");
}

#[test]
fn legacy_view_fields_stay_in_order() {
    let (prefs, _) = load("values 3 80 40 3 8\nminimap 2 false true\npos 5 0.3 0.7").unwrap();
    assert_eq!(prefs.zoom, zoom::DEFAULT);
    assert_eq!(prefs.fov, 80.);
    assert_eq!(prefs.color, 3);
    assert_eq!(prefs.radius, 8);
    assert_eq!(prefs.map_zoom, 2);
    assert!(!prefs.rotate_map);
    assert!(prefs.cave_zoom);
    assert_eq!(prefs.map_position, [0.3, 0.7]);
}

#[test]
fn camera_fov_wraps_through_default_in_both_directions() {
    let mut prefs = Prefs::default();
    for (decrease, expected) in [(false, 30.), (true, 0.), (true, 120.), (false, 0.)] {
        prefs.adjust(Adjustment::CameraFov, decrease);
        assert_eq!(prefs.fov, expected);
    }
}

#[test]
fn adjusting_one_control_preserves_other_settings() {
    let mut prefs = Prefs::default();
    prefs.adjust(Adjustment::ClickButton, false);
    assert_eq!(prefs.clicks.button, clicker::Button::Right);
    assert_eq!(prefs.clicks.delay_ms, 500);
    for _ in 0..10 {
        prefs.adjust(Adjustment::MapZoom, true);
    }
    assert_eq!(prefs.map_zoom, -1);
    assert_eq!(prefs.zoom, zoom::DEFAULT);
    assert!(prefs.rotate_map && prefs.cave_zoom);
    assert!(!prefs.on(AutoClick));
}

#[path = "maps/palette.rs"]
mod palette;

#[test]
fn caves_require_a_private_world_owned_by_this_client() {
    assert!(caves::allowed(true, true, true));
    assert!(!caves::allowed(false, true, true));
    assert!(!caves::allowed(true, false, true));
    assert!(!caves::allowed(false, false, true));
    assert!(!caves::allowed(true, true, false));
}

#[test]
fn map_colors_come_from_the_host() {
    let palette = palette::load(|packed| {
        assert_eq!(packed & 3, 2);
        Some([packed >> 2, 101, 202, 255])
    });
    assert_eq!(palette[3 * 4 + 3], [3, 101, 202, 255]);
    assert_eq!(palette[61 * 4 + 3], [61, 101, 202, 255]);
    assert_eq!(palette::load(|_| None)[3 * 4 + 3], [119, 119, 119, 255]);
}

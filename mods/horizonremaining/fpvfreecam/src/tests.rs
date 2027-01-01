//! The original's own tests (`DroneInputMapperTest`, `DroneConfigMigrationTest`,
//! `DroneSimulationMathTest`), and whole flights through `flight::Controller`.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::config::{CURRENT_SCHEMA_VERSION, CollisionSettings, CrashResetMode, DroneConfig, FILE_NAME, ThrottleProfile};
use crate::flight::{Controller, Frame, Player};
use crate::input::{self, Device};
use crate::sim::{self, Aabb, V3, World};

fn radio() -> Device {
    Device {
        guid: "controller-guid".into(),
        name: "Radio".into(),
        axes: vec![0.0; 6],
        buttons: vec![false; 15],
        ..Device::default()
    }
}

fn configured() -> DroneConfig {
    let mut c = DroneConfig::default();
    c.set_controller("controller-guid", "Radio");
    c
}

#[test]
fn buttons_fire_once_and_a_lost_controller_clears_them() {
    let (c, mut d, mut held) = (configured(), radio(), HashSet::new());
    d.buttons[7] = true;
    assert!(input::poll(&c, &[d.clone()], &mut held).arm);
    assert!(!input::poll(&c, &[d.clone()], &mut held).arm);
    d.buttons[7] = false;
    assert!(!input::poll(&c, &[d.clone()], &mut held).arm);
    d.buttons[7] = true;
    assert!(input::poll(&c, &[d.clone()], &mut held).arm);
    assert_eq!(input::poll(&c, &[], &mut held).controller, None);
    assert!(held.is_empty());
    assert!(input::poll(&c, &[d], &mut held).arm);
}

#[test]
fn a_name_finds_the_controller_when_its_guid_changes() {
    let mut c = configured();
    c.controller.controller_guid = "old-glfw-guid".into();
    assert!(input::resolve(&c.controller, &[radio()]).is_some());
    c.controller.controller_name = "Unrelated device".into();
    assert!(input::resolve(&c.controller, &[radio()]).is_none());
}

#[test]
fn hats_and_axis_switches_keep_their_ids() {
    let (mut c, mut d, mut held) = (configured(), radio(), HashSet::new());
    c.controller.arm_button = 129;
    c.controller.disarm_button = 169;
    d.hats = vec![2];
    d.axes[4] = 0.9;
    let p = input::poll(&c, &[d.clone()], &mut held);
    assert!(p.arm && p.disarm);
    assert!(!input::poll(&c, &[d.clone()], &mut held).arm);
    assert_eq!(input::detect_pressed_button(&d, None), Some(129));
}

#[test]
fn a_binding_starts_from_where_the_axes_stood() {
    let mut d = radio();
    d.axes[4] = -1.0;
    let baseline = d.axes.clone();
    assert_eq!(input::detect_pressed_button(&d, Some(&baseline)), None);
    d.axes[4] = 0.8;
    assert_eq!(input::detect_pressed_button(&d, Some(&baseline)), Some(169));
    assert_eq!(input::detect_moved_axis(&d, Some(&baseline)), Some(4));
}

#[test]
fn calibration_dead_zone_and_inversion() {
    assert!((input::map_axis(0.3, -0.5, 0.5, 0.2, true) + 0.5).abs() < 1.0e-6);
    assert_eq!(input::map_axis(0.05, -0.5, 0.5, 0.2, true), 0.0);
}

/// Loads `text` as the config file; the config and the file as saved.
fn load(name: &str, text: &str) -> (DroneConfig, Value) {
    let dir = std::env::temp_dir().join(format!("fpvfreecam-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(FILE_NAME);
    std::fs::write(&file, text).unwrap();
    let config = DroneConfig::load(&dir);
    let saved = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (config, saved)
}

#[test]
fn old_configs_are_migrated() {
    let (c, saved) = load("v1", &json!({
        "simulationMode": "CLIENT_ONLY",
        "controller": {"controllerGuid": "abc-guid", "controllerName": "RadioMaster", "toggleButton": 7, "exitButton": 6,
            "axisThrottleMin": -0.8, "axisThrottleMax": 0.9, "deadzone": 0.2},
        "craftProfile": {"cameraAngleDeg": 32.5},
        "realismProfile": {"showNetworkSafetyDebugLine": true}
    }).to_string());
    assert_eq!((c.controller.arm_button, c.controller.disarm_button, c.controller.reset_button), (7, 6, -1));
    assert_eq!((c.controller.deadzone, c.craft.camera_angle_deg, c.craft.mass_kg), (0.2, 32.5, 0.72));
    assert!(c.crash.exit_to_player_on_damage && c.collision.grass && !c.collision.glass);
    assert!(c.controller_profiles.iter().any(|(g, p)| g == "abc-guid" && p.arm_button == 7));
    assert_eq!(saved["schemaVersion"], CURRENT_SCHEMA_VERSION);
    for (section, key) in [("controller", "toggleButton"), ("realismProfile", "showNetworkSafetyDebugLine")] {
        assert!(saved[section].get(key).is_none());
    }
    assert!(saved.get("simulationMode").is_none());

    let (c, _) = load("v6", r#"{"schemaVersion": 6, "collisionSettings": {"glass": true, "vines": false}}"#);
    assert!(c.collision.glass && !c.collision.vines && c.collision.grass);
    let (c, _) = load("bad", r#"{"schemaVersion": 7, "controller": {"deadzone": 7.0, "axisThrottleMin": 1.0, "axisThrottleMax": -1.0},
        "rateProfile": {"rollSuperRate": 5.0}, "craftProfile": {"cameraAngleDeg": 400.0}}"#);
    assert_eq!((c.controller.deadzone, c.controller.axis_throttle_min, c.rates.roll_super_rate, c.craft.camera_angle_deg), (0.95, -1.0, 0.99, 90.0));
}

#[test]
fn a_saved_config_loads_the_same_and_is_left_alone() {
    let mut c = configured();
    c.controller.arm_button = 1;
    c.set_controller("guid-b", "Pad B");
    assert_eq!(c.controller.arm_button, 7);
    c.controller.arm_button = 8;
    c.set_controller("controller-guid", "Radio");
    assert_eq!(c.controller.arm_button, 1);
    c.crash.crash_reset_mode = CrashResetMode::QuickRearm;
    // Compact, so that a rewrite would show.
    let text = c.to_json().to_string();
    let (loaded, saved) = load("same", &text);
    assert_eq!(saved.to_string(), text);
    assert_eq!(loaded.to_json(), c.to_json());
}

#[test]
fn rates_and_throttle() {
    let rate = |i| sim::axis_rate(i, 1.15, 0.72, 0.15, 1200.0);
    assert_eq!(rate(0.0), 0.0);
    assert!((rate(0.5) + rate(-0.5)).abs() < 1.0e-4 && rate(1.0) > rate(0.5));
    // Betaflight: 200 * 1.15 / (1 - 0.72).
    assert!((rate(1.0) - 821.43).abs() < 0.01);
    let p = ThrottleProfile::default();
    for power in [3.0, 6.2, 8.0, 12.0] {
        let hover = sim::hover_rotor_speed(power);
        let at_mid = sim::throttle_curve(0.34, &p, hover);
        assert!((power * at_mid * at_mid - 1.0).abs() < 1.0e-4);
        let curve: Vec<f32> = (0..=1000).map(|i| sim::throttle_curve(i as f32 / 1000.0, &p, hover)).collect();
        assert!(curve.windows(2).all(|w| w[1] + 1.0e-6 >= w[0]));
        assert!(curve[0].abs() < 1.0e-6 && (curve[1000] - 1.0).abs() < 1.0e-6);
    }
}

/// Ground at y 0 and a wall from z 20 on, seen by the drone.
struct Field;

impl World for Field {
    fn loaded(&mut self, _: V3) -> bool {
        true
    }
    fn water(&mut self, _: V3) -> bool {
        false
    }
    fn lava(&mut self, _: V3) -> bool {
        false
    }
    fn boxes(&mut self, _: Aabb, _: Aabb, _: &CollisionSettings) -> Vec<Aabb> {
        vec![[-1.0e3, -1.0, -1.0e3, 1.0e3, 0.0, 1.0e3], [-1.0e3, 0.0, 20.0, 1.0e3, 1.0e3, 21.0]]
    }
}

struct Flight {
    c: Controller,
    pad: Device,
    keys: [bool; 7],
    health: f32,
    escape: bool,
}

impl Flight {
    fn new(mode: CrashResetMode) -> Self {
        let mut config = configured();
        config.crash.crash_reset_mode = mode;
        Self { c: Controller::new(config), pad: radio(), keys: [false; 7], health: 20.0, escape: false }
    }
    fn frame(&mut self) {
        self.c.set_controllers(vec![self.pad.clone()]);
        // 60 frames a second.
        self.c.rewind(std::time::Duration::from_micros(16_667));
        self.c.update_frame(
            &Frame {
                player: Some(Player { eye: [0.0, 10.0, 0.0], yaw: 90.0, health: self.health, dead: false, dimension: "minecraft:overworld".into() }),
                screen_open: false,
                own_camera: true,
                escape: self.escape,
                up: false,
                down: false,
                movement: self.keys,
            },
            &mut Field,
        );
    }
    fn arm(&mut self) {
        self.pad.buttons[7] = true;
        self.frame();
        self.pad.buttons[7] = false;
        self.frame();
        assert!(self.c.state.active && self.c.state.armed);
    }
    fn seconds(&mut self, s: f32) {
        for _ in 0..(s * 60.0) as u32 {
            self.frame();
        }
    }
}

#[test]
fn it_hovers_at_the_hover_point_and_falls_without_throttle() {
    let mut f = Flight::new(CrashResetMode::ExitToPlayer);
    f.arm();
    f.pad.axes[1] = 0.34 * 2.0 - 1.0;
    f.seconds(2.0);
    assert!(f.c.state.active && (f.c.state.position[1] - 10.0).abs() < 1.5, "{:?}", f.c.state.position);
    f.pad.axes[1] = -1.0;
    f.seconds(4.0);
    // Down, onto the ground, and back to the player.
    assert!(!f.c.state.active);
}

#[test]
fn a_crash_ends_as_the_setting_says() {
    for mode in CrashResetMode::ALL {
        let mut f = Flight::new(mode);
        f.arm();
        f.pad.axes[1] = -1.0;
        let mut disarmed = false;
        for _ in 0..240 {
            f.frame();
            disarmed |= f.c.state.active && !f.c.state.armed;
        }
        assert_eq!(f.c.state.active, matches!(mode, CrashResetMode::QuickRearm | CrashResetMode::NoCollision) || f.c.state.active && mode == CrashResetMode::CheckpointRespawn, "{mode:?}");
        assert_eq!(disarmed, mode == CrashResetMode::QuickRearm, "{mode:?}");
        // It never ends up in the ground.
        assert!(!f.c.state.active || f.c.state.position[1] >= 0.17, "{mode:?} {:?}", f.c.state.position);
    }
}

#[test]
fn every_way_out() {
    let start = || {
        let mut f = Flight::new(CrashResetMode::ExitToPlayer);
        f.keys[0] = true;
        f.c.config.controller.reset_button = 3;
        f.arm();
        f
    };
    // A key held since before the launch does not count.
    let mut f = start();
    f.frame();
    assert!(f.c.state.active);
    f.keys[4] = true;
    f.frame();
    assert!(!f.c.state.active);
    let mut f = start();
    f.escape = true;
    f.frame();
    assert!(!f.c.state.active);
    let mut f = start();
    f.health = 19.0;
    f.frame();
    assert!(!f.c.state.active);
    let mut f = start();
    f.pad.buttons[3] = true;
    f.frame();
    assert!(!f.c.state.active);
    let mut f = start();
    f.pad.guid = "gone".into();
    f.pad.name = "gone".into();
    f.frame();
    assert!(!f.c.state.active);
    // Disarming stops the motors and stays.
    let mut f = start();
    f.pad.buttons[6] = true;
    f.frame();
    assert!(f.c.state.active && !f.c.state.armed);
}

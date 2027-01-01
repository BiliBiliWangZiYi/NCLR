//! `config/DroneConfig.java` and `flight/DroneProfileDefaults.java`: `config/fpv-freecam.json`,
//! the same file, fields, defaults, limits and migrations as the Fabric mod.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

pub const FILE_NAME: &str = "fpv-freecam.json";
const LEGACY_SCHEMA_VERSION: i64 = 1;
pub const CURRENT_SCHEMA_VERSION: i64 = 7;

pub const BUTTON_BACK: i32 = 6;
pub const BUTTON_START: i32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CrashResetMode {
    #[default]
    ExitToPlayer,
    QuickRearm,
    CheckpointRespawn,
    NoCollision,
}

impl CrashResetMode {
    pub const ALL: [Self; 4] = [Self::ExitToPlayer, Self::QuickRearm, Self::CheckpointRespawn, Self::NoCollision];
    pub fn id(self) -> &'static str {
        match self {
            Self::ExitToPlayer => "EXIT_TO_PLAYER",
            Self::QuickRearm => "QUICK_REARM",
            Self::CheckpointRespawn => "CHECKPOINT_RESPAWN",
            Self::NoCollision => "NO_COLLISION",
        }
    }
    /// `formatCrashResetMode`.
    pub fn label(self) -> &'static str {
        match self {
            Self::ExitToPlayer => "Exit To Player",
            Self::QuickRearm => "Quick Rearm",
            Self::CheckpointRespawn => "Checkpoint Respawn",
            Self::NoCollision => "No Collision",
        }
    }
}

/// One JSON field, read and written as Gson does: a missing field keeps its default.
trait Field: Sized {
    fn read(v: &Value) -> Option<Self>;
    fn write(&self) -> Value;
}
impl Field for f32 {
    fn read(v: &Value) -> Option<Self> {
        v.as_f64().map(|v| v as f32)
    }
    fn write(&self) -> Value {
        // Gson writes a float's shortest text ("0.72"), not the double it widens to.
        self.to_string().parse::<f64>().ok().and_then(serde_json::Number::from_f64).map_or(Value::Null, Value::Number)
    }
}
impl Field for i32 {
    fn read(v: &Value) -> Option<Self> {
        v.as_i64().or_else(|| v.as_f64().map(|v| v as i64)).map(|v| v as i32)
    }
    fn write(&self) -> Value {
        json!(self)
    }
}
impl Field for bool {
    fn read(v: &Value) -> Option<Self> {
        v.as_bool()
    }
    fn write(&self) -> Value {
        json!(self)
    }
}
impl Field for String {
    fn read(v: &Value) -> Option<Self> {
        v.as_str().map(str::to_owned)
    }
    fn write(&self) -> Value {
        json!(self)
    }
}
impl Field for CrashResetMode {
    fn read(v: &Value) -> Option<Self> {
        // Gson leaves null for a name it doesn't know, and `clamp` makes that EXIT_TO_PLAYER.
        Some(Self::ALL.into_iter().find(|m| v.as_str() == Some(m.id())).unwrap_or_default())
    }
    fn write(&self) -> Value {
        json!(self.id())
    }
}

macro_rules! section {
    ($(#[$doc:meta])* $name:ident { $($field:ident / $json:literal : $ty:ty = $default:expr,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $(pub $field: $ty,)* }
        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
        impl $name {
            fn from_json(v: Option<&Value>) -> Self {
                let mut out = Self::default();
                if let Some(Value::Object(o)) = v {
                    $(if let Some(v) = o.get($json).and_then(Field::read) { out.$field = v; })*
                }
                out
            }
            fn to_json(&self) -> Value {
                let mut o = Map::new();
                $(o.insert($json.to_owned(), self.$field.write());)*
                Value::Object(o)
            }
        }
    };
}

section!(ControllerConfig {
    controller_guid / "controllerGuid": String = String::new(),
    controller_name / "controllerName": String = String::new(),
    arm_button / "armButton": i32 = BUTTON_START,
    disarm_button / "disarmButton": i32 = BUTTON_BACK,
    reset_button / "resetButton": i32 = -1,
    axis_throttle / "axisThrottle": i32 = 1,
    axis_yaw / "axisYaw": i32 = 0,
    axis_pitch / "axisPitch": i32 = 3,
    axis_roll / "axisRoll": i32 = 2,
    axis_throttle_min / "axisThrottleMin": f32 = -1.0,
    axis_throttle_max / "axisThrottleMax": f32 = 1.0,
    axis_yaw_min / "axisYawMin": f32 = -1.0,
    axis_yaw_max / "axisYawMax": f32 = 1.0,
    axis_pitch_min / "axisPitchMin": f32 = -1.0,
    axis_pitch_max / "axisPitchMax": f32 = 1.0,
    axis_roll_min / "axisRollMin": f32 = -1.0,
    axis_roll_max / "axisRollMax": f32 = 1.0,
    invert_throttle / "invertThrottle": bool = false,
    invert_yaw / "invertYaw": bool = false,
    invert_pitch / "invertPitch": bool = false,
    invert_roll / "invertRoll": bool = false,
    deadzone / "deadzone": f32 = 0.0,
    allow_in_flight_camera_angle_adjust / "allowInFlightCameraAngleAdjust": bool = true,
});
section!(RateProfile {
    roll_rc_rate / "rollRcRate": f32 = 1.15,
    roll_super_rate / "rollSuperRate": f32 = 0.72,
    roll_expo / "rollExpo": f32 = 0.15,
    pitch_rc_rate / "pitchRcRate": f32 = 1.10,
    pitch_super_rate / "pitchSuperRate": f32 = 0.70,
    pitch_expo / "pitchExpo": f32 = 0.15,
    yaw_rc_rate / "yawRcRate": f32 = 0.95,
    yaw_super_rate / "yawSuperRate": f32 = 0.62,
    yaw_expo / "yawExpo": f32 = 0.10,
});
section!(ThrottleProfile {
    throttle_mid / "throttleMid": f32 = 0.34,
    throttle_expo / "throttleExpo": f32 = 0.22,
    three_d_mode / "threeDMode": bool = false,
});
section!(CraftProfile {
    camera_angle_deg / "cameraAngleDeg": f32 = 30.0,
    thrust_to_weight / "thrustToWeight": f32 = 8.0,
    mass_kg / "massKg": f32 = 0.72,
    gravity / "gravity": f32 = 9.81,
    motor_spool_up_seconds / "motorSpoolUpSeconds": f32 = 0.025,
    motor_spool_down_seconds / "motorSpoolDownSeconds": f32 = 0.040,
    roll_response_seconds / "rollResponseSeconds": f32 = 0.044,
    pitch_response_seconds / "pitchResponseSeconds": f32 = 0.047,
    yaw_response_seconds / "yawResponseSeconds": f32 = 0.070,
    forward_drag / "forwardDrag": f32 = 0.018,
    side_drag / "sideDrag": f32 = 0.055,
    vertical_drag / "verticalDrag": f32 = 0.030,
});
section!(RealismProfile {
    battery_sag_strength / "batterySagStrength": f32 = 0.55,
    battery_sag_max_loss / "batterySagMaxLoss": f32 = 0.12,
    sag_recovery_seconds / "sagRecoverySeconds": f32 = 1.80,
    descent_wash_strength / "descentWashStrength": f32 = 0.35,
    load_imperfection_strength / "loadImperfectionStrength": f32 = 0.30,
    thin_air_enabled / "thinAirEnabled": bool = true,
    thin_air_max_loss / "thinAirMaxLoss": f32 = 0.20,
});
section!(CrashSettings {
    low_speed_glance_threshold / "lowSpeedGlanceThreshold": f32 = 3.0,
    hard_impact_speed_threshold / "hardImpactSpeedThreshold": f32 = 8.5,
    hard_impact_energy_threshold / "hardImpactEnergyThreshold": f32 = 40.0,
    crash_reset_mode / "crashResetMode": CrashResetMode = CrashResetMode::ExitToPlayer,
    exit_to_player_on_damage / "exitToPlayerOnDamage": bool = true,
});
section!(CollisionSettings {
    water / "water": bool = true,
    lava / "lava": bool = true,
    leaves / "leaves": bool = true,
    glass / "glass": bool = false,
    doors / "doors": bool = true,
    entities / "entities": bool = true,
    vines / "vines": bool = true,
    grass / "grass": bool = true,
});

#[derive(Clone, Debug, PartialEq, Default)]
pub struct DroneConfig {
    path: PathBuf,
    pub controller: ControllerConfig,
    /// `LinkedHashMap`: kept in order.
    pub controller_profiles: Vec<(String, ControllerConfig)>,
    pub rates: RateProfile,
    pub throttle: ThrottleProfile,
    pub craft: CraftProfile,
    pub realism: RealismProfile,
    pub crash: CrashSettings,
    pub collision: CollisionSettings,
}

fn at_least(value: &mut f32, minimum: f32, fallback: f32) {
    *value = if value.is_finite() { value.max(minimum) } else { fallback };
}
/// `Mth.clamp`, which lets NaN through as `Math.min` does.
pub fn clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min { min } else if value > max { max } else { value }
}

impl ControllerConfig {
    fn clamp(&mut self) {
        for button in [&mut self.arm_button, &mut self.disarm_button, &mut self.reset_button] {
            *button = (*button).max(-1);
        }
        self.deadzone = clamp(self.deadzone, 0.0, 0.95);
        for (min, max) in [
            (&mut self.axis_throttle_min, &mut self.axis_throttle_max),
            (&mut self.axis_yaw_min, &mut self.axis_yaw_max),
            (&mut self.axis_pitch_min, &mut self.axis_pitch_max),
            (&mut self.axis_roll_min, &mut self.axis_roll_max),
        ] {
            if *max <= *min {
                (*min, *max) = (-1.0, 1.0);
            }
        }
    }
}

impl DroneConfig {
    pub fn load(directory: &Path) -> Self {
        let path = directory.join(FILE_NAME);
        let _ = std::fs::create_dir_all(directory);
        if !path.exists() {
            let config = Self { path, ..Self::default() };
            config.save();
            return config;
        }
        let parsed = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let Some(Value::Object(source)) = parsed else {
            // `rewriteDefaults`: keep the broken file as a backup.
            let _ = std::fs::copy(&path, path.with_file_name(format!("{FILE_NAME}.bak")));
            let config = Self { path, ..Self::default() };
            config.save();
            return config;
        };
        let mut config = Self::from_json(&migrate(source.clone()));
        config.path = path;
        config.clamp();
        if config.to_json() != Value::Object(source) {
            config.save();
        }
        config
    }

    pub fn from_json(json: &Map<String, Value>) -> Self {
        let mut profiles = Vec::new();
        if let Some(Value::Object(o)) = json.get("controllerProfiles") {
            for (guid, profile) in o {
                if profile.is_object() {
                    profiles.push((guid.clone(), ControllerConfig::from_json(Some(profile))));
                }
            }
        }
        Self {
            path: PathBuf::new(),
            controller: ControllerConfig::from_json(json.get("controller")),
            controller_profiles: profiles,
            rates: RateProfile::from_json(json.get("rateProfile")),
            throttle: ThrottleProfile::from_json(json.get("throttleProfile")),
            craft: CraftProfile::from_json(json.get("craftProfile")),
            realism: RealismProfile::from_json(json.get("realismProfile")),
            crash: CrashSettings::from_json(json.get("crashSettings")),
            collision: CollisionSettings::from_json(json.get("collisionSettings")),
        }
    }

    pub fn to_json(&self) -> Value {
        let profiles: Map<String, Value> =
            self.controller_profiles.iter().map(|(guid, p)| (guid.clone(), p.to_json())).collect();
        json!({
            "schemaVersion": CURRENT_SCHEMA_VERSION,
            "controller": self.controller.to_json(),
            "controllerProfiles": profiles,
            "rateProfile": self.rates.to_json(),
            "throttleProfile": self.throttle.to_json(),
            "craftProfile": self.craft.to_json(),
            "realismProfile": self.realism.to_json(),
            "crashSettings": self.crash.to_json(),
            "collisionSettings": self.collision.to_json(),
        })
    }

    /// Write beside the file and move over it, so a crash can't leave half a config.
    pub fn save(&self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        let mut config = self.clone();
        config.clamp();
        let temp = self.path.with_file_name(format!("{FILE_NAME}.tmp"));
        let text = serde_json::to_string_pretty(&config.to_json()).unwrap_or_default();
        if let Err(e) = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, &self.path)) {
            eprintln!("[fpvfreecam] Failed to save drone config: {e}");
        }
    }

    pub fn clear_controller_selection(&mut self) {
        self.snapshot_active_profile();
        self.controller.controller_guid.clear();
        self.controller.controller_name.clear();
    }

    /// Each controller keeps its own bindings, by GUID.
    pub fn set_controller(&mut self, guid: &str, name: &str) {
        if guid == self.controller.controller_guid {
            self.controller.controller_name = name.to_owned();
            return;
        }
        self.snapshot_active_profile();
        self.controller =
            self.controller_profiles.iter().find(|(g, _)| g == guid).map(|(_, p)| p.clone()).unwrap_or_default();
        self.controller.controller_guid = guid.to_owned();
        self.controller.controller_name = name.to_owned();
    }

    fn snapshot_active_profile(&mut self) {
        let guid = self.controller.controller_guid.clone();
        if guid.is_empty() {
            return;
        }
        let profile = self.controller.clone();
        match self.controller_profiles.iter_mut().find(|(g, _)| *g == guid) {
            Some((_, p)) => *p = profile,
            None => self.controller_profiles.push((guid, profile)),
        }
    }

    pub fn clamp(&mut self) {
        self.controller.clamp();
        self.controller_profiles.iter_mut().for_each(|(_, p)| p.clamp());
        let r = &mut self.rates;
        at_least(&mut r.roll_rc_rate, 0.0, 1.15);
        at_least(&mut r.pitch_rc_rate, 0.0, 1.10);
        at_least(&mut r.yaw_rc_rate, 0.0, 0.95);
        for rate in [&mut r.roll_super_rate, &mut r.pitch_super_rate, &mut r.yaw_super_rate] {
            *rate = clamp(*rate, 0.0, 0.99);
        }
        for expo in [&mut r.roll_expo, &mut r.pitch_expo, &mut r.yaw_expo] {
            *expo = clamp(*expo, 0.0, 1.0);
        }
        self.throttle.throttle_mid = clamp(self.throttle.throttle_mid, 0.15, 0.85);
        self.throttle.throttle_expo = clamp(self.throttle.throttle_expo, 0.0, 1.0);
        let (c, d) = (&mut self.craft, CraftProfile::default());
        c.camera_angle_deg = clamp(c.camera_angle_deg, -90.0, 90.0);
        at_least(&mut c.thrust_to_weight, 0.0, d.thrust_to_weight);
        at_least(&mut c.mass_kg, 0.0, d.mass_kg);
        at_least(&mut c.gravity, 0.0, d.gravity);
        at_least(&mut c.motor_spool_up_seconds, 0.0, d.motor_spool_up_seconds);
        at_least(&mut c.motor_spool_down_seconds, 0.0, d.motor_spool_down_seconds);
        at_least(&mut c.roll_response_seconds, 0.0, d.roll_response_seconds);
        at_least(&mut c.pitch_response_seconds, 0.0, d.pitch_response_seconds);
        at_least(&mut c.yaw_response_seconds, 0.0, d.yaw_response_seconds);
        at_least(&mut c.forward_drag, 0.0, d.forward_drag);
        at_least(&mut c.side_drag, 0.0, d.side_drag);
        at_least(&mut c.vertical_drag, 0.0, d.vertical_drag);
        let r = &mut self.realism;
        r.battery_sag_strength = clamp(r.battery_sag_strength, 0.0, 1.0);
        r.battery_sag_max_loss = clamp(r.battery_sag_max_loss, 0.0, 0.35);
        at_least(&mut r.sag_recovery_seconds, 0.0, 1.80);
        r.descent_wash_strength = clamp(r.descent_wash_strength, 0.0, 1.0);
        r.load_imperfection_strength = clamp(r.load_imperfection_strength, 0.0, 1.0);
        r.thin_air_max_loss = clamp(r.thin_air_max_loss, 0.0, 0.8);
        let c = &mut self.crash;
        at_least(&mut c.low_speed_glance_threshold, 0.0, 3.0);
        at_least(&mut c.hard_impact_speed_threshold, 0.0, 8.5);
        at_least(&mut c.hard_impact_energy_threshold, 0.0, 40.0);
    }
}

fn section<'a>(json: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let entry = json.entry(key.to_owned()).or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    entry.as_object_mut().expect("just made an object")
}

fn version(json: &Map<String, Value>) -> i64 {
    json.get("schemaVersion").and_then(Value::as_i64).unwrap_or(LEGACY_SCHEMA_VERSION).max(LEGACY_SCHEMA_VERSION)
}

/// `migrateToCurrentSchema`: the flat file of the first releases, then versions 1 to 7.
fn migrate(mut json: Map<String, Value>) -> Map<String, Value> {
    if ["toggleButton", "controllerGuid", "axisThrottle", "cameraPitch", "deadzone"].iter().any(|k| json.contains_key(*k)) {
        json = migrate_flat(&json);
    }
    let int = |o: &Map<String, Value>, key: &str| o.get(key).and_then(i32::read);
    let from = version(&json);
    if from <= 1 {
        let c = section(&mut json, "controller");
        let arm = int(c, "armButton").or(int(c, "toggleButton")).unwrap_or(BUTTON_START);
        let disarm = int(c, "disarmButton").or(int(c, "exitButton")).unwrap_or(BUTTON_BACK);
        c.remove("toggleButton");
        c.remove("exitButton");
        c.insert("armButton".into(), json!(arm));
        c.insert("disarmButton".into(), json!(disarm));
        c.entry("resetButton").or_insert(json!(-1));
        section(&mut json, "crashSettings").entry("exitToPlayerOnDamage").or_insert(json!(true));
    }
    if from <= 2 && !json.get("controllerProfiles").is_some_and(Value::is_object) {
        let mut profiles = Map::new();
        if let Some(c) = json.get("controller").filter(|c| c.is_object()) {
            if let Some(guid) = c.get("controllerGuid").and_then(Value::as_str).filter(|g| !g.is_empty()) {
                profiles.insert(guid.to_owned(), c.clone());
            }
        }
        json.insert("controllerProfiles".into(), Value::Object(profiles));
    }
    if from <= 3 {
        // 0.5.0's flight model: craft tuning starts over; rates, camera and bindings stay.
        let new = CraftProfile::default().to_json();
        if let Some(craft) = json.get_mut("craftProfile").and_then(Value::as_object_mut) {
            for key in ["thrustToWeight", "massKg", "motorSpoolUpSeconds", "motorSpoolDownSeconds", "forwardDrag", "sideDrag", "verticalDrag"] {
                craft.insert(key.to_owned(), new[key].clone());
            }
        }
        if let Some(realism) = json.get_mut("realismProfile").and_then(Value::as_object_mut) {
            realism.insert("thinAirMaxLoss".into(), 0.20f32.write());
        }
    }
    if from <= 4 {
        json.insert(
            "collisionSettings".into(),
            json!({"water": true, "lava": true, "leaves": true, "glass": false, "doors": true, "entities": true}),
        );
    }
    if from <= 5 {
        section(&mut json, "collisionSettings").entry("vines").or_insert(json!(true));
    }
    if from <= 6 {
        section(&mut json, "collisionSettings").entry("grass").or_insert(json!(true));
    }
    json.insert("schemaVersion".into(), json!(CURRENT_SCHEMA_VERSION));
    json
}

fn migrate_flat(old: &Map<String, Value>) -> Map<String, Value> {
    let mut config = DroneConfig { controller: ControllerConfig::from_json(Some(&Value::Object(old.clone()))), ..DroneConfig::default() };
    let int = |key: &str, default| old.get(key).and_then(i32::read).unwrap_or(default);
    config.controller.arm_button = int("toggleButton", BUTTON_START);
    config.controller.disarm_button = int("exitButton", BUTTON_BACK);
    config.controller.reset_button = -1;
    config.craft.camera_angle_deg = old.get("cameraPitch").and_then(f32::read).unwrap_or(28.0);
    let mut json = config.to_json().as_object().cloned().unwrap_or_default();
    json.insert("schemaVersion".into(), json!(LEGACY_SCHEMA_VERSION));
    json
}

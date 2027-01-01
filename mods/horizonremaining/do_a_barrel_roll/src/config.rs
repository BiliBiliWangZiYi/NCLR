//! `config/ModConfig.java` and the server file (`ModConfigServer`), in the bytes Gson writes.
use crate::MOD_ID;
use serde_json::Value;
use std::path::PathBuf;

pub const ACTIVATION: [&str; 4] = ["VANILLA", "TRIPLE_JUMP", "HYBRID", "HYBRID_TOGGLE"];
pub const KINETIC: [&str; 4] = ["VANILLA", "HIGH_SPEED", "NONE", "INSTANT_KILL"];

pub const FORMULAS: [&str; 5] = [
    "sin($roll * TO_RAD) * cos($pitch * TO_RAD) * 10 * $banking_strength",
    "(-1 + cos($roll * TO_RAD)) * cos($pitch * TO_RAD) * 10 * $banking_strength",
    "$velocity_x * $look_x + $velocity_y * $look_y + $velocity_z * $look_z",
    "$velocity_x * $look_x + $velocity_y * $look_y + $velocity_z * $look_z",
    "$velocity_x * $look_x + $velocity_y * $look_y + $velocity_z * $look_z",
];
pub const FORMULA_KEYS: [&str; 5] = [
    "banking_x_formula",
    "banking_y_formula",
    "elevator_efficacy_formula",
    "aileron_efficacy_formula",
    "rudder_efficacy_formula",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Sensitivity {
    pub pitch: f64,
    pub yaw: f64,
    pub roll: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub format_version: i64,
    pub mod_enabled: bool,
    pub switch_roll_and_yaw: bool,
    pub invert_pitch: bool,
    pub momentum_based_mouse: bool,
    pub momentum_mouse_deadzone: f64,
    pub show_momentum_widget: bool,
    pub activation_behaviour: String,
    pub disable_when_submerged: bool,
    pub show_horizon: bool,
    pub enable_banking: bool,
    pub banking_strength: f64,
    pub simulate_control_surface_efficacy: bool,
    pub automatic_righting: bool,
    pub righting_strength: f64,
    pub enable_thrust: bool,
    pub max_thrust: f64,
    pub thrust_acceleration: f64,
    pub thrust_particles: bool,
    pub enable_easter_eggs: bool,
    pub smoothing_enabled: bool,
    pub smoothing: Sensitivity,
    pub camera_smoothing: Sensitivity,
    pub desktop: Sensitivity,
    pub controller: Sensitivity,
    /// In `FORMULA_KEYS` order.
    pub formulas: [String; 5],
}

const fn sensitivity(pitch: f64, yaw: f64, roll: f64) -> Sensitivity {
    Sensitivity { pitch, yaw, roll }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            format_version: 2,
            mod_enabled: true,
            switch_roll_and_yaw: false,
            invert_pitch: false,
            momentum_based_mouse: false,
            momentum_mouse_deadzone: 0.2,
            show_momentum_widget: true,
            activation_behaviour: "VANILLA".into(),
            disable_when_submerged: true,
            show_horizon: false,
            enable_banking: true,
            banking_strength: 20.0,
            simulate_control_surface_efficacy: false,
            automatic_righting: false,
            righting_strength: 50.0,
            enable_thrust: false,
            max_thrust: 2.0,
            thrust_acceleration: 0.1,
            thrust_particles: true,
            enable_easter_eggs: true,
            smoothing_enabled: true,
            smoothing: sensitivity(1.0, 0.4, 1.0),
            camera_smoothing: sensitivity(1.0, 2.5, 1.0),
            desktop: sensitivity(1.0, 0.4, 1.0),
            controller: sensitivity(1.0, 0.4, 1.0),
            formulas: FORMULAS.map(String::from),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, serde_json::Error> {
        let v: Value = serde_json::from_str(text)?;
        let mut c = Config::default();
        fn b(v: &Value, to: &mut bool) {
            if let Some(x) = v.as_bool() {
                *to = x;
            }
        }
        fn d(v: &Value, to: &mut f64) {
            if let Some(x) = v.as_f64() {
                *to = x;
            }
        }
        fn s3(v: &Value, to: &mut Sensitivity) {
            d(&v["pitch"], &mut to.pitch);
            d(&v["yaw"], &mut to.yaw);
            d(&v["roll"], &mut to.roll);
        }
        if let Some(x) = v["format_version_do_not_edit"].as_i64() {
            c.format_version = x;
        }
        let g = &v["general"];
        b(&g["mod_enabled"], &mut c.mod_enabled);
        let k = &g["controls"];
        b(&k["switch_roll_and_yaw"], &mut c.switch_roll_and_yaw);
        b(&k["invert_pitch"], &mut c.invert_pitch);
        b(&k["momentum_based_mouse"], &mut c.momentum_based_mouse);
        d(&k["momentum_mouse_deadzone"], &mut c.momentum_mouse_deadzone);
        b(&k["show_momentum_widget"], &mut c.show_momentum_widget);
        if let Some(a) = k["activation_behaviour"].as_str().filter(|a| ACTIVATION.contains(a)) {
            c.activation_behaviour = a.into();
        }
        b(&k["disable_when_submerged"], &mut c.disable_when_submerged);
        b(&g["hud"]["show_horizon"], &mut c.show_horizon);
        let k = &g["banking"];
        b(&k["enable_banking"], &mut c.enable_banking);
        d(&k["banking_strength"], &mut c.banking_strength);
        b(&k["simulate_control_surface_efficacy"], &mut c.simulate_control_surface_efficacy);
        b(&k["automatic_righting"], &mut c.automatic_righting);
        d(&k["righting_strength"], &mut c.righting_strength);
        let k = &g["thrust"];
        b(&k["enable_thrust"], &mut c.enable_thrust);
        d(&k["max_thrust"], &mut c.max_thrust);
        d(&k["thrust_acceleration"], &mut c.thrust_acceleration);
        b(&k["thrust_particles"], &mut c.thrust_particles);
        b(&g["misc"]["enable_easter_eggs"], &mut c.enable_easter_eggs);
        let k = &v["sensitivity"];
        b(&k["smoothing"]["smoothing_enabled"], &mut c.smoothing_enabled);
        d(&k["smoothing"]["smoothing_pitch"], &mut c.smoothing.pitch);
        d(&k["smoothing"]["smoothing_yaw"], &mut c.smoothing.yaw);
        d(&k["smoothing"]["smoothing_roll"], &mut c.smoothing.roll);
        s3(&k["camera_smoothing"], &mut c.camera_smoothing);
        s3(&k["desktop"], &mut c.desktop);
        s3(&k["controller"], &mut c.controller);
        for (i, key) in FORMULA_KEYS.iter().enumerate() {
            if let Some(x) = v["advanced"][*key].as_str() {
                c.formulas[i] = x.into();
            }
        }
        // `performMigrations`.
        if c.format_version <= 1 {
            let inverse = |x: f64| if c.smoothing_enabled { 1.0 / x } else { 0.0 };
            c.camera_smoothing = sensitivity(inverse(c.smoothing.pitch), inverse(c.smoothing.yaw), inverse(c.smoothing.roll));
            c.format_version = 2;
        }
        Ok(c)
    }

    pub fn to_json(&self) -> String {
        let n = java_double;
        let q = gson_string;
        let three = |name: &str, s: &Sensitivity| {
            format!(
                "    \"{name}\": {{\n      \"pitch\": {},\n      \"yaw\": {},\n      \"roll\": {}\n    }}",
                n(s.pitch),
                n(s.yaw),
                n(s.roll)
            )
        };
        let formulas: Vec<String> = FORMULA_KEYS
            .iter()
            .zip(&self.formulas)
            .map(|(k, f)| format!("    \"{k}\": {}", q(f)))
            .collect();
        format!(
            "{{
  \"format_version_do_not_edit\": {},
  \"general\": {{
    \"mod_enabled\": {},
    \"controls\": {{
      \"switch_roll_and_yaw\": {},
      \"invert_pitch\": {},
      \"momentum_based_mouse\": {},
      \"momentum_mouse_deadzone\": {},
      \"show_momentum_widget\": {},
      \"activation_behaviour\": {},
      \"disable_when_submerged\": {}
    }},
    \"hud\": {{
      \"show_horizon\": {}
    }},
    \"banking\": {{
      \"enable_banking\": {},
      \"banking_strength\": {},
      \"simulate_control_surface_efficacy\": {},
      \"automatic_righting\": {},
      \"righting_strength\": {}
    }},
    \"thrust\": {{
      \"enable_thrust\": {},
      \"max_thrust\": {},
      \"thrust_acceleration\": {},
      \"thrust_particles\": {}
    }},
    \"misc\": {{
      \"enable_easter_eggs\": {}
    }}
  }},
  \"sensitivity\": {{
    \"smoothing\": {{
      \"smoothing_enabled\": {},
      \"smoothing_pitch\": {},
      \"smoothing_yaw\": {},
      \"smoothing_roll\": {}
    }},
{},
{},
{}
  }},
  \"advanced\": {{
{}
  }}
}}",
            self.format_version,
            self.mod_enabled,
            self.switch_roll_and_yaw,
            self.invert_pitch,
            self.momentum_based_mouse,
            n(self.momentum_mouse_deadzone),
            self.show_momentum_widget,
            q(&self.activation_behaviour),
            self.disable_when_submerged,
            self.show_horizon,
            self.enable_banking,
            n(self.banking_strength),
            self.simulate_control_surface_efficacy,
            self.automatic_righting,
            n(self.righting_strength),
            self.enable_thrust,
            n(self.max_thrust),
            n(self.thrust_acceleration),
            self.thrust_particles,
            self.enable_easter_eggs,
            self.smoothing_enabled,
            n(self.smoothing.pitch),
            n(self.smoothing.yaw),
            n(self.smoothing.roll),
            three("camera_smoothing", &self.camera_smoothing),
            three("desktop", &self.desktop),
            three("controller", &self.controller),
            formulas.join(",\n"),
        )
    }
}

/// `ModConfigServer`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerConfig {
    pub allow_thrusting: bool,
    pub force_enabled: bool,
    pub force_installed: bool,
    pub installed_timeout: i32,
    /// Index into `KINETIC`.
    pub kinetic_damage: usize,
}

impl ServerConfig {
    pub const DEFAULT: ServerConfig = ServerConfig {
        allow_thrusting: false,
        force_enabled: false,
        force_installed: false,
        installed_timeout: 40,
        kinetic_damage: 0,
    };

    pub fn parse(text: &str) -> Result<ServerConfig, serde_json::Error> {
        let v: Value = serde_json::from_str(text)?;
        let mut c = ServerConfig::DEFAULT;
        c.allow_thrusting = v["allowThrusting"].as_bool().unwrap_or(c.allow_thrusting);
        c.force_enabled = v["forceEnabled"].as_bool().unwrap_or(c.force_enabled);
        c.force_installed = v["forceInstalled"].as_bool().unwrap_or(c.force_installed);
        c.installed_timeout = v["installedTimeout"].as_i64().map_or(c.installed_timeout, |x| x as i32);
        c.kinetic_damage = v["kineticDamage"]
            .as_str()
            .and_then(|k| KINETIC.iter().position(|x| *x == k))
            .unwrap_or(c.kinetic_damage);
        Ok(c)
    }

    /// The codec's optional fields: a value at its default isn't written.
    pub fn to_json(&self) -> String {
        let d = ServerConfig::DEFAULT;
        let mut lines = Vec::new();
        if self.allow_thrusting != d.allow_thrusting {
            lines.push(format!("  \"allowThrusting\": {}", self.allow_thrusting));
        }
        if self.force_enabled != d.force_enabled {
            lines.push(format!("  \"forceEnabled\": {}", self.force_enabled));
        }
        if self.force_installed != d.force_installed {
            lines.push(format!("  \"forceInstalled\": {}", self.force_installed));
        }
        if self.installed_timeout != d.installed_timeout {
            lines.push(format!("  \"installedTimeout\": {}", self.installed_timeout));
        }
        if self.kinetic_damage != d.kinetic_damage {
            lines.push(format!("  \"kineticDamage\": \"{}\"", KINETIC[self.kinetic_damage]));
        }
        if lines.is_empty() { "{}".into() } else { format!("{{\n{}\n}}", lines.join(",\n")) }
    }
}

/// `Double.toString`.
pub fn java_double(x: f64) -> String {
    let s = format!("{x:?}");
    match s.split_once('e') {
        Some((mantissa, exponent)) => {
            let dot = if mantissa.contains('.') { "" } else { ".0" };
            format!("{mantissa}{dot}E{exponent}")
        }
        None => s,
    }
}

/// A string as Gson writes it, HTML characters escaped.
fn gson_string(s: &str) -> String {
    let plain = Value::String(s.into()).to_string();
    plain
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('=', "\\u003d")
        .replace('\'', "\\u0027")
}

fn path(name: &str) -> PathBuf {
    PathBuf::from("config").join(name)
}

pub const CLIENT_FILE: &str = "do_a_barrel_roll-client.json";
pub const SERVER_FILE: &str = "do_a_barrel_roll-server.json";

fn write(name: &str, text: &str) {
    let p = path(name);
    let result = std::fs::create_dir_all("config").and_then(|()| std::fs::write(&p, text));
    if let Err(e) = result {
        eprintln!("[{MOD_ID}] ERROR Failed to save {name}: {e}");
    }
}

/// `loadConfigFile`: read, then write back so new fields appear.
pub fn load() -> Config {
    let config = match std::fs::read_to_string(path(CLIENT_FILE)) {
        Ok(text) if !text.trim().is_empty() => match Config::parse(&text) {
            Ok(c) => c,
            Err(e) => {
                // Java stops the game here; the file is left for the user to fix.
                eprintln!("[{MOD_ID}] ERROR Failed to load {CLIENT_FILE}: {e}");
                return Config::default();
            }
        },
        _ => Config::default(),
    };
    save(&config);
    config
}

pub fn save(config: &Config) {
    write(CLIENT_FILE, &config.to_json());
}

pub fn load_server() -> ServerConfig {
    let config = match std::fs::read_to_string(path(SERVER_FILE)) {
        Ok(text) => ServerConfig::parse(&text).unwrap_or_else(|e| {
            eprintln!("[{MOD_ID}] ERROR Failed to parse server config file, regenerating: {e}");
            ServerConfig::DEFAULT
        }),
        Err(_) => ServerConfig::DEFAULT,
    };
    save_server(&config);
    config
}

pub fn save_server(config: &ServerConfig) {
    write(SERVER_FILE, &config.to_json());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_text_reads_back_the_same() {
        let client = Config::default().to_json();
        assert_eq!(Config::parse(&client).unwrap().to_json(), client);
        let server = ServerConfig::DEFAULT.to_json();
        assert_eq!(ServerConfig::parse(&server).unwrap().to_json(), server);
    }
}

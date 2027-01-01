//! `BHCConfig.java`.

use super::hurt_cam_type::HurtCamType;
use crate::ukulib::toml_config_serializer::{TomlFields, TomlValue};

#[derive(Clone, Debug, PartialEq)]
pub struct BHCConfig {
    pub enabled: bool,
    pub multiplier: f64,
    pub heart_blink: bool,
    pub r#type: HurtCamType,
}

impl Default for BHCConfig {
    fn default() -> Self {
        Self { enabled: true, multiplier: 0.3, heart_blink: true, r#type: HurtCamType::YawBased }
    }
}

impl BHCConfig {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
    pub fn get_multiplier(&self) -> f64 {
        self.multiplier
    }
    pub fn set_multiplier(&mut self, multiplier: f64) {
        self.multiplier = multiplier;
    }
    pub fn is_heart_blink(&self) -> bool {
        self.heart_blink
    }
    pub fn set_heart_blink(&mut self, heart_blink: bool) {
        self.heart_blink = heart_blink;
    }
    pub fn get_type(&self) -> HurtCamType {
        self.r#type
    }
    pub fn set_type(&mut self, r#type: HurtCamType) {
        self.r#type = r#type;
    }

    pub fn modify_multiplier(&mut self, delta: f64) {
        self.multiplier += delta;
    }
}

/// The fields as toml4j reflects them, in declaration order.
impl TomlFields for BHCConfig {
    fn make_default() -> Self {
        Self::default()
    }

    fn fields(&self) -> Vec<(&'static str, TomlValue)> {
        vec![
            ("enabled", TomlValue::Bool(self.enabled)),
            ("multiplier", TomlValue::Float(self.multiplier)),
            ("heartBlink", TomlValue::Bool(self.heart_blink)),
            ("type", TomlValue::Str(self.r#type.name().to_string())),
        ]
    }

    fn set(&mut self, key: &str, value: TomlValue) -> Result<(), ()> {
        match (key, value) {
            ("enabled", TomlValue::Bool(b)) => self.enabled = b,
            ("multiplier", TomlValue::Float(f)) => self.multiplier = f,
            ("heartBlink", TomlValue::Bool(b)) => self.heart_blink = b,
            ("type", TomlValue::Str(s)) => self.r#type = HurtCamType::value_of(&s).ok_or(())?,
            _ => return Err(()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ukulib::toml_config_serializer::{read, write};

    #[test]
    fn writes_the_file_toml4j_writes() {
        let config = BHCConfig { multiplier: 0.15, ..BHCConfig::default() };
        assert_eq!(write(&config), "enabled = true\nmultiplier = 0.15\nheartBlink = true\ntype = \"YAW_BASED\"\n");
    }

    #[test]
    fn reads_the_users_fabric_file() {
        let text = "enabled = true\nmultiplier = 0.15\nheartBlink = true\ntype = \"YAW_BASED\"\n";
        let config: BHCConfig = read(text).unwrap();
        assert_eq!(config, BHCConfig { multiplier: 0.15, ..BHCConfig::default() });
        let old: BHCConfig = read("type = \"OLD\"\n").unwrap();
        assert_eq!(old.get_type(), HurtCamType::Old);
        assert_eq!(old.get_multiplier(), 0.3);
        assert!(read::<BHCConfig>("multiplier = \"x\"\n").is_err());
    }

    #[test]
    fn modify_multiplier_has_no_bound() {
        let mut c = BHCConfig { multiplier: 0.15, ..BHCConfig::default() };
        c.modify_multiplier(-0.1);
        c.modify_multiplier(-0.1);
        assert!(c.get_multiplier() < 0.0);
    }
}

//! `HurtCamType.java`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurtCamType {
    Old,
    YawBased,
}

impl HurtCamType {
    pub const VALUES: [HurtCamType; 2] = [HurtCamType::Old, HurtCamType::YawBased];

    /// `getName()`.
    pub fn get_name(self) -> &'static str {
        match self {
            HurtCamType::Old => "old",
            HurtCamType::YawBased => "yaw_based",
        }
    }

    /// `getTranslationKey()`.
    pub fn get_translation_key(self) -> &'static str {
        match self {
            HurtCamType::Old => "betterhurtcam.type.old",
            HurtCamType::YawBased => "betterhurtcam.type.yawBased",
        }
    }

    /// `name()`: how Gson and toml4j store the enum.
    pub fn name(self) -> &'static str {
        match self {
            HurtCamType::Old => "OLD",
            HurtCamType::YawBased => "YAW_BASED",
        }
    }

    /// `valueOf(name)`.
    pub fn value_of(name: &str) -> Option<Self> {
        Self::VALUES.into_iter().find(|t| t.name() == name)
    }

    /// `ordinal()`.
    pub fn ordinal(self) -> usize {
        Self::VALUES.iter().position(|t| *t == self).unwrap_or(0)
    }
}

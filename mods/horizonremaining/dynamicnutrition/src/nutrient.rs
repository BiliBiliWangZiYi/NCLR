//! The five nutrients, amounts of them, and where a level stands between a nutrient's two lines.

pub const COUNT: usize = 5;
pub const CARBOHYDRATES: usize = 0;
pub const PROTEIN: usize = 1;
pub const FAT: usize = 2;
pub const VITAMINS: usize = 3;
pub const MINERALS: usize = 4;

/// The most of any one nutrient a player holds.
pub const MAX: f32 = 100.0;
/// What a new player starts on.
pub const INITIAL: f32 = 50.0;

pub struct Nutrient {
    pub name: &'static str,
    pub decay_rate: f32,
    /// Below this the player is malnourished.
    pub low: f32,
    /// From here up the nutrient is on target.
    pub target: f32,
    /// For text on a dark background.
    pub text_color: u32,
    /// For bars on the panel.
    pub color: u32,
    /// The item that stands for it.
    pub icon: &'static str,
}

pub static ALL: [Nutrient; COUNT] = [
    Nutrient {
        name: "carbohydrates",
        decay_rate: 1.3,
        low: 22.0,
        target: 64.0,
        text_color: 0xFF_9A3C,
        color: 0xFFCC_6600,
        icon: "minecraft:bread",
    },
    Nutrient {
        name: "protein",
        decay_rate: 0.9,
        low: 35.0,
        target: 75.0,
        text_color: 0xFF_5555,
        color: 0xFFB2_0000,
        icon: "minecraft:cooked_beef",
    },
    Nutrient {
        name: "fat",
        decay_rate: 0.6,
        low: 8.0,
        target: 45.0,
        text_color: 0xFF_FF55,
        color: 0xFFD8_D800,
        icon: "minecraft:cooked_porkchop",
    },
    Nutrient {
        name: "vitamins",
        decay_rate: 1.0,
        low: 30.0,
        target: 78.0,
        text_color: 0x55_FF55,
        color: 0xFF00_C800,
        icon: "minecraft:carrot",
    },
    Nutrient {
        name: "minerals",
        decay_rate: 0.8,
        low: 12.0,
        target: 58.0,
        text_color: 0x55_AAFF,
        color: 0xFF00_51F2,
        icon: "minecraft:dried_kelp",
    },
];

impl Nutrient {
    pub fn label(&self) -> String {
        format!("nutrient.dynamicnutrition.{}", self.name)
    }
}

pub fn by_name(name: &str) -> Option<usize> {
    ALL.iter().position(|nutrient| nutrient.name == name)
}

/// What one food is worth.
pub type Values = [i32; COUNT];
pub const NOTHING: Values = [0; COUNT];

pub fn scaled(values: Values, factor: f32) -> Values {
    values.map(|value| (value as f32 * factor).round() as i32)
}

pub fn total(values: &Values) -> i32 {
    values.iter().sum()
}

/// Which nutrients, one bit each.
pub type Set = u8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Malnourished,
    #[default]
    Safe,
    OnTarget,
}

/// How far past a line a level must go before a status it has let go of comes back.
const HYSTERESIS: f32 = 3.0;

impl Status {
    pub fn of(nutrient: usize, level: f32, holding: Option<Status>) -> Self {
        let Nutrient { mut low, mut target, .. } = ALL[nutrient];
        match holding {
            Some(Self::Malnourished) => low += HYSTERESIS,
            Some(Self::OnTarget) => target -= HYSTERESIS,
            _ => {}
        }
        if level < low {
            Self::Malnourished
        } else if level >= target {
            Self::OnTarget
        } else {
            Self::Safe
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Malnourished => "malnourished",
            Self::Safe => "safe",
            Self::OnTarget => "on_target",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        [Self::Malnourished, Self::Safe, Self::OnTarget]
            .into_iter()
            .find(|status| status.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_is_let_go_of_later_than_it_is_reached() {
        let fat = |level, holding| Status::of(FAT, level, holding);
        assert_eq!([7.9, 8.0, 44.9, 45.0].map(|v| fat(v, None)), {
            use Status::*;
            [Malnourished, Safe, Safe, OnTarget]
        });
        assert_eq!(fat(10.9, Some(Status::Malnourished)), Status::Malnourished);
        assert_eq!(fat(11.0, Some(Status::Malnourished)), Status::Safe);
        assert_eq!(fat(42.0, Some(Status::OnTarget)), Status::OnTarget);
        assert_eq!(fat(41.9, Some(Status::OnTarget)), Status::Safe);
    }

    #[test]
    fn names_go_both_ways() {
        for (index, nutrient) in ALL.iter().enumerate() {
            assert_eq!(by_name(nutrient.name), Some(index));
        }
        assert_eq!(by_name("sugar"), None);
        assert_eq!(Status::by_name("on_target"), Some(Status::OnTarget));
    }
}

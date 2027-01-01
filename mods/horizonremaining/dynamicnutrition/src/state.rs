//! What is kept for each player: the part their client also needs, and the server's own notes.
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};

use crate::nutrient::{ALL, COUNT, INITIAL, MAX, Status, by_name};

/// How many meals are remembered.
const MEALS: usize = 32;
const DEATH_LOSS: f32 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Nutrition {
    pub levels: [f32; COUNT],
    /// The worst of the five, for announcements.
    pub status: Status,
    /// For each nutrient, whether its good or its bad effect runs.
    pub held: [Option<bool>; COUNT],
    /// Item ids, the newest last.
    pub meals: Vec<String>,
    pub ketosis: bool,
}

impl Default for Nutrition {
    fn default() -> Self {
        Self {
            levels: [INITIAL; COUNT],
            status: Status::Safe,
            held: [None; COUNT],
            meals: Vec::new(),
            ketosis: false,
        }
    }
}

impl Nutrition {
    /// As the player sees it.
    pub fn shown(&self, nutrient: usize) -> i32 {
        self.levels[nutrient].round() as i32
    }

    pub fn change(&mut self, by: [f32; COUNT]) {
        for (level, by) in self.levels.iter_mut().zip(by) {
            *level = (*level + by).clamp(0.0, MAX);
        }
    }

    pub fn remember(&mut self, item: &str) {
        self.meals.push(item.to_owned());
        let old = self.meals.len().saturating_sub(MEALS);
        self.meals.drain(..old);
    }

    /// What is above the start falls a little; what is below stays.
    pub fn die(&mut self) {
        for level in &mut self.levels {
            if *level > INITIAL {
                *level = (*level - DEATH_LOSS).max(INITIAL);
            }
        }
    }

    pub fn holding(&self, nutrient: usize) -> Option<Status> {
        self.held[nutrient].map(|good| if good { Status::OnTarget } else { Status::Malnourished })
    }

    pub fn overall(&self) -> Status {
        let of = |n| Status::of(n, self.levels[n], Some(self.status));
        (0..COUNT).map(of).min().unwrap_or_default()
    }

    pub fn deficient(&self) -> impl Iterator<Item = usize> {
        (0..COUNT).filter(|n| Status::of(*n, self.levels[*n], None) == Status::Malnourished)
    }

    fn encode(&self) -> Compound {
        let levels = ALL.iter().zip(self.levels);
        let levels = levels.map(|(n, level)| (n.name, Tag::Float(level.to_bits())));
        let held = ALL.iter().zip(self.held);
        let held = held.filter_map(|(n, good)| Some((n.name, Tag::Byte(good?.into()))));
        let meals = self.meals.iter().map(|id| Tag::String(id.as_str().into()));
        [
            ("values".into(), Tag::compound(levels)),
            ("last_status".into(), Tag::String(self.status.name().into())),
            ("effect_status".into(), Tag::compound(held)),
            ("meals".into(), Tag::List(meals.collect())),
            ("ketosis".into(), Tag::Byte(self.ketosis.into())),
        ]
        .into()
    }

    /// Anything missing or unknown is as on the first day; a value is never moved to another nutrient.
    fn decode(data: &Compound) -> Self {
        let mut read = Self::default();
        if let Some(Tag::Compound(values)) = data.get(&"values".into()) {
            for (name, value) in values {
                if let (Some(n), Tag::Float(bits)) = (name.to_string().ok().and_then(|name| by_name(&name)), value) {
                    let level = f32::from_bits(*bits);
                    read.levels[n] = if level.is_nan() { INITIAL } else { level.clamp(0.0, MAX) };
                }
            }
        }
        if let Some(Tag::Compound(held)) = data.get(&"effect_status".into()) {
            for (name, value) in held {
                if let (Some(n), Tag::Byte(good)) = (name.to_string().ok().and_then(|name| by_name(&name)), value) {
                    read.held[n] = Some(*good != 0);
                }
            }
        }
        if let Some(Tag::String(status)) = data.get(&"last_status".into()) {
            read.status = status.to_string().ok().and_then(|name| Status::by_name(&name)).unwrap_or_default();
        }
        if let Some(Tag::List(meals)) = data.get(&"meals".into()) {
            let ids = meals.iter().filter_map(|meal| match meal {
                Tag::String(id) => id.to_string().ok(),
                _ => None,
            });
            read.meals = ids.collect();
        }
        read.ketosis = matches!(data.get(&"ketosis".into()), Some(Tag::Byte(1)));
        read
    }
}

/// What only the server needs from one second to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// Food level and saturation a second ago; none before the first.
    pub food_points: f32,
    pub sustained_ticks: i32,
    pub was_malnourished: bool,
    pub ketosis_seconds: i32,
}

impl Notes {
    /// What was burned since the last call.
    pub fn burned(&mut self, food_points: f32) -> f32 {
        let before = std::mem::replace(&mut self.food_points, food_points);
        if before <= 0.0 { 0.0 } else { (before - food_points).max(0.0) }
    }

    fn encode(&self) -> Compound {
        [
            ("saved_food".into(), Tag::Float(self.food_points.to_bits())),
            ("sustained_ticks".into(), Tag::Int(self.sustained_ticks)),
            ("was_malnourished".into(), Tag::Byte(self.was_malnourished.into())),
            ("ketosis_seconds".into(), Tag::Int(self.ketosis_seconds)),
        ]
        .into()
    }

    fn decode(data: &Compound) -> Self {
        let int = |key: &str| match data.get(&key.into()) {
            Some(Tag::Int(value)) => *value,
            _ => 0,
        };
        Self {
            food_points: match data.get(&"saved_food".into()) {
                Some(Tag::Float(bits)) => f32::from_bits(*bits),
                _ => 0.0,
            },
            sustained_ticks: int("sustained_ticks"),
            was_malnourished: matches!(data.get(&"was_malnourished".into()), Some(Tag::Byte(1))),
            ketosis_seconds: int("ketosis_seconds"),
        }
    }
}

pub static NUTRITION: AttachmentType<Nutrition> = AttachmentType {
    namespace: "dynamicnutrition",
    name: "nutrition",
    default: Nutrition::default,
    codec: Some(AttachmentCodec {
        encode: |value| Ok(value.encode()),
        decode: |data| Ok::<_, AttachmentError>(Nutrition::decode(data)),
    }),
    copy_on_death: true,
    sync: true,
};

pub static NOTES: AttachmentType<Notes> = AttachmentType {
    namespace: "dynamicnutrition",
    name: "notes",
    default: Notes::default,
    codec: Some(AttachmentCodec {
        encode: |value| Ok(value.encode()),
        decode: |data| Ok::<_, AttachmentError>(Notes::decode(data)),
    }),
    copy_on_death: true,
    sync: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_reads_back() {
        let kept = Nutrition {
            levels: [0.0, 12.5, 99.9, 100.0, 50.0],
            status: Status::OnTarget,
            held: [None, Some(true), Some(false), None, None],
            meals: vec!["minecraft:bread".into(), "a:b".into()],
            ketosis: true,
        };
        assert_eq!(Nutrition::decode(&kept.encode()), kept);
        assert_eq!(Nutrition::decode(&Compound::new()), Nutrition::default());
        let notes = Notes { food_points: 31.5, sustained_ticks: 40, was_malnourished: true, ketosis_seconds: 7 };
        assert_eq!(Notes::decode(&notes.encode()), notes);
    }

    #[test]
    fn a_broken_save_does_no_harm() {
        let values = Tag::compound([
            ("fat", Tag::Float(900.0_f32.to_bits())),
            ("protein", Tag::Float(f32::NAN.to_bits())),
            ("sugar", Tag::Float(1.0_f32.to_bits())),
        ]);
        let read = Nutrition::decode(&[("values".into(), values)].into());
        assert_eq!(read.levels, [50.0, 50.0, 100.0, 50.0, 50.0]);
    }

    #[test]
    fn dying_takes_ten_but_never_below_the_start() {
        let mut nutrition = Nutrition { levels: [90.0, 55.0, 50.0, 20.0, 0.0], ..Nutrition::default() };
        nutrition.die();
        assert_eq!(nutrition.levels, [80.0, 50.0, 50.0, 20.0, 0.0]);
    }

    #[test]
    fn only_the_last_meals_are_remembered() {
        let mut nutrition = Nutrition::default();
        (0..40).for_each(|n| nutrition.remember(&n.to_string()));
        assert_eq!((nutrition.meals.len(), nutrition.meals[0].as_str()), (32, "8"));
    }

    #[test]
    fn the_worst_nutrient_is_the_status() {
        let mut nutrition = Nutrition { levels: [100.0; COUNT], ..Nutrition::default() };
        assert_eq!(nutrition.overall(), Status::OnTarget);
        nutrition.levels[1] = 74.0;
        assert_eq!(nutrition.overall(), Status::Safe);
        nutrition.status = Status::OnTarget;
        assert_eq!(nutrition.overall(), Status::OnTarget);
        nutrition.levels[4] = 1.0;
        assert_eq!(nutrition.overall(), Status::Malnourished);
        assert_eq!(nutrition.deficient().collect::<Vec<_>>(), [4]);
    }

    #[test]
    fn the_first_look_at_the_food_bar_burns_nothing() {
        let mut notes = Notes::default();
        assert_eq!([30.0, 28.5, 35.0].map(|points| notes.burned(points)), [0.0, 1.5, 0.0]);
    }
}

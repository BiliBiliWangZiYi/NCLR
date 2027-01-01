//! The game settings the boost manages, the values of each level, and which of them to write:
//! never one the player changed, never one costlier than theirs.

/// How hard the boost goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Off,
    Balanced,
    #[default]
    Max,
}

impl Level {
    /// In the order the settings page shows and stores them.
    pub const ALL: [Level; 3] = [Level::Off, Level::Balanced, Level::Max];
    pub fn name(self) -> &'static str {
        match self {
            Level::Off => "off",
            Level::Balanced => "balanced",
            Level::Max => "max",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Level::Off => "Off",
            Level::Balanced => "Balanced",
            Level::Max => "Max",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == text)
    }
}

/// The settings as plain values.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub render_distance: i32,
    pub simulation_distance: i32,
    /// Entity Distance (vanilla's `entityDistanceScaling`), 0.5 to 5.
    pub entity_distance: f32,
    /// 0 all, 1 decreased, 2 minimal.
    pub particles: u8,
    /// `true` (fancy), `fast` or `false`.
    pub clouds: String,
    pub entity_shadows: bool,
    pub biome_blend: i32,
    pub weather_radius: i32,
    pub improved_transparency: bool,
    /// One of `ENTITY_CULLING`.
    pub entity_culling: String,
    /// One of `LEAF_CULLING`.
    pub leaf_culling: String,
    pub fxaa: bool,
    pub taa: bool,
    pub translucent_batching: bool,
}

const CLOUDS: [&str; 3] = ["false", "fast", "true"];
const ENTITY_CULLING: [&str; 3] = ["off", "sync", "async"];
/// From the most faces drawn to the fewest.
const LEAF_CULLING: [&str; 5] = ["off", "hidden", "solid", "solid_aggressive", "hollow"];

impl Values {
    /// Each key with its value as text.
    pub fn fields(&self) -> [(&'static str, String); 14] {
        [
            ("render_distance", self.render_distance.to_string()),
            ("simulation_distance", self.simulation_distance.to_string()),
            ("entity_distance", self.entity_distance.to_string()),
            ("particles", self.particles.to_string()),
            ("clouds", self.clouds.clone()),
            ("entity_shadows", self.entity_shadows.to_string()),
            ("biome_blend", self.biome_blend.to_string()),
            ("weather_radius", self.weather_radius.to_string()),
            (
                "improved_transparency",
                self.improved_transparency.to_string(),
            ),
            ("entity_culling", self.entity_culling.clone()),
            ("leaf_culling", self.leaf_culling.clone()),
            ("fxaa", self.fxaa.to_string()),
            ("taa", self.taa.to_string()),
            (
                "translucent_batching",
                self.translucent_batching.to_string(),
            ),
        ]
    }

    /// Sets `key` from text; an unknown key or a value that doesn't parse changes nothing.
    fn set(&mut self, key: &str, value: &str) {
        fn put<T: std::str::FromStr>(slot: &mut T, value: &str) {
            if let Ok(value) = value.parse() {
                *slot = value;
            }
        }
        match key {
            "render_distance" => put(&mut self.render_distance, value),
            "simulation_distance" => put(&mut self.simulation_distance, value),
            "entity_distance" => put(&mut self.entity_distance, value),
            "particles" => put(&mut self.particles, value),
            "clouds" if CLOUDS.contains(&value) => self.clouds = value.into(),
            "entity_shadows" => put(&mut self.entity_shadows, value),
            "biome_blend" => put(&mut self.biome_blend, value),
            "weather_radius" => put(&mut self.weather_radius, value),
            "improved_transparency" => put(&mut self.improved_transparency, value),
            "entity_culling" if ENTITY_CULLING.contains(&value) => {
                self.entity_culling = value.into();
            }
            // Version 1 stored only whether it was on: a mode that is on already stays.
            "entity_culling" if value == "false" => self.entity_culling = "off".into(),
            "entity_culling" if value == "true" && self.entity_culling == "off" => {
                self.entity_culling = "sync".into();
            }
            "leaf_culling" if LEAF_CULLING.contains(&value) => self.leaf_culling = value.into(),
            "fxaa" => put(&mut self.fxaa, value),
            "taa" => put(&mut self.taa, value),
            "translucent_batching" => put(&mut self.translucent_batching, value),
            _ => {}
        }
    }

    /// `key=value` lines, as stored.
    pub fn text(&self) -> String {
        self.fields()
            .iter()
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect()
    }

    /// Stored `text` over `base`: keys missing or unreadable keep `base`'s.
    pub fn parse(text: &str, base: &Values) -> Values {
        let mut v = base.clone();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                v.set(key.trim(), value.trim());
            }
        }
        v
    }
}

/// Where the player's settings go: the level, and whether it may lower the distances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub level: Level,
    /// The boost may lower the render and simulation distances.
    pub cap_distance: bool,
}

/// The boost's values from the player's own `base`: never a setting costlier than theirs.
/// `upscaled` keeps TAA, which upscaling needs.
pub fn boost(to: Switch, upscaled: bool, base: &Values) -> Values {
    let mut v = base.clone();
    // (render, simulation, entity distance, particles, clouds, biome blend, weather radius, leaves)
    let (rd, sim, entity, particles, clouds, blend, weather, leaves) = match to.level {
        Level::Off => return v,
        Level::Balanced => (16, 8, 0.75, 1, "fast", 1, 5, "solid"),
        Level::Max => (12, 6, 0.5, 2, "false", 0, 3, "solid_aggressive"),
    };
    if to.cap_distance {
        v.render_distance = v.render_distance.min(rd);
        v.simulation_distance = v.simulation_distance.min(sim);
    }
    v.entity_distance = v.entity_distance.min(entity);
    v.particles = v.particles.max(particles);
    if rank(&CLOUDS, &v.clouds) > rank(&CLOUDS, clouds) {
        v.clouds = clouds.into();
    }
    v.biome_blend = v.biome_blend.min(blend);
    v.weather_radius = v.weather_radius.min(weather);
    v.entity_shadows = false;
    v.improved_transparency = false;
    if v.entity_culling == "off" {
        v.entity_culling = "sync".into();
    }
    v.translucent_batching = true;
    if rank(&LEAF_CULLING, &v.leaf_culling) < rank(&LEAF_CULLING, leaves) {
        v.leaf_culling = leaves.into();
    }
    if to.level == Level::Max {
        v.fxaa = false;
        v.taa = v.taa && upscaled;
    }
    v
}

fn rank(names: &[&str], name: &str) -> usize {
    names.iter().position(|n| *n == name).unwrap_or(0)
}

/// What is kept on disk while the boost is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The player's own values.
    pub own: Values,
    /// The boost's values. A setting that differs from them is one the player changed since.
    pub applied: Option<Values>,
    /// The values before the last switch, kept until the game's settings files hold the new
    /// ones: after a crash in between, the settings still have these, which are not the
    /// player's changes.
    pub previous: Option<Values>,
}

/// What a switch writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The game settings from now on.
    pub values: Values,
    /// What to keep; `None` when the player's own settings are back.
    pub record: Option<Record>,
}

/// The plan for `to` from the settings as they are (`current`) and what is `stored` from
/// earlier. A setting the player changed while boosted is theirs from then on: it is kept, and
/// is what Off gives back.
pub fn plan(to: Switch, upscaled: bool, current: &Values, stored: Option<&Record>) -> Plan {
    let now = current.fields();
    // Per setting: whether it is still as the boost left it.
    let mut ours = [true; 14];
    if let Some(record) = stored {
        let written: Vec<_> = [&record.applied, &record.previous]
            .into_iter()
            .flatten()
            .map(Values::fields)
            .collect();
        if !written.is_empty() {
            for (i, ours) in ours.iter_mut().enumerate() {
                *ours = written.iter().any(|w| w[i].1 == now[i].1);
            }
        }
    }
    let mut own = stored.map_or_else(|| current.clone(), |r| r.own.clone());
    let mut previous = stored
        .and_then(|r| r.applied.as_ref().or(r.previous.as_ref()))
        .unwrap_or(current)
        .clone();
    for ((key, value), ours) in now.iter().zip(ours) {
        if ours {
            previous.set(key, value);
        } else {
            own.set(key, value);
        }
    }
    let target = boost(to, upscaled, &own);
    let mut values = current.clone();
    for ((key, value), ours) in target.fields().iter().zip(ours) {
        if ours {
            values.set(key, value);
        }
    }
    Plan {
        values,
        record: (to.level != Level::Off).then_some(Record {
            own,
            applied: Some(target),
            previous: Some(previous),
        }),
    }
}

/// The settings that differ, for the chat: `render distance 32 → 12`.
pub fn changes(before: &Values, after: &Values) -> Vec<String> {
    before
        .fields()
        .into_iter()
        .zip(after.fields())
        .filter(|(b, a)| b.1 != a.1)
        .map(|((key, b), (_, a))| format!("{} {b} → {a}", key.replace('_', " ")))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const MAX: Switch = Switch {
        level: Level::Max,
        cap_distance: true,
    };
    pub(crate) const BALANCED: Switch = Switch {
        level: Level::Balanced,
        cap_distance: true,
    };
    pub(crate) const OFF: Switch = Switch {
        level: Level::Off,
        cap_distance: true,
    };

    pub(crate) fn mine() -> Values {
        Values {
            render_distance: 32,
            simulation_distance: 12,
            entity_distance: 1.0,
            particles: 0,
            clouds: "fast".into(),
            entity_shadows: true,
            biome_blend: 2,
            weather_radius: 10,
            improved_transparency: false,
            entity_culling: "off".into(),
            leaf_culling: "off".into(),
            fxaa: true,
            taa: false,
            translucent_batching: false,
        }
    }

    /// The record once the game's settings are saved.
    fn settled(plan: &Plan) -> Record {
        Record {
            previous: None,
            ..plan.record.clone().unwrap()
        }
    }

    #[test]
    fn values_round_trip_and_ignore_bad_lines() {
        let v = mine();
        let other = Values {
            render_distance: 2,
            leaf_culling: "hollow".into(),
            entity_culling: "async".into(),
            ..v.clone()
        };
        assert_eq!(Values::parse(&v.text(), &other), v);
        assert_eq!(Values::parse(&other.text(), &v), other);
        let odd = Values::parse(
            "render_distance=abc\nclouds=sometimes\nleaf_culling=SOLID\nnope=1\nparticles=2",
            &v,
        );
        assert_eq!(odd, Values { particles: 2, ..v });
    }

    #[test]
    fn version_1_files_read_the_entity_culling_switch() {
        let with = |mode: &str| Values {
            entity_culling: mode.into(),
            ..mine()
        };
        let read = |text: &str, now: &str| Values::parse(text, &with(now)).entity_culling;
        assert_eq!(read("entity_culling=false", "sync"), "off");
        assert_eq!(read("entity_culling=true", "off"), "sync");
        assert_eq!(read("entity_culling=true", "async"), "async");
    }

    #[test]
    fn max_is_never_costlier_than_yours() {
        let v = boost(MAX, false, &mine());
        assert_eq!((v.render_distance, v.simulation_distance), (12, 6));
        assert_eq!(
            (v.entity_distance, v.particles, v.clouds.as_str()),
            (0.5, 2, "false")
        );
        assert_eq!((v.biome_blend, v.weather_radius), (0, 3));
        assert!(v.translucent_batching && !v.entity_shadows && !v.fxaa);
        assert_eq!(v.entity_culling, "sync");
        assert_eq!(v.leaf_culling, "solid_aggressive");
        let low = Values {
            render_distance: 6,
            simulation_distance: 5,
            clouds: "false".into(),
            leaf_culling: "hollow".into(),
            entity_culling: "async".into(),
            ..mine()
        };
        let v = boost(BALANCED, false, &low);
        assert_eq!(
            (v.render_distance, v.simulation_distance, v.clouds.as_str()),
            (6, 5, "false")
        );
        assert_eq!(
            (v.leaf_culling.as_str(), v.entity_culling.as_str()),
            ("hollow", "async")
        );
        assert!(v.fxaa, "Balanced keeps anti-aliasing");
        assert_eq!(boost(OFF, false, &mine()), mine());
    }

    #[test]
    fn the_cap_and_upscaling_are_respected() {
        let uncapped = Switch {
            cap_distance: false,
            ..MAX
        };
        let v = boost(uncapped, false, &mine());
        assert_eq!((v.render_distance, v.simulation_distance), (32, 12));
        let taa = Values {
            taa: true,
            ..mine()
        };
        assert!(boost(MAX, true, &taa).taa);
        assert!(!boost(MAX, false, &taa).taa);
    }

    #[test]
    fn off_gives_your_settings_back() {
        let own = mine();
        let on = plan(MAX, false, &own, None);
        let record = settled(&on);
        assert_eq!(record.own, own);
        // A restart while boosted changes nothing.
        let again = plan(MAX, false, &on.values, Some(&record));
        assert_eq!(again.values, on.values);
        assert_eq!(settled(&again), record);
        let off = plan(OFF, false, &on.values, Some(&record));
        assert_eq!(
            off,
            Plan {
                values: own,
                record: None
            }
        );
        // Nothing stored: off leaves the settings as they are.
        assert_eq!(plan(OFF, false, &mine(), None).values, mine());
    }

    #[test]
    fn what_you_change_while_boosted_stays_yours() {
        let own = mine();
        let on = plan(MAX, false, &own, None);
        let mut now = on.values.clone();
        now.render_distance = 20;
        let mut record = settled(&on);
        // However often the game restarts.
        for _ in 0..3 {
            let again = plan(MAX, false, &now, Some(&record));
            assert_eq!(again.values, now);
            record = settled(&again);
        }
        let off = plan(OFF, false, &now, Some(&record));
        assert_eq!(off.values.render_distance, 20);
        assert_eq!(off.values.particles, own.particles);
        // Going to Balanced instead keeps it too, and remembers it as yours.
        let bal = plan(BALANCED, false, &now, Some(&record));
        assert_eq!(bal.values.render_distance, 20);
        assert_eq!(bal.values.particles, 1);
        assert_eq!(bal.record.unwrap().own.render_distance, 20);
    }

    #[test]
    fn switching_levels_starts_from_your_own() {
        let max = plan(MAX, false, &mine(), None);
        let record = settled(&max);
        let bal = plan(BALANCED, false, &max.values, Some(&record));
        assert_eq!(bal.values.render_distance, 16);
        assert_eq!(bal.values.clouds, "fast");
        assert!(bal.values.fxaa, "Balanced gives anti-aliasing back");
        let uncapped = Switch {
            cap_distance: false,
            ..MAX
        };
        let uncapped = plan(uncapped, false, &max.values, Some(&record));
        assert_eq!(uncapped.values.render_distance, 32);
    }

    #[test]
    fn a_crash_before_the_settings_are_saved_loses_nothing() {
        let own = mine();
        // Stored, but the game still has the old settings: first boost, then a level change.
        let first = plan(MAX, false, &own, None);
        let retry = plan(MAX, false, &own, first.record.as_ref());
        assert_eq!(retry.values, first.values);
        assert_eq!(plan(OFF, false, &own, first.record.as_ref()).values, own);

        let second = plan(BALANCED, false, &first.values, Some(&settled(&first)));
        let after = second.record.as_ref();
        assert_eq!(
            plan(BALANCED, false, &first.values, after).values,
            second.values
        );
        assert_eq!(plan(OFF, false, &first.values, after).values, own);
        // Only one of the game's two settings files was written.
        let mut half = first.values.clone();
        half.render_distance = second.values.render_distance;
        assert_eq!(plan(OFF, false, &half, after).values, own);
    }

    #[test]
    fn changes_read_well() {
        let after = Values {
            render_distance: 12,
            ..mine()
        };
        assert_eq!(changes(&mine(), &after), ["render distance 32 → 12"]);
        assert!(changes(&mine(), &mine()).is_empty());
    }
}

//! The floating icons Wynncraft puts where a tracked activity is. The server points the compass at
//! the same place, so the mod can show its own marker there and leave the icon out, as Wynntils does.
use crate::quest::Body;
use crate::waypoints::Marker;
use crate::world;
use std::collections::HashMap;

#[derive(Default)]
pub struct Signs {
    shown: HashMap<i32, &'static (char, &'static str, &'static str)>,
    /// Beams of light, and what they stand for.
    beams: HashMap<i32, &'static str>,
    beacons: HashMap<i32, &'static str>,
    compass: Option<[i32; 3]>,
}

/// The colours of Wynncraft's beams (Wynntils' ActivityBeaconKind). Lootruns have others.
const BEAMS: [(u32, &str); 11] = [
    (0x29_CC96, "Quest"),
    (0x33_B33B, "Quest"),
    (0xB3_8FAD, "Mini-quest"),
    (0x00_BDBF, "World event"),
    (0xA1_C3E6, "Discovery"),
    (0xFF_8C19, "Cave"),
    (0xCC_6677, "Dungeon"),
    (0xD6_401E, "Raid"),
    (0xF2_D349, "Boss altar"),
    (0x33_99CC, "Lootrun camp"),
    (0x1E_BF97, "Time trial"),
];

/// The colours of a lootrun's beacons (Wynntils' LootrunBeaconKind).
const BEACONS: [(u32, &str); 14] = [
    (0x00_FF80, "Green"),
    (0xFF_FF33, "Yellow"),
    (0x5C_5CE6, "Blue"),
    (0xA0_20F0, "Purple"),
    (0xBF_BFBF, "Gray"),
    (0xFF_9500, "Orange"),
    (0xFF_0000, "Red"),
    (0x80_8080, "Dark gray"),
    (0x55_FFFF, "Aqua"),
    (0xFF_3892, "Pink"),
    (0xE0_8AFF, "Violet"),
    (0x00_F010, "Crimson"),
    (0x00_F000, "Rainbow"),
    (0xFF_FFFF, "White"),
];

/// The colour of a lootrun's beacon. Gives nothing for data without an item.
fn beacon(data: &[u8]) -> Option<Option<&'static str>> {
    const ITEM: [u8; 2] = [23, 7];
    let at = data.windows(2).position(|two| two == ITEM)?;
    let item = &data[at + 2..];
    // A potion's contents: no kind, then a colour of its own.
    let colour = item.windows(6).find(|six| six[..3] == [0, 1, 0xFF]).map(|six| u32::from_be_bytes([0, six[3], six[4], six[5]]));
    Some(BEACONS.iter().find(|(rgb, _)| Some(*rgb) == colour).map(|(_, name)| *name))
}

/// A beam is a potion on display, in the beam's colour. Gives nothing for data without an item.
fn beam(data: &[u8]) -> Option<Option<&'static str>> {
    const ITEM: [u8; 2] = [23, 7];
    let at = data.windows(2).position(|two| two == ITEM)?;
    let item = &data[at + 2..];
    Some(BEAMS.iter().find(|(rgb, _)| item.windows(3).any(|three| three == &rgb.to_be_bytes()[1..])).map(|(_, name)| *name))
}

/// The icon's glyph (Wynntils' ActivityBeaconMarkerKind), what it stands for, and our icon.
static KINDS: [(char, &str, &str); 12] = [
    ('\u{E001}', "Boss altar", "boss_altar"),
    ('\u{E002}', "Discovery", "waypoint"),
    ('\u{E003}', "Cave", "cave"),
    ('\u{E004}', "Dungeon", "dungeon_entrance"),
    ('\u{E005}', "Lootrun camp", "lootrun_camp"),
    ('\u{E006}', "Mini-quest", "mini_quest_icon"),
    ('\u{E007}', "Quest", "quest_icon"),
    ('\u{E008}', "Raid", "raid_entrance"),
    ('\u{E009}', "Quest", "quest_icon"),
    ('\u{E00A}', "World event", "star"),
    ('\u{E00B}', "Mount enclosure", "mount_enclosure"),
    ('\u{E00C}', "Time trial", "time_trial_icon"),
];

fn kind(label: &str) -> Option<&'static (char, &'static str, &'static str)> {
    let mut chars = label.chars().filter(|c| !c.is_whitespace());
    let frame = [chars.next()?, chars.next()?, chars.next()?];
    let framed = frame[0] == '\u{CFFF8}' && ('\u{E010}'..='\u{E014}').contains(&frame[1]) && frame[2] == '\u{CFFDE}';
    let icon = chars.next().filter(|_| framed)?;
    KINDS.iter().find(|(glyph, ..)| *glyph == icon)
}

impl Signs {
    pub fn label(&mut self, entity: i32, text: &str) {
        match kind(text) {
            Some(kind) => drop(self.shown.insert(entity, kind)),
            None => drop(self.shown.remove(&entity)),
        }
    }

    /// Reads an entity's data for a beam.
    pub fn light(&mut self, body: &[u8]) {
        let mut body = Body(body);
        let Some(entity) = body.varint() else { return };
        match beacon(body.0) {
            Some(Some(name)) => drop(self.beacons.insert(entity, name)),
            Some(None) => drop(self.beacons.remove(&entity)),
            None => {}
        }
        match beam(body.0) {
            Some(Some(name)) => drop(self.beams.insert(entity, name)),
            Some(None) => drop(self.beams.remove(&entity)),
            None => {}
        }
    }

    pub fn any_beacon(&self) -> bool {
        !self.beacons.is_empty()
    }

    pub fn beacon(&self, entity: u32) -> Option<&'static str> {
        self.beacons.get(&(entity as i32)).copied()
    }

    /// Whether the beam is that of the tracked activity, which the mod marks itself.
    pub fn hides_beam(&self, entity: u32) -> bool {
        let name = self.beams.get(&(entity as i32));
        name.is_some_and(|name| self.shown.is_empty() || self.shown.values().any(|kind| kind.1 == *name))
    }

    pub fn hear(&mut self, packet: &str, body: &[u8]) {
        let mut body = Body(body);
        match packet {
            "minecraft:remove_entities" if !self.shown.is_empty() || !self.beams.is_empty() || !self.beacons.is_empty() => {
                for _ in 0..body.varint().unwrap_or(0) {
                    let Some(entity) = body.varint() else { return };
                    self.shown.remove(&entity);
                    self.beams.remove(&entity);
                    self.beacons.remove(&entity);
                }
            }
            "minecraft:set_default_spawn_position" => self.compass = pointed(body).or(self.compass),
            _ => {}
        }
    }

    pub fn hides(&self, entity: u32) -> bool {
        self.shown.contains_key(&(entity as i32))
    }

    /// Where the tracked activity is, under `name` if that is known.
    pub fn marker(&self, name: Option<&str>) -> Option<Marker> {
        let (_, kind, icon) = self.shown.values().next()?;
        Some(Marker { at: self.compass?, name: name.unwrap_or(kind).to_owned(), icon: world::icon(icon), colour: 0xFF_FFFF })
    }
}

/// A dimension's name, then a place packed as 26 bits of x, 26 of z and 12 of y.
fn pointed(mut body: Body<'_>) -> Option<[i32; 3]> {
    body.string()?;
    let packed = i64::from_be_bytes(body.0.get(..8)?.try_into().ok()?);
    Some([(packed >> 38) as i32, (packed << 52 >> 52) as i32, (packed << 26 >> 38) as i32])
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUEST: &str = "\u{CFFF8}\u{E011}\u{CFFDE}\u{E007}\n38m \u{E000}";

    #[test]
    fn an_activitys_icon_is_known_until_it_goes() {
        let mut signs = Signs::default();
        signs.label(300, QUEST);
        signs.label(301, "Aledar\nNPC");
        assert!(signs.hides(300) && !signs.hides(301));
        assert_eq!(signs.marker(None), None, "no place yet");

        let packed = (-805_i64 & 0x3FF_FFFF) << 38 | (-1590_i64 & 0x3FF_FFFF) << 12 | 67;
        let name = "minecraft:overworld";
        let body = [&[name.len() as u8], name.as_bytes(), &packed.to_be_bytes(), &[0; 8]].concat();
        signs.hear("minecraft:set_default_spawn_position", &body);
        let marker = signs.marker(Some("King's Recruit")).unwrap();
        assert_eq!((marker.at, marker.name.as_str()), ([-805, 67, -1590], "King's Recruit"));

        signs.hear("minecraft:remove_entities", &[1, 0xAC, 0x02]);
        assert!(!signs.hides(300) && signs.marker(None).is_none());
    }

    #[test]
    fn a_lootruns_beacons_are_known_by_colour() {
        let potion = |argb: u32| [&[23, 7, 1, 0xF1, 9, 2, 0, 42, 0, 1][..], &argb.to_be_bytes(), &[0, 0, 0xFF]].concat();
        assert_eq!([0xFFFF_9500, 0xFFFF_FFFF, 0xFF12_3456].map(|argb| beacon(&potion(argb))), [Some(Some("Orange")), Some(Some("White")), Some(None)]);
        assert_eq!(beacon(&[1, 2, 3]), None);
    }

    #[test]
    fn only_the_tracked_activitys_beam_is_hidden() {
        let potion = |entity: u8, rgb: u32| {
            [&[entity, 8, 1, 0, 23, 7, 1, 0xF1, 9, 2, 0, 42, 0, 1, 0xFF][..], &rgb.to_be_bytes()[1..], &[0, 0, 0xFF]].concat()
        };
        let mut signs = Signs::default();
        signs.light(&potion(5, 0xD6_401E));
        signs.light(&potion(6, 0x00_BDBF));
        signs.light(&potion(7, 0xFF_FF33));
        signs.label(300, "\u{CFFF8}\u{E011}\u{CFFDE}\u{E008}\n1567m");
        assert_eq!([5, 6, 7].map(|entity| signs.hides_beam(entity)), [true, false, false]);
        signs.light(&[5, 8, 1, 0, 0xFF]);
        assert!(signs.hides_beam(5), "data without an item changes nothing");
        signs.hear("minecraft:remove_entities", &[1, 5]);
        assert!(!signs.hides_beam(5));
        assert!(BEAMS.iter().all(|(_, name)| KINDS.iter().any(|kind| kind.1 == *name)));
    }

    #[test]
    fn every_icon_is_a_real_one() {
        assert!(KINDS.iter().all(|(_, _, icon)| crate::table_icons::DATA.lines().any(|line| line.split('\t').next() == Some(icon))));
    }
}

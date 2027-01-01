//! Decides, once a tick, whether the player has arrived somewhere that has a title.
use std::collections::{HashSet, VecDeque};

use crate::Title;
use crate::settings::{Settings, ShowWhen, Underground};
use crate::title_state::{Entry, Kind, TitleState};

/// Deeper than this under the surface is underground.
const UNDERGROUND_DEPTH: i32 = 8;
/// The columns, each way, asked whether a biome also exists at the surface nearby.
const SAMPLE_OFFSETS: [i32; 7] = [0, 16, -16, 32, -32, 48, -48];
const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
const RING: [(f64, f64); 8] = [
    (1.0, 0.0),
    (D, D),
    (0.0, 1.0),
    (-D, D),
    (-1.0, 0.0),
    (-D, -D),
    (0.0, -1.0),
    (D, -D),
];

/// What the tracker asks of the level the player is in. A chunk that has not arrived answers
/// None, never a default biome.
pub trait World {
    fn dimension(&self) -> &'static str;
    /// The block the player's feet are in.
    fn player(&self) -> Option<[i32; 3]>;
    fn biome(&self, pos: [i32; 3]) -> Option<String>;
    fn gliding(&self) -> bool;
    /// The player's language's text for a key.
    fn translate(&self, key: &str) -> Option<String>;
    fn has_sky(&self) -> bool;
    fn min_y(&self) -> i32;
    /// The first free block over the ground of each column. Leaves are not ground; water is.
    fn surfaces(&self, columns: &[(i32, i32)]) -> Vec<Option<i32>>;
    /// Whether something solid, not only water, is between `from` and `surface` in this column.
    fn solid_between(&self, x: i32, z: i32, from: i32, surface: i32) -> bool;
}

#[derive(Debug, Default)]
pub struct Tracker {
    dimension: Option<&'static str>,
    biome: Option<String>,
    /// The dimension just announced, until the first biome in it is decided.
    announced: Option<&'static str>,
    /// This biome's title was kept back underground, so climbing out counts as arriving.
    hidden: bool,
    /// The biome changed in flight and was not announced, so landing counts as arriving.
    glided: bool,
    /// The last names shown in this world, oldest first.
    recent: VecDeque<String>,
    /// Every name shown since the game started, whatever the world.
    ever: HashSet<String>,
}

impl Tracker {
    /// The player left the world.
    pub fn clear(&mut self) {
        *self = Self {
            ever: std::mem::take(&mut self.ever),
            ..Self::default()
        };
    }

    pub fn tick(&mut self, world: &dyn World, set: &Settings, titles: &mut TitleState) {
        if !set.enabled {
            return;
        }
        // Until the chunk is here nothing is decided, so the arrival is still an arrival later.
        let Some(pos) = world.player() else { return };
        let Some(biome) = world.biome(pos) else {
            return;
        };
        let dimension = world.dimension();
        let joined = self.dimension.is_none();
        if !joined && self.dimension != Some(dimension) {
            // No title of the world just left belongs in this one.
            titles.clear();
            if set.dimensions && !set.never_show.contains(dimension) {
                self.show(entry(world, set, dimension, Kind::Dimension), set, titles);
                self.announced = Some(dimension);
            }
        }
        self.dimension = Some(dimension);

        let gliding = set.hide_gliding && world.gliding();
        let landed = self.glided && !gliding;
        let changed = self.biome.as_ref() != Some(&biome);
        let surfaced = || self.hidden && below_surface(world, pos).is_none();
        if !changed && !landed && !surfaced() {
            return;
        }
        if gliding {
            self.glided = true;
            return;
        }
        self.glided = false;
        if changed && self.biome.is_some() && !deep_inside(world, pos, &biome, set.distance) {
            return;
        }
        if changed {
            titles.drop_waiting(set);
        }
        self.biome = Some(biome.clone());
        self.hidden = false;
        // A biome with its dimension's id is the same place, and was announced just now.
        let introduced = self.announced.take() == Some(biome.as_str());
        if introduced || joined && set.skip_spawn || set.never_show.contains(&biome) {
            return;
        }
        let mut entry = entry(world, set, &biome, Kind::Biome);
        if set.underground != Underground::Show && seen_from_underground(world, pos, &biome) {
            if set.underground == Underground::Hide {
                self.hidden = true;
                return;
            }
            entry.art = None;
        }
        // Landing where the flight began is not a repeat: it was never left on foot.
        let repeat = changed || !landed;
        if repeat && set.cooldown > 0 && titles.started_within(&entry.name, set.cooldown) {
            titles.return_to(&entry.name, set);
            return;
        }
        self.show(entry, set, titles);
    }

    fn show(&mut self, entry: Entry, set: &Settings, titles: &mut TitleState) {
        match set.show_when {
            ShowWhen::Always => {}
            ShowWhen::FirstTimeOnly => {
                if !self.ever.insert(entry.name.clone()) {
                    return;
                }
            }
            ShowWhen::NotSeenRecently => {
                if self.recent.contains(&entry.name) {
                    return;
                }
                self.recent.push_back(entry.name.clone());
                while self.recent.len() > set.remember {
                    self.recent.pop_front();
                }
            }
        }
        titles.show(entry, set);
    }
}

fn entry(world: &dyn World, set: &Settings, id: &str, kind: Kind) -> Entry {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let group = match kind {
        Kind::Dimension => "dimension",
        Kind::Biome => "biome",
    };
    Entry {
        id: id.into(),
        name: world
            .translate(&format!("{group}.{namespace}.{path}"))
            .unwrap_or_else(|| humanise(path)),
        art: Title::of(id).filter(|_| set.artwork),
        kind,
    }
}

/// `caves/frosted_grotto` as `Caves Frosted Grotto`, for a place no language names.
fn humanise(path: &str) -> String {
    path.split(['_', '/'])
        .filter_map(|word| {
            let mut letters = word.chars();
            let first = letters.next()?.to_uppercase();
            Some(first.chain(letters).collect::<String>())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn deep_inside(world: &dyn World, [x, y, z]: [i32; 3], biome: &str, distance: i32) -> bool {
    [distance, (distance + 1) / 2]
        .into_iter()
        .filter(|radius| *radius > 0)
        .flat_map(|radius| RING.map(|(dx, dz)| (dx * radius as f64, dz * radius as f64)))
        .filter_map(|(dx, dz)| world.biome([x + dx.round() as i32, y, z + dz.round() as i32]))
        .all(|there| there == biome)
}

/// The surface over the player, when they are far enough below it. Never in a dimension without
/// a sky: its ceiling would make all of it read as underground.
fn below_surface(world: &dyn World, [x, y, z]: [i32; 3]) -> Option<i32> {
    if !world.has_sky() {
        return None;
    }
    let surface = (*world.surfaces(&[(x, z)]).first()?)?;
    (y < surface - UNDERGROUND_DEPTH).then_some(surface)
}

/// A surface biome, met in a cave below it. A cave biome is nowhere at the surface, so it shows.
fn seen_from_underground(world: &dyn World, pos: [i32; 3], biome: &str) -> bool {
    let [x, y, z] = pos;
    let Some(surface) = below_surface(world, pos) else {
        return false;
    };
    // Deep water and open ravines are not caves. The block right over the head does not count.
    if !world.solid_between(x, z, y + 2, surface) {
        return false;
    }
    // Underground, a border can be tens of blocks from where it is at the surface, so one column
    // is not enough to tell.
    let columns: Vec<_> = SAMPLE_OFFSETS
        .iter()
        .flat_map(|dx| SAMPLE_OFFSETS.map(|dz| (x + dx, z + dz)))
        .collect();
    let floor = world.min_y();
    columns
        .iter()
        .zip(world.surfaces(&columns))
        .filter_map(|((x, z), top)| Some((*x, top.filter(|top| *top > floor + 1)?, *z)))
        .any(|(x, top, z)| world.biome([x, top, z]).as_deref() == Some(biome))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERWORLD: &str = "minecraft:overworld";
    const PLAINS: &str = "minecraft:plains";
    const FOREST: &str = "minecraft:forest";
    const LUSH: &str = "minecraft:lush_caves";

    /// Ground at y 64: plains for x < 0, forest from there on, lush caves below y 0.
    struct Flat {
        dimension: &'static str,
        pos: [i32; 3],
        loaded: bool,
        water_only: bool,
        cave: &'static str,
        gliding: bool,
    }

    impl Default for Flat {
        fn default() -> Self {
            Self {
                dimension: OVERWORLD,
                pos: [-100, 64, 0],
                loaded: true,
                water_only: false,
                cave: LUSH,
                gliding: false,
            }
        }
    }

    impl World for Flat {
        fn dimension(&self) -> &'static str {
            self.dimension
        }
        fn player(&self) -> Option<[i32; 3]> {
            Some(self.pos)
        }
        fn biome(&self, [x, y, _]: [i32; 3]) -> Option<String> {
            let biome = match self.dimension {
                "minecraft:the_nether" => "minecraft:nether_wastes",
                // With `cave` set, the main island ends at x 3.
                "minecraft:the_end" if x >= 3 && self.cave != LUSH => self.cave,
                "minecraft:the_end" => "minecraft:the_end",
                _ if y < 0 => self.cave,
                _ if x < 0 => PLAINS,
                _ => FOREST,
            };
            self.loaded.then(|| biome.into())
        }
        fn gliding(&self) -> bool {
            self.gliding
        }
        fn translate(&self, key: &str) -> Option<String> {
            (key == "biome.minecraft.forest").then(|| "Wald".into())
        }
        fn has_sky(&self) -> bool {
            self.dimension != "minecraft:the_nether"
        }
        fn min_y(&self) -> i32 {
            -64
        }
        fn surfaces(&self, columns: &[(i32, i32)]) -> Vec<Option<i32>> {
            columns.iter().map(|_| self.loaded.then_some(64)).collect()
        }
        fn solid_between(&self, _: i32, _: i32, from: i32, surface: i32) -> bool {
            !self.water_only && from < surface
        }
    }

    /// A player, going from place to place.
    #[derive(Default)]
    struct Trip {
        tracker: Tracker,
        titles: TitleState,
        set: Settings,
    }

    impl Trip {
        fn tick(&mut self, world: &Flat) {
            self.titles.tick(&self.set);
            self.tracker.tick(world, &self.set, &mut self.titles);
        }

        /// Stays until every title has played, and says which ones did, in order.
        fn visit(&mut self, world: Flat) -> Vec<String> {
            let mut seen: Vec<String> = Vec::new();
            for _ in 0..200 {
                self.tick(&world);
                if let Some((entry, _)) = self.titles.visible(1.0)
                    && seen.last() != Some(&entry.id)
                {
                    seen.push(entry.id.clone());
                }
            }
            seen
        }
    }

    fn with(change: impl FnOnce(&mut Settings)) -> Trip {
        let mut trip = Trip::default();
        change(&mut trip.set);
        trip
    }

    fn visit(places: impl IntoIterator<Item = Flat>) -> Vec<Vec<String>> {
        let mut trip = Trip::default();
        places.into_iter().map(|world| trip.visit(world)).collect()
    }

    const NOTHING: [&str; 0] = [];

    fn at(x: i32, y: i32) -> Flat {
        Flat {
            pos: [x, y, 0],
            ..Flat::default()
        }
    }

    #[test]
    fn joining_shows_the_biome_and_not_the_dimension() {
        assert_eq!(visit([at(-100, 64), at(-90, 64)]), [vec![PLAINS], vec![]]);
    }

    #[test]
    fn a_biome_counts_from_three_blocks_in() {
        let places = [at(-100, 64), at(0, 64), at(2, 64), at(3, 64), at(-3, 64)];
        assert_eq!(
            visit(places),
            [vec![PLAINS], vec![], vec![], vec![FOREST], vec![]]
        );
    }

    #[test]
    fn a_portal_shows_the_dimension_and_then_the_biome() {
        let nether = Flat {
            dimension: "minecraft:the_nether",
            pos: [0, 40, 0],
            ..Flat::default()
        };
        assert_eq!(
            visit([at(-100, 64), nether, at(-100, 64)]),
            [
                vec![PLAINS],
                vec!["minecraft:the_nether", "minecraft:nether_wastes"],
                vec![OVERWORLD, PLAINS],
            ]
        );
    }

    #[test]
    fn a_biome_named_like_its_dimension_is_not_shown_twice() {
        let end = Flat {
            dimension: "minecraft:the_end",
            ..Flat::default()
        };
        assert_eq!(visit([at(-100, 64), end])[1], ["minecraft:the_end"]);
    }

    #[test]
    fn a_portal_drops_the_title_of_the_world_left() {
        let mut trip = Trip::default();
        (0..12).for_each(|_| trip.tick(&at(-100, 64)));
        let nether = Flat {
            dimension: "minecraft:the_nether",
            ..Flat::default()
        };
        trip.tick(&nether);
        let (entry, alpha) = trip.titles.visible(1.0).unwrap();
        assert_eq!((entry.id.as_str(), alpha), ("minecraft:the_nether", 0.0));
    }

    #[test]
    fn a_chunk_that_has_not_arrived_decides_nothing() {
        let waiting = Flat {
            loaded: false,
            ..Flat::default()
        };
        assert_eq!(visit([waiting, at(-100, 64)]), [vec![], vec![PLAINS]]);
    }

    #[test]
    fn a_surface_biome_is_hidden_in_a_cave_until_the_player_climbs_out() {
        let places = [at(-100, 64), at(50, 30), at(50, 40), at(50, 60)];
        assert_eq!(visit(places), [vec![PLAINS], vec![], vec![], vec![FOREST]]);
    }

    #[test]
    fn a_cave_biome_shows_underground() {
        assert_eq!(visit([at(-100, 64), at(-100, -20)])[1], [LUSH]);
    }

    #[test]
    fn deep_water_is_not_a_cave() {
        let sea = Flat {
            pos: [50, 30, 0],
            water_only: true,
            ..Flat::default()
        };
        assert_eq!(visit([at(-100, 64), sea])[1], [FOREST]);
    }

    #[test]
    fn a_biome_without_art_is_shown_by_name() {
        let cave = Flat {
            pos: [-100, -20, 0],
            cave: "somemod:grotto",
            ..Flat::default()
        };
        assert_eq!(
            visit([at(-100, 64), cave, at(-100, 64)]),
            [vec![PLAINS], vec!["somemod:grotto"], vec![PLAINS]]
        );
    }

    #[test]
    fn the_surface_biome_is_found_beside_a_border() {
        // Some of the columns around x 10 are plains; the forest is still at the surface here.
        assert_eq!(visit([at(-100, 64), at(10, 30)])[1], NOTHING);
    }

    #[test]
    fn a_place_already_left_is_not_announced_late() {
        let mut trip = Trip::default();
        (0..12).for_each(|_| trip.tick(&at(-100, 64)));
        trip.tick(&at(50, 64));
        let cave = Flat {
            pos: [50, -20, 0],
            cave: "somemod:grotto",
            ..Flat::default()
        };
        assert_eq!(trip.visit(cave), [PLAINS, "somemod:grotto"]);
    }

    #[test]
    fn the_dimension_still_introduces_a_biome_whose_edge_the_player_arrives_at() {
        let end = |x, cave| Flat {
            dimension: "minecraft:the_end",
            pos: [x, 64, 0],
            cave,
            ..Flat::default()
        };
        let edge = "minecraft:end_highlands";
        let places = [at(-100, 64), end(1, edge), end(-100, edge)];
        assert_eq!(visit(places)[1..], [vec!["minecraft:the_end"], vec![]]);
    }

    #[test]
    fn names_come_from_the_language_and_else_from_the_id() {
        let named = |id, set: &Settings| entry(&Flat::default(), set, id, Kind::Biome);
        let mut set = Settings::default();
        assert_eq!(named(FOREST, &set).name, "Wald");
        assert!(named(FOREST, &set).art.is_some());
        assert_eq!(
            named("somemod:caves/old_grotto", &set).name,
            "Caves Old Grotto"
        );
        assert!(named("somemod:caves/old_grotto", &set).art.is_none());
        set.artwork = false;
        assert!(named(FOREST, &set).art.is_none());
    }

    #[test]
    fn switched_off_means_nothing_at_all() {
        let mut trip = with(|set| set.enabled = false);
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
    }

    #[test]
    fn dimensions_can_be_left_out() {
        let nether = || Flat {
            dimension: "minecraft:the_nether",
            ..Flat::default()
        };
        let mut trip = with(|set| set.dimensions = false);
        trip.visit(at(-100, 64));
        assert_eq!(trip.visit(nether()), ["minecraft:nether_wastes"]);
        let mut trip = with(|set| set.never_show = ["minecraft:the_nether".into()].into());
        trip.visit(at(-100, 64));
        assert_eq!(trip.visit(nether()), ["minecraft:nether_wastes"]);
    }

    #[test]
    fn places_on_the_list_are_never_shown() {
        let mut trip = with(|set| set.never_show = [FOREST.into()].into());
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(trip.visit(at(50, 64)), NOTHING);
    }

    #[test]
    fn the_biome_joined_in_can_be_skipped() {
        let mut trip = with(|set| set.skip_spawn = true);
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
        assert_eq!(trip.visit(at(50, 64)), [FOREST]);
        trip.tracker.clear();
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
    }

    #[test]
    fn the_distance_is_the_players() {
        let mut trip = with(|set| set.distance = 0);
        trip.visit(at(-100, 64));
        assert_eq!(trip.visit(at(0, 64)), [FOREST]);
        let mut trip = with(|set| set.distance = 10);
        trip.visit(at(-100, 64));
        assert_eq!(trip.visit(at(9, 64)), NOTHING);
        assert_eq!(trip.visit(at(10, 64)), [FOREST]);
    }

    #[test]
    fn a_surface_biome_in_a_cave_can_show_with_or_without_art() {
        for (underground, art) in [(Underground::Show, true), (Underground::PlainText, false)] {
            let mut trip = with(|set| set.underground = underground);
            trip.visit(at(-100, 64));
            trip.tick(&at(50, 30));
            let (entry, _) = trip.titles.visible(1.0).unwrap();
            assert_eq!((entry.id.as_str(), entry.art.is_some()), (FOREST, art));
        }
    }

    #[test]
    fn a_flight_is_announced_where_it_lands() {
        let flying = |x| Flat {
            gliding: true,
            ..at(x, 150)
        };
        let mut trip = with(|set| set.hide_gliding = true);
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(trip.visit(flying(50)), NOTHING);
        assert_eq!(trip.visit(at(50, 64)), [FOREST]);
        // Off, which is the default, flying is like walking.
        assert_eq!(visit([at(-100, 64), flying(50)])[1], [FOREST]);
    }

    #[test]
    fn a_title_does_not_repeat_within_its_cooldown() {
        let mut trip = with(|set| set.cooldown = 500);
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(trip.visit(at(50, 64)), [FOREST]);
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
        assert_eq!(trip.visit(at(50, 64)), NOTHING);
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
    }

    #[test]
    fn a_place_seen_recently_or_ever_can_be_passed_over() {
        let away = |trip: &mut Trip| {
            let grotto = Flat {
                cave: "somemod:grotto",
                ..at(-100, -20)
            };
            trip.visit(grotto)
        };
        let mut trip = with(|set| (set.show_when, set.remember) = (ShowWhen::NotSeenRecently, 2));
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(trip.visit(at(50, 64)), [FOREST]);
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
        assert_eq!(away(&mut trip).len(), 1);
        assert_eq!(trip.visit(at(50, 64)), NOTHING, "one of the last two");
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);

        let mut trip = with(|set| set.show_when = ShowWhen::FirstTimeOnly);
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(away(&mut trip).len(), 1);
        trip.tracker.clear();
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
    }

    #[test]
    fn landing_where_the_flight_began_is_announced_once_whatever_the_cooldown() {
        let mut trip = with(|set| (set.hide_gliding, set.cooldown) = (true, 10_000));
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        let flight = Flat {
            gliding: true,
            ..at(50, 150)
        };
        assert_eq!(trip.visit(flight), NOTHING);
        assert_eq!(trip.visit(at(-100, 64)), [PLAINS]);
        assert_eq!(trip.visit(at(-100, 64)), NOTHING);
    }
}

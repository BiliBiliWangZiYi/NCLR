//! The world as tables: map tiles, icons, places, markers, gathering nodes and territories, and
//! the maths between world and screen. The tables are made by tools/make_map.py from Wynntils'
//! open data; the zoom levels and fades follow Wynntils' MapRenderer and poi classes.
use std::sync::OnceLock;

pub const WAYPOINT_ICONS: usize = 14;
/// Where Wynntils centres the map of the whole world.
pub const WORLD_CENTRE: [f64; 2] = [-360.0, -3000.0];
/// `[x, z, width, height]` of the ground the overview picture shows.
pub const MAINLAND: [i32; 4] = [-2560, -6144, 4608, 6144];
pub const OVERVIEW: [i32; 2] = [1152, 1536];

macro_rules! table {
    ($name:ident, $row:ty, $table:expr, $read:expr) => {
        pub fn $name() -> &'static [$row] {
            static LIST: OnceLock<Vec<$row>> = OnceLock::new();
            LIST.get_or_init(|| $table.lines().filter_map($read).collect())
        }
    };
}
table!(icons, Icon, crate::table_icons::DATA, icon_row);
table!(tiles, Tile, crate::table_tiles::DATA, tile_row);
table!(markers, Marker, crate::table_markers::DATA, marker_row);
table!(places, Place, crate::table_places::DATA, place_row);
table!(resources, Resource, crate::table_nodes::DATA, resource_row);
table!(ships, Ship, crate::table_ships::DATA, ship_row);
table!(territories, Territory, crate::table_territories::DATA, territory_row);

/// A picture in the icon sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    pub name: &'static str,
    pub at: [i32; 2],
    pub size: [i32; 2],
}

fn numbers<const N: usize>(parts: &mut std::str::Split<'static, char>) -> Option<[i32; N]> {
    let mut all = [0; N];
    for one in &mut all {
        *one = parts.next()?.parse().ok()?;
    }
    Some(all)
}

fn icon_row(line: &'static str) -> Option<Icon> {
    let mut parts = line.split('\t');
    let name = parts.next()?;
    let [x, y, w, h] = numbers(&mut parts)?;
    Some(Icon { name, at: [x, y], size: [w, h] })
}

/// The icon's place in the sheet; the first one for a name that isn't there.
pub fn icon(name: &str) -> usize {
    icons().iter().position(|i| i.name == name).unwrap_or(0)
}

/// A map picture, one pixel a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    /// `[x, z, width, height]`
    pub rect: [i32; 4],
}

fn tile_row(line: &'static str) -> Option<Tile> {
    Some(Tile { rect: numbers(&mut line.split('\t'))? })
}

pub fn mapped(x: f64, z: f64) -> bool {
    tiles().iter().any(|t| {
        let [west, north, w, h] = t.rect.map(f64::from);
        (west..west + w).contains(&x) && (north..north + h).contains(&z)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Service,
    Cave,
    Combat,
    Travel,
    Miniquest,
    Quest,
}

impl Kind {
    /// In drawing order: the last ones end up on top.
    pub const ALL: [Self; 6] =
        [Self::Service, Self::Cave, Self::Combat, Self::Travel, Self::Miniquest, Self::Quest];
    pub fn setting(self) -> &'static str {
        match self {
            Self::Service => "map_service",
            Self::Cave => "map_cave",
            Self::Combat => "map_combat",
            Self::Travel => "map_travel",
            Self::Miniquest | Self::Quest => crate::map::QUESTS,
        }
    }
    /// The zoom from which the icons show in full.
    pub fn zoom(self) -> f32 {
        match self {
            Self::Service => 0.8,
            Self::Cave | Self::Miniquest => 0.28,
            Self::Combat | Self::Travel | Self::Quest => 0.166,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub kind: Kind,
    pub icon: usize,
    pub at: [i32; 3],
    pub level: i32,
    pub name: &'static str,
}

fn marker_row(line: &'static str) -> Option<Marker> {
    let mut parts = line.split('\t');
    let kind = match parts.next()? {
        "service" => Kind::Service,
        "cave" => Kind::Cave,
        "combat" => Kind::Combat,
        "travel" => Kind::Travel,
        "miniquest" => Kind::Miniquest,
        "quest" => Kind::Quest,
        _ => return None,
    };
    let icon = icon(parts.next()?);
    let [x, y, z, level] = numbers(&mut parts)?;
    Some(Marker { kind, icon, at: [x, y, z], level, name: parts.next()? })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Province,
    City,
    Town,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub layer: Layer,
    pub level: &'static str,
    pub at: [i32; 2],
    pub name: &'static str,
}

fn place_row(line: &'static str) -> Option<Place> {
    let mut parts = line.split('\t');
    let layer = match parts.next()? {
        "1" => Layer::Province,
        "2" => Layer::City,
        _ => Layer::Town,
    };
    let level = parts.next()?;
    let at = numbers(&mut parts)?;
    Some(Place { layer, level, at, name: parts.next()? })
}

impl Layer {
    /// Big names show from afar, small ones from near, and all give way to the icons up close.
    pub fn alpha(self, zoom: f32) -> f32 {
        let fade = |from: f32, to: f32| ((zoom - from) / (to - from)).clamp(0.0, 1.0);
        let alpha = match (zoom >= 1.0, self) {
            (true, Self::Province) => 0.0,
            (true, Self::City) => 1.0 - fade(1.0, 1.3),
            (true, Self::Town) => 1.0 - fade(1.5, 2.3),
            (false, Self::Province) => 1.0 - fade(0.2, 0.25),
            (false, Self::City) => 1.0,
            (false, Self::Town) => fade(0.2, 0.25),
        };
        alpha * 0.9
    }
    pub fn colour(self) -> u32 {
        match self {
            Self::Province => 0x0055_FFFF,
            Self::City => 0x00FF_FF55,
            Self::Town => 0x00FF_FFFF,
        }
    }
}

/// All the nodes of one gathering resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    pub profession: &'static str,
    pub level: i32,
    pub name: &'static str,
    pub at: Vec<[i32; 2]>,
}

fn resource_row(line: &'static str) -> Option<Resource> {
    let mut parts = line.split('\t');
    let profession = parts.next()?;
    let [level] = numbers(&mut parts)?;
    let name = parts.next()?;
    let spot = |s: &str| {
        let (x, z) = s.split_once(',')?;
        Some([x.parse().ok()?, z.parse().ok()?])
    };
    Some(Resource { profession, level, name, at: parts.next()?.split(' ').filter_map(spot).collect() })
}

/// A place the seaskipper sails to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ship {
    /// `[west, north, east, south]`
    pub rect: [i32; 4],
    pub level: i32,
    pub name: &'static str,
}

fn ship_row(line: &'static str) -> Option<Ship> {
    let mut parts = line.split('\t');
    let rect = numbers(&mut parts)?;
    Some(Ship { rect, level: parts.next()?.parse().ok()?, name: parts.next()? })
}

impl Ship {
    pub fn centre(&self) -> [f64; 2] {
        let [west, north, east, south] = self.rect.map(f64::from);
        [(west + east) / 2.0, (north + south) / 2.0]
    }
    pub fn contains(&self, at: [f64; 2]) -> bool {
        let [west, north, east, south] = self.rect.map(f64::from);
        (west..=east).contains(&at[0]) && (north..=south).contains(&at[1])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Territory {
    /// `[west, north, east, south]`
    pub rect: [i32; 4],
    pub makes: &'static str,
    pub name: &'static str,
    pub links: Vec<&'static str>,
}

fn territory_row(line: &'static str) -> Option<Territory> {
    let mut parts = line.split('\t');
    let rect = numbers(&mut parts)?;
    let (makes, name) = (parts.next()?, parts.next()?);
    let links = parts.next()?.split('|').filter(|l| !l.is_empty()).collect();
    Some(Territory { rect, makes, name, links })
}

impl Territory {
    pub fn centre(&self) -> [f64; 2] {
        let [west, north, east, south] = self.rect.map(f64::from);
        [(west + east) / 2.0, (north + south) / 2.0]
    }
    pub fn contains(&self, at: [f64; 2]) -> bool {
        let [west, north, east, south] = self.rect.map(f64::from);
        (west..=east).contains(&at[0]) && (north..=south).contains(&at[1])
    }
    pub fn colour(&self) -> u32 {
        match self.makes {
            "ore" => 0x00C8_D2DC,
            "wood" => 0x00C6_8A4A,
            "crop" => 0x00F5_D442,
            "fish" => 0x004A_B8F0,
            "emerald" => 0x0046_D868,
            _ => 0x00E0_6BE8,
        }
    }
}

/// Quests and miniquests whose name holds `search`, nearest first.
pub fn quests(search: &str, from: [f64; 3]) -> Vec<Marker> {
    let search = search.trim().to_lowercase();
    let mut found: Vec<Marker> = markers()
        .iter()
        .filter(|m| matches!(m.kind, Kind::Quest | Kind::Miniquest))
        .filter(|m| m.name.to_lowercase().contains(&search))
        .copied()
        .collect();
    found.sort_by(|a, b| distance(a.at, from).total_cmp(&distance(b.at, from)));
    found
}

/// The nearest service called so. The start of a name wins over its middle.
pub fn service(typed: &str, from: [f64; 3]) -> Option<Marker> {
    // How players say it, and how the map does.
    const SAID: [(&str, &str); 6] = [("identifier", "item identifier"), ("id", "item identifier"), ("market", "trade market"), ("tm", "trade market"), ("armor", "armour"), ("pots", "potion")];
    let typed = typed.trim().to_lowercase();
    let wanted = SAID.iter().find(|(said, _)| *said == typed).map_or(typed.as_str(), |(_, name)| name);
    let near = |fits: &dyn Fn(&str) -> bool| {
        let all = markers().iter().filter(|m| m.kind == Kind::Service && fits(&m.name.to_lowercase()));
        all.min_by(|a, b| distance(a.at, from).total_cmp(&distance(b.at, from))).cloned()
    };
    if wanted.is_empty() {
        return None;
    }
    near(&|name| name.starts_with(wanted)).or_else(|| near(&|name| name.contains(wanted)))
}

/// Squared.
pub fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// Level distance: heights would make a quest under a mountain look far away.
pub fn distance(at: [i32; 3], from: [f64; 3]) -> f64 {
    (f64::from(at[0]) + 0.5 - from[0]).hypot(f64::from(at[2]) + 0.5 - from[2])
}

pub const ZOOM_LEVELS: [f32; 2] = [1.0, 100.0];

/// GUI pixels per block at a zoom level: 0.2 to 10 screen pixels, in even steps to the eye.
pub fn zoom_of(level: f32, gui_scale: f32) -> f32 {
    0.2 * 50.0_f32.powf((level - 1.0) / 99.0) / gui_scale
}

/// A rectangle of the screen that looks down on the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// `[x, y, width, height]` in GUI pixels.
    pub rect: [f32; 4],
    /// World x and z in the middle.
    pub centre: [f64; 2],
    /// GUI pixels per block.
    pub zoom: f32,
    /// Radians the ground is turned by, clockwise; 0 has north up.
    pub turn: f32,
}

impl View {
    pub fn middle(&self) -> [f32; 2] {
        let [x, y, w, h] = self.rect;
        [x + w / 2.0, y + h / 2.0]
    }
    pub fn to_screen(&self, x: f64, z: f64) -> [f32; 2] {
        let [mx, my] = self.middle();
        let dx = (x - self.centre[0]) as f32 * self.zoom;
        let dy = (z - self.centre[1]) as f32 * self.zoom;
        let (sin, cos) = self.turn.sin_cos();
        [mx + dx * cos - dy * sin, my + dx * sin + dy * cos]
    }
    /// The world under a screen point of a map with north up.
    pub fn to_world(&self, at: [f32; 2]) -> [f64; 2] {
        let [mx, my] = self.middle();
        [
            self.centre[0] + f64::from((at[0] - mx) / self.zoom),
            self.centre[1] + f64::from((at[1] - my) / self.zoom),
        ]
    }
    pub fn contains(&self, at: [f32; 2]) -> bool {
        inside(self.rect, at)
    }
    /// Moves the middle towards a place, fast at first, by as much as `ms` milliseconds allow.
    pub fn glide(&mut self, to: [f64; 2], ms: f64) {
        const SPEED: f64 = 110.0;
        let part = 1.0 - (-ms / SPEED).exp();
        for (centre, to) in self.centre.iter_mut().zip(to) {
            let left = to - *centre;
            *centre = if (left * f64::from(self.zoom)).abs() < 0.3 { to } else { *centre + left * part };
        }
    }
    /// Changes the zoom with the world point under `at` staying under it.
    pub fn zoom_at(&mut self, at: [f32; 2], zoom: f32) {
        let before = self.to_world(at);
        self.zoom = zoom;
        let after = self.to_world(at);
        self.centre[0] += before[0] - after[0];
        self.centre[1] += before[1] - after[1];
    }
    pub fn drag(&mut self, by: [f32; 2]) {
        self.centre[0] -= f64::from(by[0] / self.zoom);
        self.centre[1] -= f64::from(by[1] / self.zoom);
    }
    /// Whether the box `[x, z, width, height]` can be seen, however the map is turned.
    pub fn sees(&self, rect: [i32; 4]) -> bool {
        let [x, z, w, h] = rect.map(f64::from);
        let reach = f64::from(self.rect[2].hypot(self.rect[3]) / 2.0 / self.zoom);
        x - reach < self.centre[0]
            && x + w + reach > self.centre[0]
            && z - reach < self.centre[1]
            && z + h + reach > self.centre[1]
    }
}

pub fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    let [x, y, w, h] = rect;
    (x..x + w).contains(&at[0]) && (y..y + h).contains(&at[1])
}

/// How opaque an icon is that shows in full from `full` on.
pub fn icon_alpha(zoom: f32, full: f32) -> f32 {
    const FADE: f32 = 0.4;
    if full <= 0.0 {
        return 1.0;
    }
    let from = full * (1.0 - FADE);
    ((zoom - from) / (full - from)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_is_found_by_how_players_say_it() {
        let name = |typed| service(typed, [-819.0, 70.0, -1581.0]).map(|m| m.name);
        assert_eq!([name("market"), name("black"), name("scribing"), name("")], [Some("Trade Market"), Some("Blacksmith"), Some("Scribing Station"), None]);
        let at = service("blacksmith", [-819.0, 70.0, -1581.0]).unwrap().at;
        assert!(distance(at, [-819.0, 70.0, -1581.0]) < 200.0, "one in Ragni");
    }

    #[test]
    fn the_map_glides_to_a_place_and_stays_there() {
        let mut view = View { rect: [0.0, 0.0, 100.0, 100.0], centre: [0.0, 0.0], zoom: 1.0, turn: 0.0 };
        view.glide([1000.5, -20.5], 16.0);
        assert!(view.centre[0] > 50.0 && view.centre[0] < 1000.0);
        for _ in 0..120 {
            view.glide([1000.5, -20.5], 16.0);
        }
        assert_eq!(view.to_screen(1000.5, -20.5), view.middle());
    }

    #[test]
    fn every_line_of_every_table_reads() {
        assert_eq!(icons().len(), crate::table_icons::DATA.lines().count());
        assert_eq!(tiles().len(), crate::table_tiles::DATA.lines().count());
        assert_eq!(markers().len(), crate::table_markers::DATA.lines().count());
        assert_eq!(places().len(), crate::table_places::DATA.lines().count());
        assert_eq!(resources().len(), crate::table_nodes::DATA.lines().count());
        assert_eq!(territories().len(), crate::table_territories::DATA.lines().count());
    }

    #[test]
    fn markers_name_real_icons_and_links_real_territories() {
        for line in crate::table_markers::DATA.lines() {
            let name = line.split('\t').nth(1).unwrap();
            assert!(icons().iter().any(|i| i.name == name), "{name}");
        }
        let known = |name: &str| territories().iter().any(|t| t.name == name);
        assert!(territories().iter().flat_map(|t| &t.links).all(|l| known(l)));
    }

    #[test]
    fn quests_lie_on_the_map() {
        let off = |m: &&Marker| !mapped(f64::from(m.at[0]), f64::from(m.at[2]));
        let lost: Vec<&str> = quests("", [0.0; 3]).iter().filter(|m| off(m)).map(|m| m.name).collect();
        assert!(lost.is_empty(), "{lost:?}");
    }

    #[test]
    fn a_turned_map_turns_about_its_middle() {
        let mut view = View { rect: [10.0, 20.0, 100.0, 100.0], centre: [5.0, 5.0], zoom: 2.0, turn: 0.0 };
        assert_eq!(view.to_screen(5.0, -5.0), [60.0, 50.0]);
        // Facing east puts east, which was on the right, at the top.
        view.turn = (180.0_f32 - -90.0).to_radians();
        let [x, y] = view.to_screen(15.0, 5.0);
        assert!((x - 60.0).abs() < 1e-3 && (y - 50.0).abs() < 1e-3, "{x} {y}");
    }

    #[test]
    fn zooming_keeps_the_point_under_the_mouse() {
        let mut view = View { rect: [10.0, 20.0, 300.0, 200.0], centre: [-1976.0, -5644.0], zoom: 0.5, turn: 0.0 };
        let mouse = [70.0, 150.0];
        let before = view.to_world(mouse);
        view.zoom_at(mouse, 3.0);
        let after = view.to_world(mouse);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
    }

    #[test]
    fn zoom_levels_span_wynntils_range() {
        assert!((zoom_of(1.0, 1.0) - 0.2).abs() < 1e-6);
        assert!((zoom_of(100.0, 2.0) - 5.0).abs() < 1e-3);
        assert_eq!(icon_alpha(0.4, 0.8), 0.0);
        assert_eq!(icon_alpha(0.8, 0.8), 1.0);
    }

    #[test]
    fn quests_are_searched_by_name_nearest_first() {
        let from = [-1976.0, 63.0, -5644.0];
        let all = quests("", from);
        assert!(all.len() > 100);
        assert!(all.is_sorted_by(|a, b| distance(a.at, from) <= distance(b.at, from)));
        let first = all[0];
        assert!(quests(&first.name.to_uppercase(), from).contains(&first));
        assert!(quests("no such quest", from).is_empty());
    }
}

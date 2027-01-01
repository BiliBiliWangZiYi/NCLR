//! The player's saved waypoints, and the markers they are following right now.
use crate::world::{WAYPOINT_ICONS, distance, icon, icons};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// Fades with the zoom, as other icons do.
    #[default]
    Default,
    Always,
    Hidden,
}

impl Visibility {
    pub const ALL: [(Self, &str); 3] =
        [(Self::Default, "Default"), (Self::Always, "Always visible"), (Self::Hidden, "Hidden")];
    pub fn label(self) -> &'static str {
        Self::ALL[self as usize].1
    }
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 3].0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waypoint {
    pub at: [i32; 3],
    pub name: String,
    /// Index into the icon sheet, below `WAYPOINT_ICONS`.
    pub icon: usize,
    /// `0xRRGGBB`
    pub colour: u32,
    pub visibility: Visibility,
}

impl Waypoint {
    /// The zoom from which it shows in full; None when it never does.
    pub fn zoom(&self) -> Option<f32> {
        match self.visibility {
            Visibility::Always => Some(0.0),
            Visibility::Hidden => None,
            Visibility::Default if ["chest_t1", "chest_t2"].contains(&icons()[self.icon].name) => Some(0.8),
            Visibility::Default => Some(0.28),
        }
    }
    pub fn marker(&self) -> Marker {
        Marker { at: self.at, name: self.name.clone(), icon: self.icon, colour: self.colour }
    }
}

/// A place the player is heading for: shown in the world, on the minimap and on the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub at: [i32; 3],
    pub name: String,
    pub icon: usize,
    pub colour: u32,
}

const MOST: usize = 1000;

pub fn save(waypoints: &[Waypoint]) -> String {
    let line = |w: &Waypoint| {
        let [x, y, z] = w.at;
        let (icon, look) = (icons()[w.icon].name, w.visibility as usize);
        format!("{x}\t{y}\t{z}\t{icon}\t{:06x}\t{look}\t{}\n", w.colour, w.name)
    };
    waypoints.iter().map(line).collect()
}

/// Reads what `save` wrote, leaving out broken lines.
pub fn load(text: &str) -> Vec<Waypoint> {
    let waypoint = |line: &str| {
        let mut parts = line.splitn(7, '\t');
        let mut number = || parts.next()?.trim().parse().ok();
        let at = [number()?, number()?, number()?];
        let icon = Some(icon(parts.next()?)).filter(|i| *i < WAYPOINT_ICONS)?;
        let colour = colour(parts.next()?)?;
        let visibility = Visibility::ALL.get(parts.next()?.parse::<usize>().ok()?)?.0;
        Some(Waypoint { at, name: tidy(parts.next()?), icon, colour, visibility })
    };
    text.lines().filter_map(waypoint).take(MOST).collect()
}

/// A name that stays on its line of the file and has no colour codes.
pub fn tidy(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && *c != '§').take(40).collect::<String>().trim().to_owned()
}

/// `#RRGGBB`, with or without the `#`.
pub fn colour(text: &str) -> Option<u32> {
    let digits = text.trim().trim_start_matches('#');
    let hex = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

/// Adds the ones that aren't there yet; answers how many.
pub fn merge(waypoints: &mut Vec<Waypoint>, more: Vec<Waypoint>) -> usize {
    let before = waypoints.len();
    for one in more {
        if waypoints.len() < MOST && !waypoints.contains(&one) {
            waypoints.push(one);
        }
    }
    waypoints.len() - before
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Added,
    Name,
    Icon,
    Distance,
}

impl Sort {
    const ALL: [(Self, &str); 4] = [
        (Self::Added, "Sort: added"),
        (Self::Name, "Sort: name"),
        (Self::Icon, "Sort: icon"),
        (Self::Distance, "Sort: distance"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL[self as usize].1
    }
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 4].0
    }
}

/// Which waypoints to list, as indices.
pub fn listed(waypoints: &[Waypoint], search: &str, sort: Sort, from: [f64; 3]) -> Vec<usize> {
    let search = search.trim().to_lowercase();
    let mut list: Vec<usize> =
        (0..waypoints.len()).filter(|i| waypoints[*i].name.to_lowercase().contains(&search)).collect();
    match sort {
        Sort::Added => {}
        Sort::Name => list.sort_by_key(|i| waypoints[*i].name.to_lowercase()),
        Sort::Icon => list.sort_by_key(|i| waypoints[*i].icon),
        Sort::Distance => list.sort_by(|a, b| {
            distance(waypoints[*a].at, from).total_cmp(&distance(waypoints[*b].at, from))
        }),
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waypoint(at: [i32; 3], name: &str) -> Waypoint {
        Waypoint { at, name: name.into(), icon: 4, colour: 0xFF8800, visibility: Visibility::Always }
    }

    #[test]
    fn waypoints_survive_saving_and_broken_lines_are_left_out() {
        let list = vec![waypoint([1, -2, 3], "Tower of Ascension"), waypoint([4, 5, 6], "")];
        assert_eq!(load(&save(&list)), list);
        let broken = "x\ty\n1\t2\t3\tquest_icon\tffffff\t0\tNot a waypoint icon\n1\t2\t3\tflag\tzzz\t0\tHere\n";
        assert!(load(broken).is_empty());
        assert_eq!(load(&format!("{broken}{}", save(&list))), list);
    }

    #[test]
    fn importing_twice_adds_nothing_new() {
        let mut list = vec![waypoint([1, 2, 3], "A")];
        let more = vec![waypoint([1, 2, 3], "A"), waypoint([1, 2, 3], "B")];
        assert_eq!(merge(&mut list, more.clone()), 1);
        assert_eq!(merge(&mut list, more), 0);
    }

    #[test]
    fn names_and_colours_are_checked() {
        assert_eq!(tidy(" a\tb\n§c "), "abc");
        assert_eq!(colour("#ff8800"), Some(0xFF8800));
        assert_eq!(colour("+f8800"), None);
        assert_eq!(colour("#fff"), None);
    }

    #[test]
    fn the_list_is_searched_and_sorted() {
        let list = [waypoint([100, 0, 0], "Beta"), waypoint([5, 0, 0], "alpha"), waypoint([50, 0, 0], "Gamma")];
        let order = |search, sort| listed(&list, search, sort, [0.0; 3]);
        assert_eq!(order("", Sort::Name), [1, 0, 2]);
        assert_eq!(order("", Sort::Distance), [1, 2, 0]);
        assert_eq!(order("AM", Sort::Added), [2]);
    }
}

//! What the menu knows of the installed mods, and how it searches, sorts, nests and counts them.
//! Plain Rust, free of any Horizon type.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// A mod's square icon.
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    /// A GUI sprite of the game, [`SPRITE`] pixels a side.
    Sprite(String),
    /// [`ICON`] pixels a side, `0xAARRGGBB`, for when the game has no room for a sprite.
    Pixels(Arc<[u32]>),
}
pub const ICON: usize = 24;
pub const SPRITE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Library,
    Client,
    Deprecated,
    Modpack,
    Minecraft,
}

impl Badge {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.trim() {
            "library" => Self::Library,
            "client" => Self::Client,
            "deprecated" => Self::Deprecated,
            "modpack" => Self::Modpack,
            "minecraft" => Self::Minecraft,
            _ => return None,
        })
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Library => "modmenu.badge.library",
            Self::Client => "modmenu.badge.clientsideOnly",
            Self::Deprecated => "modmenu.badge.deprecated",
            Self::Modpack => "modmenu.badge.modpack",
            Self::Minecraft => "modmenu.badge.minecraft",
        }
    }
    /// The translation key of the extra words a search finds this badge by.
    fn terms(self) -> Option<&'static str> {
        Some(match self {
            Self::Library => "modmenu.searchTerms.library",
            Self::Client => "modmenu.searchTerms.clientside",
            Self::Deprecated => "modmenu.searchTerms.deprecated",
            Self::Modpack => "modmenu.searchTerms.modpack",
            Self::Minecraft => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Toggle(bool),
    Choice { options: Vec<String>, index: usize },
    Range { min: f64, max: f64, step: f64, value: f64 },
    Color(u32),
    /// Text, one line or several: shown here, typed in the game's own Mods screen.
    Text(String),
}

impl Value {
    /// A range's place on its slider, 0 to 1.
    pub fn fraction(&self) -> f32 {
        match *self {
            Self::Range { min, max, value, .. } if max > min => {
                ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
            }
            _ => 0.0,
        }
    }
    /// A range's value with the decimals its step needs.
    pub fn number(&self) -> String {
        let Self::Range { step, value, .. } = *self else {
            return String::new();
        };
        let digits = (0..4)
            .find(|&d| {
                let scaled = step * 10f64.powi(d);
                (scaled - scaled.round()).abs() < 1e-6
            })
            .unwrap_or(4) as usize;
        format!("{value:.digits$}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    /// Translation keys.
    pub label: String,
    pub tooltip: Option<String>,
    pub category: Option<String>,
    pub value: Value,
}

/// One mod, as the game lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Its place in the game's own list; none for the entries every game has.
    pub index: Option<usize>,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub credits: String,
    pub license: String,
    pub license_url: Option<String>,
    pub homepage: Option<String>,
    pub issues: Option<String>,
    /// Why it does not run.
    pub problem: Option<String>,
    pub on: bool,
    /// Translation keys and their arguments.
    pub warnings: Vec<(String, Vec<String>)>,
    pub settings: Vec<Setting>,
    pub has_keys: bool,
    pub icon: Option<Icon>,
    pub badges: Vec<Badge>,
    pub parent: Option<String>,
    pub hidden: bool,
    /// Translation key and address.
    pub links: Vec<(String, String)>,
    /// The version the registry offers, and its page.
    pub update: Option<(String, String)>,
}

impl Entry {
    pub fn configurable(&self) -> bool {
        self.index.is_some() && (!self.settings.is_empty() || self.has_keys)
    }
    pub fn is(&self, badge: Badge) -> bool {
        self.badges.contains(&badge)
    }
    pub fn summary(&self) -> &str {
        self.description.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sorting {
    #[default]
    Ascending,
    Descending,
    HasUpdate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Libraries {
    #[default]
    Shown,
    Hidden,
    WithConfig,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CountPlace {
    #[default]
    Corner,
    Button,
    Both,
    Neither,
}

/// How this mod's button shows on the title and pause screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    #[default]
    Text,
    Icon,
    Hidden,
}

/// Mod Menu's own options, with its defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub sorting: Sorting,
    pub libraries: Libraries,
    pub hide_config_buttons: bool,
    pub hide_badges: bool,
    pub compact_list: bool,
    pub hide_links: bool,
    pub hide_credits: bool,
    pub hide_license: bool,
    pub count_children: bool,
    pub count_libraries: bool,
    pub count_hidden: bool,
    pub count_place: CountPlace,
    pub easter_eggs: bool,
    pub title_button: ButtonStyle,
    pub pause_button: ButtonStyle,
    pub translate_names: bool,
    pub translate_descriptions: bool,
    pub update_checker: bool,
    pub update_badge: bool,
    pub quick_configure: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sorting: Sorting::Ascending,
            libraries: Libraries::Shown,
            hide_config_buttons: false,
            hide_badges: false,
            compact_list: false,
            hide_links: false,
            hide_credits: false,
            hide_license: false,
            count_children: true,
            count_libraries: true,
            count_hidden: true,
            count_place: CountPlace::Corner,
            easter_eggs: true,
            title_button: ButtonStyle::Icon,
            pause_button: ButtonStyle::Icon,
            translate_names: true,
            translate_descriptions: true,
            update_checker: true,
            update_badge: true,
            quick_configure: true,
        }
    }
}

/// How an option is registered with the game: its key, its default, and its choices when it is
/// not a switch. Labels are Mod Menu's own `option.modmenu.<key>` translations.
pub enum Spec {
    Switch(&'static str, bool),
    Choice(&'static str, &'static [&'static str]),
}

pub const SPECS: &[(&str, &[Spec])] = &[
    (
        "modmenu.horizon.category.list",
        &[
            Spec::Choice("sorting", &["ascending", "descending", "has_update"]),
            Spec::Choice("show_libraries", &["true", "false", "with_config"]),
            Spec::Switch("compact_list", false),
            Spec::Switch("hide_badges", false),
            Spec::Switch("hide_config_buttons", false),
            Spec::Switch("quick_configure", true),
        ],
    ),
    (
        "modmenu.horizon.category.details",
        &[
            Spec::Switch("hide_mod_links", false),
            Spec::Switch("hide_mod_license", false),
            Spec::Switch("hide_mod_credits", false),
            Spec::Switch("translate_names", true),
            Spec::Switch("translate_descriptions", true),
        ],
    ),
    (
        "modmenu.horizon.category.count",
        &[
            Spec::Choice(
                "mod_count_location",
                &["title_screen", "mods_button", "title_screen_and_mods_button", "none"],
            ),
            Spec::Switch("count_children", true),
            Spec::Switch("count_libraries", true),
            Spec::Switch("count_hidden_mods", true),
            Spec::Switch("easter_eggs", true),
        ],
    ),
    (
        "modmenu.horizon.category.menus",
        &[
            Spec::Choice("mods_button_style", &["icon", "text", "hidden"]),
            Spec::Choice("game_menu_button_style", &["icon", "text", "hidden"]),
            Spec::Switch("update_checker", true),
            Spec::Switch("button_update_badge", true),
        ],
    ),
];

impl Options {
    /// Reads the options from the mod's own settings page; a missing one keeps its default.
    pub fn read(settings: &[Setting]) -> Self {
        let defaults = Self::default();
        let switch = |key: &str, default: bool| {
            settings.iter().find(|s| s.key == key).map_or(default, |s| match s.value {
                Value::Toggle(on) => on,
                _ => default,
            })
        };
        let choice = |key: &str| {
            settings.iter().find(|s| s.key == key).map_or(0, |s| match s.value {
                Value::Choice { index, .. } => index,
                _ => 0,
            })
        };
        let style = |key: &str| match choice(key) {
            1 => ButtonStyle::Text,
            2 => ButtonStyle::Hidden,
            _ => ButtonStyle::Icon,
        };
        Self {
            sorting: match choice("sorting") {
                1 => Sorting::Descending,
                2 => Sorting::HasUpdate,
                _ => Sorting::Ascending,
            },
            libraries: match choice("show_libraries") {
                1 => Libraries::Hidden,
                2 => Libraries::WithConfig,
                _ => Libraries::Shown,
            },
            count_place: match choice("mod_count_location") {
                1 => CountPlace::Button,
                2 => CountPlace::Both,
                3 => CountPlace::Neither,
                _ => CountPlace::Corner,
            },
            hide_config_buttons: switch("hide_config_buttons", defaults.hide_config_buttons),
            hide_badges: switch("hide_badges", defaults.hide_badges),
            compact_list: switch("compact_list", defaults.compact_list),
            hide_links: switch("hide_mod_links", defaults.hide_links),
            hide_credits: switch("hide_mod_credits", defaults.hide_credits),
            hide_license: switch("hide_mod_license", defaults.hide_license),
            count_children: switch("count_children", defaults.count_children),
            count_libraries: switch("count_libraries", defaults.count_libraries),
            count_hidden: switch("count_hidden_mods", defaults.count_hidden),
            easter_eggs: switch("easter_eggs", defaults.easter_eggs),
            title_button: style("mods_button_style"),
            pause_button: style("game_menu_button_style"),
            translate_names: switch("translate_names", defaults.translate_names),
            translate_descriptions: switch(
                "translate_descriptions",
                defaults.translate_descriptions,
            ),
            update_checker: switch("update_checker", defaults.update_checker),
            update_badge: switch("button_update_badge", defaults.update_badge),
            quick_configure: switch("quick_configure", defaults.quick_configure),
        }
    }
}

/// A translation, or its key when the language has none.
pub type Translate<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// How well a mod answers a search, 0 for not at all: its name first, then its id, then the rest.
fn relevance(entry: &Entry, query: &str, tr: &Translate<'_>) -> u32 {
    let has = |text: &str| text.to_lowercase().contains(query);
    let term = |key: &str| tr(key).is_some_and(|words| has(&words));
    if has(&entry.name) {
        return 3;
    }
    if has(&entry.id) {
        return 2;
    }
    let found = has(&entry.description)
        || entry.authors.iter().any(|author| has(author))
        || entry.badges.iter().any(|b| b.terms().is_some_and(term))
        || (entry.configurable() && term("modmenu.searchTerms.configurable"))
        || (entry.update.is_some() && term("modmenu.searchTerms.hasUpdate"));
    u32::from(found)
}

/// A row of the list: the mod, how deep it is nested, and how many children it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub entry: usize,
    pub depth: usize,
    pub children: usize,
}

/// The rows to show. Without a search, children show under the parents in `open`. With one, a
/// parent of a match shows too, and every match is unfolded.
pub fn rows(
    entries: &[Entry],
    options: &Options,
    query: &str,
    open: &HashSet<String>,
    tr: &Translate<'_>,
) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let shown = |entry: &Entry| {
        !entry.hidden
            && match options.libraries {
                Libraries::Shown => true,
                Libraries::Hidden => !entry.is(Badge::Library),
                Libraries::WithConfig => !entry.is(Badge::Library) || entry.configurable(),
            }
    };
    let score = |entry: &Entry| if query.is_empty() { 1 } else { relevance(entry, &query, tr) };

    let mut children: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut roots = Vec::new();
    for (i, entry) in entries.iter().enumerate().filter(|(_, e)| shown(e)) {
        // Only one level is nested: a parent that has a parent of its own is listed as a root.
        let parent = entry.parent.as_ref().and_then(|id| {
            entries
                .iter()
                .position(|p| p.id == *id && p.parent.is_none() && shown(p))
                .filter(|&p| p != i)
        });
        match parent {
            Some(parent) => children.entry(parent).or_default().push(i),
            None => roots.push(i),
        }
    }
    let best = |i: usize| {
        let below = children.get(&i).into_iter().flatten().map(|&c| score(&entries[c]));
        below.chain([score(&entries[i])]).max().unwrap_or(0)
    };
    let updated = |i: usize| {
        entries[i].update.is_some()
            || children.get(&i).into_iter().flatten().any(|&c| entries[c].update.is_some())
    };
    let sort = |list: &mut Vec<usize>, nested: bool| {
        list.sort_by_key(|&i| entries[i].name.to_lowercase());
        match options.sorting {
            Sorting::Ascending => {}
            Sorting::Descending => list.reverse(),
            Sorting::HasUpdate => list.sort_by_key(|&i| !updated(i)),
        }
        if !query.is_empty() {
            let rank = |i: usize| if nested { score(&entries[i]) } else { best(i) };
            list.retain(|&i| rank(i) > 0);
            list.sort_by_key(|&i| std::cmp::Reverse(rank(i)));
        }
    };
    sort(&mut roots, false);
    let mut out = Vec::new();
    for root in roots {
        let mut below = children.get(&root).cloned().unwrap_or_default();
        out.push(Row { entry: root, depth: 0, children: below.len() });
        if !query.is_empty() || open.contains(&entries[root].id) {
            sort(&mut below, true);
            out.extend(below.into_iter().map(|entry| Row { entry, depth: 1, children: 0 }));
        }
    }
    out
}

/// The number the menus show. Minecraft itself is not a mod.
pub fn count(entries: &[Entry], options: &Options) -> usize {
    entries
        .iter()
        .filter(|e| !e.is(Badge::Minecraft))
        .filter(|e| options.count_children || e.parent.is_none())
        .filter(|e| options.count_libraries || !e.is(Badge::Library))
        .filter(|e| options.count_hidden || !e.hidden)
        .count()
}

/// Fills `%s` in order, and `%1$s` by number.
pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = template;
    let mut next = 0;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if let Some(after) = tail.strip_prefix('s') {
            out.push_str(args.get(next).map_or("", String::as_str));
            next += 1;
            rest = after;
        } else if digits > 0 && tail[digits..].starts_with("$s") {
            let number: usize = tail[..digits].parse().unwrap_or(0);
            let value = number.checked_sub(1).and_then(|i| args.get(i));
            out.push_str(value.map_or("", String::as_str));
            rest = &tail[digits + 2..];
        } else if let Some(after) = tail.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else {
            out.push('%');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// Breaks `text` into lines no wider than `width`; a word too long for a line is cut.
pub fn wrap(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let joined = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if measure(&joined) <= width {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if line.chars().count() > 1 && measure(&line) > width {
                    line.pop();
                    lines.push(std::mem::take(&mut line));
                    line.push(c);
                }
            }
        }
        lines.push(line);
    }
    lines
}

/// `text` cut with an ellipsis to fit `width`.
pub fn fit(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    let mut cut: String = text.to_owned();
    while cut.pop().is_some() {
        let short = format!("{}...", cut.trim_end());
        if measure(&short) <= width {
            return short;
        }
    }
    String::new()
}

/// A mod's icon for when it cannot be a sprite.
pub fn pixels(rgba: &[u8]) -> Option<Icon> {
    let small = shrink(rgba, ICON)?;
    let argb = |p: &[u8]| u32::from_be_bytes([p[3], p[0], p[1], p[2]]);
    Some(Icon::Pixels(small.chunks_exact(4).map(argb).collect()))
}

/// A square RGBA image reduced to `to` pixels a side, averaging what each pixel covers.
pub fn shrink(rgba: &[u8], to: usize) -> Option<Vec<u8>> {
    let size = (rgba.len() / 4).isqrt();
    if size < to || size * size * 4 != rgba.len() {
        return None;
    }
    let mut out = Vec::with_capacity(to * to * 4);
    for y in 0..to {
        for x in 0..to {
            let (x0, x1) = (x * size / to, (x + 1) * size / to);
            let (y0, y1) = (y * size / to, (y + 1) * size / to);
            let mut sum = [0u64; 4];
            for py in y0..y1 {
                for px in x0..x1 {
                    let p = &rgba[(py * size + px) * 4..][..4];
                    let alpha = u64::from(p[3]);
                    for c in 0..3 {
                        sum[c] += u64::from(p[c]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let covered = ((x1 - x0) * (y1 - y0)) as u64;
            let colour = |c: usize| (sum[c] / sum[3].max(1)) as u8;
            out.extend([colour(0), colour(1), colour(2), (sum[3] / covered) as u8]);
        }
    }
    Some(out)
}

/// What a dropped file is, which decides the folder it goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Native,
    Other,
}

/// Reads the names in a `.hmod`'s directory; none when it is not a Horizon mod. Nothing in it is
/// unpacked or run.
pub fn package(bytes: &[u8]) -> Option<Package> {
    let u16_at = |at: usize| Some(usize::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let end = (0..=bytes.len().checked_sub(22)?).rev().find(|&at| bytes[at..].starts_with(b"PK\x05\x06"))?;
    let mut at = u32_at(end + 16)?;
    let mut names = HashSet::new();
    for _ in 0..u16_at(end + 10)? {
        if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (name, extra, comment) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        names.insert(bytes.get(at + 46..at + 46 + name)?);
        at += 46 + name + extra + comment;
    }
    let has = |name: &str| names.contains(name.as_bytes());
    has("horizon-mod.toml").then(|| {
        if has("src/lib.rs") && !has("mod.wasm") { Package::Native } else { Package::Other }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str) -> Entry {
        Entry { index: Some(0), id: id.into(), name: name.into(), on: true, ..Entry::default() }
    }
    fn ids<'a>(entries: &'a [Entry], rows: &[Row]) -> Vec<&'a str> {
        rows.iter().map(|r| entries[r.entry].id.as_str()).collect()
    }
    fn none(_: &str) -> Option<String> {
        None
    }
    fn sample() -> Vec<Entry> {
        let mut library = entry("lib", "Core Library");
        library.badges = vec![Badge::Library];
        let mut child = entry("zoom_extra", "Extra");
        child.parent = Some("zoom".into());
        let mut updated = entry("map", "Minimap");
        updated.update = Some(("2".into(), String::new()));
        updated.description = "Shows a zoomed map".into();
        vec![entry("zoom", "Zoom"), library, child, updated]
    }

    #[test]
    fn sorts_each_way() {
        let e = sample();
        let show = |sorting| {
            let options = Options { sorting, ..Options::default() };
            ids(&e, &rows(&e, &options, "", &HashSet::new(), &none))
        };
        assert_eq!(show(Sorting::Ascending), ["lib", "map", "zoom"]);
        assert_eq!(show(Sorting::Descending), ["zoom", "map", "lib"]);
        assert_eq!(show(Sorting::HasUpdate), ["map", "lib", "zoom"]);
    }

    #[test]
    fn children_unfold_under_their_parent() {
        let e = sample();
        let open = HashSet::from(["zoom".to_owned()]);
        let all = rows(&e, &Options::default(), "", &open, &none);
        assert_eq!(ids(&e, &all), ["lib", "map", "zoom", "zoom_extra"]);
        assert_eq!((all[2].children, all[3].depth), (1, 1));
    }

    #[test]
    fn a_missing_hidden_or_looping_parent_never_loses_a_mod() {
        let mut e = sample();
        e[2].parent = Some("gone".into());
        assert_eq!(rows(&e, &Options::default(), "", &HashSet::new(), &none).len(), 4);
        e[0].parent = Some("zoom_extra".into());
        e[2].parent = Some("zoom".into());
        assert_eq!(rows(&e, &Options::default(), "", &HashSet::new(), &none).len(), 4);
        e[0].parent = Some("zoom".into());
        assert_eq!(rows(&e, &Options::default(), "", &HashSet::new(), &none).len(), 4);
    }

    #[test]
    fn search_ranks_names_first_and_keeps_parents() {
        let e = sample();
        let find = |q: &str| ids(&e, &rows(&e, &Options::default(), q, &HashSet::new(), &none));
        assert_eq!(find("ZOOM"), ["zoom", "zoom_extra", "map"]);
        assert_eq!(find("extra"), ["zoom", "zoom_extra"]);
        assert!(find("nothing").is_empty());
        let tr = |key: &str| (key == "modmenu.searchTerms.library").then(|| "api library".into());
        assert_eq!(ids(&e, &rows(&e, &Options::default(), "api", &HashSet::new(), &tr)), ["lib"]);
    }

    #[test]
    fn libraries_hide_or_stay_when_configurable() {
        let mut e = sample();
        let shown = |e: &[Entry], libraries| {
            let options = Options { libraries, ..Options::default() };
            rows(e, &options, "", &HashSet::new(), &none).iter().any(|r| e[r.entry].id == "lib")
        };
        assert!(shown(&e, Libraries::Shown));
        assert!(!shown(&e, Libraries::Hidden) && !shown(&e, Libraries::WithConfig));
        e[1].has_keys = true;
        assert!(shown(&e, Libraries::WithConfig));
    }

    #[test]
    fn counts_follow_the_options() {
        let mut e = sample();
        e.push(Entry { badges: vec![Badge::Minecraft], ..entry("minecraft", "Minecraft") });
        e[3].hidden = true;
        let all = Options::default();
        assert_eq!(count(&e, &all), 4);
        assert_eq!(count(&e, &Options { count_children: false, ..all }), 3);
        assert_eq!(count(&e, &Options { count_libraries: false, ..all }), 3);
        assert_eq!(count(&e, &Options { count_hidden: false, ..all }), 3);
    }

    #[test]
    fn registered_options_match_what_is_read() {
        // Flipping each registered default must change what is read: no key is misspelt.
        for spec in SPECS.iter().flat_map(|(_, specs)| *specs) {
            let (key, value) = match spec {
                Spec::Switch(key, default) => (*key, Value::Toggle(!default)),
                Spec::Choice(key, options) => {
                    (*key, Value::Choice { options: options.iter().map(|o| (*o).into()).collect(), index: 1 })
                }
            };
            let setting = Setting { key: key.into(), label: String::new(), tooltip: None, category: None, value };
            assert_ne!(Options::read(&[setting]), Options::default(), "{key}");
        }
        assert_eq!(Options::read(&[]), Options::default());
    }

    #[test]
    fn text_is_filled_wrapped_and_cut() {
        assert_eq!(fill("v%s on %s", &["1".into(), "x".into()]), "v1 on x");
        assert_eq!(fill("%2$s %1$s 100%% %", &["a".into(), "b".into()]), "b a 100% %");
        let measure = |s: &str| s.chars().count() as f32;
        assert_eq!(wrap("one two three", 7.0, &measure), ["one two", "three"]);
        assert_eq!(wrap("abcdefgh", 3.0, &measure), ["abc", "def", "gh"]);
        assert_eq!(wrap("a\n\nb", 9.0, &measure), ["a", "", "b"]);
        assert_eq!(fit("minimap", 6.0, &measure), "min...");
        assert_eq!(fit("é", 0.0, &measure), "");
    }

    #[test]
    fn icons_shrink_and_bad_ones_are_refused() {
        let red: Vec<u8> = [255, 0, 0, 255].repeat(128 * 128);
        assert_eq!(pixels(&red), Some(Icon::Pixels([0xFFFF_0000; ICON * ICON].into())));
        assert_eq!(shrink(&red, SPRITE).unwrap().len(), SPRITE * SPRITE * 4);
        assert!(pixels(&[0; 12]).is_none() && pixels(&[]).is_none());
    }

    fn zip(names: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for name in names {
            let mut head = vec![0u8; 46];
            head[..4].copy_from_slice(b"PK\x01\x02");
            head[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend(head);
            out.extend(name.as_bytes());
        }
        let mut end = vec![0u8; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[10..12].copy_from_slice(&(names.len() as u16).to_le_bytes());
        out.extend(end);
        out
    }

    #[test]
    fn dropped_files_go_to_the_right_folder() {
        assert_eq!(package(&zip(&["horizon-mod.toml", "src/lib.rs"])), Some(Package::Native));
        assert_eq!(package(&zip(&["horizon-mod.toml", "mod.wasm"])), Some(Package::Other));
        assert_eq!(package(&zip(&["horizon-mod.toml"])), Some(Package::Other));
        assert_eq!(package(&zip(&["fabric.mod.json"])), None);
        assert_eq!(package(b"not a zip"), None);
        assert_eq!(package(&[b"PK\x05\x06".as_slice(), &[0xFF; 18]].concat()), None);
    }
}

//! `gui/TweakerMoreConfigGui.java`: the category tabs and their rows, and what each option's
//! `@Config` says about the mods it needs.
use mod_api::ClientHost;

use crate::malilib::config::ConfigFile;
use crate::malilib::gfx::MouseEvent;
use crate::malilib::gui::{ConfigScreen, Rules, SORTING, Tab};
use crate::malilib::json::Json;
use crate::malilib::options::Opt;
use crate::options::{CATEGORIES, META, MOD_NAMES, Mods, OPTIONS};

pub fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

/// `Config.Category`: the stored name, the shown one, the description.
const TABS: [(&str, &str, &str); 6] = [
    ("ALL", "All", "All options provided by TweakerMore\nUse the search bar wisely"),
    ("FEATURES", "Features", "New features provided by TweakerMore"),
    ("MC_TWEAKS", "MC Tweaks", "Tweaks on Minecraft"),
    ("MOD_TWEAKS", "Mods Tweaks", "Tweaks on mods"),
    ("PORTING", "Porting", "Stuffs porting from vanilla or mods from other Minecraft versions"),
    ("SETTING", "Setting", "Settings of TweakMore itself"),
];

fn gui_setting<'a>(c: &'a ConfigFile, name: &str) -> &'a str {
    match c.get("internal", "configGui").and_then(|g| g.get(name)) {
        Some(Json::Str(s)) => s,
        _ => "",
    }
}

pub fn open(host: &dyn ClientHost, c: &ConfigFile) -> ConfigScreen {
    let tabs = TABS
        .into_iter()
        .map(|(category, name, hover)| {
            let rows = OPTIONS.iter().zip(CATEGORIES).filter(|(_, c)| category == "ALL" || *c == category).map(|(o, _)| o).collect();
            Tab { name, hover, keybind_search: true, rows }
        })
        .collect();
    let category = gui_setting(c, "category");
    let tab = TABS.iter().position(|t| t.0 == category).unwrap_or(1);
    let mut screen = ConfigScreen::new("TweakerMore v3.34.0 Config GUI".to_string(), tabs, tab);
    screen.sorting = SORTING.iter().position(|s| s.0 == gui_setting(c, "sortingStrategy")).unwrap_or(0);
    screen.rules = rules(host);
    screen
}

/// `Setting.dumpToJson`, when it changed.
pub fn save_setting(screen: &ConfigScreen, c: &mut ConfigFile) {
    let (category, sorting) = (TABS[screen.tab].0, SORTING[screen.sorting].0);
    if gui_setting(c, "category") == category && gui_setting(c, "sortingStrategy") == sorting {
        return;
    }
    let object = vec![("category".into(), Json::Str(category.into())), ("sortingStrategy".into(), Json::Str(sorting.into()))];
    c.set("internal", "configGui", Json::Obj(object));
}

/// The version of a loaded mod. Item Scroller's part in the container options is built in.
fn version(host: &dyn ClientHost, id: &str) -> Option<String> {
    match id {
        "minecraft" => Some("26.3".into()),
        "itemscroller" => Some(String::new()),
        _ => host.mods().get(id).map(|m| m.version().to_string()),
    }
}

/// `VersionPredicate.test`, by the numbers of the versions.
fn fits(version: &str, predicate: &str) -> bool {
    let numbers = |v: &str| -> Vec<u32> {
        v.split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    predicate.split_whitespace().all(|p| {
        let at = p.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        let (mut a, mut b) = (numbers(version), numbers(&p[at..]));
        let n = a.len().max(b.len());
        a.resize(n, 0);
        b.resize(n, 0);
        match &p[..at] {
            ">=" => a >= b,
            "<=" => a <= b,
            ">" => a > b,
            "<" => a < b,
            _ => a == b,
        }
    })
}

fn rules(host: &dyn ClientHost) -> Rules {
    let met = |(id, predicates): &(&str, &[&str])| {
        version(host, id).is_some_and(|v| predicates.is_empty() || predicates.iter().any(|p| fits(&v, p)))
    };
    // `ModRestriction.isSatisfied`, over the conditions `keep` lets through.
    let satisfied = |r: &(Mods, Mods), keep: &dyn Fn(&str) -> bool| {
        r.0.iter().filter(|m| keep(m.0)).all(met) && !r.1.iter().filter(|m| keep(m.0)).any(met)
    };
    // `TweakerMoreOption.getFooter`.
    let footer = |mods: Mods, nice: bool, good: bool, title: &str, out: &mut Vec<String>| {
        if mods.is_empty() {
            return;
        }
        out.push(format!("{}\u{a7}o{title}\u{a7}r", if nice { "\u{a7}7" } else { "\u{a7}c" }));
        for m in mods {
            let name = MOD_NAMES.iter().find(|n| n.0 == m.0).map_or(m.0, |n| n.1);
            let color = if met(m) == good { "\u{a7}7" } else { "\u{a7}c" };
            out.push(format!("\u{a7}8\u{a7}o- {color}\u{a7}o{name} ({}) {}\u{a7}7\u{a7}o", m.0, m.1.join(" || ")));
        }
    };
    let options = OPTIONS
        .iter()
        .zip(&META)
        .map(|(o, meta)| {
            let r = meta.restrictions;
            let enabled = r.is_empty() || r.iter().any(|r| satisfied(r, &|_| true));
            let works = r.is_empty() || r.iter().any(|r| satisfied(r, &|id| id == "minecraft"));
            let mut lines = Vec::new();
            for (i, r) in r.iter().enumerate() {
                if i > 0 {
                    lines.push("\u{a7}8\u{a7}o--- or ---".to_string());
                }
                footer(r.0, r.0.iter().all(met), true, "Required mods:", &mut lines);
                footer(r.1, !r.1.iter().any(met), false, "Conflicted mods:", &mut lines);
            }
            (o.name, (enabled, works, lines.join("\n")))
        })
        .collect();
    Rules { options }
}

/// The comment, `schematicProPlace`'s with the state of the options it stands for.
pub fn comment(o: &Opt) -> String {
    if !o.comment.contains("##CONFIGS##") {
        return o.comment.to_string();
    }
    let lines: Vec<String> = OPTIONS
        .iter()
        .filter(|x| x.name == "autoPickSchematicBlock" || x.name == "schematicBlockPlacementRestriction")
        .map(|x| {
            let id = if x.name == x.display { String::new() } else { format!("\u{a7}7 ({})\u{a7}r", x.name) };
            format!("\u{a7}7- \u{a7}r{}{id}", x.display)
        })
        .collect();
    o.comment.replacen("##CONFIGS##", &lines.join("\n"), 1)
}

/// `yyyy-MM-dd HH:mm:ss`, in the local time zone.
pub fn date(host: &dyn mod_api::ClientHost, millis: i64) -> String {
    crate::stash::local_time(host, millis.max(0))
}

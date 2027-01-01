//! Drives the menu as a player would, on a screen that only records what is drawn.

use super::*;
use mod_api::DrawContext;
use model::{Icon, Options, Setting, Value};
use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Default)]
struct Screen {
    size: [f32; 2],
    log: String,
    clips: usize,
}

fn wide(c: char) -> f32 {
    match c {
        'i' | '!' | '.' | ',' | ':' | '\'' | '|' => 2.0,
        'l' => 3.0,
        't' | 'I' | ' ' | '[' | ']' => 4.0,
        'f' | 'k' | '(' | ')' | '"' => 5.0,
        _ => 6.0,
    }
}

impl DrawContext for Screen {
    fn size(&self) -> [f32; 2] {
        self.size
    }
    fn fill(&mut self, [x, y, w, h]: [f32; 4], argb: u32) {
        writeln!(self.log, "F\t{x}\t{y}\t{w}\t{h}\t{argb:08X}").unwrap();
    }
    fn fill_gradient(&mut self, [x, y, w, h]: [f32; 4], top: u32, bottom: u32) {
        writeln!(self.log, "G\t{x}\t{y}\t{w}\t{h}\t{top:08X}\t{bottom:08X}").unwrap();
    }
    fn text(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, _: bool) {
        writeln!(self.log, "T\t{x}\t{y}\t{argb:08X}\t{text}").unwrap();
    }
    fn sprite(&mut self, name: &str, _: [f32; 4], to: [f32; 4], _: Option<u32>) -> bool {
        let [x, y, w, h] = to;
        writeln!(self.log, "S\t{x}\t{y}\t{w}\t{h}\t{name}").unwrap();
        true
    }
    fn widget_button(
        &mut self,
        [x, y, w, h]: [f32; 4],
        _: &mod_api::Text,
        _: bool,
        _: bool,
    ) -> Result<(), mod_api::TextFormError> {
        writeln!(self.log, "W\t{x}\t{y}\t{w}\t{h}").unwrap();
        Ok(())
    }
    fn gui_tooltip(
        &mut self,
        _: &[mod_api::Text],
        [x, y]: [f32; 2],
    ) -> Result<(), mod_api::TextFormError> {
        writeln!(self.log, "TIP\t{x}\t{y}").unwrap();
        Ok(())
    }
    fn blur_behind(&mut self) {}
    fn draw_menu_background(&mut self, _: [f32; 4], _: bool) {
        writeln!(self.log, "B").unwrap();
    }
    fn text_width(&self, text: &str) -> f32 {
        text.chars().map(wide).sum()
    }
    fn push_clip(&mut self, [x, y, w, h]: [f32; 4]) -> Result<(), mod_api::GuiClipRefusal> {
        self.clips += 1;
        writeln!(self.log, "C\t{x}\t{y}\t{w}\t{h}").unwrap();
        Ok(())
    }
    fn pop_clip(&mut self) -> Result<(), mod_api::GuiClipRefusal> {
        self.clips -= 1;
        writeln!(self.log, "P").unwrap();
        Ok(())
    }
}

/// The French texts this mod ships, with the few of the game's own it uses.
fn french() -> HashMap<String, String> {
    let file = include_str!("../assets/modmenu/lang/fr_fr.json");
    let mut out: HashMap<String, String> = file
        .lines()
        .filter_map(|line| {
            let (key, value) = line.trim().trim_end_matches(',').split_once("\": \"")?;
            Some((key.trim_start_matches('"').into(), value.trim_end_matches('"').into()))
        })
        .collect();
    for (key, value) in [
        ("gui.done", "Terminé"),
        ("gui.yes", "Oui"),
        ("gui.no", "Non"),
        ("controls.keybinds.title", "Touches"),
    ] {
        out.insert(key.into(), value.into());
    }
    out
}

struct Player {
    menu: Menu,
    words: HashMap<String, String>,
    size: [f32; 2],
    mouse: [f32; 2],
}

impl Player {
    fn look(&mut self) -> String {
        let mut screen = Screen { size: self.size, ..Screen::default() };
        let words = &self.words;
        self.menu.draw(&mut screen, &|key| words.get(key).cloned(), self.mouse);
        assert_eq!(screen.clips, 0, "every clip is closed");
        screen.log
    }
    fn find(&mut self, text: &str) -> [f32; 2] {
        let log = self.look();
        let line = log
            .lines()
            .rev()
            .find(|l| l.starts_with('T') && l.ends_with(&format!("\t{text}")))
            .unwrap_or_else(|| panic!("{text} is not on screen:\n{log}"));
        let mut parts = line.split('\t').skip(1);
        let mut number = || parts.next().unwrap().parse::<f32>().unwrap();
        [number() + 1.0, number() + 2.0]
    }
    fn click(&mut self, text: &str) -> Vec<Request> {
        self.mouse = self.find(text);
        self.menu.press(self.mouse, 0);
        self.menu.release();
        self.menu.take_requests()
    }
    fn click_key(&mut self, key: &str) -> Vec<Request> {
        let text = self.words[key].clone();
        self.click(&text)
    }
    /// Presses the configure button of the selected mod.
    fn configure(&mut self) -> Vec<Request> {
        self.look();
        self.mouse = [self.size[0] - 16.0, 58.0];
        self.menu.press(self.mouse, 0);
        self.menu.take_requests()
    }
    /// Opens the sorting and libraries buttons.
    fn filters(&mut self) {
        self.look();
        let pane = (self.size[0] / 2.0).floor() - 8.0;
        let room = (pane - 52.0).clamp(20.0, 200.0);
        self.mouse = [((pane - room) / 2.0).floor() - 11.0 + room + 8.0, 30.0];
        self.menu.press(self.mouse, 0);
    }
    fn key(&mut self, key: &str) -> Vec<Request> {
        self.menu.key(&format!("key.keyboard.{key}"), false, &|| None, &|_| {});
        self.menu.take_requests()
    }
    fn write(&mut self, text: &str) {
        text.chars().for_each(|c| self.menu.typed(c));
    }
}

fn own_settings() -> Vec<Setting> {
    let setting = |category: &str, spec: &Spec| {
        let (key, value) = match spec {
            Spec::Switch(key, on) => (*key, Value::Toggle(*on)),
            Spec::Choice(key, options) => {
                let options = options.iter().map(|o| format!("option.modmenu.{key}.{o}"));
                (*key, Value::Choice { options: options.collect(), index: 0 })
            }
        };
        Setting {
            key: key.into(),
            label: format!("option.modmenu.{key}"),
            tooltip: None,
            category: Some(category.into()),
            value,
        }
    };
    SPECS.iter().flat_map(|(c, specs)| specs.iter().map(move |s| setting(c, s))).collect()
}

fn player() -> Player {
    let entry = |index: Option<usize>, id: &str, name: &str, version: &str, text: &str| Entry {
        index,
        id: id.into(),
        name: name.into(),
        version: version.into(),
        description: text.into(),
        authors: vec!["Alice".into(), "Bob".into()],
        license: "MIT".into(),
        homepage: Some("https://example.com/".into()),
        on: true,
        ..Entry::default()
    };
    let mut minecraft = entry(None, "minecraft", "Minecraft", "26.3", "");
    minecraft.badges = vec![Badge::Minecraft];
    let horizon = entry(None, "horizon", "Horizon", "0.2.110", "The game.");
    let mut own = entry(Some(0), ID, "Mod Menu", "0.1.0", "A searchable list of your mods.");
    own.settings = own_settings();
    let text = "Hold a key to zoom in.\n\nScroll to change how far.";
    let mut zoom = entry(Some(1), "zoom", "Zoom", "3.0.3", text);
    let setting = |key: &str, value| Setting {
        key: key.into(),
        label: key.into(),
        tooltip: Some("modmenu.title".into()),
        category: None,
        value,
    };
    zoom.settings = vec![
        setting("Smooth", Value::Toggle(true)),
        setting("Mode", Value::Choice { options: vec!["Hold".into(), "Press".into()], index: 0 }),
        setting("Strength", Value::Range { min: 1.0, max: 10.0, step: 0.5, value: 4.5 }),
        setting("Tint", Value::Color(0x33AAFF)),
    ];
    zoom.has_keys = true;
    zoom.update = Some(("3.1.0".into(), "https://example.com/zoom".into()));
    zoom.icon = Some(Icon::Sprite("modmenu:icon/zoom".into()));
    let mut extra = entry(Some(2), "zoom_extra", "Zoom Extra", "1.0", "More zoom.");
    extra.parent = Some("zoom".into());
    let mut broken = entry(Some(3), "broken", "Broken", "0.2", "Does not build.");
    broken.problem = Some("E_NATIVE_BUILD: it did not build".into());
    let mut off = entry(Some(4), "minimap", "Minimap", "2.2", "A small map in the corner.");
    off.on = false;
    let mut library = entry(Some(5), "core_lib", "Core Lib", "1.4", "Shared code.");
    library.badges = vec![Badge::Library];
    let mut menu = Menu::default();
    menu.sync(vec![minecraft, horizon, own, zoom, extra, broken, off, library], PathBuf::new());
    menu.opened();
    Player { menu, words: french(), size: [640.0, 360.0], mouse: [-1.0, -1.0] }
}

#[test]
fn opening_asks_for_updates_once() {
    let mut p = player();
    assert!(p.menu.take_requests().contains(&Request::Browse));
    p.menu.opened();
    assert!(!p.menu.take_requests().contains(&Request::Browse));
}

#[test]
fn a_search_narrows_the_list_and_escape_leaves() {
    let mut p = player();
    p.find("Core Lib");
    p.write("zoom");
    let log = p.look();
    assert!(log.contains("\tZoom Extra") && !log.contains("\tCore Lib"));
    p.write("zzz");
    assert!(p.look().contains("\tAucun mod ne correspond"));
    p.menu.take_requests();
    assert_eq!(p.key("escape"), [Request::Back]);
}

#[test]
fn search_edits_by_keyboard() {
    let mut p = player();
    p.write("zoom");
    p.key("left");
    p.key("backspace");
    p.menu.key("key.keyboard.a", true, &|| None, &|_| {});
    let copied = std::cell::RefCell::new(String::new());
    p.menu.key("key.keyboard.c", true, &|| None, &|t| *copied.borrow_mut() = t.into());
    assert_eq!(*copied.borrow(), "zom");
    p.menu.key("key.keyboard.v", true, &|| Some("mini\nmap".into()), &|_| {});
    assert!(p.look().contains("\tminimap"));
}

#[test]
fn a_mod_opens_links_and_its_settings() {
    let mut p = player();
    p.click("Zoom");
    let link = Request::Link("https://example.com/".into());
    assert!(p.click_key("modmenu.website").contains(&link));
    assert!(p.configure().contains(&Request::Refresh(1)));
    assert!(p.click("Smooth").contains(&Request::Press(1, 0)));
    assert!(p.click("Hold").contains(&Request::Press(1, 1)));
    let [x, y] = p.find("4.5");
    p.menu.press([x - 20.0, y], 0);
    p.menu.drag([x + 200.0, y]);
    assert!(p.menu.take_requests().contains(&Request::Slide(1, 2, 1.0)));
    p.menu.release();
    p.menu.drag([x, y]);
    assert!(p.menu.take_requests().is_empty());
    p.key("escape");
    p.find("Core Lib");
}

#[test]
fn a_mod_with_its_own_settings_window_opens_it() {
    let with = |change: fn(&mut Entry)| {
        let mut p = player();
        let zoom = p.menu.entries.iter_mut().find(|e| e.id == "zoom").unwrap();
        zoom.id = "hql".into();
        change(zoom);
        p.click("Zoom");
        p.configure()
    };
    let own = Request::Own("hql".into());
    let asked = with(|_| {});
    assert!(asked.contains(&own) && !asked.contains(&Request::Refresh(1)));
    // Its own switch can still be turned on again from here.
    let asked = with(|e| e.settings[0] = Setting { key: "enabled".into(), value: Value::Toggle(false), ..e.settings[0].clone() });
    assert!(!asked.contains(&own) && asked.contains(&Request::Refresh(1)));
    assert!(!with(|e| e.problem = Some("broken".into())).contains(&own));
}

#[test]
fn coming_back_from_a_link_keeps_the_search() {
    let mut p = player();
    p.write("zoom");
    p.click("Zoom");
    p.click_key("modmenu.website");
    p.menu.opened();
    assert!(!p.look().contains("\tCore Lib"));
    p.key("escape");
    p.menu.opened();
    assert!(p.look().contains("\tCore Lib"));
}

#[test]
fn own_options_are_pressed_from_the_filters_and_their_page() {
    let mut p = player();
    p.size = [960.0, 540.0];
    p.filters();
    let sort = format!(
        "{}: {}",
        p.words["option.modmenu.sorting"], p.words["option.modmenu.sorting.ascending"]
    );
    assert!(p.click(&sort).contains(&Request::Press(0, 0)));
    p.click("Mod Menu");
    p.configure();
    assert!(p.click_key("option.modmenu.compact_list").contains(&Request::Press(0, 2)));
}

#[test]
fn minecraft_shows_the_credits() {
    let mut p = player();
    p.click("Minecraft");
    assert!(p.click_key("modmenu.viewCredits").contains(&Request::Credits));
}

#[test]
fn long_lists_scroll_and_follow_the_keyboard() {
    let mut p = player();
    let many = (0..60).map(|i| Entry {
        index: Some(i),
        id: format!("m{i:02}"),
        name: format!("Mod {i:02}"),
        on: true,
        ..Entry::default()
    });
    p.menu.sync(many.collect(), PathBuf::new());
    assert!(!p.look().contains("\tMod 59"));
    p.menu.wheel([40.0, 200.0], -1000.0);
    assert!(p.look().contains("\tMod 59"));
    p.menu.wheel([40.0, 200.0], 1000.0);
    for _ in 0..59 {
        p.key("down");
    }
    assert!(p.look().contains("\tMod 59"));
}

#[test]
fn dropped_mods_are_copied_once_accepted_and_never_replace() {
    let dir = std::env::temp_dir().join(format!("modmenu_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("x.hmod");
    let name = b"horizon-mod.toml";
    let mut zip = vec![0u8; 46];
    zip[..4].copy_from_slice(b"PK\x01\x02");
    zip[28] = name.len() as u8;
    zip.extend(name);
    let mut end = vec![0u8; 22];
    end[..4].copy_from_slice(b"PK\x05\x06");
    end[10] = 1;
    zip.extend(end);
    std::fs::write(&file, &zip).unwrap();

    let mut p = player();
    p.menu.game_dir = dir.join("game");
    let target = dir.join("game").join("horizon-mods").join("x.hmod");
    p.menu.dropped(&file);
    p.click("Non");
    assert!(!target.exists());
    p.menu.dropped(&file);
    p.click("Oui");
    assert_eq!(std::fs::read(&target).unwrap(), zip);
    std::fs::write(&target, "mine").unwrap();
    p.click("Terminé");
    p.menu.dropped(&file);
    p.click("Oui");
    assert_eq!(std::fs::read(&target).unwrap(), b"mine");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_shortcut_is_one_more_icon_in_the_row() {
    let mut p = player();
    let words = p.words.clone();
    let tr = |key: &str| words.get(key).cloned();
    for title in [true, false] {
        // Elsewhere than on the main page or the pause menu there is nothing.
        p.menu.options = Options::default();
        p.menu.row_end = None;
        let mut screen = Screen { size: p.size, ..Screen::default() };
        assert!(p.menu.draw_shortcut(&mut screen, &tr, [0.0; 2], title).is_none());
        assert!(screen.log.is_empty(), "{}", screen.log);
        p.menu.row_end = Some([370.0, 140.0]);
        let rect = p.menu.draw_shortcut(&mut screen, &tr, [380.0, 150.0], title);
        assert_eq!(rect, Some([370.0, 140.0, 20.0, 20.0]));
        assert!(screen.log.contains("W\t370\t140\t20\t20") && screen.log.contains("TIP"));
        assert!(screen.log.contains("modmenu:gui/sprites/mods"));
        assert_eq!(screen.log.contains("(7 "), title, "{}", screen.log);
        for (style, at) in [
            (model::ButtonStyle::Text, Some([6.0, 6.0])),
            (model::ButtonStyle::Hidden, None),
        ] {
            p.menu.options.title_button = style;
            p.menu.options.pause_button = style;
            let rect = p.menu.draw_shortcut(&mut screen, &tr, [0.0; 2], title);
            assert_eq!(rect.map(|r| [r[0], r[1]]), at);
        }
    }
}

#[test]
fn a_package_is_searched_once_for_an_icon() {
    assert!(crate::search_package("searched_once"));
    assert!(!crate::search_package("searched_once"));
}
#[test]
fn every_window_size_draws() {
    for size in [[320.0, 240.0], [427.0, 240.0], [960.0, 540.0], [1.0, 1.0]] {
        let mut p = player();
        p.size = size;
        p.look();
        p.menu.dropped(Path::new("notes.txt"));
        p.look();
        p.key("escape");
        p.key("enter");
        p.look();
    }
}

/// The mods installed where this port was first tried, with their own icons.
fn installed() -> Player {
    let mut p = player();
    let sprite = |name: &str| Some(Icon::Sprite(format!("modmenu:icon/{name}")));
    let mut mods = p.menu.entries.clone();
    mods.retain(|e| ["minecraft", "horizon", "zoom", ID].contains(&e.id.as_str()));
    for e in &mut mods {
        e.icon = sprite(&e.id);
        e.update = None;
        match e.id.as_str() {
            "zoom" => {
                e.description = "Hold a key (Z by default) to zoom in; the mouse wheel changes the zoom while you hold it.".into();
            }
            ID => {
                e.name = "Mod Menu (unofficial)".into();
                e.description = "Unofficial Horizon port of Mod Menu: a searchable list of your mods, their details, links, updates and settings.".into();
            }
            _ => {}
        }
        e.authors.clear();
    }
    mods.push(Entry {
        index: Some(2),
        id: "skyhanni_port".into(),
        name: "SkyHanni Port (unofficial)".into(),
        version: "0.1.1".into(),
        description: "Unofficial Horizon port of part of SkyHanni for Hypixel SkyBlock: chat filters and compact messages.".into(),
        on: true,
        ..Entry::default()
    });
    p.menu.sync(mods, PathBuf::new());
    p
}

/// Writes what the screens look like to `MODMENU_PREVIEW`, when it is set.
#[test]
fn preview() {
    let Some(dir) = std::env::var_os("MODMENU_PREVIEW").map(PathBuf::from) else { return };
    let save = |name: &str, log: String| std::fs::write(dir.join(name), log).unwrap();
    let mut p = installed();
    p.click("Zoom");
    save("list.txt", p.look());
    let mut p = player();
    p.click("Zoom");
    p.filters();
    let log = p.look();
    let row = log.lines().find(|l| l.ends_with("\tZoom")).unwrap();
    let y: f32 = row.split('\t').nth(2).unwrap().parse().unwrap();
    p.menu.press([9.0, y + 14.0], 0);
    save("filters.txt", p.look());
    p.configure();
    save("settings.txt", p.look());
    p.key("escape");
    p.click("Mod Menu");
    p.configure();
    p.mouse = [-1.0, -1.0];
    save("options.txt", p.look());
    p.key("escape");
    p.size = [427.0, 240.0];
    save("small.txt", p.look());
}

#[test]
fn it_wears_the_theme_of_hql() {
    use crate::paint::Theme;
    assert_eq!(Theme::read("#12ab34\n"), Some(Theme::Of(0x12_AB34)));
    assert_eq!((Theme::read("vanilla"), Theme::read("own"), Theme::read("x")), (Some(Theme::Vanilla), Some(Theme::Own), None));
    let dir = std::env::temp_dir().join(format!("modmenu_theme_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("config/hql")).unwrap();
    let mut p = player();
    let plain = p.look();
    let hql = Entry { id: "hql".into(), name: "HQL".into(), on: true, ..Entry::default() };
    let mut looks = vec![plain.clone()];
    for theme in ["vanilla", "#2ec4d6"] {
        std::fs::write(dir.join("config/hql/theme"), theme).unwrap();
        let entries = p.menu.entries.iter().filter(|e| e.id != "hql").cloned().chain([hql.clone()]).collect();
        p.menu.sync(entries, dir.clone());
        looks.push(p.look());
        if let Some(out) = std::env::var_os("MODMENU_PREVIEW") {
            std::fs::write(Path::new(&out).join(format!("modmenu-theme-{}.txt", looks.len())), &looks[looks.len() - 1]).unwrap();
        }
    }
    assert!(looks[0] != looks[1] && looks[1] != looks[2]);
    // Off, its theme goes too.
    let entries = p.menu.entries.iter().filter(|e| e.id != "hql").cloned().chain([Entry { on: false, ..hql }]).collect();
    p.menu.sync(entries, dir.clone());
    assert_eq!(p.menu.theme, Theme::Own);
    crate::paint::set_theme(Theme::Own);
    std::fs::remove_dir_all(&dir).unwrap();
}
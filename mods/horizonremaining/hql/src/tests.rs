use crate::data::{Data, Kind, Way, Words, asked, initials, long, plain, short, time};
use crate::experiment::Mark;
use crate::paint::{around, inside, overlaps, spans};
use crate::sum::answer;
use crate::buttons::{self, Tile, Edit, Icon, Spot, presets, spot};
use crate::json;
use crate::ui::{Action, Key, Options, Place, slot_tip, Ui, World, drawable, layout};
use crate::{DATA, Show, long as stands_for, stack};
use mod_api::{Compound, DrawContext, ItemStack, Tag, Text};
use std::cell::{Cell, RefCell};
use std::fmt::Write;

#[path = "zones_tests.rs"]
mod zones_tests;
#[path = "helper_tests.rs"]
mod helper_tests;
#[path = "chest_tests.rs"]
mod chest_tests;
#[path = "mining_tests.rs"]
mod mining_tests;
#[path = "shortcuts_tests.rs"]
mod shortcuts_tests;
#[path = "missing_tests.rs"]
mod missing_tests;
#[path = "slayers_tests.rs"]
mod slayers_tests;
#[path = "garden_tests.rs"]
mod garden_tests;
#[path = "waters_tests.rs"]
mod waters_tests;
#[path = "feasts_tests.rs"]
mod feasts_tests;
#[path = "years_tests.rs"]
mod years_tests;
#[path = "woods_tests.rs"]
mod woods_tests;
#[path = "coords_tests.rs"]
mod coords_tests;
#[path = "souls_tests.rs"]
mod souls_tests;
#[path = "hud_tests.rs"]
mod hud_tests;
#[path = "diana_tests.rs"]
mod diana_tests;
#[path = "market_tests.rs"]
mod market_tests;
#[path = "profile_tests.rs"]
mod profile_tests;
#[path = "finder_tests.rs"]
mod finder_tests;
#[path = "storage_tests.rs"]
mod storage_tests;
#[path = "price_tests.rs"]
mod price_tests;
#[path = "theme_tests.rs"]
mod theme_tests;

struct Screen {
    /// What is drawn is cut to the last of these, each cut to the one before.
    clips: Vec<[f32; 4]>,
    size: [f32; 2],
    log: String,
}
/// The game font's widths.
fn wide(c: char) -> f32 {
    match c {
        'i' | '!' | '.' | ',' | ':' | '\'' | '|' => 2.0,
        'l' => 3.0,
        't' | 'I' | ' ' | '[' | ']' => 4.0,
        'f' | 'k' | '(' | ')' | '"' => 5.0,
        _ => 6.0,
    }
}
impl Screen {
    fn cut(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let Some(&[cx, cy, cw, ch]) = self.clips.last() else { return [x, y, w, h] };
        let (left, top) = (x.max(cx), y.max(cy));
        [left, top, ((x + w).min(cx + cw) - left).max(0.0), ((y + h).min(cy + ch) - top).max(0.0)]
    }
}
impl DrawContext for Screen {
    fn size(&self) -> [f32; 2] {
        self.size
    }
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        assert!(rect[2] >= 0.0 && rect[3] >= 0.0, "a box of {rect:?}");
        let [x, y, w, h] = self.cut(rect);
        if w == 0.0 || h == 0.0 {
            return;
        }
        writeln!(self.log, "F\t{x}\t{y}\t{w}\t{h}\t{argb:08X}").unwrap();
    }
    fn text(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, _: bool) {
        let [_, _, w, h] = self.cut([x, y, self.text_width(text).max(1.0), 8.0]);
        if !text.is_empty() && w > 0.0 && h > 4.0 {
            assert!(x >= 0.0 && x + self.text_width(text) <= self.size[0] + 1.0, "{text} leaves the screen");
            writeln!(self.log, "T\t{x}\t{y}\t{argb:08X}\t{text}").unwrap();
        }
    }
    fn text_scaled(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, _: bool, scale: f32) {
        let [_, _, w, h] = self.cut([x, y, self.text_width(text) * scale, 8.0 * scale]);
        if w > 0.0 && h > 4.0 * scale {
            assert!(x >= 0.0 && x + self.text_width(text) * scale <= self.size[0] + 1.0, "{text} leaves the screen");
        }
        writeln!(self.log, "T\t{x}\t{y}\t{argb:08X}\t{text}\t{scale}").unwrap();
    }
    fn text_width(&self, text: &str) -> f32 {
        text.chars().map(wide).sum()
    }
    fn push_clip(&mut self, clip: [f32; 4]) -> Result<(), mod_api::GuiClipRefusal> {
        let clip = self.cut(clip);
        self.clips.push(clip);
        Ok(())
    }
    fn pop_clip(&mut self) -> Result<(), mod_api::GuiClipRefusal> {
        self.clips.pop().expect("no clip is open");
        Ok(())
    }
    fn gui_tooltip(&mut self, lines: &[Text], [x, y]: [f32; 2]) -> Result<(), mod_api::text::TextFormError> {
        for line in lines {
            writeln!(self.log, "TIP\t{x}\t{y}\t{}", line.plain()).unwrap();
        }
        Ok(())
    }
}

/// A game with no items: each slot shows the first letter of its own.
struct Fake {
    now: Cell<u64>,
    french: Vec<(String, String)>,
    set: RefCell<Vec<(String, String)>>,
    files: RefCell<std::collections::BTreeMap<String, String>>,
    clipboard: RefCell<String>,
    shift: Cell<bool>,
    area: RefCell<String>,
}
impl World for Fake {
    fn stack(&self, _: &str) -> Option<ItemStack> {
        None
    }
    fn has_model(&self, _: &str) -> bool {
        false
    }
    fn say(&self, key: &str) -> String {
        // The game's own words.
        if let Some(own) = [("container.inventory", "Inventaire"), ("container.crafting", "Fabrication")].iter().find(|o| o.0 == key) {
            return own.1.into();
        }
        if key.starts_with("subtitles.") {
            return key.into();
        }
        let found = self.french.iter().find(|(k, _)| k == key);
        found.unwrap_or_else(|| panic!("{key} has no French")).1.clone()
    }
    fn millis(&self) -> u64 {
        self.now.get()
    }
    fn width(&self, text: &Text) -> f32 {
        text.plain().chars().map(wide).sum()
    }
    fn set(&self, key: &str, value: &str) {
        self.set.borrow_mut().push((key.into(), value.into()));
    }
    fn bind(&self, which: usize, key: &str) {
        self.set(crate::KEYS[which].0, key);
    }
    fn browse(&self, url: &str) -> bool {
        self.set("url", url);
        true
    }
    fn shift(&self) -> bool {
        self.shift.get()
    }
    fn paste(&self) -> Option<String> {
        Some(self.clipboard.borrow().clone())
    }
    fn copy(&self, text: &str) -> bool {
        *self.clipboard.borrow_mut() = text.into();
        true
    }
    fn run(&self, command: &str) {
        self.set("run", command);
    }
    fn load(&self, name: &str) -> Option<String> {
        self.files.borrow().get(name).cloned()
    }
    fn snbt(&self, _: &ItemStack) -> Option<String> {
        None
    }
    fn lines(&self, _: &ItemStack) -> Vec<String> {
        Vec::new()
    }
    fn wanted(&self, snbt: &str, _: Option<&ItemStack>, asked: &[String], _: bool) -> bool {
        asked.iter().any(|a| snbt.contains(a))
    }
    /// Kept as `name|count|value|description`.
    fn thing(&self, snbt: &str, _: &crate::price::Prices) -> Option<crate::finder::Thing> {
        let mut parts = snbt.split('|');
        let (name, count, each) = (parts.next()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let lines = std::iter::once(name).chain(parts).map(str::to_owned).collect();
        Some(crate::finder::Thing::new(&DATA, None, DATA.named(name), lines, count, each))
    }
    fn is(&self, key: &str) -> bool {
        self.set.borrow().iter().rev().find(|s| s.0 == key).map_or(!["isle_volcano", "isle_ashfang", "isle_matriarch", "isle_skitter", "isle_vanqshare", "pop_vanquisher", "mob_bars", "pop_arrows", "zone_total", "pop_order", "pop_badsell", "pop_lowbin", "pop_outbid", "buttons_everywhere", "fairy_souls", "fairy_track", "ch_walls", "ch_nucleus", "ch_goblin", "pop_goblin", "comm_waypoints", "comm_targets", "monolith_marks", "tunnel_paths", "routes", "mine_total", "gift_hide", "tree_compact", "wood_total", "shulker_route", "misclick", "slay_soon_rev", "slay_soon_tara", "slay_soon_sven", "slay_soon_vamp", "slay_soon_void", "slay_soon_blaze", "slay_health_rev", "slay_health_tara", "slay_health_sven", "slay_health_vamp", "slay_health_void", "slay_health_blaze", "slay_fade_rev", "slay_fade_tara", "slay_fade_sven", "slay_fade_vamp", "slay_fade_void", "slay_fade_blaze", "slay_damage_rev", "slay_damage_tara", "slay_damage_sven", "slay_damage_vamp", "slay_damage_void", "slay_damage_blaze", "slay_miniline_rev", "slay_miniline_tara", "slay_miniline_sven", "slay_miniline_void", "slay_miniline_blaze", "slay_minichat_rev", "slay_minichat_tara", "slay_minichat_sven", "slay_minichat_void", "slay_minichat_blaze", "slay_line_tara", "slay_line_void", "slay_mute_tara", "slay_total", "farm_presets", "farm_slow", "farm_keys", "farm_start", "farm_rare_hide", "farm_total", "farm_armour", "farm_borders", "guest_block", "anita_shop", "anita_cape", "pop_row", "shoot_best", "sea_total", "fest_total", "trophy_hide", "ice_hide"].contains(&key), |s| s.1 == "true")
    }
    fn fetch(&self, url: &str, number: u64) {
        self.set("fetch", &format!("{url} {number}"));
    }
    fn area(&self) -> String {
        self.area.borrow().clone()
    }
    fn keep(&self, name: &str, text: &str) {
        self.files.borrow_mut().insert(name.into(), text.into());
    }
}

fn on(key: &str) -> Key {
    Key { name: format!("key.keyboard.{key}"), held: 0, label: key.to_uppercase() }
}

struct Player {
    ui: Ui,
    world: Fake,
    size: [f32; 2],
    window: [f32; 4],
    mouse: [f32; 2],
    options: Options,
}
fn lang(text: &str) -> Vec<(String, String)> {
    let entry = |line: &str| {
        let (key, value) = line.trim().trim_end_matches(',').split_once("\": \"")?;
        Some((key.trim_start_matches('"').to_owned(), value.trim_end_matches('"').to_owned()))
    };
    text.lines().filter_map(entry).collect()
}
impl Player {
    /// An inventory open in a window this large.
    fn new(w: f32, h: f32, tall: f32) -> Self {
        let world = Fake { now: Cell::new(1000), french: lang(include_str!("../assets/hql/lang/fr_fr.json")), set: RefCell::default(), files: RefCell::default(), clipboard: RefCell::default(), shift: Cell::new(false), area: RefCell::default() };
        let window = [((w - 176.0) / 2.0).floor(), ((h - tall) / 2.0).floor(), 176.0, tall];
        let options = Options { place: Place::Mid, keys: [on("r"), on("u"), on("l"), on("o"), on("b"), on("v"), on("v"), on("g"), on("h"), on("c"), on("n"), on("j"), on("k"), on("y")], picks: [2, 2, 1, 1, 1, 2, 3], everywhere: false, colours: true, theme: 0, accent: 0xFFE5_7E2E, prices: true, span: crate::mytho::Span::Event, stays: crate::coords::USUAL, blasts: 0 };
        Self { ui: Ui::default(), world, size: [w, h], window, mouse: [1.0, 1.0], options }
    }
    fn look(&mut self) -> String {
        let mut draw = Screen { clips: Vec::new(), size: self.size, log: "B\n".into() };
        self.world.now.set(self.world.now.get() + 16);
        self.ui.begin(self.world.millis());
        self.ui.arrange(&self.world, self.size, self.window);
        let game = self.window;
        let window = self.ui.storage.rect().unwrap_or(game);
        if !self.ui.covers() && self.ui.storage.on() {
            self.ui.draw_storage(&mut draw, &self.world, self.mouse, !self.options.colours);
            // The game's own title, which must end up covered.
            writeln!(draw.log, "T\t{}\t{}\tFF404040\tGAME", game[0] + 8.0, game[1] + 6.0).unwrap();
            self.ui.cover_storage(&mut draw, &self.world, self.mouse, !self.options.colours, false, &[]);
        } else if self.ui.storage.off() {
            self.ui.draw_way_back(&mut draw, &self.world, game, self.mouse, !self.options.colours);
        } else if !self.ui.covers() {
            self.ui.draw_buttons(&mut draw, &self.world, &DATA, self.window, &[], self.mouse, true, !self.options.colours);
        }
        let taken = self.ui.buttons.shown.clone();
        if !self.ui.fills() {
            self.ui.draw_list(&mut draw, &self.world, &DATA, &self.options, window, &taken, self.mouse);
        }
        self.ui.draw_window(&mut draw, &self.world, &DATA, &self.options, self.mouse);
        self.ui.draw_tip(&mut draw, &self.world, &DATA, &self.options, self.mouse);
        assert!(draw.clips.is_empty(), "a clip stays open");
        draw.log
    }
    /// Points at the first control `wanted` picks.
    fn point(&mut self, wanted: impl Fn(Action) -> bool) {
        self.look();
        let zones = self.ui.zones();
        let [x, y, w, h] = zones.iter().find(|z| wanted(z.1)).expect("no such control").0;
        self.mouse = [x + w / 2.0, y + h / 2.0];
    }
    /// The same in the column of the settings, that may have to be scrolled.
    fn reach(&mut self, wanted: Action) {
        for up in [40.0, -1.0] {
            for _ in 0..40 {
                self.look();
                if self.ui.zones().iter().any(|z| z.1 == wanted) {
                    return self.point(|a| a == wanted);
                }
                let [x, y, _, h] = self.ui.zones().iter().find(|z| z.1 == Action::Window).expect("no window").0;
                self.mouse = [x + 20.0, y + h / 2.0];
                self.ui.wheel(&DATA, self.mouse, up);
            }
        }
        panic!("{wanted:?} is nowhere in the column");
    }
    fn point_item(&mut self, id: &str) {
        self.point(|a| matches!(a, Action::Slot(part) if part.id == id));
    }
    fn click(&mut self, button: i32) -> bool {
        self.ui.press(&self.world, &DATA, &self.options, self.mouse, button)
    }
    fn key(&mut self, key: &str, control: bool, slot: Option<&str>) -> bool {
        self.ui.key(
            &self.world, &DATA, &self.options, self.mouse, &format!("key.keyboard.{key}"), if control { 2 } else { 0 }, false,
            || slot.and_then(|id| DATA.find(id)), || Some("pasted".into()),
        )
    }
    /// Types where the caret is.
    fn kind(&mut self, text: &str) {
        for c in text.chars() {
            assert!(self.ui.typed(&self.world, c), "nothing hears {c}");
        }
    }
    fn search(&mut self, text: &str) {
        self.look();
        assert!(self.key("f", true, None));
        text.chars().for_each(|c| assert!(self.ui.typed(&self.world, c)));
        assert!(self.key("enter", false, None));
    }
}
fn ids(found: &[u32]) -> Vec<&'static str> {
    found.iter().map(|&i| DATA.item(i).id).collect()
}
fn item(id: &str) -> u32 {
    DATA.find(id).unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn the_tables_are_whole() {
    assert!(DATA.items.len() > 9000 && DATA.recipes.len() > 6500);
    assert_eq!(DATA.order.len(), DATA.items.len() - 1, "all but the coins");
    let crafts = DATA.ways(item("TERMINATOR"), false);
    assert_eq!(crafts.len(), 1);
    let craft = &DATA.recipes[crafts[0] as usize];
    assert_eq!((craft.way, craft.note), (Way::Craft, "Requires: Enderman Slayer 7"));
    let cell = craft.parts[0].unwrap();
    assert_eq!((cell.id, cell.count), ("TESSELLATED_ENDER_PEARL", 4.0));
    assert!(DATA.ways(item("JUDGEMENT_CORE"), true).contains(&crafts[0]));
    let forge = &DATA.recipes[DATA.ways(item("REFINED_DIAMOND"), false)[0] as usize];
    assert_eq!((forge.way, time(forge.seconds).as_str()), (Way::Forge, "8h"));
    // Every recipe is reached from what it makes, once.
    for (n, recipe) in (0..).zip(&DATA.recipes) {
        if let Some(made) = recipe.made.item {
            assert_eq!(DATA.ways(made, false).iter().filter(|&&w| w == n).count(), 1);
        }
    }
    let lost = DATA.recipes.iter().flat_map(|r| r.parts.iter().flatten()).filter(|p| p.item.is_none()).count();
    assert!(lost < 10, "{lost} ingredients have no item");
}

#[test]
fn every_definition_is_balanced() {
    for item in &DATA.items {
        for snbt in [drawable(item.snbt, |_| true), drawable(item.snbt, |_| false)] {
            let (mut depth, mut quoted, mut chars) = (0, false, snbt.chars());
            while let Some(c) = chars.next() {
                match c {
                    '\\' if quoted => drop(chars.next()),
                    '"' => quoted = !quoted,
                    '{' | '[' if !quoted => depth += 1,
                    '}' | ']' if !quoted => depth -= 1,
                    _ => {}
                }
            }
            assert!(depth == 0 && !quoted, "{}: {snbt}", item.id);
            assert!(!snbt.contains(",,") && !snbt.contains("{,") && !snbt.contains(",}"), "{}: {snbt}", item.id);
        }
        assert!(!item.name.is_empty() && !item.name.contains("{LVL}"), "{}", item.id);
    }
    let bow = drawable(DATA.item(item("TERMINATOR")).snbt, |_| false);
    assert!(!bow.contains("item_model") && bow.contains("TERMINATOR"));
}

#[test]
fn sums() {
    for (text, gives) in [
        ("1,5M * 3 + 20k", "4,520,000"), ("4.520.000 / 2", "2,260,000"), ("1.500,5 * 2", "3,001"), ("1.500 * 2", "3"), ("1,500 * 2", "3,000"), ("1,500.5 * 2", "3,001"), ("4,520,000 / 2", "2,260,000"), ("1,500M * 2", "3,000,000"), ("0,125 * 2", "0.25"), ("2+3*4", "14"), ("(2+3)*4", "20"), ("10/4", "2.5"), ("10/4,0", "2.5"),
        ("1.2B - 200M", "1,000,000,000"), ("100k/3", "33,333.333"), ("5-8", "-3"), ("-2*-3", "6"), ("0.1+0.2", "0.3"),
        ("1 500 000 + 1", "1,500,001"), ("3x4", "12"), ("5*3=", "15"), ("1/8000", "0.000125"), ("7 K + 1 k", "8,000"),
        ("8-3-2", "3"), ("64/4/2", "8"), ("2k*2K", "4,000,000"), ("1-1", "0"), (".5*2", "1"),
    ] {
        assert_eq!(answer(text).as_deref(), Some(gives), "{text}");
    }
    for text in ["", "5", "2.5M", "5*", "1/0", "terminator", "a+b", "5 blocks", "1.2.3+1", "(2+3", "+", "-5", "x", "k*2"] {
        assert_eq!(answer(text), None, "{text}");
    }
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.search("1,5M*3");
    let log = p.look();
    assert!(log.contains("\t= 4,500,000\n") && !log.contains("Aucun objet"), "the list stays whole");
    p.look();
    p.key("f", true, None);
    "+123456789*987654321-55555".chars().for_each(|c| assert!(p.ui.typed(&p.world, c)));
    assert!(p.look().contains("\t= "), "too long for the box, it shows over it");
}

#[test]
fn a_double_click_greys_the_rest() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.search("terminator");
    let panel = p.window;
    let hole = [panel[0] + 8.0, panel[1] + 84.0];
    let mut asks = 0;
    let mut veil = |p: &mut Player| {
        let mut draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
        p.ui.draw_veil(&mut draw, p.world.now.get(), panel, |asked| {
            asks += 1;
            assert_eq!(asked, ["terminator"]);
            vec![hole]
        });
        draw.log.lines().count()
    };
    assert_eq!(veil(&mut p), 0);
    p.point(|a| a == Action::Search);
    p.click(0);
    p.world.now.set(p.world.now.get() + 900);
    p.click(0);
    assert!(!p.ui.only, "two slow clicks are not one double click");
    p.look();
    p.click(0);
    assert!(p.ui.only);
    assert_eq!((veil(&mut p), veil(&mut p)), (4, 4));
    p.click(0);
    assert!(p.ui.only, "a third click is not a second double click");
    p.click(0);
    assert!(!p.ui.only);
    assert_eq!(veil(&mut p), 0);
    // Emptied, the box greys nothing.
    p.click(0);
    p.click(0);
    p.click(1);
    assert!(p.ui.only);
    assert_eq!(veil(&mut p), 0);
    assert_eq!(asks, 1, "found once for the two frames");
}

#[test]
fn the_veil_covers_all_but_the_holes() {
    let panel = [10.0, 10.0, 176.0, 90.0];
    for holes in [&[][..], &[[18.0, 20.0]], &[[18.0, 20.0], [36.0, 20.0], [18.0, 38.0], [60.0, 44.0]]] {
        let made = around(panel, holes);
        for (px, py) in (0..200).flat_map(|x| (0..110).map(move |y| (x as f32 + 0.5, y as f32 + 0.5))) {
            let over = made.iter().filter(|r| inside(**r, [px, py])).count();
            let open = holes.iter().any(|h| inside([h[0], h[1], 16.0, 16.0], [px, py]));
            assert_eq!(over, usize::from(inside(panel, [px, py]) && !open), "{px} {py}");
        }
    }
}

#[test]
fn the_lore_of_a_stack_is_read() {
    let part = |key: &str, text: &str| (key.into(), Tag::String(text.into()));
    let line: Compound = [part("text", "§7Damage: "), ("extra".into(), Tag::List([Tag::Compound([part("text", "+310")].into_iter().collect())].into_iter().collect()))].into_iter().collect();
    let patch: Compound = [("minecraft:lore".into(), Tag::List([Tag::Compound(line), Tag::String("Soulbound".into())].into_iter().collect()))].into_iter().collect();
    assert_eq!(stack::lore(&patch), "damage: +310 soulbound ");
}

#[test]
fn searches() {
    let find = |q: &str| ids(&DATA.search(q, None, true));
    assert_eq!(find("terminator")[0], "TERMINATOR");
    assert_eq!(find("aspect of the void")[0], "ASPECT_OF_THE_VOID");
    assert_eq!(find("  Void ASPECT ")[0], "ASPECT_OF_THE_VOID");
    assert!(find("sharpness").contains(&"SHARPNESS;5"));
    assert_eq!(find("@terminator hyperion").len(), 0);
    let both = find("terminator | hyperion");
    assert!(both.contains(&"TERMINATOR") && both.contains(&"HYPERION"));
    assert!(find("#salvation").contains(&"TERMINATOR"));
    assert!(!ids(&DATA.search("salvation", None, false)).contains(&"TERMINATOR"));
    assert!(DATA.search("bat", Some(Kind::Pet), true).iter().all(|&i| DATA.item(i).kind == Kind::Pet));
    assert_eq!(find("").len(), DATA.order.len());
    let levels: Vec<_> = find("@sharpness;").into_iter().filter(|id| id.starts_with("SHARPNESS")).collect();
    assert_eq!(levels, ["SHARPNESS;1", "SHARPNESS;2", "SHARPNESS;3", "SHARPNESS;4", "SHARPNESS;5", "SHARPNESS;6", "SHARPNESS;7"]);
}

#[test]
fn short_names() {
    let find = |q: &str| ids(&DATA.search(q, None, true));
    for (q, id) in [
        ("aote", "ASPECT_OF_THE_END"), ("aotd", "ASPECT_OF_THE_DRAGON"), ("AOTV", "ASPECT_OF_THE_VOID"),
        ("aots", "AXE_OF_THE_SHREDDED"), ("hots", "AXE_OF_THE_SHREDDED"), ("aotj", "ASPECT_OF_THE_JERRY"), ("fot", "FLOWER_OF_TRUTH"),
    ] {
        assert!(find(q).iter().take(3).any(|&i| i == id), "{q}: {:?}", find(q));
    }
    // The start of one finds them all, before what has it in its lore only.
    let all = find("aot");
    for id in ["ASPECT_OF_THE_END", "ASPECT_OF_THE_DRAGON", "ASPECT_OF_THE_VOID", "ASPECT_OF_THE_JERRY", "ASPECT_OF_THE_LEECH_1", "AXE_OF_THE_SHREDDED"] {
        assert!(all.iter().take(20).any(|&i| i == id), "{id}: {all:?}");
    }
    // A name that starts so stays before.
    assert!(find("bat").iter().take(5).all(|&i| crate::data::plain(DATA.item(DATA.find(i).unwrap()).name).to_lowercase().contains("bat")));
    assert_eq!(initials("Necron's Blade"), "", "two letters say too little");
}

#[test]
fn only_what_is_asked_answers() {
    let boots = "depth strider iii health: +160 boosters: feather falling x stealth i * co-op soulbound * epic boots";
    let hit = |q: &str, name: &str, lore: &str| Words { name, lore, id: "helix_boots", short: &[] }.closest(&asked(q), true).is_some();
    for q in ["soul eat", "soul", "eat", "ealth", "strider falling"] {
        assert!(!hit(q, "groovy helix boots", boots), "{q}");
    }
    for q in ["feather", "feather fal", "helix", "boots groovy", "helix feather falling", "soulbound", "soulb", "#feather #stealth", "x | helix"] {
        assert!(hit(q, "groovy helix boots", boots), "{q}");
    }
    assert!(hit("soul eat", "hyperion", "ultimate wise v, soul eater v"));
}

#[test]
fn a_tall_tooltip_scrolls() {
    let mut ui = Ui::default();
    let mut now = 1000;
    assert_eq!(ui.tip_part("a".into(), 23, 240.0, now), None, "23 lines fit");
    assert!(!ui.wheel_tip(-1.0, now));
    let (mut seen, mut last) = ([false; 60], usize::MAX);
    loop {
        now += 16;
        let part = ui.tip_part("a".into(), 60, 240.0, now).unwrap();
        let rows = part.lines.len() + usize::from(part.above > 0) + usize::from(part.below > 0);
        assert_eq!((rows, part.above + part.lines.len() + part.below), (23, 60));
        part.lines.clone().for_each(|i| seen[i] = true);
        if part.lines.start == last {
            break;
        }
        last = part.lines.start;
        assert!(ui.wheel_tip(-1.0, now));
    }
    assert!(seen.iter().all(|&s| s), "every line can be read");
    assert_eq!(ui.tip_part("b".into(), 60, 240.0, now).unwrap().above, 0, "another starts at its top");
    ui.wheel_tip(-1.0, now);
    assert_eq!(ui.tip_part("b".into(), 60, 240.0, now + 1000).unwrap().above, 0, "so does one shown again");
    assert!(!ui.wheel_tip(-1.0, now + 5000), "the wheel is free once it is gone");
    // In the list: the box keeps its width.
    let mut p = Player::new(427.0, 240.0, 166.0);
    let tall = DATA.items.iter().filter(|i| i.kind == Kind::Goods).max_by_key(|i| i.lore.matches(crate::data::LINE).count()).unwrap();
    p.search(&format!("@{}", tall.id.to_lowercase()));
    p.point_item(tall.id);
    let shown = |p: &mut Player| p.look().lines().filter_map(|l| Some(l.strip_prefix("TIP\t")?.rsplit('\t').next()?.to_owned())).collect::<Vec<_>>();
    let wide = |lines: &[String]| lines.iter().map(|l| l.chars().map(wide).sum::<f32>()).fold(0.0, f32::max);
    let first = shown(&mut p);
    assert!(first.len() <= 23 && first.last().unwrap().starts_with('▼'), "{first:?}");
    assert!(p.ui.wheel_tip(-1.0, p.world.now.get()));
    let then = shown(&mut p);
    assert!(then[0].starts_with('▲') && then != first && (wide(&then) - wide(&first)).abs() <= 4.0);
    // The bar: inside the box, right of its text, as far down as the tooltip is scrolled.
    let bar = |p: &mut Player| {
        let log = p.look();
        let boxes: Vec<Vec<f32>> = log.lines().filter(|l| l.starts_with("F\t") && l.split('\t').nth(3) == Some("2")).map(|l| l.split('\t').skip(1).take(4).map(|n| n.parse().unwrap()).collect()).collect();
        let [.., track, thumb] = &boxes[..] else { panic!("no bar") };
        assert!(track[0] == thumb[0] && track[1] >= 4.0 && track[1] + track[3] <= 237.0 && thumb[3] < track[3]);
        (thumb[1] - track[1], track[3] - thumb[3])
    };
    let (some, room) = bar(&mut p);
    assert!(some > 0.0 && some < room);
    (0..40).for_each(|_| assert!(p.ui.wheel_tip(-1.0, p.world.now.get())));
    let (down, room) = bar(&mut p);
    assert!((down - room).abs() <= 1.0, "at the end it touches the bottom");
    (0..40).for_each(|_| assert!(p.ui.wheel_tip(1.0, p.world.now.get())));
    assert_eq!(bar(&mut p).0, 0.0);
    assert_eq!(slot_tip([100.7, 50.2], [427.0, 240.0], [150.0, 230.0]), [112.0, 7.0]);
    assert_eq!(slot_tip([300.0, 5.0], [427.0, 240.0], [150.0, 100.0]), [134.0, 4.0]);
}

#[test]
fn stacks_of_the_game_are_known() {
    fn map(entries: Vec<(&str, Tag)>) -> Compound {
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }
    let text = |s: &str| Tag::String(s.into());
    let one = |name: &str, n: i32| Tag::Compound(map(vec![(name, Tag::Int(n))]));
    let known = |entries| stack::ids(&map(entries)).iter().find_map(|id| DATA.find(id)).map(|i| DATA.item(i).id);
    assert_eq!(known(vec![("id", text("TERMINATOR"))]), Some("TERMINATOR"));
    assert_eq!(known(vec![("id", text("INK_SACK:4"))]), Some("INK_SACK-4"));
    let pet = r#"{"type":"BAT","active":false,"exp":12.5,"tier":"LEGENDARY","hideInfo":false}"#;
    assert_eq!(known(vec![("id", text("PET")), ("petInfo", text(pet))]), Some("BAT;4"));
    let book = vec![("id", text("ENCHANTED_BOOK")), ("enchantments", one("sharpness", 5))];
    assert_eq!(known(book), Some("SHARPNESS;5"));
    let shard = vec![("id", text("ATTRIBUTE_SHARD")), ("attributes", one("accessory_size", 1))];
    assert_eq!(known(shard), Some("ATTRIBUTE_SHARD_ACCESSORY_SIZE;1"));
    let rune = vec![("id", text("RUNE")), ("runes", one("ZOMBIE_SLAYER", 1))];
    assert_eq!(known(rune), Some("ZOMBIE_SLAYER_RUNE;1"));
    let potion = vec![("id", text("POTION")), ("potion", text("absorption")), ("potion_level", Tag::Int(3))];
    assert_eq!(known(potion), Some("POTION_ABSORPTION;3"));
    assert_eq!(known(vec![("id", text("NO_SUCH_THING"))]), None);
    assert_eq!(DATA.named("§6Terminator"), DATA.find("TERMINATOR"));
    assert_eq!(DATA.named("Enchanted Book"), None, "many have this name");
    let shown = |all: &[&str]| DATA.shown(&all.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>());
    assert_eq!(shown(&["§9Enchanted Book", "§8Reward", "§9Sharpness VI", "§7Increases melee damage"]), DATA.find("SHARPNESS;6"));
    assert_eq!((shown(&["§9Sharpness VI"]), shown(&["§9Titanic Experience Bottle"])), (DATA.find("SHARPNESS;6"), DATA.find("TITANIC_EXP_BOTTLE")));
    assert_eq!((shown(&["§b+100k Enchanting Exp", "§9Sharpness VI"]), shown(&[])), (None, None));
}

#[test]
fn words_and_numbers() {
    assert_eq!([short(1.0), short(1500.0), short(20000.0), short(2.5e6)], ["1", "1,5k", "20k", "2,5M"]);
    assert_eq!([long(1500000.0), long(20.0), long(2.5)], ["1,500,000", "20", "2,5"]);
    assert_eq!([time(21600.0), time(5400.0), time(90061.0)], ["6h", "1h 30m", "1d 1h 1m 1s"]);
    assert_eq!(plain("§6§lA§r b"), "A b");
    let cut = spans("§7Damage: §c§l+310");
    assert_eq!((cut.len(), cut[0].rgb, cut[1].rgb, cut[1].marks[0]), (2, 0xAAAAAA, 0xFF5555, true));
}

#[test]
fn the_list_keeps_clear_of_everything() {
    for (w, h) in [(427.0, 240.0), (480.0, 270.0), (640.0, 360.0), (960.0, 540.0), (1280.0, 720.0)] {
        for tall in [133.0, 166.0, 222.0] {
            let window = [((w - 176.0_f32) / 2.0).floor(), ((h - tall) / 2.0_f32).floor(), 176.0, tall];
            let taken = [window[0] + 178.0, window[1], 124.0, 64.0];
            for place in [Place::Mid, Place::Left, Place::Right] {
                let at = layout([w, h], window, &[taken], place).expect("no room");
                assert!(place != Place::Left || at.search[0] == 4.0);
                assert!(place != Place::Right || at.search[0] == at.nav[0]);
                for &[x, y] in &at.cells {
                    let cell = [x, y, 18.0, 18.0];
                    assert!(x + 18.0 <= w && y + 18.0 <= h && !overlaps(cell, window) && !overlaps(cell, taken));
                    assert!(!overlaps(cell, at.nav) && !overlaps(cell, at.search) && !overlaps(cell, at.settings));
                    assert!(at.filters.iter().all(|&f| !overlaps(cell, f)));
                }
                assert!(!overlaps(at.search, window) && !overlaps(at.search, at.settings));
                for (n, &f) in at.filters.iter().enumerate() {
                    assert!(f[0] >= at.nav[0] && f[0] + f[2] <= w && f[1] + f[3] <= h && f[2] >= 8.0);
                    assert!(!overlaps(f, at.search) && !overlaps(f, at.settings) && !overlaps(f, window));
                    assert!(at.filters[..n].iter().all(|&g| !overlaps(f, g)));
                }
                assert!(at.search[2] >= 36.0);
            }
        }
    }
    assert!(layout([240.0, 200.0], [32.0, 17.0, 176.0, 166.0], &[], Place::Mid).is_none());
}

#[test]
fn r_and_u_open_recipes_and_uses() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.search("judgement core");
    p.point_item("JUDGEMENT_CORE");
    assert!(p.look().contains("TIP"), "an item says what it is");
    assert!(p.key("u", false, None));
    let log = p.look();
    assert!(p.ui.recipes_open() && log.contains("Judgement Core"));
    // From the result to its own recipe, then back.
    p.point(|a| matches!(a, Action::Slot(part) if part.id == "TERMINATOR"));
    assert!(p.key("r", false, None));
    assert!(p.look().contains("Requires:"));
    assert!(p.key("backspace", false, None));
    assert!(p.look().contains("\tJudgement Core") && p.ui.recipes_open());
    p.mouse = [1.0, 1.0];
    assert!(p.key("e", false, None), "over nothing, E closes the recipes, not the inventory");
    assert!(!p.ui.recipes_open());
    assert!(!p.key("e", false, None), "then E closes the inventory");
}

#[test]
fn slots_of_the_inventory_answer_too() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    assert!(p.key("r", false, Some("TERMINATOR")) && p.ui.recipes_open());
    assert!(p.key("escape", false, None) && !p.ui.recipes_open());
    assert!(!p.key("escape", false, None), "the game closes the inventory");
    assert!(p.key("u", false, Some("ENCHANTED_DIAMOND")) && p.ui.recipes_open());
    assert!(p.key("escape", false, None));
    // Nothing takes this: its page opens all the same, for the wiki. E is the game's.
    let useless = (0..).zip(&DATA.items).find(|(i, _)| DATA.ways(*i, true).is_empty()).unwrap().1.id;
    assert!(p.key("u", false, Some(useless)) && p.look().contains(&p.world.say("hql.no_uses")));
    p.point(|a| a == Action::Wiki);
    assert!(p.click(0) && p.key("escape", false, None));
    assert!(!p.key("e", false, Some("ENCHANTED_DIAMOND")));
    p.options.keys = [on("e"), on("k"), on("l"), on("o"), on("b"), on("v"), on("v"), on("g"), on("h"), on("c"), on("n"), on("j"), on("i"), on("y")];
    assert!(!p.key("r", false, Some("ENCHANTED_DIAMOND")));
    assert!(!p.key("u", false, Some("ENCHANTED_DIAMOND")));
    assert!(p.key("e", false, Some("ENCHANTED_DIAMOND")) && p.ui.recipes_open());
    p.key("escape", false, None);
    p.options.keys[1].held = 2;
    assert!(!p.key("k", false, Some("ENCHANTED_DIAMOND")));
    assert!(p.key("k", true, Some("ENCHANTED_DIAMOND")) && p.ui.recipes_open());
}

fn kept(p: &Player) -> Vec<Tile> {
    buttons::read(&p.world.files.borrow()["buttons.json"]).unwrap()
}

#[test]
fn json_and_base64_go_there_and_back() {
    for text in ["", "a", "ab", "abc", "NEUBUTTONS/[\"é\"]"] {
        assert_eq!(json::decode(&json::encode(text.as_bytes())).unwrap(), text.as_bytes());
    }
    assert_eq!(json::encode(b"NEUBUTTONS/[]"), "TkVVQlVUVE9OUy9bXQ==");
    let odd = "a\"b\\c\n\u{e9}";
    assert_eq!(json::Json::parse(&json::quoted(odd)).unwrap().text(), Some(odd));
    for bad in ["", "{", "[1,", "{\"a\"}", "[1] 2", "\"open", "\"\\u12", &"[".repeat(5000)] {
        assert!(json::Json::parse(bad).is_none(), "{bad:.20}");
    }
}

#[test]
fn buttons_go_from_one_mod_to_the_other() {
    for set in presets() {
        assert_eq!(buttons::read(&buttons::shared(&set)).unwrap(), set);
        // They hide neither the window nor each other, and each has its picture.
        let window = [200.0, 100.0, 176.0, 166.0];
        for (n, b) in set.iter().enumerate() {
            assert!(!overlaps(b.rect(window), window) && set[..n].iter().all(|o| !overlaps(o.rect(window), b.rect(window))));
            assert!(buttons::icon_snbt(&DATA, &b.icon).is_some_and(|s| s.contains("id:\"minecraft:")), "{}", b.icon);
        }
    }
    // As Firmament keeps them, and as NotEnoughUpdates shares them: each a text, placeholders too.
    let firmament = r#"{"buttons":[{"x":2,"y":142,"anchorRight":true,"anchorBottom":false,"icon":"BONE","command":"/pets","isGigantic":true}]}"#;
    let one = &buttons::read(firmament).unwrap()[0];
    assert!(one.big && one.command == "pets" && one.spot == Spot { x: 2, y: 142, right: true, bottom: false });
    let neu = r#"NEUBUTTONS/["{\n\t\"x\": 87,\n\t\"y\": 63,\n\t\"backgroundIndex\": 2,\n\t\"command\": \"\"\n}","{\"x\":60,\"y\":8,\"backgroundIndex\":2,\"command\":\"craft\",\"icon\":\"WORKBENCH\"}"]"#;
    let neu = json::encode(neu.as_bytes());
    assert_eq!(buttons::read(&neu).unwrap().len(), 1);
    assert_eq!(buttons::icon_snbt(&DATA, "minecraft:stone").unwrap(), "{id:\"minecraft:stone\"}");
    for bad in ["extra:island", "skull:", "skull:\"}", "a\"b", ""] {
        assert!(buttons::icon_snbt(&DATA, bad).is_none());
    }
    // One over the slots is moved above the window.
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.show(true);
    *p.world.clipboard.borrow_mut() = neu;
    p.point(|a| a == Action::Edit(Edit::Paste));
    assert!(p.click(0));
    assert!(kept(&p)[0].spot.y < 0 && kept(&p)[0].look == 2);
    *p.world.clipboard.borrow_mut() = "hello".into();
    assert!(p.click(0) && p.look().contains(&p.world.say("hql.buttons.not_a_set")) && kept(&p).len() == 1);
    p.point(|a| a == Action::Edit(Edit::Copy));
    p.click(0);
    assert_eq!(buttons::read(&p.world.clipboard.borrow()).unwrap(), kept(&p));
}

#[test]
fn a_button_is_made_moved_and_pressed() {
    for size in [[427.0, 240.0], [640.0, 360.0]] {
        let mut p = Player::new(size[0], size[1], 166.0);
        // From the settings.
        p.point(|a| a == Action::Settings);
        p.click(0);
        while !p.ui.zones().iter().any(|z| z.1 == Action::Buttons) {
            p.look();
            p.ui.wheel(&DATA, p.mouse, -1.0);
        }
        p.point(|a| a == Action::Buttons);
        assert!(p.click(0) && p.ui.buttons.editing());
        p.look();
        let [x, y, w, _] = p.window;
        // Above the window: a new one, in line, whose command is typed at once.
        p.mouse = [x + 30.0, y - 14.0];
        assert!(p.look().contains("\t+\n") && p.click(0));
        "/warp hub".chars().for_each(|c| assert!(p.ui.typed(&p.world, c)));
        assert_eq!(kept(&p)[0].command, "warp hub");
        assert_eq!(kept(&p)[0].spot, Spot { x: 25, y: -20, right: false, bottom: false });
        // Every control is in the window; the wheel goes through the icons.
        p.look();
        let window = [x, y, w, 166.0];
        for (rect, action) in p.ui.zones() {
            let corner = [rect[0] + rect[2] - 0.5, rect[1] + rect[3] - 0.5];
            assert!(matches!(action, Action::Edit(Edit::Pick(_))) || inside(window, [rect[0], rect[1]]) && inside(window, corner), "{action:?}");
        }
        p.point(|a| a == Action::Edit(Edit::Search));
        p.click(0);
        "hyperion".chars().for_each(|c| assert!(p.ui.typed(&p.world, c)));
        p.point(|a| a == Action::Edit(Edit::Icon(Icon::Goods(item("HYPERION")))));
        assert!(p.look().contains("Hyperion") && p.click(0));
        assert_eq!(kept(&p)[0].icon, "HYPERION");
        p.point(|a| a == Action::Edit(Edit::Heads(true)));
        p.click(0);
        p.key("escape", false, None);
        assert!(p.ui.buttons.editing());
        p.point(|a| a == Action::Edit(Edit::Pick(0)));
        assert!(p.click(0));
        p.point(|a| a == Action::Edit(Edit::Big));
        // 38 pixels need more than a small screen has above the window.
        let room = size[1] > 300.0;
        assert!(p.click(0) && kept(&p)[0].big == room);
        assert_eq!(p.look().contains(&p.world.say("hql.buttons.no_room")), !room);
        p.point(|a| a == Action::Edit(Edit::Look(3)));
        assert!(p.click(0) && p.click(0) && kept(&p)[0].look == 3);
        if room {
            p.point(|a| a == Action::Edit(Edit::Big));
            p.click(0);
        }
        assert!(!kept(&p)[0].big && kept(&p)[0].spot.y == -20);
        // Dragged to the right of the window; never over it, nor off the screen.
        p.point(|a| a == Action::Edit(Edit::Pick(0)));
        p.click(0);
        for to in [[x + w + 13.0, y + 52.0], [x + 60.0, y + 60.0], [size[0] - 1.0, y + 52.0]] {
            p.mouse = to;
            p.look();
        }
        p.ui.buttons.release(&p.world);
        assert_eq!(kept(&p)[0].spot, Spot { x: 2, y: 42, right: true, bottom: false });
        p.mouse = [x - 40.0, y + 5.0];
        p.look();
        assert_eq!(p.ui.buttons.all()[0].spot.x, 2, "let go, it stays");
        // One without a command doesn't stay.
        assert!(p.click(0) && p.ui.buttons.all().len() == 2);
        assert!(p.key("escape", false, None) && p.key("escape", false, None));
        assert!(p.ui.buttons.all().len() == 1 && p.ui.buttons.editing());
        // Back through the settings to the inventory, where it runs its command.
        assert!(p.key("escape", false, None) && !p.ui.buttons.editing() && p.ui.covers());
        assert!(p.key("escape", false, None) && !p.ui.covers());
        p.point(|a| a == Action::Tile(0));
        assert!(p.look().contains("/warp hub") && p.click(0));
        assert_eq!(p.world.set.borrow().last().unwrap(), &("run".into(), "warp hub".into()));
        let shown = p.ui.buttons.shown[0];
        assert!(p.ui.zones().iter().all(|z| !matches!(z.1, Action::Slot(_)) || !overlaps(z.0, shown)), "the list keeps clear of it");
        // Right click takes it away, and that can be undone.
        p.ui.show(true);
        p.point(|a| a == Action::Edit(Edit::Pick(0)));
        assert!(p.click(1) && kept(&p).is_empty());
        p.point(|a| a == Action::Edit(Edit::Undo));
        assert!(p.click(0) && kept(&p).len() == 1);
        for (set, many) in [(Edit::Simple, 7), (Edit::Warps, 23), (Edit::Clear, 0), (Edit::Undo, 23)] {
            p.point(|a| a == Action::Edit(set));
            assert!(p.click(0) && kept(&p).len() == many);
        }
        // The next game finds them again.
        let files = p.world.files.borrow().clone();
        let mut next = Player::new(size[0], size[1], 166.0);
        *next.world.files.borrow_mut() = files;
        next.look();
        assert_eq!(next.ui.buttons.all().len(), 23);
    }
    // Free with shift, and a file that can't be read is put aside, not lost.
    let window = [100.0, 100.0, 176.0, 166.0];
    assert_eq!(spot([150.0, 80.0], window, false, true), Spot { x: 41, y: -29, right: false, bottom: false });
    assert_eq!(spot([300.0, 290.0], window, false, false), Spot { x: 22, y: 22, right: true, bottom: true });
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.world.files.borrow_mut().insert("buttons.json".into(), "{oops".into());
    p.look();
    assert_eq!(p.world.files.borrow()["buttons-unread.json"], "{oops");
}

#[test]
fn skyblock_is_told_from_the_rest() {
    let on = |lines: &[&str]| stack::names_island(lines.iter().map(|l| (*l).to_owned()));
    assert!(on(&["§a§lPlayers §r§f(12)", "§b§lArea: §r§7Private Island"]) && on(&["", " Dungeon: Catacombs"]));
    assert!(!on(&["[MVP+] Someone", "Area: ", "AreaMaster", "My Area: x"]) && !on(&[]));
}

#[test]
fn the_commands_are_known() {
    use crate::opens;
    assert_eq!([opens("hql"), opens("HQL  Button"), opens("hql buttons"), opens("hql x")], [Some(Show::Settings), Some(Show::Buttons), Some(Show::Buttons), Some(Show::Settings)]);
    assert_eq!([opens("hqlx"), opens(""), opens("warp hql")], [None; 3]);
}

#[test]
fn the_wiki_opens_on_the_item() {
    for (id, page) in [
        ("ASPECT_OF_THE_VOID", "Aspect of the Void"), ("BAT;4", "Bat Pet"), ("ULTIMATE_WISE;1", "Ultimate Wise"), ("CASTER;4", "Caster"),
        ("COUTURE_RUNE;3", "Couture Rune"), ("POTION_RESISTANCE;4", "Resistance Potion"), ("YETI_SC", "Yeti"), ("GROG_NPC", "Grog"),
        ("LAPIS_GENERATOR_6", "Lapis Minion VI"), ("BAL_BOSS", "Bal"),
    ] {
        assert_eq!(DATA.item(item(id)).page(), page);
    }
    assert!(DATA.items.iter().all(|i| !i.page().is_empty() && i.wiki().is_ascii() && !i.wiki().contains(' ')));
    let mut p = Player::new(427.0, 240.0, 166.0);
    p.look();
    p.key("r", false, Some("ARACHNES_BROOD_MONSTER"));
    p.point(|a| a == Action::Wiki);
    assert!(p.click(0));
    let url = "https://hypixelskyblock.minecraft.wiki/w/Special:Search?go=Go&search=Arachne%27s+Brood";
    assert_eq!(p.world.set.borrow().last().unwrap().1, url);
    // Back from the link's own screen, the item is still open; after another absence it isn't.
    p.world.now.set(p.world.now.get() + 9000);
    p.look();
    assert!(p.ui.recipes_open());
    p.world.now.set(p.world.now.get() + 9000);
    p.look();
    assert!(!p.ui.recipes_open());
}

#[test]
fn typing_never_triggers_a_key() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.point(|a| a == Action::Search);
    assert!(p.click(0));
    p.point_item("ABICASE_BLUE_AQUA");
    for c in "rue".chars() {
        assert!(p.key(&c.to_string(), false, Some("TERMINATOR")) && p.ui.typed(&p.world, c));
    }
    assert!(!p.ui.recipes_open());
    assert!(p.look().contains("\true\n"));
    assert!(p.key("backspace", false, None) && p.look().contains("\tru\n"));
    assert!(p.key("v", true, None) && p.look().contains("\trupasted\n"));
    assert!(p.key("backspace", true, None));
    assert!(p.key("escape", false, None), "leaves the box first");
    assert!(!p.ui.typed(&p.world, 'x'));
    // A click beside the box leaves it and stays the game's.
    p.point(|a| a == Action::Search);
    p.click(0);
    p.mouse = [1.0, 1.0];
    assert!(!p.click(0) && !p.ui.typed(&p.world, 'x'));
}

#[test]
fn mouse_turns_pages_and_filters() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    let page = |log: &str| log.lines().find_map(|l| l.rsplit_once('\t')?.1.split_once('/')?.0.parse::<u32>().ok());
    assert_eq!(page(&p.look()), Some(1));
    p.point(|a| a == Action::Page(1));
    p.click(0);
    assert_eq!(page(&p.look()), Some(2));
    assert!(p.ui.wheel(&DATA, p.mouse, 1.0));
    assert_eq!(page(&p.look()), Some(1));
    assert!(!p.ui.wheel(&DATA, [1.0, 1.0], 1.0), "the wheel stays the game's elsewhere");
    p.point(|a| a == Action::Filter(2));
    assert!(p.look().contains("\tFamiliers"), "each button says its kind");
    p.click(0);
    p.look();
    let pets = p.ui.zones().iter().filter_map(|z| match z.1 {
        Action::Slot(part) => part.item,
        _ => None,
    });
    assert!(pets.map(|i| DATA.item(i).kind).all(|k| k == Kind::Pet));
    p.point(|a| a == Action::Filter(0));
    p.click(0);
    p.look();
    assert!(p.ui.zones().iter().any(|z| matches!(z.1, Action::Slot(part) if part.item.is_some_and(|i| DATA.item(i).kind != Kind::Pet))));
    assert!(p.key("o", true, None) && p.ui.hidden && !p.key("r", false, Some("TERMINATOR")));
    assert!(p.key("o", true, None) && !p.ui.hidden);
}

#[test]
fn the_settings_open_change_and_close() {
    for size in [[427.0, 240.0], [640.0, 360.0]] {
        let mut p = Player::new(size[0], size[1], 166.0);
        p.look();
        p.key("r", false, Some("TERMINATOR"));
        p.point(|a| a == Action::Settings);
        assert!(p.click(0) && p.ui.covers());
        let log = p.look();
        assert!(log.contains("\tHypixel Quality Life") && !log.contains("Requires:"));
        let window = p.ui.zones().iter().find(|z| z.1 == Action::Window).unwrap().0;
        // Every switch is somewhere, and turns; the wheel reaches those further down.
        let mut switches: Vec<_> = crate::settings::SWITCHES.iter().map(|s| s.0).chain(crate::sounds::SOUNDS.iter().map(|s| s.0)).chain(crate::calendar::EVENTS.iter().map(|e| e.key)).collect();
        switches.retain(|s| *s != "enabled");
        switches.push(crate::blasts::KEY);
        for section in 0..crate::settings::SECTION_COUNT {
            p.ui.menu.unfold();
            p.ui.menu.pick(section);
            for _ in 0..140 {
                p.look();
                let shown: Vec<_> = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Set(..)) && z.0[3] >= 15.0).copied().collect();
                for (rect, action) in shown {
                    let Action::Set(key, value) = action else { unreachable!() };
                    if key != "search_position" && !switches.contains(&key) {
                        continue;
                    }
                    p.mouse = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                    assert!(inside(window, p.mouse) && p.click(0));
                    assert_eq!(p.world.set.borrow().last(), Some(&(key.into(), value.into())));
                    switches.retain(|s| *s != key);
                    // A group that is off holds what is in it.
                    if key.starts_with("notifs_") {
                        p.look();
                        assert!(p.click(0));
                    }
                }
                assert!(p.ui.wheel(&DATA, p.mouse, -1.0));
            }
        }
        assert!(switches.is_empty(), "never shown: {switches:?}");
        // The blocks over the world are the HUD's own.
        p.reach(Action::Category(0));
        assert!(p.click(0));
        p.point(|a| a == Action::Hud(crate::hud::Move::Flip(1)));
        assert!(p.ui.hud.has(1) && p.click(0) && !p.ui.hud.has(1) && p.world.load("hud.json").is_some());
        // A theme, and a colour of one's own.
        p.reach(Action::Section(crate::settings::THEME));
        p.click(0);
        p.point(|a| a == Action::Theme(1));
        assert!(p.click(0) && p.world.set.borrow().last() == Some(&("theme".into(), "1".into())));
        // The player's own colour becomes that of the preset.
        let preset = format!("#{:06x}", crate::paint::PRESETS[1].2 & 0xFF_FFFF);
        assert!(p.world.set.borrow().contains(&("theme_color".into(), preset)));
        while !p.ui.zones().iter().any(|z| z.1 == Action::Mixer(1)) {
            p.ui.wheel(&DATA, p.mouse, -1.0);
            p.look();
        }
        p.point(|a| a == Action::Mixer(0));
        assert!(p.click(0));
        let own = crate::settings::CUSTOM.to_string();
        assert!(p.world.set.borrow().ends_with(&[("theme_color".into(), "#36e2e2".into()), ("theme".into(), own)]), "{:?}", p.world.set.borrow().last_chunk::<2>());
        p.ui.menu.release();
        // The bars follow the preset chosen; the player's own colour only counts once it is.
        let at = |theme| crate::settings::Menu::mix(&crate::ui::Options { theme, accent: 0xFFE5_7E2E, ..p.options.clone() });
        let pink = crate::paint::PRESETS.iter().position(|t| t.0 == "pink").unwrap();
        assert!(at(pink) != at(0) && at(crate::paint::VANILLA)[1] == 0 && at(crate::settings::CUSTOM) == at(0), "{:?}", at(pink));
        p.reach(Action::Section(crate::settings::OTHERS));
        p.click(0);
        // A key is asked for, then pressed; Escape keeps the old one.
        let last = |p: &Player| p.world.set.borrow().last().cloned().unwrap();
        p.point(|a| a == Action::Bind(0));
        assert!(inside(window, p.mouse) && p.click(0) && p.look().contains("> ... <"));
        assert!(p.key("left.shift", false, None) && p.look().contains("> ... <"));
        assert!(p.key("k", false, None) && last(&p) == ("recipe".into(), "key.keyboard.k".into()));
        assert!(p.click(0) && p.key("escape", false, None) && p.ui.covers() && last(&p).1 == "key.keyboard.k");
        // The other's key: they trade.
        p.point(|a| a == Action::Bind(1));
        assert!(p.click(0) && p.key("r", false, None) && last(&p) == ("utility".into(), "key.keyboard.r".into()));
        p.point(|a| a == Action::Bind(2));
        assert!(inside(window, p.mouse) && p.click(0) && p.key("m", false, None) && last(&p) == ("lock".into(), "key.keyboard.m".into()));
        p.world.set.borrow_mut().pop();
        let set = p.world.set.borrow().clone();
        assert_eq!(set[set.len() - 2], ("recipe".into(), "key.keyboard.u".into()));
        assert!(p.key("escape", false, None) && p.ui.recipes_open(), "back to the recipes under it");
        assert!(p.look().contains("Requires:"));
        assert!(p.key("escape", false, None) && !p.ui.covers());
        // Over an inventory.
        p.point(|a| a == Action::Settings);
        assert!(p.click(0) && p.ui.covers());
        assert!(!p.key("r", false, Some("TERMINATOR")) || !p.ui.recipes_open(), "what it hides doesn't answer");
        p.point(|a| a == Action::Close);
        assert!(p.click(0) && !p.ui.covers());
        p.search("terminator");
        p.point_item("TERMINATOR");
        assert!(p.key("r", false, None) && p.look().contains("Requires:"));
    }
}

#[test]
fn a_page_never_takes_every_skin() {
    let mut p = Player::new(960.0, 540.0, 166.0);
    p.look();
    let (mut seen, mut last) = (0, 0);
    loop {
        p.look();
        let shown: Vec<u32> = p.ui.zones().iter().filter_map(|z| if let Action::Slot(part) = z.1 { part.item } else { None }).collect();
        assert!(shown.iter().filter(|&&i| DATA.item(i).head).count() <= 72);
        assert_eq!(shown, DATA.order[seen..seen + shown.len()], "no item is skipped");
        seen += shown.len();
        last += 1;
        if seen == DATA.order.len() {
            break;
        }
        p.point(|a| a == Action::Page(1));
        p.click(0);
    }
    println!("{last} pages");
}

#[test]
fn an_inventory_opened_later_starts_clean() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.key("r", false, Some("TERMINATOR"));
    p.world.now.set(p.world.now.get() + 5000);
    p.look();
    assert!(!p.ui.recipes_open());
}

/// Every page of every item's recipes, in the smallest and a usual window: nothing leaves its
/// place and nothing panics.
fn every_page(size: [f32; 2], part: usize) {
    let mut p = Player::new(size[0], size[1], 166.0);
    p.look();
    let window = p.ui.window_rect();
    for i in (part..DATA.items.len()).step_by(4) {
        for uses in [false, true] {
            p.ui.open(&DATA, i as u32, uses);
            for tab in 0..p.ui.tabs().max(1) {
                p.ui.pick(tab);
                // The first pages tell enough of those with hundreds.
                for _ in 0..3 {
                    p.look();
                    let slots = p.ui.zones().iter().skip_while(|z| z.1 != Action::Window);
                    for (rect, action) in slots {
                        let corner = [rect[0] + rect[2] - 0.5, rect[1] + rect[3] - 0.5];
                        assert!(inside(window, [rect[0], rect[1]]) && inside(window, corner), "{action:?} of {}", DATA.items[i].id);
                    }
                    p.ui.key(&p.world, &DATA, &p.options, [1.0, 1.0], "key.keyboard.right", 0, false, || None, || None);
                }
            }
        }
    }
}
#[test]
fn pages_small_1() {
    every_page([427.0, 240.0], 0);
}
#[test]
fn pages_small_2() {
    every_page([427.0, 240.0], 1);
}
#[test]
fn pages_usual_1() {
    every_page([640.0, 360.0], 2);
}
#[test]
fn pages_usual_2() {
    every_page([640.0, 360.0], 3);
}

/// After `/hql`, what is no command of its own is looked for in the settings.
#[test]
fn what_no_command_is_is_searched() {
    for (command, sought) in [("hql corpse", "corpse"), ("HQL  Mine Shaft ", "Mine Shaft"), ("hql souls", "souls"), ("hql mining", "mining"), ("hql", ""), ("hql button", ""), ("hql search", ""), ("hql route", ""), ("hql way onyx", ""), ("hql mining reset", ""), ("hql souls all", ""), ("pv Alex", "Alex"), ("pv", "")] {
        assert_eq!(crate::whom(command), sought, "{command}");
    }
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.show(false);
    let all = p.look();
    p.ui.menu.seek("minimap");
    let found = p.look();
    assert!(found.contains("minimap") && found != all, "{found}");
    // It can be written on, and is gone the next time.
    p.kind(" zzz");
    assert!(p.look().contains("minimap zzz"));
    p.ui.show(false);
    p.ui.menu.seek("");
    assert!(!p.look().contains("\tminimap"));
}
#[test]
fn the_short_commands_stand_for_the_long() {
    assert_eq!(["dh", "i", "H"].map(stands_for), [Some("warp dungeon_hub"), Some("is"), Some("hub")]);
    assert_eq!(["is", "hub", "h x", "", "warp dungeon_hub", "hql"].map(stands_for), [None; 6]);
    assert_eq!(["isle", "/Bayou"].map(crate::warp), [Some("warp isle".to_owned()), Some("warp bayou".to_owned())]);
    // Hypixel's own, HQL's, and those with more after them go as they are.
    for own in ["is", "hub", "h", "dh", "i", "pv", "hud", "tps", "equipment", "calendar", "warp isle", "park me", "dragontail", ""] {
        assert_eq!(crate::warp(own), None, "{own}");
    }
    let mut once = crate::WARPS.to_vec();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), crate::WARPS.len());
    assert!(crate::tps("/TPS") && !crate::tps("tps now"));
}

#[test]
fn both_languages_say_the_same_keys() {
    let keys = |text| lang(text).into_iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(keys(include_str!("../assets/hql/lang/fr_fr.json")), keys(include_str!("../assets/hql/lang/en_us.json")));
}

#[test]
fn loading_is_quick() {
    let start = std::time::Instant::now();
    let data = Data::load();
    println!("loaded {} items in {:?}", data.items.len(), start.elapsed());
}

#[test]
fn preview() {
    let Some(dir) = std::env::var_os("HQL_PREVIEW").map(std::path::PathBuf::from) else { return };
    let save = |name: &str, log: String| std::fs::write(dir.join(name), log).unwrap();
    let mut p = Player::new(640.0, 360.0, 166.0);
    save("hql-list.txt", p.look());
    let pages: std::collections::BTreeSet<String> = DATA.items.iter().map(|i| format!("{:?}\t{}", i.kind, i.page())).collect();
    save("pages.txt", pages.into_iter().collect::<Vec<_>>().join("\n"));
    p.search("dragon");
    save("hql-search.txt", p.look());
    p.key("r", false, Some("TERMINATOR"));
    save("hql-craft.txt", p.look());
    p.key("u", false, Some("TERMINATOR"));
    p.ui.open(&DATA, item("ENCHANTED_DIAMOND_BLOCK"), true);
    save("hql-uses.txt", p.look());
    p.ui.open(&DATA, item("BAT;4"), false);
    save("hql-pet.txt", p.look());
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.search("terminator");
    p.ui.only = true;
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
    let [x, y, ..] = p.window;
    draw.fill(p.window, 0xFFC6_C6C6);
    p.ui.draw_veil(&mut draw, 0, p.window, |_| vec![[x + 8.0, y + 84.0], [x + 62.0, y + 142.0]]);
    save("hql-veil.txt", p.look() + &draw.log);
    p.ui.only = false;
    p.search("");
    p.point(|a| a == Action::Search);
    p.click(1);
    p.search("1,5M * 3 + 20k");
    save("hql-sum.txt", p.look());
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.point(|a| a == Action::Settings);
    p.click(0);
    for section in 0..crate::settings::SECTION_COUNT {
        p.ui.menu.pick(section);
        p.look();
        save(&format!("hql-settings-{section}.txt"), p.look());
    }
    for theme in [1, 6] {
        p.options.theme = theme;
        crate::paint::set_theme(crate::paint::PRESETS[theme].1);
        save(&format!("hql-theme-{theme}.txt"), p.look());
    }
    crate::paint::set_theme(crate::paint::Theme::Own);
    let mut p = Player::new(640.0, 360.0, 166.0);
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
    let log = p.look();
    p.ui.draw_next(&mut draw, &p.world, p.window, [1.0, 1.0], 1_798_027_200);
    save("hql-next.txt", log + &draw.log);
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    for (n, mark) in [Mark::Now, Mark::Then, Mark::Number(1, true), Mark::Number(12, false), Mark::Hidden(true), Mark::Hidden(false)].into_iter().enumerate() {
        crate::experiment::draw(&mut draw, mark, 0, [240.0 + 18.0 * n as f32, 200.0], &Default::default());
    }
    let mut trade = crate::paint::Painter { draw: &mut draw, mouse: [0.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
    crate::trade::draw(&mut trade, p.window, ["Toi", "Someone"], [12_340_000.0, 950_000.0]);
    save("hql-helpers.txt", draw.log);
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    // The bobber: near, far, at the edge, and out of sight.
    draw.log.push_str("F\t158\t200\t4\t4\tFFFF0000\nF\t398\t200\t4\t4\tFFFF0000\n");
    for (at, away) in [(Some([160.0, 198.0]), 6.0), (Some([400.0, 198.0]), 20.0), (Some([639.0, 3.0]), 10.0), (Some([-50.0, 90.0]), 10.0), (None, 10.0)] {
        crate::fishing::draw(&mut draw, at, away, 0);
    }
    assert_eq!(crate::paint::on_screen([0.0, 0.0, 0.5], [640.0, 360.0]), [320.0, 180.0]);
    assert_eq!(crate::paint::on_screen([-1.0, 1.0, 0.5], [640.0, 360.0]), [0.0, 0.0]);
    save("hql-fishing.txt", draw.log);
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    let mut prize = crate::paint::Painter { draw: &mut draw, mouse: [0.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
    prize.framed(p.window, crate::paint::ORANGE, crate::paint::WINDOW);
    crate::experiment::tell(&mut prize, p.window, &p.world.say("hql.exp.prize"), &p.world.say("hql.exp.enough"));
    save("hql-prize.txt", draw.log);
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    for (n, value) in [950.0, 12_400.0, 1_250_000.0, 48_000_000.0, 1_600_000_000.0].into_iter().enumerate() {
        let at = [240.0 + 18.0 * n as f32, 120.0];
        crate::experiment::draw(&mut draw, Mark::Hidden(n % 2 == 0), n, at, &Default::default());
        crate::experiment::label(&mut draw, value, at);
    }
    save("hql-values.txt", draw.log);
    if let Some(set) = std::env::var_os("HQL_SET") {
        let text = std::fs::read_to_string(set).unwrap();
        let all = buttons::read(&text).unwrap();
        let lost: Vec<_> = all.iter().filter(|b| buttons::icon_snbt(&DATA, &b.icon).is_none()).collect();
        println!("SET {} of {}, no icon: {lost:?}", all.len(), text.matches("\"command\"").count());
    }
    p.ui.show(true);
    p.point(|a| a == Action::Edit(Edit::Warps));
    p.click(0);
    save("hql-buttons.txt", p.look());
    p.point(|a| a == Action::Edit(Edit::Pick(3)));
    p.click(0);
    p.mouse = [1.0, 1.0];
    save("hql-button.txt", p.look());
    p.key("escape", false, None);
    p.key("escape", false, None);
    save("hql-inventory.txt", p.look());
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.size = [640.0, 260.0];
    let tall = DATA.items.iter().filter(|i| i.kind == Kind::Goods).max_by_key(|i| i.lore.matches(crate::data::LINE).count()).unwrap();
    p.search(&format!("@{}", tall.id.to_lowercase()));
    p.point_item(tall.id);
    p.look();
    p.ui.wheel_tip(-1.0, p.world.now.get());
    let log = p.look();
    let lines: Vec<&str> = log.lines().filter_map(|l| l.strip_prefix("TIP\t")?.splitn(3, '\t').nth(2)).collect();
    if let Some(track) = log.lines().rev().filter(|l| l.starts_with("F\t")).nth(1) {
        let [x, y, w, h] = std::array::from_fn(|n| track.split('\t').nth(n + 1).unwrap().parse::<f32>().unwrap());
        let wide = lines.iter().map(|l| l.chars().map(wide).sum::<f32>()).fold(0.0, f32::max);
        let left = x + w - wide;
        let (before, bar) = log.split_at(log.find(track).unwrap());
        let mut all = format!("{before}F\t{}\t{}\t{}\t{}\tFF5020A0\nF\t{}\t{}\t{}\t{}\tFF100818\n", left - 4.0, y - 4.0, wide + 8.0, h + 8.0, left - 3.0, y - 3.0, wide + 6.0, h + 6.0);
        for (i, line) in lines.iter().enumerate() {
            writeln!(all, "T\t{left}\t{}\tFFFFFFFF\t{line}", y + i as f32 * 10.0).unwrap();
        }
        save("hql-tip.txt", all + bar);
    }
    save("hql-menu.txt", theme_tests::painted(Some("minecraft:generic_9x6"), Some("SkyBlock Menu"), 6).0);
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.world.keep("buttons.json", &buttons::shared(&buttons::presets()[0]));
    p.options.colours = false;
    p.point(|a| a == Action::Filter(1));
    save("hql-plain.txt", p.look());
    save("hql-own.txt", theme_tests::painted(None, None, 0).0);
    for (name, size) in [("hql-storage", [853.0, 480.0]), ("hql-storage-small", [640.0, 360.0])] {
        let mut p = storage_tests::stocked(size[0], size[1]);
        p.ui.storage.enter_menu(&p.world, crate::storage::Shown::Page(0), 54);
        p.point(|a| a == Action::Store(crate::storage::Store::Page(1)));
        save(&format!("{name}.txt"), p.look());
        p.options.colours = false;
        save(&format!("{name}-plain.txt"), p.look());
        p.options.colours = true;
        p.point(|a| a == Action::Store(crate::storage::Store::Search));
        p.click(0);
        p.kind("hyperion");
        p.look();
        save(&format!("{name}-search.txt"), p.look());
    }
    let mut p = finder_tests::owner(640.0, 360.0);
    p.ui.find(&p.world, String::new());
    p.look();
    p.point(|a| a == Action::Find(crate::finder::Find::Row(0)));
    p.click(0);
    save("hql-find.txt", p.look());
    let mut p = Player::new(480.0, 270.0, 222.0);
    p.look();
    p.ui.open(&DATA, item("ABYSSAL_MINER_SC"), false);
    save("hql-small.txt", p.look());
}

#[test]
fn an_item_has_the_colour_of_its_rarity() {
    use mod_api::{Compound, Tag};
    let patch = |lore: &[&str], pet: Option<&str>| {
        let text = |s: &str| Tag::String(s.into());
        let mut entries = vec![("minecraft:lore".into(), Tag::List(lore.iter().map(|l| text(l)).collect()))];
        if let Some(pet) = pet {
            entries.push(("minecraft:custom_data".into(), Tag::Compound(Compound::from_iter([("petInfo".into(), text(pet))]))));
        }
        crate::stack::rarity(&Compound::from_iter(entries))
    };
    for (line, colour) in [
        ("§f§lCOMMON", 0xFF_FFFF), ("§a§lUNCOMMON HOE", 0x55_FF55), ("§9§lRARE", 0x55_55FF), ("§5§lEPIC BOW", 0xAA_00AA),
        ("§6§lLEGENDARY DUNGEON SWORD", 0xFF_AA00), ("§d§l§ka§r §d§lMYTHIC DUNGEON SWORD §d§l§ka", 0xFF_55FF),
        ("§b§lDIVINE", 0x55_FFFF), ("§c§lVERY SPECIAL HATCESSORY", 0xFF_5555), ("§d§lSHINY MYTHIC BOW", 0xFF_55FF),
    ] {
        assert_eq!(patch(&["§7Damage: §c+260", line], None), Some(colour), "{line}");
        // The auctions write on under it.
        assert_eq!(patch(&[line, "§7Buy it now: §65,000 coins", "§eClick to inspect!"], None), Some(colour), "{line}");
    }
    for line in ["§6§lRARE DROP!", "§7Rare things", "EPIC loot", "RARE 5"] {
        assert_eq!(patch(&[line], None), None, "{line}");
    }
    assert_eq!(patch(&["§eClick to summon!"], Some(r#"{"type":"BAT","tier":"LEGENDARY"}"#)), Some(0xFF_AA00));
}

#[test]
fn a_lock_is_on_the_item_and_stays() {
    use crate::locks::{self, Locks};
    use mod_api::{Compound, Tag};
    let data = |id: &str, uuid: &str| {
        let text = |s: &str| Tag::String(s.into());
        Compound::from_iter([("id".into(), text(id)), ("uuid".into(), text(uuid))])
    };
    let world = Player::new(640.0, 360.0, 166.0).world;
    let one = locks::name(Some(&data("HYPERION", "a-1")), "minecraft:iron_sword");
    assert_ne!(one, locks::name(Some(&data("HYPERION", "b-2")), "minecraft:iron_sword"), "another of its kind is free");
    // Stacks without a number of their own go by their kind.
    let kind = locks::name(Some(&data("ENCHANTED_DIAMOND", "")), "minecraft:diamond");
    assert_eq!(kind, "kind ENCHANTED_DIAMOND");
    assert_eq!(locks::name(None, "minecraft:diamond"), "kind minecraft:diamond");
    let mut all = Locks::new();
    assert!(!all.any(&world) && all.turn(&world, one.clone()) && all.turn(&world, kind.clone()));
    // Read again after a restart.
    let mut again = Locks::new();
    assert!(again.has(&world, &one) && again.has(&world, &kind) && !again.has(&world, "kind DIRT"));
    assert!(!again.turn(&world, one.clone()) && !Locks::new().has(&world, &one) && Locks::new().has(&world, &kind));
    // The player's own slots: not the craft's, nor a chest's.
    assert_eq!([locks::own(46), locks::own(90), locks::own(39)], [5..46, 54..90, 3..39]);
    assert!(locks::own(5).is_empty());
    // Where the game puts the first and the last item of the hotbar in 640 by 360.
    assert_eq!([locks::hotbar([640.0, 360.0], 0), locks::hotbar([640.0, 360.0], 8)], [[232.0, 341.0], [392.0, 341.0]]);
}

#[test]
fn an_option_is_found_in_every_section() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.look();
    // Nothing is typed before the box is chosen, and E still closes.
    assert!(!p.ui.typed(&p.world, 'x'));
    p.point(|a| a == Action::Look);
    assert!(p.click(0) && p.ui.covers());
    let shows = |p: &Player, key: &str| p.ui.zones().iter().any(|z| matches!(z.1, Action::Set(k, _) if k == key));
    // "e" is a letter there; accents and capitals don't matter, nor the order of the words.
    assert!(p.key("e", false, None) && p.ui.covers());
    p.kind("TRESOR burrows");
    let log = p.look();
    assert!(shows(&p, "diana_burrows") && !shows(&p, "diana_line") && log.contains("Event > Diana"), "{log}");
    hud_tests::picture("hql-settings-search", &log);
    // The categories without it are hidden, and come back once nothing is looked for.
    let there = |p: &Player, action: Action| p.ui.zones().iter().any(|z| z.1 == action);
    let (diana, event, hud) = (Action::Section(crate::settings::DIANA), Action::Category(4), Action::Category(0));
    assert!(there(&p, diana) && there(&p, event) && !there(&p, hud) && !there(&p, Action::Section(crate::settings::POPUP)) && !there(&p, Action::Section(crate::settings::ENCHANTING)));
    p.point(|a| matches!(a, Action::Set("diana_burrows", _)));
    assert!(p.click(0) && p.world.set.borrow().last().unwrap().0 == "diana_burrows");
    let ask = |p: &mut Player, text: &str| {
        p.look();
        assert!(p.key("f", true, None) && p.key("escape", false, None) && p.key("f", true, None));
        p.kind(text);
        p.look();
    };
    ask(&mut p, "waypoint duree");
    let log = p.look();
    hud_tests::picture("hql-settings-stays", &log);
    p.point(|a| a == Action::Set("waypoint_time", "4"));
    assert!(p.click(0) && *p.world.set.borrow().last().unwrap() == ("waypoint_time".into(), "4".into()));
    ask(&mut p, "touche warp");
    assert!(p.ui.zones().iter().any(|z| z.1 == Action::Bind(crate::settings::WARP)));
    // A block of two sections shows once.
    ask(&mut p, "diana gains");
    assert_eq!(p.ui.zones().iter().filter(|z| z.1 == Action::Hud(crate::hud::Move::Flip(crate::hud::DIANA[0]))).count(), 1);
    ask(&mut p, "cyan");
    assert!(p.ui.zones().iter().any(|z| z.1 == Action::Theme(5)));
    ask(&mut p, "zzz");
    assert!(p.look().contains("Aucune option") && !there(&p, event) && !there(&p, hud));
    assert!(p.look().contains("Aucune option") && !p.ui.zones().iter().any(|z| matches!(z.1, Action::Set(..))));
    // Its section, by its name; then all of it shows again.
    ask(&mut p, "minion");
    let on = p.ui.zones().iter().rfind(|z| z.1 == Action::Section(crate::settings::TIPS)).unwrap().0;
    p.mouse = [on[0] + 3.0, on[1] + 3.0];
    // Clicked, it alone shows, with what was looked for only; a second click brings the others back.
    let all = p.look();
    assert!(p.click(0));
    p.look();
    let log = p.look();
    assert!(log.contains("minion") && shows(&p, "minion_xp") && !log.contains("Etherwarp") && log.contains("Miscellaneous > "), "{log}");
    p.point(|a| a == Action::Section(crate::settings::TIPS));
    assert!(p.click(0));
    p.look();
    assert_eq!(p.look().contains("Event > "), all.contains("Event > "));
    ask(&mut p, "fairy");
    let mining = Action::Category(27);
    assert!(there(&p, mining) && shows(&p, "fairy_souls"));
    p.point(|a| a == mining);
    assert!(p.click(0));
    p.look();
    assert!(there(&p, Action::Category(53)) && !shows(&p, "fairy_souls") && p.look().contains("Crystal Hollows"));
    p.point(|a| a == Action::Section(crate::settings::OTHERS));
    assert!(p.click(0));
    p.look();
    assert!(shows(&p, "fairy_souls") && there(&p, mining) && !there(&p, hud));
    hud_tests::picture("hql-settings-within", &p.look());
    // Escape leaves the box first, then the window; what was typed doesn't stay.
    assert!(p.key("f", true, None));
    p.kind("pet");
    assert!(p.key("escape", false, None) && p.ui.covers() && p.key("escape", false, None) && !p.ui.covers());
    p.look();
    p.point(|a| a == Action::Settings);
    assert!(p.click(0) && p.look().contains("Chercher") && there(&p, event) && there(&p, hud));
}

#[test]
fn categories_and_groups_unfold() {
    use crate::settings::{DIANA, ENCHANTING, HUD, PET, POPUP};
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.look();
    let shows = |p: &Player, action: Action| p.ui.zones().iter().any(|z| z.1 == action);
    let press = |p: &mut Player, action: Action| {
        p.point(|a| a == action);
        assert!(p.click(0));
        p.look();
    };
    // By its place in the column.
    let (hud, event) = (Action::Category(0), Action::Category(4));
    assert!(!shows(&p, Action::Section(PET)) && !shows(&p, Action::Section(DIANA)) && shows(&p, Action::Section(ENCHANTING)));
    // It opens on what it holds; a second click folds it, and what it holds still shows.
    press(&mut p, event);
    assert!(shows(&p, Action::Section(DIANA)) && shows(&p, Action::Section(POPUP)) && shows(&p, Action::Set("pop_mines", "false")) || p.look().contains("Event > Diana"));
    press(&mut p, event);
    assert!(!shows(&p, Action::Section(DIANA)) && p.look().contains("Event > Diana"));
    press(&mut p, event);
    press(&mut p, Action::Section(DIANA));
    // One with options of its own shows them first, and only then folds. The arrow does only that.
    press(&mut p, hud);
    press(&mut p, Action::Section(PET));
    press(&mut p, hud);
    assert!(shows(&p, Action::Section(PET)) && shows(&p, Action::Hud(crate::hud::Move::Flip(0))));
    press(&mut p, hud);
    assert!(!shows(&p, Action::Section(PET)));
    press(&mut p, Action::Fold("hql.set.hud"));
    assert!(shows(&p, Action::Section(PET)) && shows(&p, Action::Section(HUD)) != shows(&p, hud));
    // The groups of what a category holds.
    press(&mut p, Action::Section(DIANA));
    assert!(p.look().contains("Montrer les burrows") && !p.look().contains("Alerte de boss"));
    press(&mut p, Action::Fold("hql.diana.burrows"));
    press(&mut p, Action::Fold("hql.diana.bosses"));
    assert!(!p.look().contains("Montrer les burrows") && p.look().contains("Alerte de boss"));
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    hud_tests::picture("hql-settings-default", &log);
    // The structures to show are a list to tick, folded at first.
    p.ui.menu.pick(crate::settings::HOLLOWS);
    assert!(p.look().contains("12/12") && !p.look().contains("Lost Precursor City"));
    let ticks = |p: &Player| p.ui.zones().iter().any(|z| matches!(z.1, Action::Set("see_city", _)));
    assert!(!ticks(&p));
    press(&mut p, Action::Fold("hql.ch.structures"));
    assert!(ticks(&p));
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    hud_tests::picture("hql-settings-structures", &log);
    // So are the warps, and the sounds by category; those with nothing yet say so.
    for (section, list, key, name) in [(DIANA, "hql.diana.where", "warp_da", "destination"), (crate::settings::SOUND, "hql.sound.combat", "snd_teleport", "sounds")] {
        p.ui.menu.pick(section);
        if section == DIANA {
            p.look();
            press(&mut p, Action::Fold("hql.diana.warps"));
        }
        p.look();
        press(&mut p, Action::Fold(list));
        assert!(shows(&p, Action::Set(key, "false")) || shows(&p, Action::Set(key, "true")));
        crate::paint::set_theme(crate::paint::Theme::Vanilla);
        let log = p.look();
        crate::paint::set_theme(crate::paint::Theme::Own);
        hud_tests::picture(&format!("hql-set-{name}"), &log);
    }
    // The markets and the factory are under Miscellaneous, the Rift is right under Enchanting.
    p.ui.menu.pick(crate::settings::MONEY);
    p.look();
    let log = p.look();
    assert!(log.contains("Miscellaneous > Bazaar et AH") && log.contains("Chocolate Factory") && shows(&p, Action::Section(crate::settings::CHOC)), "{log}");
    let top = |p: &Player, action: Action| p.ui.zones().iter().find(|z| z.1 == action).unwrap().0[1];
    assert!(top(&p, Action::Section(ENCHANTING)) < top(&p, Action::Section(crate::settings::RIFT)) && top(&p, Action::Section(crate::settings::RIFT)) < top(&p, Action::Category(53)));
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    hud_tests::picture("hql-set-money", &log);
    // The events, the slayers and the fishing have all of theirs.
    for section in (crate::settings::SOON..crate::settings::SECTION_COUNT).chain([crate::settings::FISHING, ENCHANTING]) {
        p.ui.menu.pick(section);
        let log = p.look();
        assert!(p.ui.zones().iter().any(|z| matches!(z.1, Action::Set(..) | Action::Hud(crate::hud::Move::Flip(_)))), "{section}");
        assert!(!log.contains("Bientôt"), "{section}");
        hud_tests::picture(&format!("hql-set-slay-{section}"), &log);
    }
    p.ui.menu.pick(HUD);
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    hud_tests::picture("hql-set-hud", &log);
}

#[test]
fn the_chat_is_copied_with_a_button_or_a_key() {
    use crate::settings::{CHAT, COPY};
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(CHAT);
    // The key is the page's last row, under the fold.
    p.look();
    p.ui.wheel(&DATA, [400.0, 200.0], -20.0);
    p.point(|a| a == Action::Bind(COPY));
    let last = |p: &Player| p.world.set.borrow().last().cloned();
    // The other buttons are taken as they are; the left one gives up.
    assert!(p.click(0) && p.click(2));
    assert_eq!(last(&p), Some(("copy".into(), "key.mouse.middle".into())));
    assert!(p.click(0) && p.click(4));
    assert_eq!(last(&p), Some(("copy".into(), "key.mouse.5".into())));
    // It serves in the chat only: whatever has the same key keeps it.
    let before = p.world.set.borrow().len();
    p.look();
    p.point(|a| a == Action::Bind(COPY));
    assert!(p.click(0) && p.key("k", false, None));
    p.look();
    p.point(|a| a == Action::Bind(COPY));
    assert!(p.click(0) && p.key("l", false, None));
    assert_eq!(p.world.set.borrow()[before..], [("copy".to_owned(), "key.keyboard.k".to_owned()), ("copy".to_owned(), "key.keyboard.l".to_owned())]);
}

#[test]
fn two_warps_may_share_their_key() {
    use crate::settings::{GLACITE, SHAFT};
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(GLACITE);
    let log = p.look();
    assert!(log.contains("Touche pour warp la party"));
    hud_tests::picture("hql-settings-shaft", &log);
    p.point(|a| a == Action::Bind(SHAFT));
    assert!(p.click(0));
    p.look();
    let before = p.world.set.borrow().len();
    assert!(p.key("v", false, None));
    // The key of Diana's warps keeps it too.
    assert_eq!(p.world.set.borrow()[before..], [("shaft".to_owned(), "key.keyboard.v".to_owned())]);
}

/// An NPC has a pin on its page, an item the way its price went.
#[test]
fn a_page_has_a_pin_or_a_graph() {
    let Some(dir) = std::env::var_os("HQL_PREVIEW").map(std::path::PathBuf::from) else { return };
    let save = |name: &str, log: String| std::fs::write(dir.join(name), log).unwrap();
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.search("andrea");
    p.key("r", false, Some("ANDREA_NPC"));
    let log = p.look();
    save("hql-npc.txt", log.clone());
    assert!(log.contains("Torrhus Canyon") && log.contains("-712 108 178"), "{log}");
    p.point(|a| a == Action::Pin);
    assert!(p.click(0) && crate::aids::pinned("ANDREA_NPC"));
    p.look();
    assert!(p.click(0) && !crate::aids::pinned("ANDREA_NPC"));
    p.mouse = [1.0, 1.0];
    p.key("escape", false, None);
    p.search("hyperion");
    p.key("r", false, Some("HYPERION"));
    p.look();
    p.point(|a| a == Action::Graph);
    assert!(p.click(0));
    p.look();
    let asked = p.world.set.borrow().iter().rev().find(|s| s.0 == "fetch").unwrap().1.clone();
    let (url, number) = asked.split_once(' ').unwrap();
    assert_eq!(url, "https://sky.coflnet.com/api/item/price/HYPERION/history/week");
    assert!(crate::market::answered(number.parse().unwrap(), Some(r#"[{"avg":900000000,"time":"1"},{"avg":950000000,"time":"2"},{"avg":870000000,"time":"3"}]"#)));
    let log = p.look();
    save("hql-graph.txt", log.clone());
    assert!(log.contains("coflnet.com") && log.contains("870"), "{log}");
}

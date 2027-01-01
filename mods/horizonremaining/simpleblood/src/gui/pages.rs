//! `Pages.java`: every page of the settings screen.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use mod_api::Identifier;

use super::gfx::{Cx, Gfx, mix, tf};
use super::widget::{self, Choice, Get, Kind, Play, Row, Run, Set, W};
use super::{Act, Ask, Reshape, SkinJob, act, ask, edit, presets, sounds};
use crate::config::{self, Config, EntitySettings, SurfaceSettings};
use crate::hit::{How, Weapon, weapon_told};
use crate::kinds::{BloodKind, giblet_for_blood, giblet_parse};
use crate::skin;

/// `PreviewScene.Kind`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    Hit, Drip, Death, Puddle, Footprints, Water, Armor, Giblets, Weapons, Bone, Metal, Wood, Ember, Spirit, Wind, Glow,
    Rain, Drying, Coat, CoatDrying, Mix,
}

/// `PreviewScene.Aspect`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Drips, Splash, Directional, Sweep, Exit, LowHealth,
}
const ALL: &[Aspect] =
    &[Aspect::Drips, Aspect::Splash, Aspect::Directional, Aspect::Sweep, Aspect::Exit, Aspect::LowHealth];

/// `PreviewScene.ZOMBIE`, `YOU`, `OTHER`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Figure {
    #[default]
    Zombie,
    You,
    Other,
}

/// What the scene beside a setting plays (`PreviewSource`).
#[derive(Clone)]
pub struct Preview {
    pub scene: Scene,
    pub colour: Get<i32>,
    pub aspects: &'static [Aspect],
    pub config: Option<Arc<Config>>,
    pub figure: Figure,
    pub blood: Option<Get<BloodKind>>,
    pub weapon: Option<(Weapon, Option<String>)>,
}

/// A setting: read, write, default.
pub struct Opt<T> {
    get: Get<T>,
    set: Set<T>,
    def: T,
}

impl<T: Copy + 'static> Opt<T> {
    fn also(self, f: impl Fn(T) + 'static) -> Self {
        let set = self.set;
        Opt {
            get: self.get,
            set: Rc::new(move |v| {
                set(v);
                f(v);
            }),
            def: self.def,
        }
    }
}

macro_rules! opt {
    ($($p:ident).+) => {
        Opt {
            get: Rc::new(|| config::get().$($p).+),
            set: Rc::new(|v| edit(|c| c.$($p).+ = v)),
            def: Config::default().$($p).+,
        }
    };
}
/// The same for a word, which the file may lack.
macro_rules! word {
    ($($p:ident).+) => {
        Opt {
            get: Rc::new(|| config::get().$($p).+.clone().unwrap_or_default()),
            set: Rc::new(|v: String| edit(|c| c.$($p).+ = Some(v))),
            def: Config::default().$($p).+.unwrap_or_default(),
        }
    };
}

#[derive(Clone)]
pub struct Page {
    pub group: String,
    pub title: String,
    pub hint: String,
    pub pane: bool,
    pub searchable: bool,
    pub build: fn(&mut Builder),
}

pub fn all(cx: &Cx) -> Vec<Page> {
    let list: [(&str, &str, &str, bool, fn(&mut Builder)); 23] = [
        ("home", "overview", "the_big_switch_how_much", true, overview),
        ("home", "presets", "pick_a_look_one_click", true, preset_page),
        ("blood", "bleeding", "when_blood_comes_out_hits", true, bleeding),
        ("blood", "drops", "how_drops_fly_and_which", true, drops),
        ("blood", "giblets", "chunks_that_fly_off", true, giblets),
        ("blood", "colour_and_type", "what_you_bleed_and_how", true, colour),
        ("world", "puddles", "blood_on_blocks", true, puddles),
        ("world", "footprints", "trails_through_fresh_blood", true, footprints),
        ("world", "weather", "rain_and_heat", true, weather),
        ("bodies", "blood_on_mobs", "blood_that_sticks_to_bodies", true, bodies),
        ("bodies", "ragdolls", "physics_mod_ragdollified_saro_s", true, ragdolls),
        ("combat", "weapons", "the_wound_each_weapon_makes", true, wounds),
        ("combat", "armor", "sparks_shards_and_a_clank", true, weapons),
        ("combat", "damage_types", "what_kinds_of_damage_draw", true, damage_types),
        ("creatures", "mobs", "which_mob_bleeds_what", false, mobs),
        ("creatures", "modded_mobs", "mobs_from_other_mods", false, modded),
        ("creatures", "materials", "bone_metal_wood_embers_sparks", true, kinds),
        ("effects", "water", "clouds_under_water", true, water),
        ("effects", "sound", "splats_drips_squelches", true, sound),
        ("effects", "shaders", "for_iris_shader_packs", true, shaders),
        ("advanced", "performance", "limits_for_slower_machines", true, performance),
        ("advanced", "interface", "this_screen_and_the_menu", true, interface_page),
        ("advanced", "backup", "save_share_and_reset", true, backup),
    ];
    let t = |key: &str| super::gfx::t(cx.host, &format!("simpleblood.gui.all.{key}"));
    list.into_iter()
        .map(|(group, title, hint, normal, build)| Page {
            group: t(group),
            title: t(title),
            hint: t(hint),
            pane: normal,
            searchable: normal,
            build,
        })
        .collect()
}

pub struct Builder<'a, 'h> {
    pub cx: &'a Cx<'h>,
    list: &'a mut W,
    header: &'a mut W,
    list_only: bool,
    defaults: Config,
    cursor: i32,
    header_cursor: i32,
    filter: Option<String>,
    filter_page: String,
    filter_section: Option<String>,
    filter_shown: bool,
    found: usize,
    even: bool,
    row_w: i32,
    control_w: i32,
    scene: Option<(Scene, Get<i32>, &'static [Aspect])>,
    preview_config: Option<Arc<Config>>,
    figure: Figure,
    blood: Option<Get<BloodKind>>,
    weapon: Option<(Weapon, Option<String>)>,
    /// `lastRow`: whether the last setting got a row.
    last: bool,
    pending: Vec<MobEntry>,
}

impl<'a, 'h> Builder<'a, 'h> {
    pub fn new(cx: &'a Cx<'h>, list: &'a mut W, header: &'a mut W, list_only: bool) -> Self {
        let row_w = list.w - 14;
        Builder {
            cx,
            list,
            header,
            list_only,
            defaults: Config::defaults(),
            cursor: 4,
            header_cursor: 6,
            filter: None,
            filter_page: String::new(),
            filter_section: None,
            filter_shown: false,
            found: 0,
            even: true,
            row_w,
            control_w: if row_w < 250 { 90 } else { 120 },
            scene: None,
            preview_config: None,
            figure: Figure::Zombie,
            blood: None,
            weapon: None,
            last: false,
            pending: Vec::new(),
        }
    }
    pub fn header_height(&self) -> i32 {
        if self.header_cursor > 6 { self.header_cursor + 2 } else { 0 }
    }
    /// A text under `simpleblood.gui.`; `@s` is the seconds' unit.
    fn t(&self, key: &str) -> String {
        match key {
            "@s" => super::gfx::t(self.cx.host, "simpleblood.unit.seconds"),
            "%" | "" => key.to_owned(),
            _ => super::gfx::t(self.cx.host, &format!("simpleblood.gui.{key}")),
        }
    }
    fn tf(&self, key: &str, args: &[&str]) -> String {
        tf(self.cx.host, &format!("simpleblood.gui.{key}"), args)
    }

    fn fixed(&mut self, mut w: W, height: i32) {
        if self.list_only || self.filter.is_some() {
            return;
        }
        (w.x, w.y) = (self.header.x + 8, self.header.y + self.header_cursor);
        self.header.add(w);
        self.header_cursor += height + 6;
    }
    fn preview(&mut self, scene: Scene, colour: Get<i32>, aspects: &'static [Aspect]) {
        self.scene = Some((scene, colour, aspects));
    }
    fn no_preview(&mut self) {
        self.scene = None;
    }

    fn admit(&mut self, name: &str, tip: &str) -> bool {
        let Some(filter) = &self.filter else { return true };
        let section = self.filter_section.as_deref().unwrap_or("");
        if !format!("{name} {tip} {section} {}", self.filter_page).to_lowercase().contains(filter.as_str()) {
            return false;
        }
        if !self.filter_shown {
            self.filter_shown = true;
            let page = self.filter_page.clone();
            self.add_heading(match section {
                "" => page,
                s if s == page => page,
                s => format!("{page} \u{b7} {s}"),
            });
        }
        self.found += 1;
        true
    }
    fn heading(&mut self, key: &str) {
        self.heading_text(self.t(key));
    }
    fn heading_text(&mut self, text: String) {
        if self.filter.is_some() {
            self.filter_section = Some(text);
            self.filter_shown = false;
        } else {
            self.add_heading(text);
        }
    }
    fn add_heading(&mut self, text: String) {
        let y = self.cursor + if self.cursor <= 4 { 0 } else { 8 };
        let h = W::new(Kind::Heading(text)).at(10, y, self.row_w - 20, 18);
        self.cursor = y + 18 + 2;
        self.even = true;
        self.list.add(h);
    }
    fn note(&mut self, key: &str) {
        self.note_text(&self.t(key));
    }
    fn note_text(&mut self, text: &str) {
        if self.filter.is_some() {
            return;
        }
        let width = self.row_w - 20;
        let mut lines = vec![String::new()];
        for word in text.split(' ') {
            let line = lines.last_mut().expect("one line");
            let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if !line.is_empty() && self.cx.text_width(&tried) > width {
                lines.push(word.to_owned());
            } else {
                *line = tried;
            }
        }
        let mut y = self.cursor + 2;
        for line in lines.into_iter().filter(|l| !l.is_empty()) {
            self.list.add(W::new(Kind::Label(line, widget::TEXT_DIM)).at(10, y, width, 10));
            y += 10;
        }
        self.cursor = y + 3;
    }
    fn wide(&mut self, w: W) {
        if self.filter.is_some() {
            return;
        }
        let h = w.h;
        self.list.add(w.at(10, self.cursor + 3, self.row_w - 20, h));
        self.cursor += 3 + h + 5;
    }

    fn row(&mut self, name: String, tip: String, control: W, side: Option<W>, back: Option<(Get<bool>, Run)>) {
        self.last = false;
        if !self.admit(&name, &tip) {
            return;
        }
        let live = config::get().general.live_previews;
        let preview = self.scene.as_ref().filter(|_| live).map(|(scene, colour, aspects)| Preview {
            scene: *scene,
            colour: colour.clone(),
            aspects,
            config: self.preview_config.clone(),
            figure: self.figure,
            blood: self.blood.clone(),
            weapon: self.weapon.clone(),
        });
        let h = if tip.is_empty() { 28 } else { 40 };
        let (is_default, reset) = back.unzip();
        let mut row = W::new(Kind::Row(Row { name, desc: tip, is_default, reset, icon: None, preview }))
            .at(0, self.cursor, self.row_w, h);
        row.kids.push(control);
        row.kids.extend(side);
        self.even = !self.even;
        self.list.add(row);
        self.last = true;
        self.cursor += h;
    }
    /// The words of a row and how it goes back to its default.
    fn setting<T: PartialEq + Clone + 'static>(&mut self, name: String, tip: String, control: W, opt: Opt<T>) {
        let (get, set, def) = (opt.get, opt.set, opt.def);
        let same = def.clone();
        let back: (Get<bool>, Run) = (Rc::new(move || get() == same), Rc::new(move || set(def.clone())));
        self.row(name, tip, control, None, Some(back));
    }

    fn bool(&mut self, name: &str, tip: &str, opt: Opt<bool>) {
        let (name, tip) = (self.t(name), self.t(tip));
        self.bool_as(name, tip, opt);
    }
    fn bool_as(&mut self, name: String, tip: String, opt: Opt<bool>) {
        let control = W::toggle(opt.get.clone(), opt.set.clone());
        self.setting(name, tip, control, opt);
    }
    fn slider(&mut self, name: &str, tip: &str, range: [i32; 3], unit: &str, opt: Opt<i32>) {
        let unit = self.t(unit);
        self.slider_as(name, tip, range, Rc::new(move |v| format!("{v}{unit}")), opt);
    }
    fn slider_as(&mut self, name: &str, tip: &str, range: [i32; 3], format: Rc<dyn Fn(i32) -> String>, opt: Opt<i32>) {
        let control = self.slider_widget(range, format, &opt, 0);
        let (name, tip) = (self.t(name), self.t(tip));
        self.setting(name, tip, control, opt);
    }
    fn slider_widget(&self, [min, max, step]: [i32; 3], format: Rc<dyn Fn(i32) -> String>, opt: &Opt<i32>, less: i32) -> W {
        // `valueRoom`
        let room = self.cx.text_width(&format(min)).max(self.cx.text_width(&format(max))) + 6;
        let mut s = W::slider(min, max, step, format, opt.get.clone(), opt.set.clone());
        s.w = self.control_w - less + room;
        s
    }
    fn sound_slider(&mut self, name: &str, tip: &str, sound: &'static str, opt: Opt<i32>) {
        let slider = self.slider_widget([0, 200, 5], Rc::new(|v| format!("{v}%")), &opt, 24);
        let play = W::new(Kind::Play(Play {
            toggle: Rc::new(move |cx| sounds::toggle(cx, sound)),
            active: Rc::new(|| config::get().audio.sound_enabled),
            playing: Rc::new(move || sounds::playing() == Some(sound)),
            sounding: Rc::new(sounds::sounding),
            while_playing: Rc::new(sounds::tick),
            glow: 0.0,
        }))
        .tip(vec![self.t("page.play_it_over_and_over"), self.t("page.the_panel_on_the_right")]);
        let set_on = move |on: bool| {
            edit(|c| {
                c.audio.muted.retain(|m| m != sound);
                if !on {
                    c.audio.muted.push(sound.to_owned());
                }
            });
        };
        let on = W::new(Kind::Check(Rc::new(move || !config::get().audio.is_muted(sound)), Rc::new(set_on)))
            .tip(vec![self.t("page.this_sound_on_or_off")]);
        let (get, set, def) = (opt.get, opt.set, opt.def);
        let back: (Get<bool>, Run) = (
            Rc::new(move || get() == def && !config::get().audio.is_muted(sound)),
            Rc::new(move || {
                set(def);
                set_on(true);
            }),
        );
        let (name, tip) = (self.t(name), self.t(tip));
        self.row(name, tip, slider, Some(W::pair(on, play)), Some(back));
    }
    fn choice(&mut self, name: &str, tip: &str, options: &[(&str, String)], opt: Opt<String>) {
        let (name, tip) = (self.t(name), self.t(tip));
        self.choice_as(name, tip, options, opt);
    }
    fn choice_as(&mut self, name: String, tip: String, options: &[(&str, String)], opt: Opt<String>) {
        let mut control = choice_widget(options, opt.get.clone(), opt.set.clone());
        control.w = self.control_w;
        self.setting(name, tip, control, opt);
    }
    /// A family's wound (`wounds`).
    fn wound(&mut self, name: &str, tip: &str, opt: Opt<String>) {
        let set = opt.set;
        let set: Set<String> = Rc::new(move |v| {
            set(v);
            act(Act::Refresh);
        });
        self.choice(name, tip, &wound_options(self), Opt { set, ..opt });
    }
    fn colour(&mut self, name: &str, tip: &str, note: Option<String>, opt: Opt<i32>) {
        let (get, set) = (opt.get.clone(), opt.set.clone());
        let open: Run = Rc::new(move || act(Act::Picker(get(), set.clone(), note.clone())));
        let mut swatch = W::new(Kind::Swatch(opt.get.clone(), open));
        swatch.w = self.control_w.min(110);
        let (name, tip) = (self.t(name), self.t(tip));
        let get = opt.get;
        self.setting(name, tip, swatch, Opt { get: Rc::new(move || get() & 0xFF_FFFF), set: opt.set, def: opt.def & 0xFF_FFFF });
    }
    fn action(&mut self, name: &str, tip: &str, button: &str, run: impl Fn() + 'static) {
        let button = self.action_button(button, Rc::new(run));
        let (name, tip) = (self.t(name), self.t(tip));
        self.row(name, tip, button, None, None);
    }
    fn action_button(&self, key: &str, run: Run) -> W {
        let text = self.t(key);
        let w = (self.cx.text_width(&text) + 24).min(self.control_w);
        let mut button = W::button(text, run);
        button.w = w;
        button
    }
    /// The row just added.
    fn last_row(&mut self) -> Option<&mut W> {
        self.list.kids.last_mut().filter(|_| self.last)
    }
}

/// `Segmented` for two, `Dropdown` for more.
fn choice_widget(options: &[(&str, String)], get: Get<String>, set: Set<String>) -> W {
    let (keys, labels) = options.iter().map(|(k, l)| ((*k).to_owned(), l.clone())).unzip();
    let choice = Choice { keys, labels, get, set };
    W::new(if options.len() <= 2 { Kind::Segmented(choice) } else { Kind::Dropdown(choice) })
}

/// The same words for a set of keys, from `simpleblood.gui.labels.`.
fn labelled(b: &Builder, keys: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    keys.iter().map(|(key, label)| (*key, b.t(&format!("labels.{label}")))).collect()
}

const KINDS: [(&str, &str, &str); 9] = [
    ("liquid", "blood", "minecraft:red_dye"),
    ("debris", "debris", "minecraft:gravel"),
    ("ember", "ember", "minecraft:blaze_powder"),
    ("powder", "powder", "minecraft:snowball"),
    ("bone", "bone", "minecraft:bone_meal"),
    ("metal", "metal", "minecraft:iron_nugget"),
    ("wood", "wood", "minecraft:stick"),
    ("spirit", "spirit", "minecraft:glowstone_dust"),
    ("wind", "wind", "minecraft:wind_charge"),
];

fn kind_options(b: &Builder) -> Vec<(&'static str, String)> {
    labelled(b, &KINDS.map(|(key, label, _)| (key, label)))
}

const WOUNDS: [(&str, &str); 6] =
    [("blade", "sweep"), ("axe", "chop"), ("mace", "slam"), ("arrow", "pierce"), ("spear", "skewer"), ("other", "spray")];

fn wound_options(b: &Builder) -> Vec<(&'static str, String)> {
    labelled(b, &WOUNDS)
}

pub fn search(b: &mut Builder, pages: &[Page], text: &str) {
    b.filter = Some(text.to_lowercase());
    for page in pages.iter().filter(|p| p.searchable) {
        b.filter_page = page.title.clone();
        (b.filter_section, b.filter_shown) = (None, false);
        b.no_preview();
        (page.build)(b);
    }
    b.no_preview();
    if b.found == 0 {
        b.filter = None;
        b.note_text(&b.tf("search.nothing_found_for", &[text.trim()]));
    }
}

fn mob_colour() -> Get<i32> {
    Rc::new(|| config::get().vanilla_entities.entities.get("zombie").map_or(0x660303, |z| z.blood_color))
}

fn preset_page(b: &mut Builder) {
    b.preview(Scene::Hit, mob_colour(), ALL);
    for (i, p) in presets::ALL.iter().enumerate() {
        let mut look = (*config::get()).clone();
        (p.apply)(&mut look);
        b.preview_config = Some(Arc::new(look));
        let mut button = b.action_button("presets.apply", Rc::new(move || act(Act::Preset(i))));
        if let Kind::Button(apply) = &mut button.kind {
            apply.done = Some((Rc::new(move || matches(i)), b.t("presets.applied_2")));
        }
        let name = super::gfx::t(b.cx.host, p.name);
        let tip = super::gfx::t(b.cx.host, p.description);
        b.row(name, tip, button, None, None);
    }
    b.preview_config = None;
    b.no_preview();
}

/// `PresetMatch`: whether the settings are already that look, asked anew each quarter second.
fn matches(which: usize) -> bool {
    thread_local! {
        static MATCH: std::cell::Cell<(f32, [bool; presets::ALL.len()])> = const { std::cell::Cell::new((-1.0, [false; presets::ALL.len()])) };
    }
    let (at, mut found) = MATCH.get();
    let now = widget::anim::now();
    if at < 0.0 || now - at > 0.25 {
        let current = config::get();
        found = std::array::from_fn(|i| {
            let mut copy = (*current).clone();
            (presets::ALL[i].apply)(&mut copy);
            copy == *current
        });
        MATCH.set((now, found));
    }
    found[which]
}

/// `ownKindShown`
fn own_kind_shown() -> bool {
    let you = &config::get().player;
    let mine = skin::type_of(you.client_player_blood_kind.as_deref().unwrap_or("liquid"), you.client_player_blood_glows);
    skin::own_type().unwrap_or_else(|| "liquid".into()) == mine
}

fn colour(b: &mut Builder) {
    b.heading("colour.you");
    b.figure = Figure::You;
    b.blood = Some(Rc::new(|| BloodKind::parse(config::get().player.client_player_blood_kind.as_deref())));
    b.preview(Scene::Hit, Rc::new(|| config::get().player.client_player_blood_color), ALL);
    let note = b.t("colour.only_you_see_this_until");
    b.colour("colour.your_colour", "colour.what_you_bleed", Some(note), opt!(player.client_player_blood_color));
    let kinds = kind_options(b);
    b.choice("colour.your_type", "colour.blood_bone_metal_embers_snow", &kinds, word!(player.client_player_blood_kind));
    b.bool("colour.your_blood_glows", "colour.your_blood_glows_in_the_dark", opt!(player.client_player_blood_glows));
    b.blood = None;
    b.figure = Figure::Zombie;
    b.no_preview();
    b.heading("colour.showing_them_to_others");
    let p = |key: &str| b.t(&format!("own_colour_text.{key}"));
    let [reading, not_kind, taken, sent, seen, only_you] = [
        "checking_your_skin",
        "others_see_your_colour_not",
        "taken_out_others_see_it",
        "uploaded_others_see_it_once",
        "others_see_your_colour_and",
        "only_you_see_your_colour",
    ]
    .map(p);
    let still = p("others_still_see");
    let text = move || {
        let (carried, sent_now) = (skin::own_colour(), skin::just_uploaded());
        let here = carried == config::get().player.client_player_blood_color & 0xFF_FFFF;
        match carried {
            skin::READING => reading.clone(),
            _ if here && !own_kind_shown() => not_kind.clone(),
            _ if here && sent_now => sent.clone(),
            _ if here => seen.clone(),
            skin::NONE if sent_now => taken.clone(),
            skin::NONE => only_you.clone(),
            _ => still.replacen("%s", &format!("#{carried:06X}"), 1),
        }
    };
    let tone = || match skin::own_colour() {
        skin::READING => widget::QUIET,
        c if c == config::get().player.client_player_blood_color & 0xFF_FFFF && own_kind_shown() => widget::GOOD,
        _ => widget::WARN,
    };
    b.wide(W::new(Kind::Notice { text: Rc::new(text), tone: Rc::new(tone), swatch: Rc::new(skin::own_colour) }));
    b.action("colour.upload", "colour.saves_your_colour_and_type", "colour.upload", || act(Act::Skin(SkinJob::Upload)));
    b.action("colour.save_as_file", "colour.to_upload_the_skin_yourself", "colour.save_file", || act(Act::Skin(SkinJob::Save)));
    b.action("colour.take_them_out", "colour.removes_your_colour_and_type", "colour.remove", || act(Act::Skin(SkinJob::Remove)));

    b.heading("colour.other_players");
    b.figure = Figure::Other;
    b.preview(Scene::Hit, Rc::new(|| config::get().player.other_players_blood_color), ALL);
    b.colour("colour.other_players", "colour.for_players_with_nothing_saved", None, opt!(player.other_players_blood_color));
    b.figure = Figure::Zombie;
    b.no_preview();
    b.bool("colour.colours_from_skins", "colour.use_the_colour_and_type", opt!(player.colour_from_skins));
}

/// Name, tip and entries of a group of damage types.
const DAMAGE: [(&str, &str, &[&str]); 9] = [
    ("falls", "hitting_the_ground_too_hard", &["minecraft:fall"]),
    ("fire_and_lava", "burning_lava_magma_campfires", &["#minecraft:is_fire"]),
    ("explosions", "creepers_tnt_beds_in_the", &["#minecraft:is_explosion"]),
    ("arrows_and_tridents", "anything_shot_or_thrown", &["#minecraft:is_projectile"]),
    ("magic", "potions_poison_the_wither", &["minecraft:magic", "minecraft:indirect_magic", "minecraft:wither"]),
    (
        "thorns_and_spikes",
        "thorns_cactus_berry_bushes",
        &[
            "minecraft:thorns",
            "minecraft:cactus",
            "minecraft:sweet_berry_bush",
            "minecraft:stalagmite",
            "minecraft:falling_stalactite",
        ],
    ),
    ("freezing", "powder_snow", &["#minecraft:is_freezing"]),
    ("lightning", "struck_by_lightning", &["#minecraft:is_lightning"]),
    ("starving", "an_empty_hunger_bar", &["minecraft:starve"]),
];

/// Minecraft first, then by name.
fn by_mod(ids: impl Iterator<Item = String>) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for id in ids {
        let space = id.split(':').next().unwrap_or_default().to_owned();
        match out.iter_mut().find(|(s, _)| *s == space) {
            Some((_, list)) => list.push(id),
            None => out.push((space, vec![id])),
        }
    }
    out.sort_by_key(|(space, _)| (space != "minecraft", space.clone()));
    out
}

/// `Platform.modName`
fn mod_name(cx: &Cx, id: &str) -> String {
    cx.host.mods().get(id).map_or_else(|| id.to_owned(), |m| m.name().to_string())
}

fn draws(c: &Config, id: &str, tags: &HashSet<String>) -> bool {
    crate::hit::kind_draws_blood(c, id, |tag| tags.contains(tag))
}

fn damage_types(b: &mut Builder) {
    b.heading("damage_types.quick_groups");
    for (name, tip, entries) in DAMAGE {
        let (name, tip) = (b.t(&format!("labels.{name}")), b.t(&format!("labels.{tip}")));
        let blocked = |c: &Config, e: &str| c.general.no_bleed_damage_types.iter().any(|t| t == e);
        b.bool_as(name, tip, Opt {
            get: Rc::new(move || entries.iter().any(|e| !blocked(&config::get(), e))),
            set: Rc::new(move |on| {
                edit(|c| {
                    let list = &mut c.general.no_bleed_damage_types;
                    if on {
                        list.retain(|t| !entries.contains(&t.as_str()));
                    } else {
                        for e in entries {
                            if !list.iter().any(|t| t == e) {
                                list.push((*e).to_owned());
                            }
                        }
                    }
                });
                act(Act::Refresh);
            }),
            def: true,
        });
    }
    let host = b.cx.host;
    let registry = "minecraft:damage_type";
    let types = host.local_player().and_then(|_| host.registry_entries(registry)).unwrap_or_default();
    if types.is_empty() {
        b.heading("damage_types.every_damage_type");
        return b.note("damage_types.join_a_world_to_see");
    }
    for (space, mut ids) in by_mod(types.iter().map(ToString::to_string)) {
        let vanilla = space == "minecraft";
        let heading = if vanilla { b.t("damage_types.minecraft") } else { mod_name(b.cx, &space) };
        b.heading_text(heading);
        ids.sort();
        for id in ids {
            // The tags anything here asks about, so that the switch needs no world.
            let entry = host.registry_entry(registry, &id);
            let config = config::get();
            let named = config.general.no_bleed_damage_types.iter().filter_map(|e| e.trim().strip_prefix('#'));
            let groups = DAMAGE.iter().flat_map(|g| g.2).filter_map(|e| e.strip_prefix('#'));
            let tags: HashSet<String> = named
                .chain(groups)
                .filter(|t| entry.as_ref().and_then(|e| host.registry_entry_in_tag(e, t)).unwrap_or(false))
                .map(str::to_owned)
                .collect();
            let group = DAMAGE.iter().find(|(_, _, entries)| {
                entries.iter().any(|e| e.strip_prefix('#').map_or(*e == id, |tag| tags.contains(tag)))
            });
            let tip = match group {
                Some((name, ..)) => {
                    let name = b.t(&format!("labels.{name}"));
                    b.tf("damage_types.group", &[&name])
                }
                None if vanilla => id.clone(),
                None => b.t("damage_types.draws_blood_like_a_hit"),
            };
            let without = |c: &Config, id: &str| {
                let mut c = c.clone();
                c.general.bleed_damage_types.retain(|t| t != id);
                c.general.no_bleed_damage_types.retain(|t| t != id);
                c
            };
            let def = draws(&without(&config, &id), &id, &tags);
            let (get_id, get_tags) = (id.clone(), tags.clone());
            let name = nice_name(&id);
            b.bool_as(name, tip, Opt {
                get: Rc::new(move || draws(&config::get(), &get_id, &get_tags)),
                set: Rc::new(move |on| {
                    edit(|c| {
                        *c = without(c, &id);
                        if draws(c, &id, &tags) != on {
                            let general = &mut c.general;
                            let list = if on { &mut general.bleed_damage_types } else { &mut general.no_bleed_damage_types };
                            list.push(id.clone());
                        }
                    });
                }),
                def,
            });
        }
    }
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

fn nice_name(id: &str) -> String {
    let path = id.split_once(':').map_or(id, |p| p.1).replace(['_', '/'], " ");
    if path.is_empty() { id.to_owned() } else { capital(&path) }
}

/// `Pages.pretty`
fn pretty(id: &str) -> String {
    let (space, path) = id.split_once(':').map_or(("", id), |p| p);
    let words = path.split('_').filter(|p| !p.is_empty()).map(capital).collect::<Vec<_>>().join(" ");
    if space.is_empty() { words } else { format!("{space}: {words}") }
}

fn ragdolls(b: &mut Builder) {
    b.note("ragdolls.needs_a_ragdoll_mod_none");
    physics_mod(b);
}

fn detected_weapons(b: &mut Builder) {
    let host = b.cx.host;
    if host.local_player().is_none() {
        b.heading("detected_weapons.detected_weapons");
        return b.note("detected_weapons.join_a_world_to_see");
    }
    let told = |id: &str| {
        let parsed = Identifier::parse(id).ok()?;
        let key = host.item_key(&parsed)?;
        let tags = host.tags();
        let in_tag = |t: &str| Identifier::parse(t).ok().and_then(|t| tags.key(&t)).is_some_and(|t| tags.is_in_tag(key, t) == Some(true));
        let pierces = ["minecraft:kinetic_weapon", "minecraft:piercing_weapon"]
            .iter()
            .any(|c| host.item_default_component(key, c).is_some());
        Some(weapon_told(id, in_tag, pierces, host.max_stack_size(key).unwrap_or(64) as i32))
    };
    let config = config::get();
    let ids = host.item_ids().into_iter().map(|id| id.to_string());
    let weapons = ids.filter(|id| {
        config.directional.item_wounds.contains_key(id) || told(id).is_some_and(|t| t.0 != Weapon::Other)
    });
    for (space, ids) in by_mod(weapons) {
        let heading =
            if space == "minecraft" { b.t("detected_weapons.minecraft_weapons") } else { mod_name(b.cx, &space) };
        b.heading_text(heading);
        for id in ids {
            let Some((weapon, how)) = told(&id) else { continue };
            let auto = family_wound(&config, weapon);
            let mut options = wound_options(b);
            let spray = options.iter().find(|o| o.0 == auto).or(options.first()).map(|o| o.1.clone()).unwrap_or_default();
            options.insert(0, ("auto", b.tf("detected_weapons.auto", &[&spray])));
            b.preview(Scene::Weapons, mob_colour(), ALL);
            b.weapon = Some((weapon, Some(id.clone())));
            let family = match weapon {
                Weapon::Blade => "swords",
                Weapon::Axe => "axes",
                Weapon::Mace => "maces",
                Weapon::Arrow => "shot_and_thrown",
                Weapon::Spear => "spears",
                _ => "the_rest",
            };
            let family = b.t(&format!("labels.{family}"));
            let how = super::gfx::t(host, match how {
                How::Tag => "simpleblood.weapon_how.item_tag",
                How::Type => "simpleblood.weapon_how.item_type",
                How::Attack => "simpleblood.weapon_how.attack_style",
                How::Name => "simpleblood.weapon_how.its_name",
                How::None => "simpleblood.weapon_how.no_match",
            });
            let tip = b.tf("detected_weapons.told_by", &[&family, &how.to_lowercase()]);
            let (get_id, set_id) = (id.clone(), id.clone());
            b.choice_as(item_name(b.cx, &id), tip, &options, Opt {
                get: Rc::new(move || config::get().directional.item_wounds.get(&get_id).cloned().unwrap_or("auto".into())),
                set: Rc::new(move |v: String| {
                    edit(|c| {
                        if v == "auto" || v == family_wound(c, weapon) {
                            c.directional.item_wounds.shift_remove(&set_id);
                        } else {
                            c.directional.item_wounds.insert(set_id.clone(), v.clone());
                        }
                    });
                }),
                def: "auto".to_owned(),
            });
            if let Some(Kind::Row(row)) = b.last_row().map(|w| &mut w.kind) {
                row.icon = Some(id);
            }
        }
    }
    b.weapon = None;
    b.no_preview();
}

fn item_name(cx: &Cx, id: &str) -> String {
    let path = id.replace(':', ".").replace('/', ".");
    let named = |kind: &str| cx.host.translate(&format!("{kind}.{path}"));
    named("item").or_else(|| named("block")).unwrap_or_else(|| nice_name(id))
}

fn family_wound(c: &Config, weapon: Weapon) -> String {
    let d = &c.directional;
    match weapon {
        Weapon::Blade => &d.sword_wound,
        Weapon::Axe => &d.axe_wound,
        Weapon::Mace => &d.mace_wound,
        Weapon::Arrow => &d.arrow_wound,
        Weapon::Spear => &d.spear_wound,
        _ => &d.fist_wound,
    }
    .clone()
    .unwrap_or_default()
}

thread_local! {
    static MOB_FILTER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static MODDED_FILTER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static NEW_ID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn admits(filter: &str, id: &str, path: &str) -> bool {
    filter.is_empty() || id.contains(filter) || pretty(path).to_lowercase().contains(filter)
}

fn mobs(b: &mut Builder) {
    let filter = MOB_FILTER.with_borrow(String::clone);
    let mut field = W::field(b.t("mobs.find_a_mob"), &filter, Some(Rc::new(|s| {
        MOB_FILTER.set(s);
        act(Act::Refresh);
    })));
    field.w = (b.row_w - 8).min(220);
    b.fixed(field, 20);
    let mut ids: Vec<String> = config::get().vanilla_entities.entities.keys().cloned().collect();
    ids.sort();
    let filter = filter.trim().to_lowercase();
    ids.retain(|id| !["armor_stand", "giant", "illusioner"].contains(&id.as_str()) && admits(&filter, id, id));
    let none = ids.is_empty();
    b.pending = ids.into_iter().map(|id| MobEntry { id, vanilla: true, guessed: false }).collect();
    flush_mobs(b);
    if none {
        b.note("mobs.nothing_found");
    }
}

/// The mobs of other mods, by id; the game module fills it in.
pub static MODDED_MOBS: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());

fn modded(b: &mut Builder) {
    let filter = MODDED_FILTER.with_borrow(String::clone);
    let width = ((b.row_w - 70) / 2).min(160);
    let mut line = W::new(Kind::Offset(vec![[0, 0], [width + 8, 0], [2 * width + 12, 0]])).at(0, 0, b.row_w, 20);
    let find = W::field(b.t("modded.find_a_mob"), &filter, Some(Rc::new(|s| {
        MODDED_FILTER.set(s);
        act(Act::Refresh);
    })));
    line.add(find.at(0, 0, width, 20));
    let words = [b.t("modded.needs_to_look_like_modid"), b.t("modded.already_on_the_list")];
    let add: Run = Rc::new(move || {
        let id = NEW_ID.with_borrow(|s| s.trim().to_owned());
        if !id.contains(':') || id.ends_with(':') {
            return act(Act::Toast(words[0].clone()));
        }
        if config::get().modded_entities.custom_entities.contains_key(&id) {
            return act(Act::Toast(words[1].clone()));
        }
        log::info!("Simple Blood: added modded entity via config UI: {id}");
        MobEntry { id, vanilla: false, guessed: false }.set(|_| {});
        NEW_ID.set(String::new());
        act(Act::Rebuild);
    });
    let mut id = W::field("modid:mob_name".into(), &NEW_ID.with_borrow(String::clone), Some(Rc::new(|s| NEW_ID.set(s))));
    if let Kind::Field(f) = &mut id.kind {
        f.enter = Some(add.clone());
    }
    line.add(id.at(0, 0, width, 20).tip(vec![b.t("modded.a_mob_that_is_not")]));
    line.add(W::button(b.t("modded.add"), add).at(0, 0, 50, 20));
    b.fixed(line, 20);

    let here = MODDED_MOBS.read().unwrap_or_else(|e| e.into_inner()).clone();
    let config = config::get();
    let custom = &config.modded_entities.custom_entities;
    let mut missing: Vec<String> = custom.keys().filter(|id| !here.contains(id)).cloned().collect();
    missing.sort();
    if here.is_empty() && missing.is_empty() {
        b.cursor += 6;
        return b.note("modded.no_other_mod_adds_mobs");
    }
    b.note("modded.modded_mobs_sorted_automatically_your");
    let filter = filter.trim().to_lowercase();
    let entry = |id: String| MobEntry { guessed: !custom.contains_key(&id), id, vanilla: false };
    let mut shown = 0;
    for (space, mut ids) in by_mod(here.into_iter()) {
        ids.retain(|id| admits(&filter, id, id.split_once(':').map_or(id, |p| p.1)));
        if ids.is_empty() {
            continue;
        }
        shown += ids.len();
        b.heading_text(mod_name(b.cx, &space));
        b.pending = ids.into_iter().map(entry).collect();
        flush_mobs(b);
    }
    missing.retain(|id| filter.is_empty() || id.contains(&filter));
    if !missing.is_empty() {
        shown += missing.len();
        b.heading("modded.not_installed");
        b.note("modded.kept_for_mods_that_are");
        b.pending = missing.into_iter().map(entry).collect();
        flush_mobs(b);
    }
    if shown == 0 {
        b.note("modded.nothing_found");
    }
}

/// A mob on its card (`MobEntry`), and where its settings are.
#[derive(Clone)]
pub struct MobEntry {
    pub id: String,
    pub vanilla: bool,
    pub guessed: bool,
}

const PAD: i32 = 5;
const NAME_Y: i32 = PAD + 18 + 4;
const KIND_Y: i32 = NAME_Y + 8 + 4;
const CARD_H: i32 = KIND_Y + 16 + PAD;
const CARD_GAP: i32 = 4;

fn flush_mobs(b: &mut Builder) {
    let cols = ((b.row_w - 8 + CARD_GAP) / (84 + CARD_GAP)).max(2);
    let w = (b.row_w - 8 - (cols - 1) * CARD_GAP) / cols;
    let entries = std::mem::take(&mut b.pending);
    for line in entries.chunks(cols as usize) {
        for (k, entry) in line.iter().enumerate() {
            let card = W::new(Kind::Card(entry.clone())).at(4 + k as i32 * (w + CARD_GAP), b.cursor, w, CARD_H);
            b.list.add(card);
        }
        b.cursor += CARD_H + CARD_GAP;
    }
}

impl MobEntry {
    fn get(&self) -> EntitySettings {
        let config = config::get();
        let found = if self.vanilla {
            config.vanilla_entities.entities.get(&self.id).cloned()
        } else {
            config.modded_entities.effective(&self.id)
        };
        found.unwrap_or_default()
    }
    /// A change to its settings; a guess becomes a setting of its own (`editable`).
    fn set(&self, f: impl FnOnce(&mut EntitySettings)) {
        edit(|c| {
            if self.vanilla {
                if let Some(s) = c.vanilla_entities.entities.get_mut(&self.id) {
                    f(s);
                }
                return;
            }
            if !c.modded_entities.custom_entities.contains_key(&self.id) {
                let mut own = c.modded_entities.effective(&self.id).unwrap_or_default();
                own.giblets = EntitySettings::default().giblets;
                c.modded_entities.custom_entities.insert(self.id.clone(), own);
            }
            if let Some(s) = c.modded_entities.custom_entities.get_mut(&self.id) {
                f(s);
            }
        });
    }
    pub fn open(&self) {
        act(Act::Popup(self.clone()));
    }
    fn full(&self) -> String {
        if self.id.contains(':') { self.id.clone() } else { format!("minecraft:{}", self.id) }
    }
    fn name(&self) -> String {
        pretty(self.id.split_once(':').map_or(&self.id, |p| p.1))
    }
    fn draw_egg(&self, g: &mut Gfx, x: i32, y: i32) {
        g.item(&format!("{}_spawn_egg", self.full()), x, y);
    }

    pub fn draw_card(&self, g: &mut Gfx, [x, y, w, h]: [i32; 4], hover: f32) {
        let host = g.cx.host;
        let words = |key: &str| super::gfx::t(host, &format!("simpleblood.gui.{key}"));
        let s = self.get();
        g.fill(x, y, x + w, y + h, widget::EDGE);
        g.fill(x + 1, y + 1, x + w - 1, y + h - 1, mix(0xFF29292E, 0xFF34343A, hover));
        g.fill(x + 1, y + 1, x + w - 1, y + 2, 0x18FFFFFF);
        let cx = x + w / 2;
        g.slot(cx - 9, y + PAD);
        self.draw_egg(g, cx - 8, y + PAD + 1);
        let (name, inner) = (self.name(), w - 2 * PAD);
        let nw = g.text_width(&name).min(inner);
        g.text_clipped(&name, cx - nw / 2, y + NAME_Y, inner, if s.enabled { widget::TEXT } else { widget::TEXT_DIM });
        let kind = KINDS.iter().find(|k| Some(k.0) == s.kind.as_deref());
        let glowing = s.glows && s.kind.as_deref() == Some("liquid");
        let (_, label, item) = kind.unwrap_or(&KINDS[0]);
        let label = words(&if glowing { "mob_name.glowing".to_owned() } else { format!("labels.{label}") });
        let lw = g.text_width(&label).min(inner - 16 - 3 - 4 - 7);
        let (kx, ky) = (cx - (16 + 3 + lw + 4 + 7) / 2, y + KIND_Y);
        let ty = ky + 5;
        g.item(if glowing { "minecraft:glow_ink_sac" } else { item }, kx, ky);
        g.text_clipped(&label, kx + 19, ty, lw, if s.enabled { 0xFFC9C5BF } else { widget::TEXT_DARK });
        let dx = kx + 19 + lw + 4;
        g.fill(dx, ty, dx + 7, ty + 7, widget::EDGE);
        g.fill(dx + 1, ty + 1, dx + 6, ty + 6, 0xFF000000 | s.blood_color as u32 & 0xFF_FFFF);
        if self.guessed {
            g.text(&words("mob_name.auto"), x + PAD, y + PAD, 0xFF8FD3AE);
        } else if !self.vanilla {
            g.text(&words("mob_name.yours"), x + PAD, y + PAD, widget::CHANGED);
        }
    }

    pub fn draw_popup(&self, g: &mut Gfx, [x, y, w, h]: [i32; 4], l: &widget::PopupLook) {
        let s = self.get();
        g.fill(x, y, x + w, y + h, widget::EDGE);
        g.fill(x + 1, y + 1, x + w - 1, y + h - 1, 0xFF29292E);
        g.fill(x + 1, y + 1, x + w - 1, y + 2, 0x20FFFFFF);
        g.fill(x + 1, y + l.foot, x + w - 1, y + h - 1, 0xFF232327);
        g.fill(x + 1, y + l.foot, x + w - 1, y + l.foot + 1, 0x20FFFFFF);
        g.slot(x + l.pad, y + l.pad);
        self.draw_egg(g, x + l.pad + 1, y + l.pad + 1);
        let room = w - l.pad * 2 - 26;
        g.text_clipped(&self.name(), x + l.pad + 26, y + l.pad + 1, room, widget::TEXT);
        g.text_clipped(&self.id, x + l.pad + 26, y + l.pad + 11, room, widget::DESC);
        for rule in [l.head_rule, l.mid_rule] {
            g.fill(x + l.pad, y + rule, x + w - l.pad, y + rule + 1, 0x20FFFFFF);
        }
        for (i, label) in l.labels.iter().enumerate() {
            g.text(label, x + l.pad, y + l.fields + i as i32 * l.gap + 3, 0xFFC9C5BF);
        }
        let col = (w - l.pad * 2 - l.gutter) / 2;
        let on = [s.enabled, s.can_drip_at_low_health, s.transform_to_stains, s.glows];
        for (i, (name, on)) in l.names.iter().zip(on).enumerate() {
            let i = i as i32;
            let colour = if on { 0xFFC9C5BF } else { widget::TEXT_DIM };
            g.text_clipped(name, x + l.pad + i % 2 * (col + l.gutter), y + l.switches + i / 2 * l.gap + 3, col - 34, colour);
        }
    }

    /// `mobPopup`
    pub fn popup(&self, cx: &Cx) -> W {
        let host = cx.host;
        let t = |key: &str| super::gfx::t(host, &format!("simpleblood.gui.{key}"));
        let p = |key: &str| t(&format!("mob_popup.{key}"));
        let (pad, gap, row, gutter) = (12, 20, 14, 16);
        let head_rule = pad + 18 + 8;
        let fields = head_rule + 9;
        let mid_rule = fields + 3 * gap + row + 9;
        let switches = mid_rule + 9;
        let foot = switches + gap + row + 10;
        let foot_h = 28;
        let (w, h) = ((cx.width - 24).min(280), foot + foot_h);
        let (x0, y0) = ((cx.width - w) / 2, (cx.height - h) / 2);
        let ctrl_w = (w - pad * 2 - 60).min(140);
        let col = (w - pad * 2 - gutter) / 2;
        let look = widget::PopupLook {
            names: ["bleeds", "drips", "pools", "glows"].map(p),
            labels: ["type", "colour", "armor", "giblets"].map(p),
            pad,
            gap,
            gutter,
            head_rule,
            fields,
            mid_rule,
            switches,
            foot,
        };
        let mut c = W::new(Kind::Popup(self.clone(), look)).at(x0, y0, w, h);
        let ctrl = x0 + w - pad - ctrl_w;
        let field_y = |i: i32| y0 + fields + i * gap;
        let words = |options: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
            options.iter().map(|(k, l)| (*k, t(&format!("labels.{l}")))).collect()
        };
        macro_rules! get {
            (|$s:ident| $value:expr) => {{
                let e = self.clone();
                Rc::new(move || { let $s = e.get(); $value })
            }};
        }
        macro_rules! set {
            (|$s:ident, $v:ident $(: $t:ty)?| $change:expr) => {{
                let e = self.clone();
                Rc::new(move |$v $(: $t)?| e.set(|$s| $change))
            }};
        }
        let kinds = words(&KINDS.map(|(key, label, _)| (key, label)));
        c.add(choice_widget(&kinds, get!(|s| s.kind.unwrap_or_default()), set!(|s, v| s.kind = Some(v))).at(ctrl, field_y(0), ctrl_w, 14));

        let colour: Get<i32> = get!(|s| s.blood_color);
        let pick: Set<i32> = set!(|s, v| s.blood_color = v);
        let now = colour.clone();
        let open: Run = Rc::new(move || act(Act::Picker(now(), pick.clone(), None)));
        c.add(W::new(Kind::Swatch(colour, open)).at(ctrl, field_y(1), ctrl_w, row));

        let armor = words(&[("auto", "auto"), ("armor", "armor"), ("metal", "metal")]);
        c.add(
            choice_widget(&armor, get!(|s| s.armor.unwrap_or("auto".into())), set!(|s, v| s.armor = Some(v)))
                .at(ctrl, field_y(2), ctrl_w, 14)
                .tip(vec![p("auto_sparks_only_off_metal"), p("armor_counts_as_wearing_metal"), p("metal_a_body_of_metal")]),
        );

        let own: Get<i32> = get!(|s| giblet_parse(s.giblets.as_deref()).unwrap_or_else(|| giblet_for_blood(s.blood_color)));
        let put: Set<i32> = set!(|s, rgb: i32| s.giblets = Some(format!("#{:06X}", rgb & 0xFF_FFFF)));
        let giblets = words(&[("auto", "auto"), ("off", "off"), ("colour", "own_colour")]);
        let mode: Get<String> = get!(|s| match s.giblets.as_deref() {
            v if giblet_parse(v).is_some() => "colour",
            Some("off") => "off",
            _ => "auto",
        }
        .to_owned());
        let (rgb, paint, word): (_, _, Set<String>) = (own.clone(), put.clone(), set!(|s, v| s.giblets = Some(v)));
        let choose: Set<String> = Rc::new(move |v| if v == "colour" { paint(rgb()) } else { word(v) });
        c.add(
            choice_widget(&giblets, mode, choose)
                .at(ctrl, field_y(3), ctrl_w - row - 4, 14)
                .tip(vec![p("giblets_auto"), p("giblets_off"), p("giblets_colour")]),
        );
        let now = own.clone();
        let open: Run = Rc::new(move || act(Act::Picker(now(), put.clone(), None)));
        c.add(W::new(Kind::Swatch(own, open)).at(ctrl + ctrl_w - row, field_y(3), row, row));

        let toggles: [(Get<bool>, Set<bool>); 4] = [
            (get!(|s| s.enabled), set!(|s, v| s.enabled = v)),
            (get!(|s| s.can_drip_at_low_health), set!(|s, v| s.can_drip_at_low_health = v)),
            (get!(|s| s.transform_to_stains), set!(|s, v| s.transform_to_stains = v)),
            (get!(|s| s.glows), set!(|s, v| s.glows = v)),
        ];
        for (i, (get, set)) in toggles.into_iter().enumerate() {
            let i = i as i32;
            let mut toggle = W::toggle(get, set);
            (toggle.x, toggle.y) = (x0 + pad + i % 2 * (col + gutter) + col - toggle.w, y0 + switches + i / 2 * gap);
            c.add(toggle);
        }
        let button_y = y0 + foot + (foot_h - row) / 2;
        let done = p("done");
        let done_w = (cx.text_width(&done) + 24).max(56);
        c.add(W::button(done, Rc::new(|| act(Act::ClosePopup))).accent(true).at(x0 + w - pad - done_w, button_y, done_w, row));
        if !self.vanilla && !self.guessed {
            let back = p("back_to_the_guess");
            let back_w = cx.text_width(&back) + 14;
            let id = self.id.clone();
            let undo: Run = Rc::new(move || {
                edit(|c| drop(c.modded_entities.custom_entities.shift_remove(&id)));
                act(Act::Rebuild);
                act(Act::ClosePopup);
            });
            c.add(W::button(back, undo).at(x0 + pad, button_y, back_w, row));
        }
        c
    }
}

fn overview(b: &mut Builder) {
    b.preview(Scene::Hit, mob_colour(), ALL);
    b.bool("overview.blood", "overview.off_means_no_blood_at", opt!(general.mod_enabled));
    b.slider("overview.how_much", "overview.scales_all_blood_at_once", [10, 300, 5], "%", opt!(general.blood_amount));
    b.no_preview();
    if b.cx.host.local_player().is_some() {
        b.heading("overview.try_it");
        b.action("overview.drip_on_what_you_are", "overview.aim_at_a_block_then", "overview.drip", || act(Act::Drip));
        b.action("overview.big_splat_away_from_you", "overview.aim_at_a_block_then", "overview.spray", || act(Act::Spray));
        b.action("overview.mop_it_all_up", "overview.removes_every_puddle_and_stain", "overview.clear", || act(Act::Clear));
    }
}

fn bleeding(b: &mut Builder) {
    b.heading("bleeding.hits");
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Drips, Aspect::Splash, Aspect::Directional]);
    b.bool("bleeding.hit_burst", "bleeding.blood_sprays_when_something_is", opt!(particles.hit_burst));
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Drips, Aspect::Splash]);
    b.slider("bleeding.amount", "bleeding.drops_per_hit", [20, 300, 10], "%", opt!(hit_burst.burst_intensity));
    b.slider("bleeding.duration", "bleeding.how_long_each_spray_lasts", [30, 200, 10], "%", opt!(hit_burst.burst_duration));
    b.slider("bleeding.spread", "bleeding.how_wide_it_sprays", [30, 200, 10], "%", opt!(hit_burst.burst_spread));
    b.no_preview();
    b.slider("bleeding.cooldown", "bleeding.pause_between_sprays_on_one", [0, 500, 25], "bleeding.ms", opt!(hit_burst.damage_cooldown));
    b.bool("bleeding.players_bleed", "bleeding.players_bleed_too_except_in", opt!(player.player_bleed));
    b.heading("bleeding.deaths");
    b.preview(Scene::Death, mob_colour(), ALL);
    b.bool("bleeding.death_burst", "bleeding.a_big_spray_on_death", opt!(particles.death_burst));
    b.slider("bleeding.amount", "bleeding.drops_on_death", [20, 300, 10], "%", opt!(death_burst.death_intensity));
    b.slider("bleeding.spread", "bleeding.how_far_it_flies", [30, 200, 10], "%", opt!(death_burst.death_spread));
    b.bool("bleeding.pool_under_the_body", "bleeding.a_pool_spreads_where_the", opt!(surfaces.corpse_pools));
    b.heading("bleeding.dripping_wounds");
    b.preview(Scene::Drip, mob_colour(), ALL);
    b.bool("bleeding.dripping_wounds", "bleeding.hurt_mobs_keep_dripping_for", opt!(particles.low_health_drip));
    b.no_preview();
    b.slider("bleeding.starts_below", "bleeding.health_left_when_the_dripping", [10, 90, 5], "%", opt!(low_health.threshold));
    b.preview(Scene::Drip, mob_colour(), ALL);
    b.slider("bleeding.how_often", "bleeding.drips_per_second_roughly", [20, 500, 10], "%", opt!(low_health.drip_frequency));
    b.slider("bleeding.how_much", "bleeding.drops_per_drip", [20, 300, 10], "%", opt!(low_health.drip_intensity));
    b.no_preview();
    b.slider("bleeding.lasts", "bleeding.stops_this_long_after_the", [3, 120, 1], "@s", opt!(low_health.drip_duration_seconds));
    b.heading("bleeding.coughing");
    b.bool("bleeding.coughing", "bleeding.players_low_on_health_cough", opt!(cough.enabled));
    b.slider("bleeding.starts_below", "bleeding.health_left_when_the_coughing", [5, 90, 5], "%", opt!(cough.threshold));
    b.slider("bleeding.how_often", "bleeding.a_fit_every_few_seconds", [20, 500, 10], "%", opt!(cough.frequency));
    b.slider("bleeding.how_much", "bleeding.drops_per_cough", [20, 300, 10], "%", opt!(cough.amount));
    b.slider("bleeding.fit_length", "bleeding.coughs_in_a_row", [1, 6, 1], "", opt!(cough.fit_length));
    b.bool("bleeding.other_players_cough", "bleeding.other_players_low_on_health", opt!(cough.other_players));
}

fn giblets(b: &mut Builder) {
    b.preview(Scene::Giblets, mob_colour(), ALL);
    b.bool("giblets.giblets", "giblets.meat_chunks_fly_off_on", opt!(gore.giblets));
    b.slider("giblets.amount", "giblets.how_many_chunks_fly_off", [10, 300, 10], "%", opt!(gore.giblet_amount));
    b.bool("giblets.blood_trail", "giblets.chunks_bleed_and_splash_on", opt!(gore.giblet_trails));
}

fn drops(b: &mut Builder) {
    b.heading("drops.flight");
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Drips, Aspect::Splash]);
    b.slider("drops.size", "drops.how_big_each_drop_is", [50, 300, 10], "%", opt!(particles.particle_size));
    b.slider("drops.lifetime", "drops.how_long_drops_stay_in", [10, 200, 10], "%", opt!(particles.particle_lifetime));
    b.slider("drops.gravity", "drops.how_fast_drops_fall", [50, 200, 10], "%", opt!(particles.particle_gravity));
    b.slider("drops.drag", "drops.more_drag_shorter_flights", [0, 200, 10], "%", opt!(particles.particle_drag));
    b.slider("drops.speed", "drops.how_fast_hits_throw_drops", [25, 300, 5], "%", opt!(particles.throw_speed));
    b.slider("drops.upward", "drops.how_high_hits_throw_drops", [0, 300, 5], "%", opt!(particles.throw_up));
    b.heading("drops.direction");
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Directional]);
    b.bool("drops.directional", "drops.blood_flies_back_toward_the", opt!(directional.enabled));
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Directional, Aspect::Splash]);
    b.slider("drops.share", "drops.how_much_follows_the_blow", [0, 100, 5], "%", opt!(directional.share));
    b.preview(Scene::Weapons, mob_colour(), ALL);
    b.bool("drops.weapon_flavour", "drops.each_weapon_bleeds_its_own", opt!(directional.weapon_flavour));
    b.preview(Scene::Hit, mob_colour(), &[Aspect::Exit]);
    b.bool("drops.exit_spray", "drops.a_bit_comes_out_the", opt!(directional.entry_spatter));
}

fn puddles(b: &mut Builder) {
    b.preview(Scene::Puddle, mob_colour(), ALL);
    b.bool("puddles.puddles", "puddles.blood_stays_where_drops_land", opt!(surfaces.enabled).also(|on| {
        if !on {
            ask(Ask::Unload);
        }
    }));
    let resolution = Opt {
        get: Rc::new(|| config::get().surfaces.resolution.to_string()),
        set: Rc::new(|v: String| {
            let v: i32 = v.parse().unwrap_or(16);
            if v != config::get().surfaces.resolution {
                act(Act::Reshape(Reshape::PIXEL_SIZE, Rc::new(move || edit(|c| c.surfaces.resolution = v))));
            }
        }),
        def: b.defaults.surfaces.resolution.to_string(),
    };
    let sizes = [("16", b.t("puddles.normal")), ("8", b.t("puddles.chunky"))];
    b.choice("puddles.pixel_size", "puddles.block_sized_pixels_or_double", &sizes, resolution);
    let modes = [("block", b.t("puddles.follow_block")), ("pattern", b.t("puddles.pattern"))];
    b.choice("puddles.shading", "puddles.follow_the_block_or_a", &modes, word!(surfaces.highlight_mode));
    b.slider("puddles.amount", "puddles.how_much_each_drop_paints", [25, 300, 5], "%", opt!(surfaces.amount));
    b.preview(Scene::Puddle, mob_colour(), ALL);
    b.bool("puddles.walls_and_ceilings", "puddles.blood_on_walls_and_ceilings", opt!(surfaces.walls_and_ceilings));
    b.no_preview();
    let detailed = Opt {
        set: Rc::new(|v: bool| {
            if v != config::get().surfaces.detailed_shapes {
                act(Act::Reshape(Reshape::SHAPES, Rc::new(move || edit(|c| c.surfaces.detailed_shapes = v))));
            }
        }),
        ..opt!(surfaces.detailed_shapes)
    };
    b.bool("puddles.detailed_shapes", "puddles.blood_follows_the_real_shape", detailed);
    b.heading("puddles.drying");
    b.preview(Scene::Drying, mob_colour(), ALL);
    b.slider("puddles.opacity", "puddles.how_see_through_the_blood", [20, 100, 2], "%", opt!(surfaces.opacity));
    let (forever, seconds) = (b.t("puddles.forever"), b.t("@s"));
    const FOREVER: i32 = SurfaceSettings::LIFETIME_FOREVER;
    let format = Rc::new(move |v: i32| if v >= FOREVER { forever.clone() } else { format!("{v}{seconds}") });
    b.slider_as("puddles.lasts", "puddles.seconds_until_it_dries", [5, FOREVER, 5], format, opt!(surfaces.lifetime_seconds));
    b.bool("puddles.forever_fresh", "puddles.forever_blood_stays_wet", opt!(surfaces.forever_fresh));
    b.heading("puddles.mixing");
    b.preview(Scene::Mix, mob_colour(), ALL);
    b.bool("puddles.colours_mix", "puddles.blood_of_different_colours_blends", opt!(surfaces.mixing));
    b.slider("puddles.marbling", "puddles.swirls_where_it_meets_rather", [0, 100, 5], "%", opt!(surfaces.marbling));
}

fn footprints(b: &mut Builder) {
    b.preview(Scene::Footprints, mob_colour(), ALL);
    b.bool("footprints.footprints", "footprints.fresh_blood_leaves_a_trail", opt!(surfaces.footprints));
    b.slider("footprints.trail_length", "footprints.steps_until_feet_are_clean", [2, 16, 1], "", opt!(surfaces.footprint_steps));
    b.heading("footprints.walking_through_blood");
    b.bool("footprints.wading", "footprints.steps_push_smear_and_tread", opt!(surfaces.wading));
    b.slider("footprints.splashes", "footprints.drops_kicked_up_by_steps", [0, 300, 10], "%", opt!(surfaces.wade_splash));
    b.bool("footprints.wakes", "footprints.steps_send_a_ripple_across", opt!(surfaces.wakes));
    b.slider("footprints.trampling", "footprints.trodden_blood_dries_sooner", [0, 300, 10], "%", opt!(surfaces.trample));
    b.no_preview();
    b.heading("footprints.first_person");
    b.bool("footprints.steps_follow_view_bob", "footprints.your_steps_land_as_the", opt!(surfaces.view_bob_steps));
}

fn weather(b: &mut Builder) {
    b.preview(Scene::Rain, mob_colour(), ALL);
    b.bool("weather.rain_washes", "weather.rain_washes_blood_away_faster", opt!(surfaces.rain_washes));
    b.no_preview();
    b.bool("weather.heat_dries_blood", "weather.blood_dries_fast_near_fire", opt!(surfaces.heat_dries));
}

fn bodies(b: &mut Builder) {
    b.preview(Scene::Coat, mob_colour(), ALL);
    b.bool("bodies.blood_on_mobs", "bodies.hits_leave_blood_on_bodies", opt!(mob_coat.enabled));
    b.slider("bodies.amount", "bodies.how_much_stays_on_the", [0, 300, 10], "%", opt!(mob_coat.amount));
    b.preview(Scene::CoatDrying, mob_colour(), ALL);
    b.slider("bodies.lasts", "bodies.seconds_until_it_dries", [5, 300, 5], "@s", opt!(mob_coat.lifetime_seconds));
    b.preview(Scene::Coat, mob_colour(), ALL);
    b.bool("bodies.runs_down", "bodies.heavy_blood_runs_down_the", opt!(mob_coat.runs));
    b.bool("bodies.drips_off", "bodies.drips_off_and_stains_the", opt!(mob_coat.drips));
}

fn weapons(b: &mut Builder) {
    b.heading("weapons.hard_armor");
    b.preview(Scene::Armor, mob_colour(), ALL);
    b.note("weapons.metal_and_diamond_count_as");
    b.slider("weapons.blood_through_armor", "weapons.blood_that_gets_through_hard", [0, 100, 5], "%", opt!(combat.armor_bleed));
    b.bool("weapons.sparks", "weapons.metal_hits_spark_off_armor", opt!(combat.armor_sparks));
    b.bool("weapons.shards", "weapons.flakes_chip_off_the_armor", opt!(combat.armor_shards));
    b.bool("weapons.clank", "weapons.a_metal_clank_or_a", opt!(combat.armor_clank));
}

fn wounds(b: &mut Builder) {
    b.note("wounds.pick_another_wound_for_any");
    b.preview(Scene::Weapons, mob_colour(), ALL);
    b.heading("wounds.wound_per_weapon");
    b.weapon = Some((Weapon::Blade, None));
    b.wound("wounds.swords", "wounds.a_fan_of_streaks_along", word!(directional.sword_wound));
    b.weapon = Some((Weapon::Axe, None));
    b.wound("wounds.axes", "wounds.a_heavy_splash_and_a", word!(directional.axe_wound));
    b.weapon = Some((Weapon::Mace, None));
    b.wound("wounds.maces", "wounds.slammed_down_a_crater_on", word!(directional.mace_wound));
    b.weapon = Some((Weapon::Arrow, None));
    b.wound("wounds.shot_and_thrown", "wounds.a_narrow_stream_out_the", word!(directional.arrow_wound));
    b.weapon = Some((Weapon::Spear, None));
    b.wound("wounds.spears", "wounds.a_deep_stab_out_the", word!(directional.spear_wound));
    b.weapon = Some((Weapon::Other, None));
    b.wound("wounds.fists_and_the_rest", "wounds.a_plain_burst", word!(directional.fist_wound));
    b.weapon = None;
    b.no_preview();
    b.note("wounds.needs_weapon_flavour_on_blood");
    detected_weapons(b);
}

fn water(b: &mut Builder) {
    b.preview(Scene::Water, mob_colour(), ALL);
    b.bool("water.blood_clouds", "water.drops_become_clouds_under_water", opt!(underwater.transform_to_fog));
    b.slider("water.cloud_size", "water.how_big_the_clouds_get", [30, 300, 10], "%", opt!(underwater.fog_size));
    b.slider("water.cloud_lifetime", "water.how_long_they_hang_around", [30, 200, 10], "%", opt!(underwater.fog_lifetime));
    b.slider("water.cloud_opacity", "water.how_thick_they_look", [30, 200, 10], "%", opt!(underwater.fog_opacity));
}

fn sound(b: &mut Builder) {
    b.bool("sound.sounds", "sound.every_sound_of_the_mod", opt!(audio.sound_enabled));
    b.slider("sound.volume", "sound.louder_or_quieter", [0, 200, 5], "%", opt!(audio.sound_volume));
    b.slider("sound.pitch", "sound.higher_or_lower", [50, 150, 5], "%", opt!(audio.sound_pitch));
    b.heading("sound.each_sound");
    b.note("sound.on_top_of_the_volume");
    b.sound_slider("sound.hits", "sound.hits_and_deaths", "HITS", opt!(audio.hit_volume));
    b.sound_slider("sound.drops_landing", "sound.drops_hitting_blocks_and_puddles", "LANDING", opt!(audio.landing_volume));
    b.sound_slider("sound.ledge_drips", "sound.blood_dripping_off_ledges", "LEDGE_DRIPS", opt!(audio.ledge_drip_volume));
    b.sound_slider("sound.wound_drips", "sound.a_badly_hurt_mob_dripping", "WOUND_DRIPS", opt!(audio.wound_drip_volume));
    b.sound_slider("sound.mace_slaps", "sound.the_wet_slap_of_a", "SLAPS", opt!(audio.slap_volume));
    b.sound_slider("sound.water", "sound.blood_falling_into_water", "WATER", opt!(audio.water_volume));
    b.sound_slider("sound.heat", "sound.sizzling_near_fire_and_lava", "HEAT", opt!(audio.heat_volume));
    b.sound_slider("sound.pieces", "sound.chips_flakes_and_giblets_landing", "PIECES", opt!(audio.piece_volume));
    b.sound_slider("sound.footsteps", "sound.squelching_through_blood", "FOOTSTEPS", opt!(audio.footstep_volume));
    b.sound_slider("sound.armor", "sound.metal_clanking_on_armor", "ARMOR", opt!(audio.armor_volume));
    b.sound_slider("sound.limbs_tearing_off", "sound.a_ragdoll_losing_a_head", "TEARS", opt!(audio.tear_volume));
    b.sound_slider("sound.coughing", "sound.a_player_low_on_health", "COUGHS", opt!(audio.cough_volume));
}

fn shaders(b: &mut Builder) {
    b.note("shaders.only_with_an_iris_shader");
    b.preview(Scene::Water, mob_colour(), ALL);
    b.slider("shaders.clouds_with_shaders", "shaders.cloud_thickness_with_shaders_on", [10, 200, 10], "%", opt!(underwater.shader_cloud_opacity));
    b.preview(Scene::Puddle, mob_colour(), ALL);
    b.bool("shaders.skip_swaying_blocks", "shaders.no_blood_on_swaying_plants", opt!(surfaces.skip_swaying_blocks));
}

fn performance(b: &mut Builder) {
    b.slider("performance.drop_cap", "performance.most_drops_in_the_air", [100, 6000, 100], "", opt!(general.particle_budget));
    b.slider("performance.max_painted_faces", "performance.most_bloody_block_faces_oldest", [128, 3000, 64], "", opt!(surfaces.max_tiles));
    b.slider("performance.render_distance", "performance.blood_beyond_this_is_hidden", [16, 128, 4], "performance.blocks", opt!(surfaces.render_distance));
}

fn interface_page(b: &mut Builder) {
    b.bool("interface_page.menu_button", "interface_page.blood_button_on_title_and", opt!(general.menu_button));
    b.bool("interface_page.animations", "interface_page.menu_animations", opt!(general.menu_animations));
    b.bool("interface_page.slider_sounds", "interface_page.sliders_click_as_they_move", opt!(general.slider_sounds));
    b.bool("interface_page.live_previews", "interface_page.the_preview_scene_beside_settings", opt!(general.live_previews).also(|_| act(Act::Rebuild)));
}

fn backup(b: &mut Builder) {
    b.heading("backup.your_settings");
    b.action("backup.save_to_file", "backup.pick_where_to_save_your", "backup.save", || act(Act::Save));
    b.action("backup.load_from_file", "backup.pick_a_settings_file_to", "backup.load", || act(Act::Load));
    b.action("backup.copy_as_text", "backup.to_paste_anywhere_like_a", "backup.copy", || act(Act::Copy));
    b.action("backup.paste_from_text", "backup.load_settings_someone_copied", "backup.paste", || act(Act::Paste));
    b.action("backup.open_folder", "backup.where_saved_settings_go_first", "backup.open", || act(Act::OpenFolder));
    b.action("backup.reset_everything", "backup.everything_back_to_default_cancel", "backup.reset", || act(Act::ResetAll));
}

fn kinds(b: &mut Builder) {
    b.note("kinds.what_bloodless_mobs_throw_set");
    b.heading("kinds.bone");
    b.preview(Scene::Bone, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.chips_per_hit_from_skeletons", [0, 300, 10], "%", opt!(kinds.bone_amount));
    b.slider("kinds.dust", "kinds.how_thick_the_dust_looks", [10, 200, 10], "%", opt!(kinds.bone_dust_opacity));
    b.heading("kinds.metal");
    b.preview(Scene::Metal, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.flakes_per_hit_from_golems", [0, 300, 10], "%", opt!(kinds.metal_amount));
    b.bool("kinds.glint", "kinds.flakes_catch_the_light", opt!(kinds.metal_glint));
    b.heading("kinds.wood");
    b.preview(Scene::Wood, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.splinters_per_hit_from_the", [0, 300, 10], "%", opt!(kinds.wood_amount));
    b.slider("kinds.resin", "kinds.drops_that_stay_resin_and", [0, 100, 5], "%", opt!(kinds.resin_share));
    b.heading("kinds.embers");
    b.preview(Scene::Ember, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.embers_per_hit_from_blazes", [0, 300, 10], "%", opt!(kinds.ember_amount));
    b.bool("kinds.smoke", "kinds.wisps_of_smoke_among_embers", opt!(kinds.ember_smoke));
    b.heading("kinds.sparks");
    b.preview(Scene::Spirit, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.sparks_per_hit_from_vexes", [0, 300, 10], "%", opt!(kinds.spark_amount));
    b.heading("kinds.wind");
    b.preview(Scene::Wind, mob_colour(), ALL);
    b.slider("kinds.amount", "kinds.gusts_per_hit_from_breezes", [0, 300, 10], "%", opt!(kinds.wind_amount));
    b.slider("kinds.thickness", "kinds.how_thick_the_gusts_look", [10, 200, 10], "%", opt!(kinds.wind_opacity));
    b.heading("kinds.pieces");
    b.preview(Scene::Bone, mob_colour(), ALL);
    b.slider("kinds.lifetime", "kinds.how_long_pieces_last", [25, 300, 25], "%", opt!(kinds.piece_lifetime));
    b.heading("kinds.glowing_blood");
    b.preview(Scene::Glow, mob_colour(), ALL);
    b.bool("kinds.glow", "kinds.glow_squid_ink_glows", opt!(kinds.glow));
    b.slider("kinds.cloud_thickness", "kinds.glowing_clouds_under_water", [10, 200, 10], "%", opt!(kinds.glow_cloud_opacity));
}

fn physics_mod(b: &mut Builder) {
    b.bool("physics_mod.ragdolls_bleed", "physics_mod.bodies_left_by_ragdoll_mods", opt!(general.physics_mod_ragdolls));
    b.heading("physics_mod.the_body");
    b.slider("physics_mod.bleeding_lasts", "physics_mod.how_long_a_body_drips", [1, 60, 1], "@s", opt!(physics_mod.bleed_seconds));
    b.slider("physics_mod.drips", "physics_mod.how_much_blood_drips_off", [0, 300, 10], "%", opt!(physics_mod.drips));
    b.heading("physics_mod.cut_off_heads_and_limbs");
    b.slider("physics_mod.spurts", "physics_mod.how_hard_a_stump_and", [0, 300, 10], "%", opt!(physics_mod.spurts));
    b.slider("physics_mod.blood_supply", "physics_mod.how_much_blood_a_body", [25, 400, 25], "%", opt!(physics_mod.blood_supply));
    b.note("physics_mod.every_stump_pumps_from_the");
    b.heading("physics_mod.landing_and_sliding");
    b.slider("physics_mod.splashes", "physics_mod.drops_thrown_up_where_a", [0, 300, 10], "%", opt!(physics_mod.splashes));
    b.bool("physics_mod.stains", "physics_mod.a_hard_landing_leaves_a", opt!(physics_mod.stains));
    b.slider("physics_mod.stain_size", "physics_mod.how_big_those_stains_are", [25, 300, 25], "%", opt!(physics_mod.stain_size));
    b.slider("physics_mod.uncut_bodies_stain", "physics_mod.how_often_a_body_in", [0, 100, 5], "%", opt!(physics_mod.whole_ragdoll_stains));
    b.bool("physics_mod.smears", "physics_mod.parts_sliding_along_the_ground", opt!(physics_mod.smears));
    b.slider("physics_mod.smear_amount", "physics_mod.how_often_a_sliding_part", [10, 200, 10], "%", opt!(physics_mod.smear_amount));
    b.heading("physics_mod.mobs_that_break_apart");
    b.bool("physics_mod.broken_mobs_bleed", "physics_mod.mobs_physics_mod_breaks_into", opt!(physics_mod.pieces));
}

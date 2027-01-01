//! The "Select block" window: every block in its section, a list of kinds at the left, a filter for
//! the shape, and the properties of a block on a right click. They are kept for the next time.
use super::{config, form, theme, widgets};
use crate::api::Cx;
use crate::world::states::{States, is};
use egui::{Align2, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::ops::Range;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind {
    All,
    Wood,
    Stone,
    Color,
    Ground,
    Plants,
    Metal,
    Light,
    Redstone,
    Furniture,
    Other,
}
impl Kind {
    const ALL: [(Kind, &'static str); 11] = [
        (Kind::All, "All blocks"),
        (Kind::Wood, "Wood"),
        (Kind::Stone, "Stone"),
        (Kind::Color, "Coloured"),
        (Kind::Ground, "Ground"),
        (Kind::Plants, "Plants"),
        (Kind::Metal, "Ores and metal"),
        (Kind::Light, "Light"),
        (Kind::Redstone, "Redstone"),
        (Kind::Furniture, "Furniture"),
        (Kind::Other, "Other"),
    ];
}
/// Every section with the words that put a block into it: `=whole`, `^start`, `end$`, `~_end` after
/// one of the sixteen colours, a plain part, and `!part` for what does not belong. Among all blocks
/// one stands in the first section that fits, among those of a kind in the first of that kind.
const SECTIONS: &[(Kind, &str, &str)] = &[
    (Kind::Wood, "Oak", "^oak_ ^stripped_oak_ =petrified_oak_slab !leaves !sapling"),
    (Kind::Wood, "Spruce", "^spruce_ ^stripped_spruce_ !leaves !sapling"),
    (Kind::Wood, "Birch", "^birch_ ^stripped_birch_ !leaves !sapling"),
    (Kind::Wood, "Jungle", "^jungle_ ^stripped_jungle_ !leaves !sapling"),
    (Kind::Wood, "Acacia", "^acacia_ ^stripped_acacia_ !leaves !sapling"),
    (Kind::Wood, "Dark oak", "^dark_oak_ ^stripped_dark_oak_ !leaves !sapling"),
    (Kind::Wood, "Pale oak", "^pale_oak_ ^stripped_pale_oak_ =creaking_heart !leaves !sapling"),
    (Kind::Wood, "Mangrove", "^mangrove_ ^stripped_mangrove_ =muddy_mangrove_roots !leaves !propagule"),
    (Kind::Wood, "Cherry", "^cherry_ ^stripped_cherry_ !leaves !sapling"),
    (Kind::Wood, "Poplar", "^poplar_ ^stripped_poplar_ !leaves !sapling"),
    (Kind::Wood, "Bamboo", "^bamboo_ ^stripped_bamboo_ !sapling"),
    (Kind::Wood, "Crimson", "^crimson_ ^stripped_crimson_ !nylium !roots !fungus"),
    (Kind::Wood, "Warped", "^warped_ ^stripped_warped_ !nylium !roots !fungus !wart"),
    (Kind::Stone, "Stone", "=stone ^stone_slab ^stone_stairs ^stone_button ^stone_pressure ^smooth_stone =infested_stone"),
    (Kind::Stone, "Stone bricks", "stone_brick !end_stone !blackstone"),
    (Kind::Stone, "Cobblestone", "cobblestone"),
    (Kind::Stone, "Deepslate", "deepslate !_ore"),
    (Kind::Stone, "Andesite", "andesite"),
    (Kind::Stone, "Diorite", "diorite"),
    (Kind::Stone, "Granite", "granite"),
    (Kind::Stone, "Tuff", "tuff"),
    (Kind::Stone, "Calcite and dripstone", "=calcite dripstone"),
    (Kind::Stone, "Bricks", "=bricks ^brick_ ^mud_brick =packed_mud"),
    (Kind::Stone, "Resin", "resin"),
    (Kind::Stone, "Sandstone", "sandstone"),
    (Kind::Stone, "Cinnabar", "cinnabar"),
    (Kind::Stone, "Sulfur", "sulfur"),
    (Kind::Stone, "Blackstone", "blackstone"),
    (Kind::Stone, "Basalt", "basalt"),
    (Kind::Stone, "Nether bricks", "nether_brick"),
    (Kind::Stone, "Quartz", "quartz !_ore"),
    (Kind::Stone, "Prismarine", "prismarine"),
    (Kind::Stone, "End stone and purpur", "end_stone purpur"),
    (Kind::Stone, "Obsidian and bone", "obsidian =bone_block =bedrock"),
    (Kind::Color, "Wool", "~_wool"),
    (Kind::Color, "Carpet", "~_carpet"),
    (Kind::Color, "Concrete", "~_concrete !powder"),
    (Kind::Color, "Concrete powder", "~_concrete_powder"),
    (Kind::Color, "Terracotta", "=terracotta ~_terracotta"),
    (Kind::Color, "Glazed terracotta", "~_glazed_terracotta"),
    (Kind::Color, "Glass", "=glass =glass_pane =tinted_glass ~_stained_glass"),
    (Kind::Color, "Candles", "=candle ~_candle"),
    (Kind::Color, "Beds", "~_bed"),
    (Kind::Color, "Banners", "~_banner"),
    (Kind::Color, "Shulker boxes", "shulker_box"),
    (Kind::Ground, "Earth and grass", "=dirt =coarse_dirt =rooted_dirt =dirt_path =grass_block =podzol =mycelium =farmland =mud =clay"),
    (Kind::Ground, "Sand and gravel", "=sand =red_sand =suspicious_sand gravel"),
    (Kind::Ground, "Snow and ice", "snow =ice _ice$ !cauldron"),
    (Kind::Ground, "Moss and sculk", "moss_block moss_carpet =sculk =sculk_vein =sculk_catalyst"),
    (Kind::Ground, "Nether", "=netherrack nylium =soul_sand =soul_soil =magma_block wart_block"),
    (Kind::Ground, "Water and lava", "=water =lava"),
    (Kind::Plants, "Leaves", "leaves$ =leaf_litter"),
    (Kind::Plants, "Saplings", "sapling propagule azalea$"),
    (Kind::Plants, "Flowers", "tulip dandelion poppy orchid allium bluet daisy cornflower lily_of wither_rose torchflower sunflower lilac rose_bush peony pitcher eyeblossom petals wildflowers spore_blossom cactus_flower chorus_flower"),
    (Kind::Plants, "Mushrooms", "mushroom fungus shroomlight"),
    (Kind::Plants, "Grass and bushes", "grass$ fern bush$ shrub dripleaf sprouts roots !sea !beet"),
    (Kind::Plants, "Vines", "vine glow_lichen hanging_moss"),
    (Kind::Plants, "Coral", "coral"),
    (Kind::Plants, "Under water", "kelp seagrass lily_pad sea_pickle sponge frogspawn"),
    (Kind::Plants, "Crops", "=wheat =carrots =potatoes =beetroots =nether_wart =hay_block =cactus =bamboo =chorus_plant =bee_nest melon pumpkin cocoa sugar_cane"),
    (Kind::Metal, "Ores", "_ore$ ^raw_ =ancient_debris"),
    (Kind::Metal, "Iron", "^iron_ =heavy_weighted_pressure_plate =heavy_core"),
    (Kind::Metal, "Copper", "copper lightning_rod"),
    (Kind::Metal, "Amethyst", "amethyst"),
    (Kind::Metal, "Gold, gems and others", "=gold_block =light_weighted_pressure_plate =diamond_block =emerald_block =lapis_block =redstone_block =coal_block =netherite_block"),
    (Kind::Light, "Lanterns and torches", "lantern$ torch$ campfire =end_rod !sea_"),
    (Kind::Light, "Lamps", "glowstone sea_lantern shroomlight froglight redstone_lamp bulb =beacon respawn_anchor"),
    (Kind::Light, "Candles", "candle$"),
    (Kind::Light, "Glowing", "=magma_block =lava glow_lichen crying_obsidian =light"),
    (Kind::Redstone, "Power and signals", "redstone =lever =target daylight_detector tripwire_hook lightning_rod sculk_sensor observer comparator repeater !_ore"),
    (Kind::Redstone, "Machines", "piston dispenser dropper hopper =crafter note_block slime_block honey_block =tnt"),
    (Kind::Redstone, "Rails", "rail$"),
    (Kind::Redstone, "Buttons and plates", "_button$ _pressure_plate$"),
    (Kind::Redstone, "Doors and gates", "_door$ _trapdoor$ _gate$"),
    (Kind::Furniture, "Storage", "chest$ =barrel bookshelf decorated_pot _shelf$ shulker_box"),
    (Kind::Furniture, "Work blocks", "furnace smoker anvil _table$ stonecutter grindstone loom composter cauldron brewing_stand lectern beehive jukebox"),
    (Kind::Furniture, "Beds, signs and banners", "_bed$ _sign$ _banner$"),
    (Kind::Furniture, "Decoration", "flower_pot item_frame _skull$ _head$ =bell =cake =ladder scaffolding _chain$ cobweb _bars$ conduit statue lodestone _egg$ dried_ghast honeycomb sculk_shrieker"),
    (Kind::Other, "For makers of worlds", "command_block structure_ =jigsaw =barrier =light spawner =vault test_ end_portal"),
    (Kind::Other, "Other", "!never"),
];
const COLORS: [&str; 16] = ["white", "light_gray", "gray", "black", "brown", "red", "orange", "yellow", "lime", "green", "cyan", "light_blue", "blue", "purple", "magenta", "pink"];
/// The colour an id starts with, and what follows it.
fn color(id: &str) -> Option<(usize, &str)> {
    COLORS.iter().enumerate().find_map(|(i, c)| Some((i, id.strip_prefix(c).filter(|r| r.starts_with('_'))?)))
}
fn fits(id: &str, words: &str) -> bool {
    let mut any = false;
    let mut only = true;
    for w in words.split(' ') {
        if let Some(no) = w.strip_prefix('!') {
            if id.contains(no) {
                return false;
            }
            continue;
        }
        only = false;
        any |= match w.as_bytes()[0] {
            b'=' => id == &w[1..],
            b'^' => id.starts_with(&w[1..]),
            b'~' => color(id).is_some_and(|c| c.1.starts_with(&w[1..])),
            _ => w.strip_suffix('$').map_or_else(|| id.contains(w), |w| id.ends_with(w)),
        };
    }
    any || only
}
fn section(id: &str, kind: Kind) -> Option<usize> {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    SECTIONS.iter().position(|s| (kind == Kind::All || s.0 == kind) && fits(id, s.2) && (s.1 != "Other" || nowhere_else(id)))
}
/// Whether no other section has it.
fn nowhere_else(id: &str) -> bool {
    !SECTIONS[..SECTIONS.len() - 1].iter().any(|s| fits(id, s.2))
}

/// What a block is shaped like, to find all stairs at once.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Any,
    Full,
    Stairs,
    Slabs,
    Walls,
    Fences,
    Doors,
    Panes,
    Flat,
}
impl Form {
    const ALL: [(Form, &'static str); 9] = [(Form::Any, "Any shape"), (Form::Full, "Full blocks"), (Form::Stairs, "Stairs"), (Form::Slabs, "Slabs"), (Form::Walls, "Walls"), (Form::Fences, "Fences and gates"), (Form::Doors, "Doors and trapdoors"), (Form::Panes, "Panes, bars and chains"), (Form::Flat, "Carpets, plates, buttons")];
    fn has(self, id: &str, is: u16) -> bool {
        match self {
            Form::Any => true,
            Form::Full => is & is::FULL != 0,
            Form::Stairs => id.ends_with("_stairs"),
            Form::Slabs => id.ends_with("_slab"),
            Form::Walls => id.ends_with("_wall"),
            Form::Fences => id.ends_with("_fence") || id.ends_with("_fence_gate"),
            Form::Doors => id.ends_with("door"),
            Form::Panes => ["_pane", "_bars", "_chain"].iter().any(|e| id.ends_with(e)),
            Form::Flat => ["_carpet", "_pressure_plate", "_button"].iter().any(|e| id.ends_with(e)),
        }
    }
}
/// Where a block stands in its section: whole ones first, then what is made of them.
fn rank(id: &str) -> usize {
    const ENDS: [&str; 15] = ["_stairs", "_slab", "_wall", "_fence", "_fence_gate", "_door", "_trapdoor", "_pane", "_pressure_plate", "_button", "_shelf", "_hanging_sign", "_sign", "_bars", "_chain"];
    ENDS.iter().position(|e| id.ends_with(e)).map_or(0, |i| i + 1)
}

/// The places of `found` that belong to one section.
type Part = (&'static str, Range<usize>);
struct Pick {
    /// Who asked.
    id: egui::Id,
    search: String,
    kind: Kind,
    form: Form,
    /// What `found` belongs to.
    looked: Option<(String, Kind, Form)>,
    found: Vec<u32>,
    /// The sections of `found`; for a search there is none, the best comes first.
    parts: Vec<Part>,
    chosen: Option<u32>,
    focus: bool,
    /// Frames since the one who asked was last there.
    alone: u32,
}
static PICK: Mutex<Option<Pick>> = Mutex::new(None);
/// What was shown last, for the next time.
static LAST: Mutex<(Kind, Form)> = Mutex::new((Kind::All, Form::Any));
fn pick() -> MutexGuard<'static, Option<Pick>> {
    PICK.lock().unwrap_or_else(|e| e.into_inner())
}
/// Opens "Select block" for the widget `id`, which asks [`chosen`] from the next frame on.
pub fn choose(id: egui::Id) {
    let (kind, form) = *LAST.lock().unwrap_or_else(|e| e.into_inner());
    *pick() = Some(Pick { id, search: String::new(), kind, form, looked: None, found: Vec::new(), parts: Vec::new(), chosen: None, focus: true, alone: 0 });
}
pub fn chosen(id: egui::Id) -> Option<u32> {
    let mut p = pick();
    let asked = p.as_mut().filter(|p| p.id == id)?;
    asked.alone = 0;
    let s = asked.chosen?;
    *p = None;
    Some(s)
}
/// True while the window is open (Escape closes it first).
pub fn choosing() -> bool {
    pick().is_some()
}
pub fn stop_choosing() {
    *pick() = None;
}

/// A block as the user turned it in the library, else as it is.
fn own(states: &States, state: u32) -> u32 {
    let Some(b) = states.of(state).filter(|b| b.default == state) else { return state };
    config::with(|c| c.properties.get(&b.id).cloned()).and_then(|t| states.parse(&t)).filter(|s| states.of(*s).is_some_and(|o| o.id == b.id)).unwrap_or(state)
}
/// Keeps the properties for the next time; those it comes with need no keeping.
fn keep(states: &States, state: u32) {
    let Some(b) = states.of(state) else { return };
    config::with(|c| if state == b.default { c.properties.remove(&b.id) } else { c.properties.insert(b.id.clone(), states.text(state)) });
}

impl Pick {
    fn look(&mut self, states: &States) {
        let now = (self.search.clone(), self.kind, self.form);
        if self.looked.as_ref() == Some(&now) {
            return;
        }
        self.looked = Some(now);
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = (self.kind, self.form);
        self.parts.clear();
        let fits = |s: u32| states.states.get(s as usize).zip(states.of(s)).is_some_and(|(s, b)| self.form.has(&b.id, s.is));
        let found = find(states, &self.search).into_iter().filter(|&s| fits(s));
        if !self.search.trim().is_empty() {
            self.found = found.filter(|&s| self.kind == Kind::All || states.of(s).is_some_and(|b| section(&b.id, self.kind).is_some())).collect();
            return;
        }
        let mut all: Vec<_> = found.filter_map(|s| {
            let b = states.of(s)?;
            let id = b.id.strip_prefix("minecraft:").unwrap_or(&b.id);
            Some(((section(id, self.kind)?, rank(id), color(id).map_or(0, |c| c.0 + 1)), s))
        }).collect();
        all.sort_by_key(|a| a.0);
        for (i, ((section, ..), _)) in all.iter().enumerate() {
            let name = SECTIONS[*section].1;
            match self.parts.last_mut() {
                Some(p) if p.0 == name => p.1.end = i + 1,
                _ => self.parts.push((name, i..i + 1)),
            }
        }
        self.found = all.into_iter().map(|a| a.1).collect();
    }
}

const TILE: f32 = 40.0;
const GAP: f32 = 2.0;
const HEAD: f32 = 26.0;
const LIST: f32 = 116.0;
/// The room left for the window that asked, with its margins.
const ASKING: f32 = 340.0;
/// Drawn once a frame, over everything.
pub fn picker(ctx: &egui::Context, cx: &mut Cx<'_>, world: Rect) {
    let mut lock = pick();
    let Some(p) = lock.as_mut().filter(|p| p.chosen.is_none()) else { return };
    // The window that asked is gone: nobody would take the block.
    p.alone += 1;
    if p.alone > 20 {
        *lock = None;
        return;
    }
    let mut shut = false;
    let t = theme::now();
    let frame = egui::Frame::window(&ctx.global_style()).fill(t.ground);
    let whole = LIST + theme::GAP * 2.0 + 9.0 * (TILE + GAP) + 10.0;
    // At the right of the view, so that the window that asked stays free at its left.
    let wide = whole.min(world.width() - ASKING).max(LIST + 230.0);
    let corner = pos2((world.right() - wide - 40.0).max(world.left() + 8.0), world.top() + 8.0);
    egui::Window::new("Select block").id(egui::Id::unique("buildedit choose block")).title_bar(false).frame(frame).default_size([wide, 560.0_f32.min(world.height() - 40.0)]).min_width(LIST + 200.0).default_pos(corner).constrain_to(world).order(egui::Order::Foreground).show(ctx, |ui| {
        // A row a little too wide would make the window grow with every frame.
        let room = ui.available_width();
        ui.set_max_width(room);
        shut = form::title(ui, "Select block");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            let shapes = (room * 0.36).min(168.0).floor();
            let r = ui.allocate_ui(vec2(room - shapes - theme::GAP - 1.0, theme::TALL), |ui| form::search(ui, &mut p.search, "Name, id, #tag or old number")).inner;
            if std::mem::take(&mut p.focus) {
                r.request_focus();
            }
            p.look(cx.states);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                p.chosen = p.found.first().map(|&s| own(cx.states, s));
            }
            let shown = Form::ALL.iter().find(|f| f.0 == p.form).map_or("", |f| f.1);
            ui.allocate_ui(vec2(shapes, theme::TALL), |ui| {
                form::list_with(ui, egui::Id::unique("buildedit block shape"), shown, theme::TALL, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    for (f, name) in Form::ALL {
                        if form::chosen(ui, p.form == f, name).clicked() {
                            p.form = f;
                        }
                    }
                });
            });
        });
        ui.add_space(theme::GAP);
        let area = ui.available_rect_before_wrap();
        // The two columns are laid out by hand: the window is as large as both.
        ui.allocate_rect(area, Sense::hover());
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(area.min, vec2(LIST, area.height()))));
        kinds(&mut left, &mut p.kind);
        let right = Rect::from_min_max(pos2(area.left() + LIST + theme::GAP * 2.0, area.top()), area.max);
        ui.painter().vline(area.left() + LIST + theme::GAP, area.y_range(), Stroke::new(1.0, t.line));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(right));
        let ui = &mut ui;
        tags(ui, cx.states, &mut p.search);
        p.look(cx.states);
        if p.found.is_empty() {
            form::note(ui, "No block is called that.");
            if (p.kind != Kind::All || p.form != Form::Any) && form::quiet(ui, "Search all blocks").clicked() {
                (p.kind, p.form) = (Kind::All, Form::Any);
            }
        }
        let recent: Vec<u32> = if p.search.is_empty() && p.kind == Kind::All && p.form == Form::Any { config::with(|c| c.recent.clone()).iter().filter_map(|t| cx.states.parse(t)).collect() } else { Vec::new() };
        if let Some(s) = grid(ui, cx.states, &recent, &p.found, &p.parts) {
            p.chosen = Some(s);
        }
    });
    if shut {
        *lock = None;
    }
}
/// The list of kinds at the left.
fn kinds(ui: &mut Ui, now: &mut Kind) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let t = theme::now();
    for (kind, name) in Kind::ALL {
        let (rect, r) = ui.allocate_exact_size(vec2(LIST, 26.0), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *now == kind, name));
        let on = *now == kind;
        if on || r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, 4.0, if on { t.accent } else { t.field });
        }
        ui.painter().text(rect.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, name, theme::body(theme::BODY), if on { t.on_accent } else { t.text });
        if r.clicked() {
            *now = kind;
        }
    }
}
/// Tags to go on with while one is typed.
fn tags(ui: &mut Ui, states: &States, search: &mut String) {
    let Some(part) = search.strip_prefix('#').map(str::to_lowercase) else { return };
    let mut all: Vec<&str> = states.tags.keys().map(|t| t.strip_prefix("minecraft:").unwrap_or(t)).filter(|t| t.contains(&part) && *t != part).collect();
    all.sort_by_key(|t| (!t.starts_with(&part), t.len(), *t));
    ui.horizontal_wrapped(|ui| {
        for t in all.into_iter().take(12) {
            if ui.small_button(t).clicked() {
                *search = format!("#{t}");
            }
        }
    });
}
/// Everything stands on whole pixels of the screen, so that all gaps are the same.
#[derive(Clone, Copy)]
struct Raster {
    tile: f32,
    gap: f32,
    across: usize,
}
impl Raster {
    fn new(wide: f32, pixels: f32) -> Self {
        let whole = |v: f32| (v * pixels).round() / pixels;
        let gap = whole(GAP).max(1.0 / pixels);
        let across = ((wide + gap) / (TILE + gap)).floor().max(1.0);
        // As large as the width allows: the grid ends where the search field does.
        let tile = (((wide + gap) / across - gap) * pixels).floor() / pixels;
        Self { tile, gap, across: across as usize }
    }
    fn high(&self, n: usize) -> f32 {
        n.div_ceil(self.across) as f32 * (self.tile + self.gap)
    }
}
/// The blocks under the names of their sections; the one clicked.
fn grid(ui: &mut Ui, states: &States, recent: &[u32], found: &[u32], parts: &[Part]) -> Option<u32> {
    let pixels = ui.ctx().pixels_per_point();
    let g = Raster::new(ui.available_width() - 10.0, pixels);
    let recent = &recent[..recent.len().min(g.across)];
    let whole = [("", 0..found.len())];
    let parts = if parts.is_empty() { &whole[..] } else { parts };
    let all = std::iter::once(("Used last", recent)).filter(|r| !r.1.is_empty()).chain(parts.iter().map(|(n, r)| (*n, &found[r.clone()])));
    let head = |name: &str| if name.is_empty() { 0.0 } else { HEAD };
    let high: f32 = all.clone().map(|(name, b)| head(name) + g.high(b.len())).sum();
    let mut out = None;
    egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, seen| {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
        let start = pos2((area.left() * pixels).round() / pixels, (area.top() * pixels).round() / pixels);
        let mut y = 0.0;
        for (part, (name, blocks)) in all.enumerate() {
            if !name.is_empty() && y + HEAD > seen.top() && y < seen.bottom() {
                let t = theme::now();
                ui.painter().text(start + vec2(0.0, y + HEAD / 2.0 + 1.0), Align2::LEFT_CENTER, name, theme::body(theme::SMALL), t.weak);
            }
            y += head(name);
            let row = g.tile + g.gap;
            let rows = ((seen.top() - y) / row).floor().max(0.0) as usize..(((seen.bottom() - y) / row).ceil().max(0.0) as usize).min(blocks.len().div_ceil(g.across));
            for r in rows {
                for c in 0..g.across.min(blocks.len().saturating_sub(r * g.across)) {
                    let i = r * g.across + c;
                    let rect = Rect::from_min_size(start + vec2(c as f32 * row, y + r as f32 * row), vec2(g.tile, g.tile));
                    let r = tile(ui, states, (part, i), blocks[i], rect, name != "Used last");
                    out = out.or(r);
                }
            }
            y += g.high(blocks.len());
        }
    });
    out
}
/// One block; the state it was clicked with. `turns`: it stands as the user turned it.
fn tile(ui: &mut Ui, states: &States, id: (usize, usize), state: u32, rect: Rect, turns: bool) -> Option<u32> {
    let mut now = if turns { own(states, state) } else { state };
    let r = ui.interact(rect, ui.scope_id().with(("block", id)), Sense::click_and_drag());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, widgets::name(states, state)));
    let live = r.hovered() || r.has_focus() || r.context_menu_opened();
    theme::tile(ui, rect, live, false);
    // A picture is made of sixteen parts: a whole number of pixels for each keeps it sharp.
    let pixels = ui.ctx().pixels_per_point();
    let side = ((rect.width() * 0.86 * pixels / 16.0).floor().max(1.0) * 16.0) / pixels;
    let corner = rect.min + vec2(((rect.width() - side) / 2.0 * pixels).round() / pixels, ((rect.height() - side) / 2.0 * pixels).round() / pixels);
    let inside = Rect::from_min_size(corner, vec2(side, side));
    widgets::draw(ui, states, now, inside);
    widgets::newer(ui, states, state, rect);
    if r.drag_started() || r.dragged() {
        r.dnd_set_drag_payload(widgets::Dragged(vec![now]));
    }
    let many = states.states.get(state as usize).is_some_and(|s| !s.properties.is_empty());
    let mut out = r.clicked().then_some(now);
    if many {
        let before = now;
        widgets::menu(&r, states, &mut now, |ui, state| {
            if ui.button("Use this block").clicked() {
                out = Some(*state);
                ui.close();
            }
            let first = states.of(*state).map_or(*state, |b| b.default);
            if *state != first && ui.button("Reset its properties").clicked() {
                *state = first;
            }
        });
        if now != before {
            keep(states, now);
        }
    }
    if !r.context_menu_opened() {
        widgets::named(r, states, now, if many { "Click to use it. Right click to change its properties, such as the way it faces: they are kept." } else { "Click to use it." });
    }
    out
}

/// Default states of the blocks `text` means: part of a name or id, `#tag`, an old number
/// (`35` or `35:14`), or a whole state like `oak_stairs[facing=east]`.
pub fn find(states: &States, text: &str) -> Vec<u32> {
    let text = text.trim().to_lowercase();
    if let Some(tag) = text.strip_prefix('#') {
        return tagged(states, tag);
    }
    if let Some(s) = super::numbers::block(&text).and_then(|id| states.parse(id)) {
        return vec![s];
    }
    if text.contains('[') {
        return states.parse(&text).into_iter().collect();
    }
    let rank = |b: &crate::world::states::Block| {
        let id = b.id.strip_prefix("minecraft:").unwrap_or(&b.id);
        let name = b.name.to_lowercase();
        match () {
            _ if text.is_empty() => Some(0),
            _ if name == text || id == text || b.id == text => Some(0),
            _ if name.starts_with(&text) || id.starts_with(&text) => Some(1),
            _ if name.contains(&text) || b.id.contains(&text) || id.replace('_', " ").contains(&text) => Some(2),
            _ => None,
        }
    };
    let mut l: Vec<(u32, u32)> = states.blocks.iter().filter(|b| b.item || !text.is_empty() || ["minecraft:water", "minecraft:lava"].contains(&b.id.as_str())).filter_map(|b| Some((rank(b)?, b.default))).collect();
    l.sort_by_key(|l| l.0);
    l.into_iter().map(|l| l.1).collect()
}
/// The default states of a block tag's blocks.
pub fn tagged(states: &States, tag: &str) -> Vec<u32> {
    let l = states.tags.get(tag).or_else(|| states.tags.get(&format!("minecraft:{tag}")));
    l.into_iter().flatten().filter_map(|&b| states.blocks.get(b as usize)).map(|b| b.default).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_block_has_its_place() {
        let of = |id: &str| section(id, Kind::All).map(|s| SECTIONS[s].1).unwrap();
        for (id, name) in [("oak_planks", "Oak"), ("dark_oak_leaves", "Leaves"), ("stripped_dark_oak_log", "Dark oak"), ("sandstone_stairs", "Sandstone"), ("red_sand", "Sand and gravel"), ("sand", "Sand and gravel"), ("light_blue_wool_slab", "Wool"), ("red_concrete_powder", "Concrete powder"), ("blue_ice", "Snow and ice"), ("redstone_block", "Gold, gems and others"), ("sea_lantern", "Lamps"), ("mossy_stone_brick_wall", "Stone bricks"), ("end_stone_bricks", "End stone and purpur"), ("deepslate_iron_ore", "Ores"), ("waxed_exposed_cut_copper_stairs", "Copper"), ("mud_bricks", "Bricks"), ("warped_wart_block", "Nether"), ("brown_mushroom", "Mushrooms"), ("lever", "Power and signals"), ("crafting_table", "Work blocks"), ("barrier", "For makers of worlds"), ("something_new", "Other")] {
            assert_eq!(of(&format!("minecraft:{id}")), name, "{id}");
        }
        // A lantern of copper stands with the copper, and among the lights too.
        assert_eq!((of("copper_lantern"), section("copper_lantern", Kind::Light).map(|s| SECTIONS[s].1)), ("Copper", Some("Lanterns and torches")));
        assert_eq!(section("oak_planks", Kind::Other), None);
    }
    #[test]
    fn tiles_stand_on_whole_pixels() {
        for pixels in [1.0, 1.5, 1.7, 2.0, 3.0] {
            for wide in [200.0, 333.0, 387.5, 801.0] {
                let g = Raster::new(wide, pixels);
                let whole = |v: f32| (v * pixels - (v * pixels).round()).abs() < 1e-2;
                assert!(whole(g.tile) && whole(g.gap) && g.tile >= 39.0);
                let used = g.across as f32 * (g.tile + g.gap) - g.gap;
                assert!(used <= wide + 1e-3 && wide - used <= g.across as f32 / pixels + 1e-3);
            }
        }
    }
    /// `BLOCKS=names.txt cargo test sections_of_all -- --ignored --nocapture` lists every section.
    #[test]
    #[ignore]
    fn sections_of_all() {
        let Ok(names) = std::env::var("BLOCKS").map_err(|_| ()).and_then(|f| std::fs::read_to_string(f).map_err(|_| ())) else { return };
        for (i, s) in SECTIONS.iter().enumerate() {
            println!("{:?} / {}: {}", s.0, s.1, names.lines().filter(|n| section(n, Kind::All) == Some(i)).collect::<Vec<_>>().join(" "));
        }
    }
}

//! What the creative inventory gains: Enter in the search takes the first hit, and two tabs of our
//! own at its left side, the colour picker and the gradient helper. A tab covers the item grid; the
//! hotbar below it stays the game's, so blocks are put there as from any other tab.
use super::menu::{Paint, Rect, WHITE, inside};
use super::{Settings, on, with};
use crate::editor::server::{self, Ask};
use crate::world::states::{States, is};
use mod_api::{ClientHost, Flow, GuiDraw, ItemStack, ScreenView};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Color,
    Gradient,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Tab(Tab),
    Similar(usize),
    /// How strong the colour is across, how bright upwards.
    Field,
    Hue,
    Hex,
    Dropper,
    Filter(usize),
    Bin,
    Input(usize),
    Output(usize),
    Next(usize),
    ToPainter,
    ToGradient,
    ToHotbar,
}
/// A block with an item: its average colour, and whether it is whole, solid, opaque and the same on
/// all sides.
#[derive(Clone, Debug)]
pub struct Colored {
    pub stack: ItemStack,
    pub id: String,
    pub name: String,
    pub rgb: [f32; 3],
    ok: [f32; 3],
    is: [bool; 4],
}
/// What the game's side does for the screen, in the next frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// The search's first hit into the slot in hand.
    First,
    /// This item at the pointer; none lets it go.
    Carry(Option<String>),
}
/// The creative screen as the game had it in its last frame.
#[derive(Clone, Default)]
pub struct Shown {
    pub search: bool,
    pub carried: Option<ItemStack>,
}
struct Panel {
    tab: Option<Tab>,
    rect: Rect,
    states: Option<Arc<States>>,
    /// The colours and the version of the textures they are from.
    colors: Option<(u64, Arc<Vec<Colored>>)>,
    /// Hue, saturation, brightness, 0 to 1.
    hsb: [f32; 3],
    hex: String,
    typing: bool,
    /// The slider or the field that is held.
    held: Option<What>,
    row: usize,
    dropped: Option<usize>,
    inputs: [Option<usize>; 9],
    /// How many better hits each output passes over.
    next: [usize; 9],
    shown: Shown,
    wishes: Vec<Wish>,
    /// The blocks by likeness, and what they were sorted for.
    like: Option<([u32; 3], [bool; 4], Vec<usize>)>,
}
impl Default for Panel {
    fn default() -> Self {
        let mut p = Self { tab: None, rect: [0; 4], states: None, colors: None, hsb: [0.55, 0.6, 0.85], hex: String::new(), typing: false, held: None, row: 0, dropped: None, inputs: [None; 9], next: [0; 9], shown: Shown::default(), wishes: Vec::new(), like: None };
        p.fresh();
        p
    }
}
static PANEL: Mutex<Option<Panel>> = Mutex::new(None);
fn panel<T>(f: impl FnOnce(&mut Panel) -> T) -> T {
    f(PANEL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}
const FILTERS: [(&str, &str); 4] = [("Full", "Only full cubes"), ("Solid", "Only blocks you can't walk through"), ("Opaque", "Only blocks you can't see through"), ("Plain", "Only blocks with the same texture on all sides")];
const LIKE_ROWS: usize = 5;
const ACROSS: usize = 5;
/// The game's own hotbar row of the creative screen, from its corner.
const HOTBAR: Rect = [8, 111, 162, 18];

/// Once a frame from the game's side while the creative screen is open: what it shows.
pub fn show(shown: Shown) -> Vec<Wish> {
    panel(|p| {
        p.shown = shown;
        std::mem::take(&mut p.wishes)
    })
}
pub fn set_states(states: &Arc<States>) {
    panel(|p| if p.states.is_none() { p.states = Some(states.clone()) });
}
/// The screen is shut, or the world left.
pub fn closed() {
    panel(|p| {
        p.wishes.clear();
        (p.held, p.typing, p.shown) = (None, false, Shown::default());
    });
}

fn tabs(s: &Settings) -> Vec<Tab> {
    [(s.color_tab, Tab::Color), (s.gradient_tab, Tab::Gradient)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// Ours to change: the creative screen, for one who may build here.
fn ours(v: &ScreenView<'_>) -> bool {
    on() && v.id == "creative"
}
impl Panel {
    /// The tab shown, which may have been switched off since.
    fn tab(&self, s: &Settings) -> Option<Tab> {
        self.tab.filter(|t| tabs(s).contains(t))
    }
    fn places(&self, s: &Settings) -> Vec<(Rect, What)> {
        let [x, y, ..] = self.rect;
        let mut out: Vec<(Rect, What)> = tabs(s).into_iter().enumerate().map(|(i, t)| ([x - 28, y + 6 + 28 * i as i32, 28, 28], What::Tab(t))).collect();
        let at = |r: Rect| [r[0] + x, r[1] + y, r[2], r[3]];
        match self.tab(s) {
            None => return out,
            Some(Tab::Color) => {
                out.extend((0..ACROSS * LIKE_ROWS).map(|i| (at([8 + 18 * (i % ACROSS) as i32, 17 + 18 * (i / ACROSS) as i32, 18, 18]), What::Similar(self.row * ACROSS + i))));
                out.push((at([106, 18, 64, 46]), What::Field));
                out.push((at([176, 18, 10, 46]), What::Hue));
                out.push((at([125, 69, 43, 14]), What::Hex));
                out.push((at([169, 67, 18, 18]), What::Dropper));
                out.extend((0..4).map(|i| (at([105 + 47 * (i % 2), 88 + 10 * (i / 2), 46 - 11 * (i % 2), 10]), What::Filter(i as usize))));
            }
            Some(Tab::Gradient) => {
                out.extend((0..9).map(|i| (at([8 + 18 * i as i32, 17, 18, 18]), What::Input(i))));
                out.extend((0..9).map(|i| (at([8 + 18 * i as i32, 41, 18, 18]), What::Output(i))));
                out.extend((0..9).map(|i| (at([8 + 18 * i as i32, 60, 17, 9]), What::Next(i))));
                out.extend((0..4).map(|i| (at([8 + [0, 38, 82, 132][i], 75, [36, 42, 48, 36][i], 10]), What::Filter(i))));
                for (i, w) in [What::ToPainter, What::ToGradient, What::ToHotbar].into_iter().enumerate() {
                    out.push((at([8 + 60 * i as i32, 92, 58, 14]), w));
                }
            }
        }
        out.push((at([172, 111, 18, 18]), What::Bin));
        out
    }
    fn all(&self) -> Arc<Vec<Colored>> {
        self.colors.as_ref().map(|c| c.1.clone()).unwrap_or_default()
    }
    fn set(&mut self, rgb: [f32; 3]) {
        let new = hsb(rgb);
        // Grey and black keep the hue chosen before.
        let hue = if new[1] == 0.0 || new[2] == 0.0 { self.hsb[0] } else { new[0] };
        self.hsb = [hue, new[1], new[2]];
        self.fresh();
    }
    fn fresh(&mut self) {
        self.row = 0;
        if !self.typing {
            self.hex = hex(rgb(self.hsb));
        }
    }
    fn like(&mut self, filter: [bool; 4]) -> &[usize] {
        let key = self.hsb.map(f32::to_bits);
        if self.like.as_ref().is_none_or(|l| l.0 != key || l.1 != filter) {
            let all = self.all();
            self.like = Some((key, filter, nearest(&all, oklab(rgb(self.hsb)), filter, |c| c.ok)));
        }
        self.like.as_ref().map_or(&[], |l| &l.2)
    }
    /// The nine blocks of the gradient.
    fn outputs(&self, filter: [bool; 4]) -> [Option<usize>; 9] {
        let all = self.all();
        let known = self.inputs.map(|i| i.and_then(|i| all.get(i)).map(|c| c.ok));
        let want = between(known);
        std::array::from_fn(|i| {
            let want = want[i]?;
            if let (Some(own), 0) = (self.inputs[i], self.next[i]) {
                return Some(own);
            }
            let found = nearest(&all, want, filter, |c| c.ok);
            let n = found.len().max(1);
            // The block chosen comes first, then the others by likeness.
            match self.inputs[i] {
                Some(own) => found.into_iter().filter(|f| *f != own).nth((self.next[i] - 1) % n),
                None => found.get(self.next[i] % n).copied(),
            }
        })
    }
    fn carried(&self, host: &dyn ClientHost) -> Option<usize> {
        let id = self.shown.carried.as_ref()?.item().id(host).to_string();
        self.all().iter().position(|c| c.id == id)
    }
    fn hold(&mut self, what: What, r: Rect, at: [f32; 2]) {
        let part: [f32; 2] = std::array::from_fn(|i| ((at[i] - r[i] as f32) / (r[i + 2] - 1) as f32).clamp(0.0, 1.0));
        match what {
            What::Field => {
                (self.hsb[1], self.hsb[2]) = (part[0], 1.0 - part[1]);
                self.fresh();
            }
            What::Hue => {
                // The end is the red of the beginning.
                self.hsb[0] = part[1].min(0.999);
                self.fresh();
            }
            _ => {}
        }
    }
}

/// Indices of the blocks that pass the filter, most alike first.
fn nearest(all: &[Colored], want: [f32; 3], filter: [bool; 4], color: fn(&Colored) -> [f32; 3]) -> Vec<usize> {
    let apart = |c: &Colored| (0..3).map(|i| (color(c)[i] - want[i]).powi(2)).sum::<f32>();
    let mut out: Vec<(f32, usize)> = all.iter().enumerate().filter(|(_, c)| (0..4).all(|i| !filter[i] || c.is[i])).map(|(i, c)| (apart(c), i)).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|o| o.1).collect()
}
/// Empty places between two known colours lie evenly between them; those outside stay empty.
fn between(known: [Option<[f32; 3]>; 9]) -> [Option<[f32; 3]>; 9] {
    std::array::from_fn(|i| {
        let before = (0..=i).rev().find_map(|n| Some((n, known[n]?)))?;
        let after = (i..9).find_map(|n| Some((n, known[n]?)))?;
        let part = if after.0 == before.0 { 0.0 } else { (i - before.0) as f32 / (after.0 - before.0) as f32 };
        Some(std::array::from_fn(|c| before.1[c] + (after.1[c] - before.1[c]) * part))
    })
}
/// sRGB, 0 to 1, as OKLab (Björn Ottosson's public numbers).
fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}
fn hsb([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let hue = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [hue / 6.0, if max == 0.0 { 0.0 } else { d / max }, max]
}
fn rgb([h, s, b]: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let k = ([5.0, 3.0, 1.0][i] + h * 6.0) % 6.0;
        b - b * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}
fn whole(rgb: [f32; 3]) -> u32 {
    rgb.iter().fold(0xFF, |a, v| a << 8 | (v.clamp(0.0, 1.0) * 255.0).round() as u32)
}
fn hex(rgb: [f32; 3]) -> String {
    format!("{:06X}", whole(rgb) & 0xFF_FFFF)
}
fn from_hex(text: &str) -> Option<[f32; 3]> {
    let n = u32::from_str_radix(text, 16).ok().filter(|_| text.len() == 6)?;
    Some([16, 8, 0].map(|s| (n >> s & 255) as f32 / 255.0))
}

/// The colours of all blocks that have an item, from the textures they show.
fn colors(_host: &dyn ClientHost, _states: &States) -> Vec<Colored> {
    // This SDK has no creative-inventory search result list for mods, on
    // either side of the host boundary. Keep the colour and gradient tabs
    // empty instead of fabricating block entries.
    Vec::new()
}

/// Over the open screen. Only the settings are read before ours are drawn: other screens cost nothing.
pub fn draw(host: &dyn ClientHost, e: &mut mod_api::ScreenRenderPostEvent<'_>) {
    if !ours(e.screen) {
        return;
    }
    let s = with(|s| s.settings);
    let mut held = PANEL.lock().unwrap_or_else(|e| e.into_inner());
    let c = held.get_or_insert_default();
    c.rect = e.screen.rect.map(|v| v as i32);
    let (tab, mouse) = (c.tab(&s), e.screen.mouse);
    let version = host.block_sprites_version();
    if let (Some(_), Some(states)) = (tab, c.states.clone().filter(|_| c.colors.as_ref().is_none_or(|c| c.0 != version))) {
        let ids = |c: &Panel, l: &[Option<usize>]| l.iter().map(|i| i.and_then(|i| c.all().get(i).map(|c| c.id.clone()))).collect::<Vec<_>>();
        let kept = [ids(c, &c.inputs), ids(c, &[c.dropped])];
        c.colors = Some((version, Arc::new(colors(host, &states))));
        let find = |id: &Option<String>| id.as_ref().and_then(|id| c.all().iter().position(|c| c.id == *id));
        let (inputs, dropped) = (std::array::from_fn(|i| find(&kept[0][i])), find(&kept[1][0]));
        (c.inputs, c.dropped, c.like) = (inputs, dropped, None);
        c.fresh();
        log::info!("{} blocks with a colour in the inventory", c.all().len());
    }
    let places = c.places(&s);
    let mut p = Paint(&mut *e.draw, 1.0);
    let mut tip = None;
    for (r, w) in &places {
        let What::Tab(t) = w else { continue };
        let now = tab == Some(*t);
        // The game's own side tab, so it fits any resource pack.
        p.sprite(if now { "advancements/tab_left_middle_selected" } else { "advancements/tab_left_middle" }, [r[0], r[1], 32, 28]);
        let icon = [r[0] + 9, r[1] + 7, 14, 14];
        p.fill(icon, 0xFF37_3737);
        for i in 0..12 {
            let part = i as f32 / 11.0;
            let [x, y, h] = [icon[0] + 1 + i, icon[1] + 1, 12];
            // All hues, or from dark to light.
            let (top, bottom) = if *t == Tab::Color { (rgb([part * 0.92, 0.55, 1.0]), rgb([part * 0.92, 0.95, 0.8])) } else { ([0.12 + part * 0.8; 3], [0.12 + part * 0.8; 3]) };
            p.shade([x, y, 1, h], whole(top), whole(bottom));
        }
        if inside(*r, mouse) {
            tip = Some(if *t == Tab::Color { "Colour picker".to_owned() } else { "Gradient helper".to_owned() });
        }
    }
    if let Some(tab) = tab {
        let [x, y, ..] = c.rect;
        p.fill([x + 4, y + 4, 187, 106], 0xFFC6_C6C6);
        p.fill([x + 171, y + 110, 20, 21], 0xFFC6_C6C6);
        p.plain(if tab == Tab::Color { "Colour picker" } else { "Gradient helper" }, x + 8, y + 6, 0xFF40_4040);
        if tab == Tab::Gradient {
            p.plain("+", x + 174, y + 22, 0xFF40_4040);
            p.plain("=", x + 174, y + 46, 0xFF40_4040);
        } else {
            p.sunk([x + 105, y + 68, 16, 16]);
            p.fill([x + 106, y + 69, 14, 14], whole(rgb(c.hsb)));
        }
        let filter = s.color_filter;
        let (all, like) = (c.all(), if tab == Tab::Color { c.like(filter).to_vec() } else { Vec::new() });
        let outputs = if tab == Tab::Gradient { c.outputs(filter) } else { [None; 9] };
        for (r, w) in &places {
            let hot = inside(*r, mouse);
            let mut slot = |p: &mut Paint<'_>, block: Option<usize>| {
                p.slot(*r);
                if let Some(b) = block.and_then(|b| all.get(b)) {
                    p.0.item_stack(&b.stack, [(r[0] + 1) as f32, (r[1] + 1) as f32], 16.0);
                    if hot {
                        tip = Some(format!("{}  #{}", b.name, hex(b.rgb)));
                    }
                }
                if hot {
                    p.over([r[0] + 1, r[1] + 1, 16, 16], 0x80FF_FFFF);
                }
            };
            match *w {
                What::Similar(i) => slot(&mut p, like.get(i).copied()),
                What::Input(i) => slot(&mut p, c.inputs[i]),
                What::Output(i) => slot(&mut p, outputs[i]),
                What::Dropper => {
                    slot(&mut p, c.dropped);
                    if hot && c.dropped.is_none() {
                        tip = Some("Eyedropper: put a block here".into());
                    }
                }
                What::Bin => {
                    p.slot(*r);
                    p.middle("X", r[0] + 9, r[1] + 5, if hot { 0xFFFF_8080 } else { 0xFFFF_4040 });
                    if hot {
                        tip = Some("Destroy item".into());
                    }
                }
                What::Field => {
                    p.sunk([r[0] - 1, r[1] - 1, r[2] + 2, r[3] + 2]);
                    for u in 0..r[2] {
                        p.shade([r[0] + u, r[1], 1, r[3]], whole(rgb([c.hsb[0], u as f32 / (r[2] - 1) as f32, 1.0])), 0xFF00_0000);
                    }
                    let at = [r[0] + (c.hsb[1] * (r[2] - 1) as f32) as i32, r[1] + ((1.0 - c.hsb[2]) * (r[3] - 1) as f32) as i32];
                    p.frame([at[0] - 2, at[1] - 2, 5, 5], 0xFF00_0000);
                    p.frame([at[0] - 1, at[1] - 1, 3, 3], WHITE);
                    if hot {
                        tip = Some("Left to right: stronger. Up: brighter".into());
                    }
                }
                What::Hue => {
                    p.sunk([r[0] - 1, r[1] - 1, r[2] + 2, r[3] + 2]);
                    for v in 0..r[3] {
                        p.fill([r[0], r[1] + v, r[2], 1], whole(rgb([v as f32 / r[3] as f32, 0.9, 1.0])));
                    }
                    let at = r[1] + (c.hsb[0] * (r[3] - 1) as f32) as i32;
                    p.fill([r[0] - 2, at - 1, r[2] + 4, 3], 0xFF00_0000);
                    p.fill([r[0] - 1, at, r[2] + 2, 1], WHITE);
                    if hot {
                        tip = Some("Hue".into());
                    }
                }
                What::Hex => {
                    p.fill(*r, 0xFF00_0000);
                    p.frame(*r, if c.typing { WHITE } else { 0xFFA0_A0A0 });
                    let good = !c.typing || from_hex(&c.hex).is_some();
                    let end = if c.typing && c.hex.len() < 6 { "_" } else { "" };
                    p.text(&format!("{}{end}", c.hex), r[0] + 4, r[1] + 3, if good { WHITE } else { 0xFFFF_6060 });
                    if hot && !c.typing {
                        tip = Some("Colour code: click and type".into());
                    }
                }
                What::Filter(i) => {
                    let b = [r[0], r[1] + 1, 7, 7];
                    p.slot(b);
                    if filter[i] {
                        p.fill([b[0] + 2, b[1] + 2, 3, 3], 0xFF20_2020);
                    }
                    p.plain(FILTERS[i].0, r[0] + 9, r[1] + 1, if hot { 0xFF00_0000 } else { 0xFF40_4040 });
                    if hot {
                        tip = Some(FILTERS[i].1.into());
                    }
                }
                What::Next(i) => {
                    if outputs[i].is_some() {
                        p.knob(*r, ">", hot);
                        if hot {
                            tip = Some("Next match (right click: back)".into());
                        }
                    }
                }
                What::ToPainter | What::ToGradient | What::ToHotbar => {
                    let (text, long) = match w {
                        What::ToPainter => ("Painter", "To the painter's gradient"),
                        What::ToGradient => ("Gradient", "To the gradient painter"),
                        _ => ("Hotbar", "Copy to the hotbar"),
                    };
                    p.knob(*r, text, hot);
                    if hot {
                        tip = Some(long.into());
                    }
                }
                What::Tab(_) => {}
            }
        }
        // The game drew it below ours.
        if let Some(i) = &c.shown.carried {
            p.0.item_stack(i, mouse.map(|v| v - 8.0), 16.0);
            tip = None;
        }
    }
    if let Some(t) = tip {
        p.tip(&t, mouse);
    }
}

fn press(c: &mut Panel, host: &dyn ClientHost, s: &mut Settings, what: What, r: Rect, at: [f32; 2], right: bool) {
    if what != What::Hex {
        c.typing = false;
        c.hex = hex(rgb(c.hsb));
    }
    let (all, filter) = (c.all(), s.color_filter);
    let take = |c: &mut Panel, i: Option<usize>| {
        let id = i.and_then(|i| all.get(i)).map(|b| b.id.clone());
        // As in the game's own tabs a second click lets go.
        let id = id.filter(|_| c.shown.carried.is_none());
        c.wishes.push(Wish::Carry(id));
    };
    match what {
        What::Tab(t) => c.tab = if c.tab(s) == Some(t) { None } else { Some(t) },
        What::Similar(i) => {
            let i = c.like(filter).get(i).copied();
            take(c, i);
        }
        What::Field | What::Hue => {
            c.held = Some(what);
            c.hold(what, r, at);
        }
        What::Hex => c.typing = true,
        What::Dropper => {
            c.dropped = c.carried(host).filter(|_| !right);
            if let Some(b) = c.dropped.and_then(|b| all.get(b)) {
                c.set(b.rgb);
            }
        }
        What::Filter(i) => {
            s.color_filter[i] ^= true;
            (c.row, c.next) = (0, [0; 9]);
        }
        What::Bin => c.wishes.push(Wish::Carry(None)),
        What::Input(i) => {
            c.next = [0; 9];
            match c.carried(host).filter(|_| !right) {
                Some(b) => c.inputs[i] = Some(b),
                None => {
                    let old = c.inputs[i].take();
                    if !right && c.shown.carried.is_none() {
                        take(c, old);
                    }
                }
            }
        }
        What::Output(i) => {
            let i = c.outputs(filter)[i];
            take(c, i);
        }
        What::Next(i) => c.next[i] = if right { c.next[i].saturating_sub(1) } else { c.next[i] + 1 },
        What::ToHotbar => {
            for (i, b) in c.outputs(filter).into_iter().enumerate() {
                if let Some(b) = b.and_then(|b| all.get(b)) {
                    server::ask(Ask::Slot(i as u32, Some(b.stack.clone())));
                }
            }
        }
        What::ToPainter | What::ToGradient => {
            let list: Vec<&Colored> = c.outputs(filter).into_iter().flatten().filter_map(|b| all.get(b)).collect();
            if list.is_empty() {
                return;
            }
            let blocks: Vec<serde_json::Value> = list.iter().map(|b| serde_json::json!({ "block": b.id, "value": 1.0 })).collect();
            let (tool, v) = if what == What::ToPainter { ("painter", serde_json::json!({ "mode": "Gradient", "blocks": blocks })) } else { ("gradient_painter", serde_json::json!({ "blocks": blocks })) };
            crate::editor::command(&format!("tool {tool} {v}"));
            with(|s| super::say(s, format!("{} blocks sent to the {}", blocks.len(), if tool == "painter" { "Painter" } else { "Gradient painter" })));
        }
    }
}
/// A button on the screen. Ours keep it from the game; the hotbar row, the game's own tabs and all
/// round the screen are the game's.
pub fn mouse(host: &dyn ClientHost, v: &ScreenView<'_>, button: i32, down: bool) -> Flow {
    if !ours(v) {
        return Flow::Continue;
    }
    let mut s = with(|s| s.settings);
    let before = s;
    let at = v.mouse;
    let flow = panel(|c| {
        if !down && c.held.take().is_some() {
            return Flow::Cancel;
        }
        c.rect = v.rect.map(|v| v as i32);
        let hit = c.places(&s).into_iter().find(|p| inside(p.0, at));
        if hit.is_none() && c.tab(&s).is_none() {
            return Flow::Continue;
        }
        let [x, y, w, h] = c.rect;
        if hit.is_none() && inside([x + HOTBAR[0], y + HOTBAR[1], HOTBAR[2], HOTBAR[3]], at) {
            c.typing = false;
            return Flow::Continue;
        }
        if hit.is_none() && !inside(c.rect, at) {
            // One of the game's tabs, right above and below its panel.
            if down && inside([x, y - 28, w, h + 56], at) {
                c.tab = None;
            }
            return Flow::Continue;
        }
        if let Some((r, what)) = hit.filter(|_| down && button < 2) {
            press(c, host, &mut s, what, r, at, button == 1);
        }
        Flow::Cancel
    });
    if s != before {
        with(|w| w.settings = s);
    }
    flow
}
pub fn dragged(v: &ScreenView<'_>) -> Flow {
    if !ours(v) {
        return Flow::Continue;
    }
    let s = with(|s| s.settings);
    panel(|c| {
        let Some(what) = c.held else { return Flow::Continue };
        if let Some((r, _)) = c.places(&s).into_iter().find(|p| p.1 == what) {
            c.hold(what, r, v.mouse);
        }
        Flow::Cancel
    })
}
/// The wheel over the list of similar blocks; elsewhere on our tab it does nothing.
pub fn scrolled(v: &ScreenView<'_>, by: f64) -> Flow {
    if !ours(v) {
        return Flow::Continue;
    }
    let s = with(|s| s.settings);
    panel(|c| {
        let Some(tab) = c.tab(&s) else { return Flow::Continue };
        if tab == Tab::Color && by != 0.0 {
            let rows = c.like(s.color_filter).len().div_ceil(ACROSS).saturating_sub(LIKE_ROWS);
            c.row = if by > 0.0 { c.row.saturating_sub(1) } else { (c.row + 1).min(rows) };
        }
        Flow::Cancel
    })
}
/// Escape and the inventory key shut the screen as ever, and the keys act over the hotbar row.
pub fn key(host: &dyn ClientHost, v: &ScreenView<'_>, key: &str) -> Flow {
    if !ours(v) {
        return Flow::Continue;
    }
    let s = with(|s| s.settings);
    let name = key.trim_start_matches("key.keyboard.");
    let closes = host.all_keybinds().iter().any(|b| b.id == "key.inventory" && b.key == key);
    panel(|c| {
        let enter = ["enter", "keypad.enter"].contains(&name);
        if c.tab(&s).is_none() {
            if enter && s.search_add && c.shown.search {
                c.wishes.push(Wish::First);
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        if name == "escape" {
            return Flow::Continue;
        }
        if c.typing {
            match name {
                "backspace" => drop(c.hex.pop()),
                "delete" => c.hex.clear(),
                _ if enter => c.typing = false,
                _ => {}
            }
            return Flow::Cancel;
        }
        let [x, y, ..] = c.rect;
        let over = inside([x + HOTBAR[0], y + HOTBAR[1], HOTBAR[2], HOTBAR[3]], v.mouse);
        // In the search tab below ours the game would type them.
        if !c.shown.search && (closes || over) { Flow::Continue } else { Flow::Cancel }
    })
}
pub fn typed(v: &ScreenView<'_>, ch: char) -> Flow {
    if !ours(v) {
        return Flow::Continue;
    }
    let s = with(|s| s.settings);
    panel(|c| {
        if c.tab(&s).is_none() {
            return Flow::Continue;
        }
        if c.typing && ch.is_ascii_hexdigit() {
            if c.hex.len() >= 6 {
                c.hex.clear();
            }
            c.hex.push(ch.to_ascii_uppercase());
            if let Some(rgb) = from_hex(&c.hex) {
                c.set(rgb);
            }
        }
        Flow::Cancel
    })
}
/// Tooltips of the slots below our tab.
pub fn tooltip(host: &dyn ClientHost) -> Flow {
    if !on() {
        return Flow::Continue;
    }
    let s = with(|s| s.settings);
    let at = host.cursor();
    panel(|c| {
        let [x, y, w, _] = c.rect;
        if c.tab(&s).is_some() && host.observed_screen_id().is_some_and(|s| s.id == "creative") && inside([x, y, w, HOTBAR[1]], at) { Flow::Cancel } else { Flow::Continue }
    })
}
/// Where our tabs stand, for mods that lay out panels round the screen.
pub fn areas(e: &mut mod_api::ScreenExclusionAreasEvent<'_>) {
    if ours(e.screen) {
        let n = tabs(&with(|s| s.settings)).len();
        if n > 0 {
            e.areas.push([e.screen.rect[0] - 28.0, e.screen.rect[1] + 6.0, 28.0, 28.0 * n as f32]);
        }
    }
}

impl Paint<'_> {
    /// Without a shadow.
    fn plain(&mut self, text: &str, x: i32, y: i32, color: u32) {
        let _ = self.0.gui_paint(&[GuiDraw::Text { text: mod_api::Text::literal(text), x, y, color, shadow: false }]);
    }
    /// A slot as the game's screens have it.
    fn slot(&mut self, [x, y, w, h]: Rect) {
        self.fill([x, y, w, h], 0xFF8B_8B8B);
        self.fill([x, y, w - 1, 1], 0xFF37_3737);
        self.fill([x, y, 1, h - 1], 0xFF37_3737);
        self.fill([x + 1, y + h - 1, w - 1, 1], WHITE);
        self.fill([x + w - 1, y + 1, 1, h - 1], WHITE);
    }
    fn sprite(&mut self, name: &'static str, [x, y, w, h]: Rect) {
        self.paint(GuiDraw::Sprite { sprite: name.into(), x, y, w, h, region: None, color: WHITE, blend: mod_api::client::hud_layout::Blend::Textured });
    }
    /// The game's own button.
    fn knob(&mut self, r: Rect, text: &str, hot: bool) {
        self.sprite(if hot { "widget/button_highlighted" } else { "widget/button" }, r);
        self.middle(text, r[0] + r[2] / 2, r[1] + r[3] / 2 - 4, WHITE);
    }
    fn shade(&mut self, [x, y, w, h]: Rect, top: u32, bottom: u32) {
        self.paint(GuiDraw::FillGradient { x0: x, y0: y, x1: x + w, y1: y + h, top, bottom });
    }
    /// The edge of a hole in the panel, as slots have it.
    fn sunk(&mut self, r: Rect) {
        self.slot(r);
    }
    fn over(&mut self, r: Rect, color: u32) {
        self.fill(r, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_go_there_and_back() {
        for c in [[1.0, 0.0, 0.0], [0.2, 0.6, 0.4], [0.1, 0.2, 0.9], [0.5, 0.5, 0.5], [0.9, 0.1, 0.8]] {
            let back = rgb(hsb(c));
            assert!((0..3).all(|i| (back[i] - c[i]).abs() < 1e-3), "{c:?} {back:?}");
        }
        assert_eq!(from_hex(&hex([1.0, 0.5, 0.0])).map(hex), Some("FF8000".into()));
        assert_eq!(from_hex("12"), None);
    }
    #[test]
    fn white_is_white_in_oklab() {
        let w = oklab([1.0; 3]);
        assert!((w[0] - 1.0).abs() < 1e-3 && w[1].abs() < 1e-3 && w[2].abs() < 1e-3, "{w:?}");
    }
    #[test]
    fn a_gradient_fills_only_between_its_ends() {
        let mut k = [None; 9];
        (k[1], k[5]) = (Some([0.0; 3]), Some([1.0; 3]));
        let g = between(k);
        assert_eq!((g[0], g[6]), (None, None));
        assert_eq!(g[3], Some([0.5; 3]));
        assert_eq!(g[5], Some([1.0; 3]));
    }
}

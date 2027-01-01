// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's looks: their skin, the width of its arms and the way they move.
use crate::{
    config, face,
    kit::{self, Rect},
    lang::{game, tr, trf},
    skins::{self, Choice, Face, Kind},
    styles::{self, Show},
    ui::{BODY, Button, ERROR, Go, MUTED, OK, Page, Ui, View, WHITE, approach, faded, half, soft},
};
use std::sync::atomic::{AtomicU32, Ordering};

pub const MARGIN: f32 = 8.0;
pub const PAD: f32 = 15.0;
const PANE_TOP: f32 = 60.0;
const LINE: f32 = 10.0;
/// Where a row's words begin, beside its icon.
pub const ICON_TEXT: f32 = 29.0;
pub const SELECTED: u32 = 0xFF4C_9A5C;
pub const YELLOW: u32 = 0xFFFF_D866;
const NO_FACE: u32 = 0xFF3A_4150;
const ARMS: [&str; 3] = ["auto", "wide", "slim"];
/// Degrees the player turns for each pixel the mouse is dragged.
const TURN: f32 = 1.8;

/// How far the player is still to be turned, as the page was dragged.
static SPIN: AtomicU32 = AtomicU32::new(0);

pub fn take_spin() -> f32 {
    f32::from_bits(SPIN.swap(0, Ordering::Relaxed))
}

pub fn page() -> Box<dyn Page> {
    Box::<Appearance>::default()
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Hub,
    Skin,
    Arms,
    Anim,
}

impl Section {
    fn title(self) -> String {
        tr(match self {
            Self::Hub => "appearance.title",
            Self::Skin => "appearance.card.skin",
            Self::Arms => "appearance.card.arms",
            Self::Anim => "appearance.card.anim",
        })
    }
}

#[derive(Default)]
struct Appearance {
    section: Section,
    /// Where it goes once the pane has faded.
    pending: Option<Section>,
    leaving: bool,
    /// Whether it leaves for the face editor.
    to_face: bool,
    /// How far the page, its panel and the panel's contents have come up, from 0 to 1.
    shown: f32,
    open: f32,
    pane: f32,
    scroll: Scroll,
    name: String,
    /// The style the mouse is on.
    over: Option<&'static str>,
}

/// The pane's contents as they are laid down, one below the other.
pub struct Pane {
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub alpha: f32,
    pub live: bool,
}

/// How far a pane has scrolled.
#[derive(Default)]
pub struct Scroll {
    at: f32,
    goal: f32,
    /// How tall the pane's contents were.
    tall: f32,
}

impl Scroll {
    /// Draws a pane in `area`, with a bar beside it when it is longer.
    pub fn show<T>(&mut self, ui: &mut Ui<'_>, area @ [x, top, w, h]: Rect, alpha: f32, live: bool, draw: impl FnOnce(&mut Ui<'_>, &mut Pane) -> T) -> T {
        let most = (self.tall - h).max(0.0);
        self.goal = (self.goal - ui.scrolled(area) * 18.0).clamp(0.0, most);
        self.at += (self.goal - self.at) * (1.0 - (-ui.dt * 16.0).exp());
        if (self.goal - self.at).abs() < 0.05 {
            self.at = self.goal;
        }
        let start = top - self.at.round();
        let mut pane = Pane { x, w, y: start, alpha, live };
        ui.focused = None;
        ui.clip_list(area);
        let out = draw(ui, &mut pane);
        ui.end_clip();
        self.tall = pane.y - start;
        if let Some([_, y, _, tall]) = ui.focused {
            if y < top {
                self.goal -= top - y + 4.0;
            } else if y + tall > top + h {
                self.goal += y + tall - top - h + 4.0;
            }
        }
        if alpha > 0.05 {
            ui.scrollbar([x + w + 2.0, top, h], self.at, h, self.tall);
        }
        out
    }
}

impl Pane {
    fn heading(&mut self, ui: &mut Ui<'_>, text: &str) {
        self.words(ui, text, WHITE, 1);
        self.y += 3.0;
    }

    pub fn words(&mut self, ui: &mut Ui<'_>, text: &str, color: u32, most: usize) {
        for line in lines(ui, text, self.w, most) {
            write(ui, &line, [self.x, self.y], color, self.alpha);
            self.y += LINE;
        }
    }

    pub fn button(&self, ui: &mut Ui<'_>, button: Button) -> bool {
        ui.button(&button.alpha(self.alpha))
    }

    /// A row with nothing in it yet, marked when it is the one worn; whether it was pressed.
    pub fn row(&self, ui: &mut Ui<'_>, rect: Rect, on: bool) -> bool {
        let pressed = self.button(ui, Button::new(rect, "").active(self.live));
        if on {
            ui.fill([rect[0], rect[1], 2.0, rect[3]], faded(SELECTED, self.alpha));
        }
        pressed
    }

    fn icon_row(&self, ui: &mut Ui<'_>, tall: f32, icon: &str, label: &str, on: bool) -> bool {
        let rect = [self.x, self.y, self.w, tall];
        let pressed = self.row(ui, rect, on);
        ui.icon(icon, [self.x + 7.0, self.y + half(tall - 16.0)], 16.0, self.alpha);
        let label = ui.cut(label, self.w - ICON_TEXT - 6.0, "...");
        write(ui, &label, [self.x + ICON_TEXT, self.y + half(tall - 8.0)], if on { WHITE } else { BODY }, self.alpha);
        pressed
    }
}

pub fn write(ui: &mut Ui<'_>, text: &str, at: [f32; 2], color: u32, alpha: f32) {
    // The game takes an almost clear colour for a solid one.
    if alpha > 0.04 {
        ui.text(text, at, faded(color, alpha));
    }
}

fn lines(ui: &Ui<'_>, text: &str, width: f32, most: usize) -> Vec<String> {
    let mut lines = ui.split(text, width);
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(ui.cut(&rest, width, "..."));
    }
    lines
}

fn draw_face(ui: &mut Ui<'_>, face: Option<Face>, [x, y]: [f32; 2], alpha: f32) {
    let Some(face) = face else { return ui.fill([x, y, 16.0, 16.0], faded(NO_FACE, alpha)) };
    for (i, color) in face.into_iter().enumerate() {
        ui.fill([x + (i % 8 * 2) as f32, y + (i / 8 * 2) as f32, 2.0, 2.0], faded(color, alpha));
    }
}

fn arms_line() -> String {
    let name = |arms: &str| tr(&format!("appearance.arms.{arms}"));
    match skins::arms() {
        "auto" => trf("appearance.arms.auto_now", &[&name(if skins::has_slim_arms() { "slim" } else { "wide" })]),
        arms => name(arms),
    }
}

fn skin_line() -> String {
    let worn = skins::current();
    let name = if worn.kind == Kind::Own { tr("skin.current_own") } else { worn.name() };
    trf("skin.current", &[&name])
}

fn history_label(choice: &Choice) -> String {
    if choice.account {
        return trf("skin.backup_label", &[&choice.label]);
    }
    let kind = tr(if choice.kind == Kind::Player { "skin.kind_player" } else { "skin.kind_file" });
    format!("{kind}: {}", choice.label)
}

impl Page for Appearance {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        self.step(ui.dt);
        if self.leaving && self.shown <= 0.0 {
            if std::mem::take(&mut self.to_face) {
                self.leaving = false;
                return Go::Open(face::page::page());
            }
            return Go::Back;
        }
        let turned = std::mem::take(&mut ui.input().turned);
        SPIN.store((f32::from_bits(SPIN.load(Ordering::Relaxed)) + turned * TURN).to_bits(), Ordering::Relaxed);
        let dropped = std::mem::take(&mut ui.input().dropped);
        let is_png = |path: &std::path::PathBuf| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if let Some(path) = dropped.into_iter().find(is_png) {
            skins::load_file(path);
            self.go(Section::Skin);
        }
        let open = soft(self.open);
        self.hub(ui, (1.0 - open) * self.shown);
        if open > 0.01 {
            return self.panel(ui, open);
        }
        Go::Stay
    }

    fn view(&self) -> View {
        if self.goal() == Section::Hub { View::Center } else { View::Side }
    }

    fn escape(&mut self) -> Go {
        if self.goal() == Section::Hub { self.leaving = true } else { self.go(Section::Hub) }
        Go::Stay
    }

    fn closed(&mut self, _: &dyn mod_api::ClientHost) {
        SPIN.store(0, Ordering::Relaxed);
    }
}

impl Appearance {
    fn goal(&self) -> Section {
        self.pending.unwrap_or(self.section)
    }

    fn go(&mut self, to: Section) {
        if to != self.goal() && !self.leaving {
            self.pending = Some(to);
        }
    }

    fn is_live(&self) -> bool {
        self.pending.is_none() && !self.leaving
    }

    fn step(&mut self, dt: f32) {
        self.shown = approach(self.shown, if self.leaving { 0.0 } else { 1.0 }, dt / if self.leaving { 0.18 } else { 0.3 });
        self.open = approach(self.open, if self.goal() == Section::Hub { 0.0 } else { 1.0 }, dt / 0.4);
        let Some(next) = self.pending else {
            self.pane = if self.section == Section::Hub { 0.0 } else { approach(self.pane, 1.0, dt / 0.2) };
            return;
        };
        self.pane = approach(self.pane, 0.0, dt / 0.12);
        if self.pane <= 0.0 {
            self.show_worn();
            (self.section, self.pending) = (next, None);
            self.scroll = Scroll::default();
        }
    }

    /// Ends the look at another style.
    fn show_worn(&mut self) {
        if self.over.take().is_some() {
            styles::show(Show::Style(styles::worn().to_owned()));
        }
    }

    fn hub(&mut self, ui: &mut Ui<'_>, alpha: f32) {
        if alpha <= 0.02 {
            return;
        }
        let (w, h) = (ui.w, ui.h);
        let title = tr("appearance.title");
        let left = half(w - ui.width(&title));
        write(ui, &title, [left, 14.0], WHITE, alpha);
        let live = self.is_live() && self.section == Section::Hub && self.open < 0.35;
        let zone = (w * 0.3).round().clamp(96.0, 300.0);
        let wide = (half(w - zone) - 2.0 * MARGIN).clamp(92.0, 170.0);
        let (tall, middle, right) = (36.0, half(h), w - MARGIN - wide);
        let style = styles::worn();
        let cards = [
            (Some(Section::Skin), [MARGIN, middle - tall - 6.0], "skin".to_owned(), skin_line()),
            (None, [MARGIN, middle + 6.0], "face".to_owned(), tr("appearance.card.face.line")),
            (Some(Section::Arms), [right, middle - tall - 6.0], format!("arms_{}", skins::arms()), arms_line()),
            (Some(Section::Anim), [right, middle + 6.0], format!("style_{style}"), styles::name(style)),
        ];
        for (section, [x, y], icon, line) in cards {
            if ui.button(&Button::new([x, y, wide, tall], "").active(live).alpha(alpha)) {
                match section {
                    Some(section) => self.go(section),
                    None => (self.leaving, self.to_face) = (true, true),
                }
            }
            ui.icon(&icon, [x + 7.0, y + 10.0], 16.0, alpha);
            let room = wide - ICON_TEXT - 16.0;
            let title = section.map_or_else(|| tr("appearance.card.face"), Section::title);
            let (title, line) = (ui.cut(&title, room, "..."), ui.cut(&line, room, "..."));
            write(ui, &title, [x + ICON_TEXT, y + 7.0], WHITE, alpha);
            write(ui, &line, [x + ICON_TEXT, y + 20.0], MUTED, alpha);
            write(ui, ">", [x + wide - 12.0, y + 14.0], MUTED, alpha);
        }
        let done = game("gui.done");
        let wide = (ui.width(&done) + 40.0).clamp(96.0, 160.0);
        let button = Button::new([half(w - wide), h - 30.0, wide, 20.0], done).active(live).alpha(alpha);
        self.leaving |= ui.button(&button);
    }

    fn panel(&mut self, ui: &mut Ui<'_>, open: f32) -> Go {
        let wide = (ui.w * 0.46).round().clamp(182.0, 256.0);
        let x = MARGIN - ((1.0 - open) * (wide + 16.0)).round();
        let tall = ui.h - 2.0 * MARGIN;
        let alpha = open * self.shown;
        for (rect, color) in kit::card([x, MARGIN, wide, tall]) {
            ui.fill(rect, faded(color, alpha));
        }
        let (left, inner) = (x + PAD, wide - 2.0 * PAD);
        let fade = alpha * soft(self.pane);
        let title = ui.cut(&self.section.title(), inner, "...");
        write(ui, &title, [left, MARGIN + 37.0], WHITE, fade);
        ui.fill([left, MARGIN + 49.0, inner, 1.0], faded(0x40FF_FFFF, fade));
        let live = self.is_live() && self.section != Section::Hub;
        let back = game("gui.back");
        let room = (ui.width(&back) + 32.0).min(inner);
        let button = Button::new([left - 6.0, MARGIN + 11.0, room, 18.0], back).icon("back").quiet().active(live).alpha(alpha);
        if ui.button(&button) {
            self.go(Section::Hub);
        }
        let area = [left, MARGIN + PANE_TOP, inner, (tall - PAD - PANE_TOP).max(1.0)];
        self.contents(ui, area, fade, live)
    }

    fn contents(&mut self, ui: &mut Ui<'_>, area: Rect, alpha: f32, live: bool) -> Go {
        let mut scroll = std::mem::take(&mut self.scroll);
        let go = scroll.show(ui, area, alpha, live, |ui, pane| match self.section {
            Section::Hub => Go::Stay,
            Section::Skin => self.skin(ui, pane),
            Section::Arms => self.arms(ui, pane),
            Section::Anim => self.styles(ui, pane),
        });
        self.scroll = scroll;
        go
    }

    fn skin(&mut self, ui: &mut Ui<'_>, pane: &mut Pane) -> Go {
        let (x, w, live) = (pane.x, pane.w, pane.live);
        let offline = skins::is_offline();
        pane.heading(ui, &tr("appearance.menu_skin"));
        if offline {
            pane.words(ui, &tr("appearance.menu_skin.hint"), YELLOW, 2);
            pane.y += 4.0;
        }
        if pane.row(ui, [x, pane.y, w, 24.0], skins::current().kind == Kind::Own) {
            skins::use_own();
        }
        draw_face(ui, skins::own_face(), [x + 4.0, pane.y + 4.0], pane.alpha);
        let label = ui.cut(&tr(if offline { "skin.use_own" } else { "appearance.my_account_skin" }), w - 28.0, "...");
        write(ui, &label, [x + 24.0, pane.y + 8.0], WHITE, pane.alpha);
        pane.y += 28.0;

        let choose = Button::new([x, pane.y, w, 20.0], tr("skin.pick_file")).icon("image");
        if pane.button(ui, choose.active(live && !crate::files::is_choosing())) {
            skins::choose_file();
        }
        pane.y += 26.0;

        let find = tr("skin.find");
        let wide = (ui.width(&find) + 36.0).max(40.0);
        let can_find = live && !skins::is_searching() && !self.name.trim().is_empty();
        let field = [x + 1.0, pane.y + 1.0, w - wide - 5.0, 18.0];
        let entered = ui.field(field, &tr("skin.player_name"), &mut self.name, 16, pane.alpha);
        let button = Button::new([x + w - wide, pane.y, wide, 20.0], find).icon("search").active(can_find);
        if pane.button(ui, button) || entered && can_find {
            skins::load_player(&self.name);
        }
        pane.y += 24.0;

        let status = skins::status();
        let below = pane.y + 2.0 * LINE + 8.0;
        pane.words(ui, &status.text, if status.is_error { ERROR } else { OK }, 2);
        pane.y = below;

        let mut go = Go::Stay;
        pane.heading(ui, &tr("appearance.account"));
        let hint = if offline { tr("port.sign_in") } else { tr("appearance.account.hint") };
        pane.words(ui, &hint, MUTED, 3);
        pane.y += 4.0;
        let button = Button::new([x, pane.y, w, 20.0], tr("skin.apply")).icon("upload").primary(true);
        if pane.button(ui, button.active(live && skins::can_apply())) {
            go = Go::Open(Confirm::page(Ask::Apply(skins::current())));
        }
        pane.y += 32.0;

        pane.heading(ui, &tr("appearance.history"));
        let history = skins::history();
        if history.is_empty() {
            pane.words(ui, &tr("appearance.history.empty"), MUTED, 3);
        }
        let worn = skins::current();
        for choice in history {
            if let Go::Open(page) = history_row(ui, pane, &choice, choice.is_same(&worn), offline) {
                go = Go::Open(page);
            }
        }
        pane.y += 4.0;
        go
    }

    fn arms(&mut self, ui: &mut Ui<'_>, pane: &mut Pane) -> Go {
        for arms in ARMS {
            let label = tr(&format!("appearance.arms.{}", if arms == "auto" { arms.to_owned() } else { format!("{arms}_long") }));
            if pane.icon_row(ui, 24.0, &format!("arms_{arms}"), &label, skins::arms() == arms) {
                config::change(ui.host, |c| c.arms = arms.to_owned());
            }
            pane.y += 28.0;
        }
        Go::Stay
    }

    fn styles(&mut self, ui: &mut Ui<'_>, pane: &mut Pane) -> Go {
        let mut over = None;
        for id in styles::ALL {
            let rect = [pane.x, pane.y, pane.w, 22.0];
            if pane.icon_row(ui, 22.0, &format!("style_{id}"), &styles::name(id), styles::worn() == id) {
                config::change(ui.host, |c| c.animation_style = id.to_owned());
            }
            if pane.live && ui.over(rect) {
                over = Some(id);
            }
            pane.y += 25.0;
        }
        if over.is_some() && over != self.over {
            self.over = over;
            styles::show(Show::Style(over.unwrap_or_default().to_owned()));
        } else if ui.mouse[0] > pane.x + pane.w + PAD {
            self.show_worn();
        }
        Go::Stay
    }
}

fn history_row(ui: &mut Ui<'_>, pane: &mut Pane, choice: &Choice, on: bool, offline: bool) -> Go {
    const TALL: f32 = 26.0;
    const BIN: f32 = 18.0;
    let (x, y, w) = (pane.x, pane.y, pane.w);
    pane.y += TALL + 4.0;
    let back = tr("appearance.put_back");
    let again = if choice.account && !offline { ui.width(&back) + 32.0 } else { 0.0 };
    let row = w - BIN - 2.0 - if again > 0.0 { again + 2.0 } else { 0.0 };
    if pane.row(ui, [x, y, row, TALL], on) {
        skins::select(choice);
    }
    draw_face(ui, skins::face_of(choice), [x + 4.0, y + 5.0], pane.alpha);
    let lines = lines(ui, &history_label(choice), row - 28.0, 2);
    let top = y + half(TALL - lines.len() as f32 * LINE) + 1.0;
    for (i, line) in lines.iter().enumerate() {
        write(ui, line, [x + 24.0, top + i as f32 * LINE], WHITE, pane.alpha);
    }
    let mut go = Go::Stay;
    if again > 0.0 {
        let button = Button::new([x + row + 2.0, y, again, TALL], back).icon("upload").tip(tr("appearance.put_back.tip"));
        if pane.button(ui, button.active(pane.live)) {
            go = Go::Open(Confirm::page(Ask::Restore(choice.clone())));
        }
    }
    let button = Button::new([x + w - BIN, y, BIN, TALL], "").icon("trash").tip(tr("appearance.remove.tip"));
    if pane.button(ui, button.active(pane.live)) {
        // A copy of the account's skin may be the only one.
        if choice.account {
            go = Go::Open(Confirm::page(Ask::Remove(choice.clone())));
        } else {
            skins::remove(choice);
        }
    }
    go
}

enum Ask {
    Apply(Choice),
    Restore(Choice),
    Remove(Choice),
}

/// Asks before something others see, or that can't be undone.
struct Confirm(Ask);

impl Confirm {
    fn page(ask: Ask) -> Box<dyn Page> {
        Box::new(Self(ask))
    }

    fn act(&self) {
        match &self.0 {
            Ask::Apply(choice) => skins::apply(choice.clone()),
            Ask::Restore(choice) => {
                skins::select(choice);
                skins::apply(choice.clone());
            }
            Ask::Remove(choice) => skins::remove(choice),
        }
    }
}

impl Page for Confirm {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let account = || format!("{}\n\n{}", tr("skin.confirm_body"), tr("appearance.account.saved"));
        let (title, body, yes) = match self.0 {
            Ask::Apply(_) => (tr("skin.confirm_title"), account(), tr("skin.confirm_yes")),
            Ask::Restore(_) => (tr("appearance.restore_title"), account(), tr("skin.confirm_yes")),
            Ask::Remove(_) => (tr("appearance.remove_title"), tr("appearance.remove_body"), tr("appearance.remove_yes")),
        };
        let wide = (ui.w - 2.0 * MARGIN).min(260.0);
        let inner = wide - 2.0 * PAD;
        let (title, body) = (ui.split(&title, inner), ui.split(&body, inner));
        let words = (title.len() + body.len()) as f32 * LINE;
        let tall = words + 2.0 * PAD + 38.0;
        let (x, y) = (half(ui.w - wide), half(ui.h - tall));
        ui.card([x, y, wide, tall]);
        let middle = x + half(wide);
        let mut at = y + PAD;
        for (lines, color) in [(&title, WHITE), (&body, BODY)] {
            for line in lines {
                ui.centered(line, [middle, at], color);
                at += LINE;
            }
            at += 8.0;
        }
        let each = half(inner - 4.0);
        let is_yes = ui.button(&Button::new([x + PAD, y + tall - PAD - 20.0, each, 20.0], yes).primary(!matches!(self.0, Ask::Remove(_))));
        let is_no = ui.button(&Button::new([x + PAD + each + 4.0, y + tall - PAD - 20.0, each, 20.0], game("gui.cancel")));
        if is_yes {
            self.act();
        }
        if is_yes || is_no { Go::Back } else { Go::Stay }
    }

    fn view(&self) -> View {
        View::Side
    }
}

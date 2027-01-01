// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The mod's settings, the scene picker and the wallpaper picker, drawn over the game's options.
use crate::{
    config::{self, Config},
    files::{self, Ask},
    kit::Rect,
    lang::{game, tr, trf},
    tips,
    ui::{self, BODY, Button, ERROR, Go, MUTED, Page, Ui, WHITE, half},
    wallpaper::{self, own},
};
use mod_api::{DrawContext, Text};

pub const SCENES: [&str; 4] = ["room", "snowy_glade", "campfire_night", "northern_lights"];

/// The picture a wallpaper's tile shows.
pub fn thumbnail(id: &str) -> String {
    format!("dreamsmenu:wallpaper_{id}")
}

/// Where the game's options have the button that opens the settings; Done moves to its right.
pub fn entry([w, h]: [f32; 2]) -> Rect {
    [(w / 2.0).floor() - 155.0, h - 27.0, 150.0, 20.0]
}

pub fn draw_entry(draw: &mut dyn DrawContext, size: [f32; 2], mouse: [f32; 2]) {
    let rect = entry(size);
    drop(draw.widget_button(rect, &Text::literal(tr("settings.button")), true, ui::inside(rect, mouse)));
}

/// The scene's name on the screen, `auto`'s for any other.
pub fn scene_name(id: &str) -> String {
    tr(&format!("scene.{}", if SCENES.contains(&id) { id } else { "auto" }))
}

fn on_off(on: bool) -> String {
    tr(if on { "settings.on" } else { "settings.off" })
}

/// The settings, with one of their tabs open.
#[derive(Default)]
pub struct Settings {
    tab: usize,
    scroll: usize,
    /// A tip opened them, so there is no other screen to go back to.
    from_tip: bool,
}

pub const SOUND: usize = 3;
pub const CUTSCENES: usize = 2;

type Change = fn(&mut Config);

enum Does {
    Open(fn() -> Box<dyn Page>),
    Change(Change),
    Volume,
}

struct Row {
    icon: String,
    label: String,
    does: Does,
}

fn row(icon: &str, label: String, does: Does) -> Row {
    Row { icon: icon.to_owned(), label, does }
}

fn toggle(icon: &str, key: &str, on: bool, change: Change) -> Row {
    row(icon, trf(&format!("settings.{key}"), &[&on_off(on)]), Does::Change(change))
}

/// Where the player is after a world: among the planets or on the title.
fn exit_to(worlds: bool) -> Row {
    let (icon, place) = if worlds { ("planet", "worlds") } else { ("home", "title") };
    let label = trf("settings.cutscene.exit_to", &[&tr(&format!("settings.cutscene.exit_to.{place}"))]);
    let switch: Change = |c| {
        let next = if c.exit_to == "worlds" { "title" } else { "worlds" };
        next.clone_into(&mut c.exit_to);
    };
    row(icon, label, Does::Change(switch))
}

const TABS: [(&str, &str); 5] =
    [("scene", "scene"), ("player", "face"), ("cutscenes", "clapper"), ("sound", "speaker"), ("buttons", "kit")];

fn rows(tab: usize, in_world: bool) -> Vec<Row> {
    let c = config::get();
    match tab {
        0 => vec![
            row("scene", trf("settings.scene.pick", &[&scene_name(&c.scene)]), Does::Open(|| Box::new(Scenes))),
            row(
                "monitor",
                trf("settings.scene.wallpaper", &[&wallpaper::name(wallpaper::current())]),
                Does::Open(|| Box::<Wallpapers>::default()),
            ),
            toggle("pack", "scene.packs", c.resource_packs, |c| c.resource_packs = !c.resource_packs),
            row(
                "planet",
                format!("{}: {}", tr("space.planets"), on_off(c.space_menus)),
                Does::Change(|c| c.space_menus = !c.space_menus),
            ),
        ],
        1 => {
            let mut rows = Vec::new();
            if !in_world {
                rows.push(row("skin", tr("settings.player.appearance"), Does::Open(crate::skin::page)));
            }
            let style = if c.animation_style.is_empty() { "classic" } else { &c.animation_style };
            rows.push(row(
                &format!("style_{style}"),
                trf("settings.player.style", &[&tr(&format!("style.{style}"))]),
                Does::Open(crate::styles::page),
            ));
            rows.push(toggle("face", "player.face", c.face_animations, |c| c.face_animations = !c.face_animations));
            rows
        }
        2 => vec![
            toggle("arrive", "cutscene.arrival", c.arrival_cutscene, |c| c.arrival_cutscene = !c.arrival_cutscene),
            toggle("leave", "cutscene.exit", c.exit_cutscene, |c| c.exit_cutscene = !c.exit_cutscene),
            exit_to(c.exit_to == "worlds"),
            toggle("bulb", "tips", c.tips, |c| c.tips = !c.tips),
        ],
        3 => vec![
            toggle(if c.music { "music" } else { "speaker_muted" }, "sound.music", c.music, |c| c.music = !c.music),
            row("speaker", trf("settings.sound.volume", &[&(c.music_volume * 100.0).round()]), Does::Volume),
            row("music", tr("settings.sound.picker"), Does::Open(crate::music::page)),
            toggle("campfire", "sound.ambience", c.ambience, |c| c.ambience = !c.ambience),
        ],
        _ => vec![row(
            "kit",
            trf("kit.design", &[&tr(if c.kit_buttons { "kit.design.dreams" } else { "kit.design.vanilla" })]),
            Does::Change(|c| c.kit_buttons = !c.kit_buttons),
        )],
    }
}

impl Settings {
    pub fn at(tab: usize) -> Self {
        Self { tab, ..Self::default() }
    }
    pub fn from_tip(tab: usize) -> Self {
        Self { from_tip: true, ..Self::at(tab) }
    }
}

impl Page for Settings {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let (w, h) = (ui.w, ui.h);
        ui.title(&tr("settings.title"), [half(w), 14.0]);
        let tabs = TABS.map(|(id, icon)| (tr(&format!("settings.tab.{id}")), icon));
        let widths = tabs.each_ref().map(|(name, _)| ui.width(name) + 34.0);
        let (mut y, mut start) = (30.0, 0);
        while start < tabs.len() {
            let (mut end, mut total) = (start, 0.0);
            while end < tabs.len() && (end == start || total + widths[end] + 4.0 <= w - 16.0) {
                total += widths[end] + 4.0;
                end += 1;
            }
            let mut x = half(w) - half(total - 4.0);
            for i in start..end {
                let tab = Button::new([x, y, widths[i], 20.0], &tabs[i].0).icon(tabs[i].1).primary(i == self.tab);
                if ui.button(&tab) {
                    (self.tab, self.scroll) = (i, 0);
                }
                x += widths[i] + 4.0;
            }
            y += 22.0;
            start = end;
        }
        let wide = (w - 24.0).min(240.0);
        let top = y + 8.0;
        let rows = rows(self.tab, ui.host.local_player().is_some());
        let fit = (((h - 34.0 - top) / 24.0) as usize).max(1);
        let most = rows.len().saturating_sub(fit);
        let turned = ui.scrolled([0.0, 0.0, w, h]);
        if turned != 0.0 {
            self.scroll = if turned > 0.0 { self.scroll.saturating_sub(1) } else { self.scroll + 1 };
        }
        self.scroll = self.scroll.min(most);
        ui.scrollbar([half(w) + half(wide) + 4.0, top, fit as f32 * 24.0 - 4.0], self.scroll as f32, fit as f32, rows.len() as f32);
        let left = half(w) - half(wide);
        let mut go = Go::Stay;
        let shown = rows.len();
        for (i, row) in rows.into_iter().skip(self.scroll).take(fit.min(shown)).enumerate() {
            let rect = [left, top + i as f32 * 24.0, wide, 20.0];
            if matches!(row.does, Does::Volume) {
                volume(ui, rect, &row.label);
            } else if ui.button(&Button::new(rect, row.label).icon(row.icon)) {
                match row.does {
                    Does::Open(page) => go = Go::Open(page()),
                    Does::Change(change) => config::change(ui.host, change),
                    Does::Volume => {}
                }
            }
        }
        if ui.button(&Button::new([half(w) - 100.0, h - 26.0, 200.0, 20.0], game("gui.done"))) {
            go = Go::Back;
        }
        go
    }
    fn closed(&mut self, host: &dyn mod_api::ClientHost) {
        config::save(host);
        if self.from_tip {
            tips::leave_options();
        }
    }
}

/// The slider of the music's volume.
pub fn volume(ui: &mut Ui<'_>, rect: Rect, label: &str) {
    if let Some(value) = ui.slider(rect, label, config::read(|c| c.music_volume)) {
        config::set(|c| c.music_volume = value);
    }
}

struct Scenes;

impl Page for Scenes {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let (w, h) = (ui.w, ui.h);
        ui.title(&tr("scene.title"), [half(w), 16.0]);
        let (ix, iy) = (10.0, h - 30.0);
        ui.fill([ix, iy + 1.0, 11.0, 11.0], 0xFF5A_6E92);
        ui.fill([ix + 1.0, iy, 9.0, 13.0], 0xFF5A_6E92);
        ui.text("i", [ix + 4.0, iy + 3.0], WHITE);
        ui.text(&tr("scene.auto_hint"), [ix + 17.0, iy + 3.0], 0xFF9A_A6BC);
        let chosen = config::read(|c| c.scene.clone());
        let rows = SCENES.len() as f32 + 1.0;
        let tall = |step: f32| rows * step + 48.0 - step;
        let (top, bottom) = (28.0, h - 34.0);
        let mut step = 24.0;
        while step > 20.0 && tall(step) > bottom - top {
            step -= 2.0;
        }
        let x = half(w) - 100.0;
        let mut y = top + half(bottom - top - tall(step)).max(0.0);
        for id in std::iter::once("auto").chain(SCENES) {
            let picked = if id == "auto" { !SCENES.contains(&chosen.as_str()) } else { chosen == id };
            let name = scene_name(id);
            let label = if picked { format!("✔ {name}") } else { name };
            let mut button = Button::new([x, y, 200.0, 20.0], label).primary(picked);
            if id == "auto" {
                button = button.aside(format!(" ({})", scene_name(SCENES[crate::own_scene()])));
            }
            if ui.button(&button) {
                config::change(ui.host, |c| c.scene = id.to_owned());
            }
            y += step;
        }
        if ui.button(&Button::new([x, y + 28.0 - step, 200.0, 20.0], game("gui.done"))) {
            return Go::Back;
        }
        Go::Stay
    }
}

/// The wallpapers and, last, the player's own picture.
#[derive(Default)]
struct Wallpapers;

fn choose_picture() {
    let ask = Ask { title: tr("wallpaper.dialog_title"), name: tr("wallpaper.dialog_filter"), endings: &own::KINDS };
    files::choose(ask, |picked| {
        if let Some(file) = picked {
            own::take(file);
        }
    });
}

/// The row of buttons at the bottom: their places, and where the space for the pictures ends.
fn picture_buttons([w, h]: [f32; 2], widths: [f32; 3]) -> ([Rect; 3], f32) {
    let [pick, remove, done] = widths;
    let whole = pick + remove + done + 8.0;
    if whole <= w - 16.0 {
        let (x, y) = (half(w - whole), h - 26.0);
        return ([[x, y, pick, 20.0], [x + pick + 4.0, y, remove, 20.0], [x + pick + remove + 8.0, y, done, 20.0]], y);
    }
    let (each, y) = (half(w - 20.0).min(150.0), h - 48.0);
    let (x, wide) = (half(w - 2.0 * each - 4.0), 2.0 * each + 4.0);
    ([[x, y, each, 20.0], [x + each + 4.0, y, each, 20.0], [half(w - wide), h - 26.0, wide, 20.0]], y)
}

impl Wallpapers {
    fn tile(ui: &mut Ui<'_>, id: &'static str, rect: Rect, picked: bool) {
        ui.card(rect);
        let [x, y, tw, _] = rect;
        let picture @ [px, py, pw, ph] = [x + 11.0, y + 11.0, tw - 22.0, ((tw - 22.0) * 9.0 / 16.0).floor()];
        let is_there = id != own::ID || own::picture().is_some();
        let whole = [0.0, 0.0, wallpaper::W as f32, wallpaper::H as f32];
        if !is_there || !ui.draw.sprite(&thumbnail(id), whole, picture, None) {
            ui.fill(picture, if is_there { 0xFF0B_0F30 } else { 0xFF10_141F });
        }
        if !is_there {
            let text = tr(if own::is_busy() { "wallpaper.loading_short" } else { "wallpaper.own_empty" });
            let lines = ui.split(&text, pw - 8.0);
            let top = py + half(ph - lines.len() as f32 * 9.0);
            for (i, line) in lines.iter().enumerate() {
                ui.title_in(line, [px + half(pw), top + i as f32 * 9.0], MUTED);
            }
        }
        let edge = match (picked, ui.over(rect)) {
            (true, _) => WHITE,
            (_, true) => 0xCCFF_FFFF,
            _ => 0x55FF_FFFF,
        };
        ui.outline([px - 1.0, py - 1.0, pw + 2.0, ph + 2.0], edge);
        if picked {
            ui.outline([px - 2.0, py - 2.0, pw + 4.0, ph + 4.0], 0x66FF_FFFF);
        }
        let name = wallpaper::name(id);
        let label = ui.cut(&if picked { format!("✔ {name}") } else { name }, pw, "...");
        ui.title_in(&label, [x + half(tw), py + ph + 6.0], if picked { WHITE } else { BODY });
        if ui.clicked(rect) {
            ui::click_sound(ui.host);
            if is_there {
                config::change(ui.host, |c| id.clone_into(&mut c.wallpaper));
            } else if !own::is_busy() {
                choose_picture();
            }
        }
    }

    /// What is done about the player's picture, or why it can't be used.
    fn status(ui: &mut Ui<'_>, y: f32) {
        let (text, color) = match own::error() {
            _ if own::is_busy() => (tr("wallpaper.loading"), MUTED),
            Some(lost) => (trf("wallpaper.error", &[&lost.text()]), ERROR),
            None => return,
        };
        for (i, line) in ui.split(&text, ui.w - 20.0).iter().take(2).enumerate() {
            ui.title_in(line, [half(ui.w), y + i as f32 * 9.0], color);
        }
    }
}

impl Page for Wallpapers {
    fn shows_wallpapers(&self) -> bool {
        true
    }
    /// A picture may have been chosen since the last click.
    fn closed(&mut self, host: &dyn mod_api::ClientHost) {
        config::save(host);
    }
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        own::look();
        let size @ [w, _] = [ui.w, ui.h];
        ui.title(&tr("wallpaper.title"), [half(w), 8.0]);
        let dropped = std::mem::take(&mut ui.input().dropped);
        if let Some(file) = dropped.into_iter().find(|file| own::is_picture(file)) {
            own::take(file);
        }
        let labels = [tr("wallpaper.pick"), tr("wallpaper.remove"), game("gui.done")];
        let widths = [(70.0, 38.0), (70.0, 38.0), (60.0, 18.0)];
        let widths = [0, 1, 2].map(|i| (ui.width(&labels[i]) + widths[i].1).max(widths[i].0));
        let (places, top) = picture_buttons(size, widths);
        let [pick, remove, done] = labels;
        let is_idle = !own::is_busy() && !files::is_choosing();
        let picked = wallpaper::current();
        let count = wallpaper::ALL.len() + 1;
        for (id, rect) in wallpaper::ALL.into_iter().chain([own::ID]).zip(tiles(count, w, top - 26.0)) {
            Self::tile(ui, id, rect, picked == id);
        }
        Self::status(ui, top - 22.0);
        if ui.button(&Button::new(places[0], pick).icon("image").primary(true).active(is_idle)) {
            choose_picture();
        }
        if ui.button(&Button::new(places[1], remove).icon("trash").active(is_idle && own::picture().is_some())) {
            own::remove();
            if picked == own::ID {
                config::change(ui.host, |c| wallpaper::ALL[0].clone_into(&mut c.wallpaper));
            }
        }
        if ui.button(&Button::new(places[2], done)) { Go::Back } else { Go::Stay }
    }
}

/// Places for `count` wallpapers between the title and `bottom`, as big as they fit.
fn tiles(count: usize, w: f32, bottom: f32) -> Vec<Rect> {
    let (top, wide, tall) = (22.0, w - 16.0, bottom - 22.0);
    let (mut thumb, mut across) = (0.0, 1);
    for cols in 1..=count {
        let (c, rows) = (cols as f32, count.div_ceil(cols) as f32);
        let by_width = ((wide - (c - 1.0) * 6.0) / c).floor() - 22.0;
        let row = ((tall - (rows - 1.0) * 6.0) / rows).floor();
        let fits = by_width.min(((row - 37.0) * 16.0 / 9.0).floor()).min(150.0);
        if fits > thumb {
            (thumb, across) = (fits, cols);
        }
    }
    let thumb = thumb.max(36.0);
    let (tw, th) = (thumb + 22.0, (thumb * 9.0 / 16.0).floor() + 36.0);
    let place = |n: usize, size: f32| n as f32 * size + (n as f32 - 1.0) * 6.0;
    let x0 = half(w - place(across, tw));
    let y0 = top + half(tall - place(count.div_ceil(across), th)).max(0.0);
    (0..count)
        .map(|i| [x0 + (i % across) as f32 * (tw + 6.0), y0 + (i / across) as f32 * (th + 6.0), tw, th])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpapers_fit_beside_each_other() {
        for size in [[427.0, 240.0], [320.0, 240.0], [640.0, 360.0], [213.0, 240.0]] {
            let (buttons, top) = picture_buttons(size, [130.0, 110.0, 60.0]);
            assert!(buttons.iter().all(|b| b[0] >= 8.0 && b[0] + b[2] <= size[0] - 8.0 && b[1] + b[3] <= size[1]));
            let tiles = tiles(6, size[0], top - 26.0);
            for (i, a) in tiles.iter().enumerate() {
                assert!(a[0] >= 8.0 && a[0] + a[2] <= size[0] - 8.0, "{size:?} {a:?}");
                assert!(a[1] >= 22.0 && a[1] + a[3] <= top - 26.0, "{size:?} {a:?}");
                for b in &tiles[..i] {
                    assert!(b[0] + b[2] <= a[0] || b[1] + b[3] <= a[1], "{size:?} {a:?} {b:?}");
                }
            }
        }
    }
}

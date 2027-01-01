// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What a flat world is made of, and the biome of a world with only one.
use super::{Ask, Biome, Frame, Layer, Preset, backed, done_or_back, matches, scroll::Scroll, title};
use crate::{
    lang::{fill, game, tr},
    ui::{BODY, Button, MUTED, Ui, WHITE, click_sound, faded, half},
};
use mod_api::Identifier;

const LAYER: f32 = 22.0;
const PRESET: f32 = 24.0;
const BIOME: f32 = 16.0;
/// The longest code the game takes.
const LONGEST_CODE: usize = 1230;
const LONGEST_SEARCH: usize = 48;

fn item(ui: &mut Ui<'_>, id: &str, [x, y]: [f32; 2], alpha: f32) {
    ui.fill([x, y, 18.0, 18.0], faded(0xFF20_2020, alpha));
    let key = Identifier::parse(id).ok().and_then(|id| ui.host.item_key(&id));
    if let Some(key) = key.filter(|_| alpha > 0.5) {
        ui.draw.item(key, [x + 1.0, y + 1.0], 16.0);
    }
}

#[derive(Default)]
pub struct Layers {
    chosen: Option<usize>,
    scroll: Scroll,
}

impl Layers {
    pub fn draw(&mut self, ui: &mut Ui<'_>, frame: Frame, layers: &[Layer], asks: &mut Vec<Ask>) {
        let (top, alpha) = (frame.top(), frame.alpha);
        title(ui, frame, &game("createWorld.customize.flat.title"));
        // After the last one was removed, the one over it is chosen.
        self.chosen = self.chosen.filter(|_| !layers.is_empty()).map(|i| i.min(layers.len() - 1));
        let [presets, remove] = frame.halves(top);
        if ui.button(&Button::new(presets, game("createWorld.customize.presets")).alpha(alpha)) {
            asks.push(Ask::OpenPresets);
        }
        let button = Button::new(remove, game("createWorld.customize.flat.removeLayer"));
        let removes = ui.button(&button.active(self.chosen.is_some()).alpha(alpha));
        let removes = removes || ui.key("delete").is_some() || ui.key("backspace").is_some();
        if let Some(i) = self.chosen.filter(|_| removes) {
            asks.push(Ask::RemoveLayer(i));
        }
        ui.text(&game("createWorld.customize.flat.tile"), [frame.left + 25.0, top + 26.0], faded(BODY, alpha));
        let height = game("createWorld.customize.flat.height");
        let x = frame.left + frame.inner - ui.width(&height) - 4.0;
        ui.text(&height, [x, top + 26.0], faded(BODY, alpha));
        for shown in self.scroll.rows(ui, frame.list(38.0), &vec![LAYER; layers.len()], alpha) {
            let [x, y, w, _] = shown.rect;
            let layer = &layers[shown.index];
            backed(ui, shown.rect, shown.hovered, self.chosen == Some(shown.index), alpha);
            item(ui, &layer.item, [x + 2.0, y + 2.0], alpha);
            let place = match shown.index {
                0 => ".top",
                i if i == layers.len() - 1 => ".bottom",
                _ => "",
            };
            let height = fill(&game(&format!("createWorld.customize.flat.layer{place}")), &[&layer.height]);
            let wide = ui.width(&height);
            let name = ui.cut(&layer.name, w - wide - 34.0, "...");
            ui.text(&name, [x + 25.0, y + 7.0], faded(WHITE, alpha));
            ui.text(&height, [x + w - wide - 4.0, y + 7.0], faded(MUTED, alpha));
            if ui.clicked(shown.rect) {
                click_sound(ui.host);
                self.chosen = Some(shown.index);
            }
        }
        ui.end_clip();
        if done_or_back(ui, frame, "gui.done", true, asks) {
            asks.push(Ask::Done);
        }
    }
}

#[derive(Default)]
pub struct Presets {
    chosen: Option<usize>,
    scroll: Scroll,
}

impl Presets {
    pub fn draw(&mut self, ui: &mut Ui<'_>, frame: Frame, presets: &[Preset], told: &str, asks: &mut Vec<Ask>) {
        let (top, left, alpha) = (frame.top(), frame.left, frame.alpha);
        title(ui, frame, &game("createWorld.customize.presets.title"));
        let share = ui.cut(&game("createWorld.customize.presets.share"), frame.inner, "...");
        ui.text(&share, [left, top], faded(BODY, alpha));
        let copy = tr("create.copy");
        let wide = (ui.width(&copy) + 10.0).max(36.0);
        let mut code = told.to_owned();
        ui.field([left, top + 12.0, frame.inner - wide - 4.0, 18.0], "", &mut code, LONGEST_CODE, alpha);
        if code != told {
            asks.push(Ask::Code(code.clone()));
        }
        if ui.button(&Button::new([left + frame.inner - wide, top + 12.0, wide, 18.0], copy).alpha(alpha)) {
            asks.push(Ask::Copy(code.clone()));
        }
        let list = ui.cut(&game("createWorld.customize.presets.list"), frame.inner, "...");
        ui.text(&list, [left, top + 33.0], faded(MUTED, alpha));
        for shown in self.scroll.rows(ui, frame.list(46.0), &vec![PRESET; presets.len()], alpha) {
            let [x, y, w, _] = shown.rect;
            let preset = &presets[shown.index];
            backed(ui, shown.rect, shown.hovered, self.chosen == Some(shown.index), alpha);
            item(ui, &preset.item, [x + 2.0, y + 2.0], alpha);
            let name = ui.cut(&preset.name, w - 30.0, "...");
            ui.text(&name, [x + 26.0, y + 8.0], faded(WHITE, alpha));
            if ui.clicked(shown.rect) {
                click_sound(ui.host);
                self.chosen = Some(shown.index);
                asks.push(Ask::Preset(shown.index));
            }
        }
        ui.end_clip();
        let usable = self.chosen.is_some() || code.chars().count() > 1;
        if done_or_back(ui, frame, "createWorld.customize.presets.select", usable, asks) {
            asks.push(Ask::Done);
        }
    }
}

#[derive(Default)]
pub struct Biomes {
    query: String,
    scroll: Scroll,
    /// The one chosen here, if it was another.
    chosen: Option<String>,
    /// The chosen one was brought into view.
    revealed: bool,
}

impl Biomes {
    pub fn draw(&mut self, ui: &mut Ui<'_>, frame: Frame, biomes: &[Biome], told: &str, asks: &mut Vec<Ask>) {
        let alpha = frame.alpha;
        title(ui, frame, &game("createWorld.customize.buffet.title"));
        let search = [frame.left, frame.top(), frame.inner, 18.0];
        ui.field(search, &tr("create.search_biomes"), &mut self.query, LONGEST_SEARCH, alpha);
        let is_found = |b: &Biome| matches(&format!("{} {}", b.name, b.id), &self.query);
        let found: Vec<_> = biomes.iter().enumerate().filter(|(_, b)| is_found(b)).collect();
        let area = frame.list(24.0);
        let heights = vec![BIOME; found.len()];
        if !std::mem::replace(&mut self.revealed, true)
            && let Some(row) = found.iter().position(|(_, b)| b.id == told)
        {
            self.scroll.reveal(row, &heights, area[3]);
        }
        if found.is_empty() {
            ui.text(&tr("create.no_biomes"), [area[0] + 4.0, area[1] + 6.0], faded(MUTED, alpha));
        }
        for shown in self.scroll.rows(ui, area, &heights, alpha) {
            let [x, y, w, _] = shown.rect;
            let biome = found[shown.index].1;
            let on = biome.id == self.chosen.as_deref().unwrap_or(told);
            backed(ui, shown.rect, shown.hovered, on, alpha);
            let wide = ui.width(&biome.id).min(half(w));
            let name = ui.cut(&biome.name, w - wide - 14.0, "...");
            ui.text(&name, [x + 4.0, y + 4.0], faded(if on { WHITE } else { BODY }, alpha));
            if shown.hovered || on {
                let id = ui.cut(&biome.id, wide, "...");
                ui.text(&id, [x + w - wide - 4.0, y + 4.0], faded(MUTED, alpha));
            }
            if shown.hovered {
                ui.tip(&*biome.id);
            }
            if ui.clicked(shown.rect) {
                click_sound(ui.host);
                self.chosen = Some(biome.id.clone());
            }
        }
        ui.end_clip();
        let chosen = self.chosen.as_deref().unwrap_or(told);
        let place = biomes.iter().position(|b| b.id == chosen);
        if done_or_back(ui, frame, "gui.done", place.is_some(), asks) {
            asks.extend(place.map(Ask::Biome));
        }
    }
}

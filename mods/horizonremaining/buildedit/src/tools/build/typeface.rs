//! Choosing a font: a list that shows the user's own words in each of them.
use super::fonts::{self, Kind};
use super::letters::{Style, letters};
use crate::editor::form::Hint;
use crate::editor::{config, form, theme};
use egui::{Align2, Color32, ColorImage, Rect, Sense, TextureHandle, Ui, pos2, vec2};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// The list, and an entry of it.
const WIDE: f32 = 316.0;
const HIGH: f32 = 46.0;
const LIST: f32 = 276.0;
/// A picture in pixels, and how high its capital letters are.
const PICTURE: [usize; 2] = [580, 56];
const CAPITAL: f64 = 32.0;
/// Fonts read at once.
const AT_ONCE: usize = 3;
/// Letters of the words that are shown.
const LETTERS: usize = 16;

type Made = Vec<(String, Option<ColorImage>)>;
/// The words in each font that was looked at, painted aside.
#[derive(Default)]
struct Pictures {
    words: String,
    asked: HashSet<String>,
    made: Arc<Mutex<Made>>,
    under_way: usize,
    ready: HashMap<String, Option<TextureHandle>>,
}
impl Pictures {
    fn show(&mut self, words: &str) {
        if self.words != words {
            *self = Self { words: words.into(), ..Default::default() };
        }
    }
    fn take(&mut self, ctx: &egui::Context) {
        let made = std::mem::take(&mut *self.made.lock().unwrap_or_else(|e| e.into_inner()));
        for (font, image) in made {
            self.under_way = self.under_way.saturating_sub(1);
            let texture = image.map(|i| ctx.load_texture(format!("font {font}"), i, egui::TextureOptions::LINEAR));
            self.ready.insert(font, texture);
        }
    }
    /// None as long as it is not there; `Some(None)` if the font cannot write the words.
    fn of(&mut self, font: &str) -> Option<Option<egui::TextureId>> {
        if let Some(p) = self.ready.get(font) {
            return Some(p.as_ref().map(TextureHandle::id));
        }
        if self.under_way < AT_ONCE && self.asked.insert(font.to_owned()) {
            self.under_way += 1;
            let (font, words, made) = (font.to_owned(), self.words.clone(), self.made.clone());
            std::thread::spawn(move || {
                let image = std::panic::catch_unwind(|| picture(&font, &words)).ok().flatten();
                made.lock().unwrap_or_else(|e| e.into_inner()).push((font, image));
            });
        }
        None
    }
}
/// The words in white on nothing, their middle in the middle of the height.
fn picture(font: &str, words: &str) -> Option<ColorImage> {
    let style = Style { size: 24.0, tiny: font == fonts::TINY, ..Default::default() };
    let l = if fonts::own(font) { letters(None, words, &style) } else {
        let (data, i) = fonts::data(font).ok()?;
        letters(Some((&data, i)), words, &style)
    }.ok()?;
    let [wide, high] = l.size();
    if wide <= 0.0 || high <= 0.0 {
        return None;
    }
    // Blocks for a pixel; tall letters are made to fit.
    let by = (24.0 / CAPITAL).max(high / PICTURE[1] as f64);
    let low = (high - PICTURE[1] as f64 * by) / 2.0;
    let across = ((wide / by).ceil() as usize).clamp(1, PICTURE[0]);
    let mut out = Vec::with_capacity(across * PICTURE[1]);
    for y in 0..PICTURE[1] {
        for x in 0..across {
            let on = (0..16).filter(|i| l.at((x as f64 + (f64::from(i % 4) + 0.5) / 4.0) * by, low + ((PICTURE[1] - 1 - y) as f64 + (f64::from(i / 4) + 0.5) / 4.0) * by) > 0).count();
            out.push(Color32::from_white_alpha((on * 255 / 16) as u8));
        }
    }
    Some(ColorImage::new([across, PICTURE[1]], out))
}

/// What the list is asked for, and its pictures.
#[derive(Default)]
pub struct Typeface {
    kind: Option<Kind>,
    find: String,
    file: crate::files::pick::Pick,
    pictures: Pictures,
}
impl Typeface {
    /// The rows of the font and its faces; changes `font`, its full name.
    pub fn show(&mut self, ui: &mut Ui, font: &mut String, words: &str) {
        let all = fonts::all();
        let at = all.find(font);
        let shown = at.map_or_else(|| font.clone(), |a| all.families[a.0].name.clone());
        self.pictures.take(ui.ctx());
        let mut take = None;
        form::row(ui, "Font", |ui| {
            form::list_with(ui, ui.scope_id().with("typeface"), shown, theme::TALL, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                take = self.list(ui, &all, at.map(|a| a.0), words);
                if take.is_some() {
                    ui.close();
                }
            });
        }).response.hint("The typeface of the letters. The list shows your own words in each of them.");
        if let Some(i) = take {
            *font = all.families[i].faces[0].1.clone();
            self.find.clear();
            used(font);
        }
        self.add(ui, font);
        // Bold, italic and the like.
        let Some((family, face)) = all.find(font) else { return };
        let faces = &all.families[family].faces;
        if faces.len() > 1 {
            let mut now = face;
            let names: Vec<(usize, &str)> = faces.iter().enumerate().map(|(i, f)| (i, &*f.0)).collect();
            form::choose(ui, "Font style", &mut now, &names);
            if now != face {
                *font = faces[now].1.clone();
                used(font);
            }
        }
    }
    /// The button for a font file of one's own, with the folders of this computer.
    fn add(&mut self, ui: &mut Ui, font: &mut String) {
        let r = form::quiet(ui, "Add your own font...").hint("Takes a .ttf or .otf file, such as one you downloaded. It stays in the list from then on.");
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(330.0).show(|ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
                let start = std::env::home_dir().map(|h| h.join("Downloads")).filter(|p| p.is_dir()).unwrap_or_else(fonts::folder);
                let Some(file) = self.file.show(ui, &start, &fonts::ENDS) else { return };
                match fonts::add(&file) {
                    Ok(name) => {
                        crate::editor::say(format!("Added the font {name}"));
                        used(&name);
                        *font = name;
                    }
                    Err(e) => crate::editor::say(e),
                }
                ui.close();
            });
        });
    }
    /// The family that was clicked.
    fn list(&mut self, ui: &mut Ui, all: &fonts::All, now: Option<usize>, words: &str) -> Option<usize> {
        ui.set_width(WIDE);
        let r = form::search(ui, &mut self.find, "Name of the font");
        form::first(&r);
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.spacing_mut().button_padding = vec2(7.0, 3.0);
            for (kind, name) in Kind::ALL {
                form::choice(ui, &mut self.kind, kind, name);
            }
        });
        let words: String = words.lines().find(|l| !l.trim().is_empty()).unwrap_or("Text").trim().chars().take(LETTERS).collect();
        self.pictures.show(&words);
        let find = self.find.trim().to_lowercase();
        let mut found: Vec<usize> = Vec::new();
        if find.is_empty() && self.kind.is_none() {
            // Those used last come first, and once more in their place.
            found.extend(config::with(|c| c.fonts.clone()).iter().filter_map(|f| all.find(f)).map(|f| f.0));
        }
        let last = found.len();
        // What cannot write our letters is at the end of the whole list.
        let mut rest: Vec<usize> = (0..all.families.len()).filter(|i| {
            let f = &all.families[*i];
            self.kind.is_none_or(|k| k == f.kind) && f.name.to_lowercase().contains(&find)
        }).collect();
        rest.sort_by_key(|i| all.families[*i].kind == Kind::Other);
        found.extend(rest);
        let mut out = found.first().copied().filter(|_| enter && !find.is_empty());
        ui.spacing_mut().item_spacing.y = 1.0;
        egui::ScrollArea::vertical().id_salt("fonts").max_height(LIST).min_scrolled_height(LIST).auto_shrink([false, false]).show_rows(ui, HIGH, found.len(), |ui, rows| {
            for n in rows {
                let f = &all.families[found[n]];
                if self.entry(ui, n, f, now == Some(found[n]), n + 1 == last) {
                    out = Some(found[n]);
                }
            }
        });
        if found.is_empty() {
            form::note(ui, "No font is called that.");
        }
        out
    }
    fn entry(&mut self, ui: &mut Ui, n: usize, f: &fonts::Family, now: bool, line: bool) -> bool {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
        let r = ui.interact(rect, ui.scope_id().with(("font", n)), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &f.name));
        let t = theme::now();
        if now || r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, 4.0, if now { t.accent } else { t.hover });
        }
        let ink = if now { t.on_accent } else { t.text };
        let faces = if f.faces.len() > 1 { format!("{}, {} styles", f.name, f.faces.len()) } else { f.name.clone() };
        ui.painter().text(rect.left_bottom() + vec2(9.0, -4.0), Align2::LEFT_BOTTOM, faces, theme::body(theme::SMALL), if now { ink } else { t.weak });
        let place = Rect::from_min_size(rect.left_top() + vec2(9.0, 1.0), vec2(PICTURE[0] as f32, PICTURE[1] as f32) / 2.0);
        match self.pictures.of(&f.faces[0].1) {
            Some(Some(p)) => {
                // As wide as it was made, two pixels for a point.
                let wide = self.pictures.ready.get(&f.faces[0].1).and_then(Option::as_ref).map_or(0.0, |h| h.resolution()[0] as f32 / 2.0);
                let to = Rect::from_min_size(place.min, vec2(wide, place.height()));
                ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).image(p, to, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), ink);
            }
            Some(None) => _ = ui.painter().text(place.left_center(), Align2::LEFT_CENTER, "Has no such letters", theme::body(theme::BODY), t.weak),
            None => {}
        }
        if line {
            ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, t.weak));
        }
        r.clicked()
    }
}
/// Remembers the fonts used last.
fn used(font: &str) {
    config::with(|c| {
        c.fonts.retain(|f| f != font);
        c.fonts.insert(0, font.to_owned());
        c.fonts.truncate(4);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_are_painted_in_a_font() {
        for font in [fonts::BLOCKY, fonts::TINY, "Builtin sans", "Builtin mono"] {
            let p = picture(font, "Text").unwrap();
            let on = p.pixels().iter().filter(|c| c.a() > 200).count();
            assert!(p.resolution()[1] == PICTURE[1] && p.resolution()[0] > 40 && on > 200 && on < p.pixels().len() * 3 / 4, "{font} {:?} {on}", p.resolution());
        }
        assert!(picture("no such font", "Text").is_none() && picture(fonts::BLOCKY, " ").is_none());
    }
}

//! The blueprint browser: folders, pictures, search and tags. A click takes one into the
//! clipboard; right click turns, mirrors, renames or removes.
use crate::editor::form::{Hint, primary};
use crate::editor::{form, theme, thumbnail};
use super::clipboard::turns;
use crate::api::{Cx, Panel};
use crate::editor::{Wish, config, say, wish};
use crate::files::blueprint::{Header, head, renamed};
use crate::files::pick::{self, ORDER, label};
use crate::files::{self, With};
use crate::world::turn::Turn;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Goes up when a blueprint is saved, so the browser reads its folder anew.
static CHANGED: AtomicU32 = AtomicU32::new(0);
pub fn changed() {
    CHANGED.fetch_add(1, Relaxed);
}
pub fn folder() -> PathBuf {
    pick::own("blueprints")
}

/// The side of a picture, and the room between two cards.
const PICTURE: f32 = 96.0;
const CARD_GAP: f32 = 6.0;

struct Entry {
    path: PathBuf,
    header: Header,
    picture: Option<egui::TextureHandle>,
    /// Too small for this screen, or missing: a new one is made when it is seen.
    coarse: bool,
}
/// A new picture on its way: the blocks, then what they look like.
enum Redo {
    Cells(PathBuf, Receiver<Option<Drawn>>),
    Picture(PathBuf, Receiver<Option<Drawn>>),
}
enum Drawn {
    Cells(thumbnail::Cells),
    Picture(egui::ColorImage),
}
impl Entry {
    fn name(&self) -> String {
        if self.header.name.is_empty() { self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { self.header.name.clone() }
    }
}
type Read = (PathBuf, Result<(Header, Option<(egui::ColorImage, bool)>), String>);
/// The largest file of another program a picture is made of, in bytes.
const PICTURED: u64 = 4 << 20;
fn is_own(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bp"))
}
/// Where the picture made for a file is kept: another one when the file changes.
fn kept_picture(file: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let m = std::fs::metadata(file).ok()?;
    let mut h = std::hash::DefaultHasher::new();
    (file, m.len(), m.modified().ok()?).hash(&mut h);
    Some(config::dir().join("pictures").join(format!("{:016x}.png", h.finish())))
}
/// `edge` pixels square, each the mean of those it stands for; a smaller one stays as it is.
fn fitted(from: egui::ColorImage, edge: usize) -> egui::ColorImage {
    let [w, h] = from.resolution();
    if w <= edge || h <= edge {
        return from;
    }
    let part = |i: usize, all: usize| i * all / edge..((i + 1) * all).div_ceil(edge);
    let pixels = (0..edge * edge).map(|n| {
        let (mut sum, mut count) = ([0u32; 4], 0);
        for y in part(n / edge, h) {
            for x in part(n % edge, w) {
                from.pixels()[y * w + x].to_array().iter().zip(&mut sum).for_each(|(v, s)| *s += u32::from(*v));
                count += 1;
            }
        }
        let [r, g, b, a] = sum.map(|s| (s / count) as u8);
        egui::Color32::from_rgba_premultiplied(r, g, b, a)
    }).collect();
    egui::ColorImage::new([edge; 2], pixels)
}
#[derive(Default)]
pub struct Browser {
    /// Below [`folder`].
    at: PathBuf,
    past: Vec<PathBuf>,
    search: String,
    inside: bool,
    tags: Vec<String>,
    folders: Vec<PathBuf>,
    all: Vec<Entry>,
    broken: usize,
    coming: Option<Receiver<Read>>,
    /// What `all` was read for.
    read: Option<(PathBuf, bool, u32)>,
    renaming: Option<(PathBuf, String)>,
    removing: Option<PathBuf>,
    new_folder: Option<String>,
    redo: Option<Redo>,
    /// The folder Litematica and WorldEdit keep their files in, once it is there.
    shared: Option<PathBuf>,
}
/// A folder's blueprints in the user's order, then by name; with `deep` those of its folders too.
fn listed(folder: &Path, deep: bool) -> Vec<PathBuf> {
    let (folders, mut files) = pick::list(folder, &files::ends());
    let order = std::fs::read_to_string(folder.join(ORDER)).unwrap_or_default();
    let order: Vec<&str> = order.lines().collect();
    files.sort_by_key(|f| order.iter().position(|o| *o == label(f)).unwrap_or(usize::MAX));
    if deep {
        files.extend(folders.iter().flat_map(|f| listed(f, true)));
    }
    files
}
/// All there are, for the search.
pub fn every() -> Vec<PathBuf> {
    listed(&folder(), true)
}
fn counted(path: &Path, cx: &mut Cx<'_>) -> Result<(), String> {
    let (states, host): (_, &dyn mod_api::ClientHost) = (cx.states.clone(), cx.game.host());
    super::materials::blueprint(label(path), files::open(path, &With { states: &states, upgrade: &host })?.clip);
    Ok(())
}
/// Reads a blueprint into the clipboard.
pub fn load(path: &Path, turn: Option<Turn>, cx: &mut Cx<'_>) -> Result<(), String> {
    let states = cx.states.clone();
    let host: &dyn mod_api::ClientHost = cx.game.host();
    let l = files::open(path, &With { states: &states, upgrade: &host })?;
    let blocks = l.clip.edit.blocks();
    let mut clip = match turn {
        Some(t) => l.clip.turned(t, &states),
        None => l.clip.clone(),
    };
    let name = label(path);
    clip.edit.name = name.clone();
    *cx.clipboard = Some(Arc::new(clip));
    log::info!("{name}: {blocks} blocks, {} left out", l.missing.values().sum::<u64>());
    say(l.complaint().map_or_else(|| format!("{name}: {} blocks in the clipboard", crate::editor::grouped(blocks)), |c| format!("{name}: {c}")));
    Ok(())
}

impl Browser {
    fn here(&self) -> PathBuf {
        folder().join(&self.at)
    }
    fn go(&mut self, to: PathBuf) {
        self.past.push(std::mem::replace(&mut self.at, to));
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        let want = (self.at.clone(), self.inside, CHANGED.load(Relaxed));
        if self.read.as_ref() != Some(&want) {
            let _ = std::fs::create_dir_all(folder());
            self.read = Some(want);
            self.all.clear();
            self.broken = 0;
            self.folders = pick::list(&self.here(), &[]).0;
            let (send, receive) = channel();
            let (here, inside, ctx) = (self.here(), self.inside, ctx.clone());
            let edge = (PICTURE * ctx.pixels_per_point()).round() as usize;
            std::thread::spawn(move || {
                for p in listed(&here, inside) {
                    // Only blueprints tell about themselves; pictures of other files are made here.
                    let read = if is_own(&p) { std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| head(&b).map(|(h, p)| (h, p.to_vec()))) } else { Ok(Default::default()) };
                    let read = read.and_then(|(h, picture)| {
                        let own = kept_picture(&p).and_then(|k| std::fs::read(k).ok()).and_then(|b| crate::panels::image::decode(std::io::Cursor::new(b)).ok());
                        let picture = own.or_else(|| crate::panels::image::decode(std::io::Cursor::new(picture)).ok());
                        // One that somebody chose stays.
                        let coarse = picture.as_ref().is_none_or(|p| p.resolution()[0] < edge) && !h.locked;
                        Ok((h, picture.map(|p| (fitted(p, edge), coarse))))
                    });
                    if send.send((p, read)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
            self.coming = Some(receive);
        }
        let Some(coming) = &self.coming else { return };
        // A few a frame: each picture goes to the graphics card.
        for _ in 0..8 {
            let (path, read) = match coming.try_recv() {
                Ok(next) => next,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.coming = None;
                    break;
                }
            };
            match read {
                Ok((header, picture)) => {
                    let coarse = picture.as_ref().is_none_or(|p| p.1);
                    let picture = picture.map(|p| ctx.load_texture(format!("blueprint {}", path.display()), p.0, egui::TextureOptions::LINEAR));
                    self.all.push(Entry { path, header, picture, coarse });
                }
                Err(e) => {
                    log::warn!("{}: {e}", path.display());
                    self.broken += 1;
                }
            }
        }
    }
    /// Makes the pictures that are too coarse anew, one after the other: `seen` is the next one.
    fn sharpen(&mut self, ctx: &egui::Context, cx: &mut Cx<'_>, seen: Option<usize>) {
        const RAYS: usize = 3;
        let edge = (PICTURE * ctx.pixels_per_point()).round() as usize;
        match self.redo.take() {
            Some(Redo::Cells(path, r)) => match r.try_recv() {
                Ok(Some(Drawn::Cells(cells))) => {
                    let view = self.all.iter().find(|e| e.path == path).map_or(thumbnail::Turning::FIRST, |e| thumbnail::View { yaw: e.header.yaw.into(), pitch: e.header.pitch.into(), zoom: 1.0 });
                    let model = thumbnail::Model::new(cx, cells);
                    let (send, receive) = channel();
                    let (to, ctx) = (kept_picture(&path), ctx.clone());
                    std::thread::spawn(move || {
                        // Large enough for a larger interface too.
                        let large = edge.max(256);
                        let rgba = model.render(view, [large; 2], RAYS);
                        if let Some(to) = to {
                            let _ = to.parent().map(std::fs::create_dir_all);
                            config::write(&to, &crate::ops::files::png(&rgba, large)).unwrap_or_else(|e| log::warn!("{}: {e}", to.display()));
                        }
                        let _ = send.send(Some(Drawn::Picture(fitted(egui::ColorImage::from_rgba_unmultiplied([large; 2], &rgba), edge))));
                        ctx.request_repaint();
                    });
                    self.redo = Some(Redo::Picture(path, receive));
                }
                Err(TryRecvError::Empty) => self.redo = Some(Redo::Cells(path, r)),
                _ => {}
            },
            Some(Redo::Picture(path, r)) => match r.try_recv() {
                Ok(Some(Drawn::Picture(image))) => if let Some(e) = self.all.iter_mut().find(|e| e.path == path) {
                    e.picture = Some(ctx.load_texture(format!("blueprint {}", path.display()), image, egui::TextureOptions::LINEAR));
                },
                Err(TryRecvError::Empty) => self.redo = Some(Redo::Picture(path, r)),
                _ => {}
            },
            None => if let Some(e) = seen.and_then(|i| self.all.get_mut(i)) {
                e.coarse = false;
                let (send, receive) = channel();
                let (path, states) = (e.path.clone(), cx.states.clone());
                if !is_own(&path) && std::fs::metadata(&path).is_ok_and(|m| m.len() > PICTURED) {
                    return;
                }
                std::thread::spawn(move || {
                    // Blocks of older versions are named anew only by the game itself: then the old picture stays.
                    let all = files::open(&path, &With { states: &states, upgrade: &files::Same }).ok().filter(|l| l.missing.is_empty());
                    let _ = send.send(all.map(|l| Drawn::Cells(thumbnail::Cells::new(&l.clip, &states))));
                });
                self.redo = Some(Redo::Cells(e.path.clone(), receive));
            },
        }
    }
    fn bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if form::small(ui, "add", "New folder", "Makes a folder in the one shown here.").clicked() {
                    self.new_folder = Some(String::new());
                }
                if form::small(ui, "refresh", "Read again", "Looks for files that came in from outside the game.").clicked() {
                    changed();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| self.path(ui));
            });
        });
        let here = self.here();
        form::halves(ui, |ui| if form::quiet(ui, "Save selection").hint("Saves what is selected as a blueprint, a litematic, a schematic or a structure.").clicked() {
            wish(Wish::Action("operation.save_blueprint".into()));
        }, |ui| if form::quiet(ui, "Open folder").hint("Shows these files outside the game. What you put there appears here.").clicked() {
            pick::reveal(&here);
        });
        form::search(ui, &mut self.search, "Search files");
        if !self.folders.is_empty() || self.inside {
            form::check(ui, &mut self.inside, "Show subfolders too").hint("Lists the blueprints of all folders below this one as well.");
        }
        let known = tags(self.all.iter().flat_map(|e| &e.header.tags));
        if known.is_empty() && self.tags.is_empty() {
            return;
        }
        form::row(ui, "Tags", |ui| {
            let title = if self.tags.is_empty() { "Any".into() } else { self.tags.join(", ") };
            form::list_with(ui, ui.scope_id().with("tags"), title, theme::ROW, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                for t in &known {
                    let mut on = self.tags.contains(t);
                    if form::check(ui, &mut on, t).clicked() {
                        self.tags.retain(|k| k != t);
                        self.tags.extend(on.then(|| t.clone()));
                    }
                }
            });
        });
    }
    /// Back, and where we are: a click on a folder above goes there.
    fn path(&mut self, ui: &mut egui::Ui) {
        if ui.add_enabled_ui(!self.past.is_empty(), |ui| form::small(ui, "back", "Back", "Goes to the folder you were in before.").clicked()).inner
            && let Some(p) = self.past.pop()
        {
            self.at = p;
        }
        let t = theme::now();
        let up = if self.shared.as_ref() == Some(&self.at) { Some(PathBuf::new()) } else { self.at.parent().map(Path::to_owned) };
        if let Some(up) = up {
            let name = if up.as_os_str().is_empty() { "Blueprints".into() } else { label(&up) };
            let text = egui::RichText::new(name).color(t.weak);
            if ui.add(egui::Button::new(text).frame_when_inactive(false)).hint("Goes up to this folder.").clicked() {
                self.go(up);
            }
            ui.label(egui::RichText::new("/").color(t.weak));
        }
        let name = if self.at.as_os_str().is_empty() { "All blueprints".into() } else { label(&self.at) };
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new(name).font(theme::bold(theme::BODY))).truncate());
    }
    /// The folders here, a row each, and the field for a new one.
    fn tree(&mut self, ui: &mut egui::Ui) {
        let mut enter = None;
        let shared = self.shared.as_ref().filter(|_| self.at.as_os_str().is_empty());
        for f in self.folders.iter().chain(shared) {
            let (rect, r) = ui.allocate_exact_size(egui::vec2(form::room(ui), theme::ROW), egui::Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label(f)));
            let t = theme::now();
            if r.hovered() || r.has_focus() {
                ui.painter().rect_filled(rect, 4.0, t.field);
            }
            crate::editor::icons::draw(ui.painter(), egui::Rect::from_center_size(rect.left_center() + egui::vec2(14.0, 0.0), egui::vec2(16.0, 16.0)), "folder", "", t.icon);
            let text = egui::WidgetText::from(label(f)).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width() - 38.0, egui::TextStyle::Body);
            ui.painter().galley(egui::pos2(rect.left() + 30.0, (rect.center().y - text.size().y / 2.0).round()), text, t.text);
            if r.clicked() {
                enter = Some(if Some(f) == shared { f.clone() } else { self.at.join(label(f)) });
            }
        }
        if let Some(e) = enter {
            self.go(e);
        }
        let Some(name) = &mut self.new_folder else { return };
        let r = form::text(ui, "new folder", name, "Name of the new folder");
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if enter && !name.trim().is_empty() {
            if let Err(e) = std::fs::create_dir_all(folder().join(&self.at).join(config::file_name(name))) {
                say(format!("The folder cannot be made: {e}"));
            }
            self.new_folder = None;
            changed();
        } else if escape || r.lost_focus() {
            self.new_folder = None;
        } else {
            form::first(&r);
        }
    }
    fn grid(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let find = self.search.trim().to_lowercase();
        let mut done = Ok(());
        let mut shown = 0;
        let mut coarse = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if find.is_empty() {
                self.tree(ui);
                if !self.folders.is_empty() || self.shared.is_some() {
                    ui.add_space(theme::GAP);
                }
            }
            // Cards as wide as their columns, so that both edges stand in line.
            let room = form::room(ui);
            let across = ((room + CARD_GAP) / (PICTURE + 8.0 + CARD_GAP)).floor().max(1.0);
            let card = egui::vec2(((room + CARD_GAP) / across - CARD_GAP).floor(), PICTURE + 46.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(CARD_GAP, CARD_GAP);
                for (n, e) in self.all.iter().enumerate() {
                    let name = e.name();
                    let fits = find.is_empty() || name.to_lowercase().contains(&find) || label(&e.path).to_lowercase().contains(&find);
                    if !fits || !self.tags.iter().all(|t| e.header.tags.contains(t)) {
                        continue;
                    }
                    shown += 1;
                    let own = is_own(&e.path);
                    let blocks = if own { format!("{} blocks", crate::editor::grouped(e.header.blocks.max(0) as u64)) } else { e.path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default() };
                    let (rect, r) = ui.allocate_exact_size(card, egui::Sense::click());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if ui.is_rect_visible(rect) {
                        let t = theme::now();
                        if r.hovered() || r.has_focus() {
                            ui.painter().rect_filled(rect, 5.0, if r.is_pointer_button_down_on() { t.hover } else { t.field });
                        }
                        coarse = coarse.or(e.coarse.then_some(n));
                        let square = egui::Rect::from_min_size(egui::pos2((rect.center().x - PICTURE / 2.0).round(), rect.top() + 4.0), egui::vec2(PICTURE, PICTURE));
                        match &e.picture {
                            Some(p) => egui::Image::new((p.id(), square.size())).corner_radius(4.0).paint_at(ui, square),
                            None => crate::editor::icons::draw(ui.painter(), egui::Rect::from_center_size(square.center(), egui::vec2(28.0, 28.0)), "image", "", t.weak),
                        }
                        for (text, y, color, size) in [(&name, 4.0, t.text, theme::BODY), (&blocks, 21.0, t.weak, theme::SMALL)] {
                            let text = egui::WidgetText::from(egui::RichText::new(text).font(theme::body(size))).into_galley(ui, Some(egui::TextWrapMode::Truncate), card.x - 8.0, egui::TextStyle::Body);
                            let at = egui::pos2((rect.center().x - text.size().x / 2.0).round(), square.bottom() + y);
                            ui.painter().galley(at, text, color);
                        }
                    }
                    let mut what = format!("{blocks}{}. A click takes it in hand, ready to place; a right click turns, renames or deletes it.", if e.header.air { " with air" } else { "" });
                    if !e.header.author.is_empty() {
                        what = format!("By {}, {what}", e.header.author);
                    }
                    if !e.header.tags.is_empty() {
                        what += &format!(" Tags: {}.", e.header.tags.join(", "));
                    }
                    let r = r.explain(&name, "", &what);
                    if r.clicked() && !crate::tools::build::browse::take(&e.path) {
                        wish(Wish::Place(e.path.clone()));
                    }
                    r.context_menu(|ui| {
                        if let Some(t) = turns(ui) {
                            done = load(&e.path, Some(t), cx);
                        }
                        ui.separator();
                        if ui.button("Count materials").hint("Shows how many pieces and stacks of each block it takes.").clicked() {
                            done = counted(&e.path, cx);
                            ui.close();
                        }
                        if ui.button("Rename...").clicked() {
                            self.renaming = Some((e.path.clone(), name.clone()));
                            ui.close();
                        }
                        if ui.button("Delete...").clicked() {
                            self.removing = Some(e.path.clone());
                            ui.close();
                        }
                    });
                }
            });
            if self.broken > 0 {
                form::warning(ui, format!("{} files could not be read; the log says why.", self.broken));
            }
            if self.all.is_empty() && self.broken == 0 && self.coming.is_none() {
                form::note(ui, "Nothing here yet. Select a building and press Save selection, or put files into the folder.");
            } else if shown == 0 && !self.all.is_empty() {
                form::note(ui, "Nothing here has this name and these tags.");
            }
        });
        self.sharpen(ui.ctx(), cx, coarse);
        if let Err(e) = done {
            say(format!("The blueprint cannot be read: {e}"));
        }
    }
    /// The questions asked about one blueprint.
    fn ask(&mut self, ctx: &egui::Context) {
        if let Some((path, name)) = &mut self.renaming {
            let (mut ok, mut stay) = (false, true);
            egui::Window::new("Rename blueprint").pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).title_bar(false).resizable(false).show(ctx, |ui| {
                ui.set_width(268.0);
                let shut = form::title(ui, "Rename blueprint");
                let enter = form::text(ui, "blueprint name", name, "Name").lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(theme::GAP);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok = primary(ui, !name.trim().is_empty(), "Rename", "").clicked() || enter && !name.trim().is_empty();
                    stay = !form::quiet(ui, "Cancel").clicked() && !shut;
                });
            });
            if ok {
                let done = if !is_own(path) {
                    let end = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                    std::fs::rename(&*path, pick::free(path.parent().unwrap_or(Path::new("")), name, &end)).map_err(|e| e.to_string())
                } else { std::fs::read(&*path).map_err(|e| e.to_string()).and_then(|b| {
                    let h = Header { name: name.trim().into(), ..head(&b)?.0 };
                    config::write(path, &renamed(&b, &h)?)
                }) };
                done.unwrap_or_else(|e| say(format!("It cannot be renamed: {e}")));
                changed();
            }
            if ok || !stay {
                self.renaming = None;
            }
        }
        if let Some(path) = &self.removing {
            let mut ok = None;
            egui::Window::new("Delete blueprint").pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).title_bar(false).resizable(false).show(ctx, |ui| {
                ui.set_width(268.0);
                if form::title(ui, "Delete blueprint") {
                    ok = Some(false);
                }
                form::note(ui, format!("{} is deleted for good. This cannot be undone.", label(path)));
                ui.add_space(theme::GAP);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary(ui, true, "Delete", "").clicked() {
                        ok = Some(true);
                    }
                    if form::quiet(ui, "Keep it").clicked() {
                        ok = Some(false);
                    }
                });
            });
            if ok == Some(true) {
                std::fs::remove_file(path).unwrap_or_else(|e| say(format!("It cannot be deleted: {e}")));
                changed();
            }
            if ok.is_some() {
                self.removing = None;
            }
        }
    }
}
/// The tags of `used` and those kept for later, sorted.
pub fn tags<'a>(used: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut all: Vec<String> = kept().into_iter().chain(used.cloned()).collect();
    all.sort_by_key(|t| t.to_lowercase());
    all.dedup();
    all
}
fn kept() -> Vec<String> {
    std::fs::read(config::dir().join("blueprint_tags.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// Makes a tag to choose from.
pub fn keep_tag(tag: &str) {
    let mut all = kept();
    if !all.iter().any(|t| t == tag) {
        all.push(tag.into());
        if let Ok(b) = serde_json::to_vec_pretty(&all) {
            config::write(&config::dir().join("blueprint_tags.json"), &b).unwrap_or_else(say);
        }
    }
}
impl Panel for Browser {
    fn id(&self) -> &'static str {
        "blueprints"
    }
    fn title(&self) -> &'static str {
        "Blueprints"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let shared = cx.game.host().instance_dir().join("schematics");
        self.shared = shared.is_dir().then_some(shared);
        self.refresh(ui.ctx());
        self.bar(ui);
        ui.add_space(theme::GAP);
        self.grid(ui, cx);
        self.ask(ui.ctx());
    }
}

//! A picture to build after, in a window of its own over the editor. PNG, JPEG or WebP; those in
//! `config/buildedit/images` are offered, any other opens by its path.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::editor::{config, paint, say};
use egui::{TextureHandle, TextureOptions, Vec2, vec2};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default)]
struct Image {
    /// The window that asks for a file.
    asking: bool,
    path: String,
    listed: Vec<PathBuf>,
    picture: Option<(TextureHandle, egui::ColorImage)>,
    /// The picture between two worlds.
    kept: Option<egui::ColorImage>,
    nearest: bool,
    borderless: bool,
    opacity: f32,
    in_game: bool,
}
/// The picture for normal play: texture, its size, its place (parts of the window), opacity.
type InGame = (String, [f32; 2], [f32; 4], f32);
static IN_GAME: Mutex<Option<InGame>> = Mutex::new(None);
thread_local!(static IMAGE: RefCell<Image> = RefCell::new(Image { opacity: 1.0, ..Default::default() }));

fn folder() -> PathBuf {
    config::dir().join("images")
}
pub fn open() {
    let _ = std::fs::create_dir_all(folder());
    IMAGE.with_borrow_mut(|i| {
        i.asking = true;
        i.listed = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| ["png", "jpg", "jpeg", "webp"].iter().any(|k| e.eq_ignore_ascii_case(k)))).collect();
        i.listed.sort();
    });
}
fn read(path: &Path) -> Result<egui::ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.starts_with(b"\x89PNG") {
        return decode(std::io::Cursor::new(bytes));
    }
    let (size, rgba) = crate::tools::build::fetch::decode(&bytes)?.levels.swap_remove(0);
    Ok(egui::ColorImage::from_rgba_unmultiplied(size.map(|v| v as usize), &rgba))
}
/// A PNG file's picture.
pub fn decode(from: impl std::io::BufRead + std::io::Seek) -> Result<egui::ColorImage, String> {
    let mut decoder = png::Decoder::new(from);
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("the picture is too large")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    let size = [info.width as usize, info.height as usize];
    if size[0].max(size[1]) > 8192 {
        return Err("the picture is larger than 8192 pixels".into());
    }
    let data = &data[..info.buffer_size()];
    Ok(match info.color_type {
        png::ColorType::GrayscaleAlpha => {
            let rgba: Vec<u8> = data.as_chunks::<2>().0.iter().flat_map(|[g, a]| [*g, *g, *g, *a]).collect();
            egui::ColorImage::from_rgba_unmultiplied(size, &rgba)
        }
        _ => egui::ColorImage::from_rgba_unmultiplied(size, data),
    })
}
impl Image {
    fn options(&self) -> TextureOptions {
        if self.nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR }
    }
    fn load(&mut self, ctx: &egui::Context, path: &Path) {
        match read(path) {
            Ok(p) => {
                self.picture = Some((ctx.load_texture("buildedit reference", p.clone(), self.options()), p));
                self.asking = false;
            }
            Err(e) => say(format!("Cannot open the picture: {e}")),
        }
    }
    fn ask(&mut self, ctx: &egui::Context) {
        let (mut open, mut chosen) = (form::float::stays(ctx, egui::Id::unique("buildedit open image")), None);
        egui::Window::new("Open reference image").open(&mut open).collapsible(false).resizable(false).default_width(320.0).default_pos(ctx.content_rect().center() - vec2(170.0, 60.0)).show(ctx, |ui| {
            for p in &self.listed {
                if crate::editor::form::chosen(ui, false, p.file_name().unwrap_or_default().to_string_lossy()).clicked() {
                    chosen = Some(p.clone());
                }
            }
            if self.listed.is_empty() {
                ui.weak("Pictures in this folder are listed here (PNG, JPEG, WebP):");
                ui.weak(folder().display().to_string());
            }
            ui.separator();
            ui.horizontal(|ui| {
                let picked = ui.vertical(|ui| crate::files::pick::field(ui, &mut self.path, "Path of a picture", &crate::files::pick::PICTURES)).inner;
                // A path that is typed is ready with Enter or the button.
                let whole = picked && !ui.ctx().egui_wants_keyboard_input() && std::path::Path::new(self.path.trim()).is_file();
                if (ui.button("Open").clicked() || whole || ui.input(|i| i.key_pressed(egui::Key::Enter))) && !self.path.trim().is_empty() {
                    chosen = Some(PathBuf::from(self.path.trim()));
                }
            });
        });
        self.asking = open;
        if let Some(p) = chosen {
            self.load(ctx, &p);
        }
    }
    fn show(&mut self, ctx: &egui::Context) {
        let Some((texture, pixels)) = &self.picture else { return };
        let (id, whole) = (texture.id(), texture.resolution_vec2());
        let (mut close, before) = (false, self.nearest);
        // Small ones too: a window as wide as an icon has no room for its title.
        let first: Vec2 = whole * (320.0 / whole.max_elem().max(1.0));
        let mut open = form::float::stays(ctx, egui::Id::unique("buildedit reference image"));
        // Beside the tool options, not over them.
        let mut w = egui::Window::new("Reference image").open(&mut open).collapsible(false).title_bar(!self.borderless).resizable(true).default_size(first).default_pos(ctx.content_rect().min + vec2(390.0, 60.0)).min_size(if self.borderless { vec2(32.0, 32.0) } else { vec2(160.0, 60.0) });
        if self.borderless {
            w = w.frame(egui::Frame::NONE);
        }
        let mut place = egui::Rect::NOTHING;
        w.show(ctx, |ui| {
            let room = ui.available_size();
            let size = whole * (room.x / whole.x).min(room.y / whole.y).max(0.01);
            let tint = egui::Color32::from_white_alpha((self.opacity * 255.0) as u8);
            ui.allocate_ui(room, |ui| {
                let r = ui.add(egui::Image::new((id, size)).tint(tint).sense(egui::Sense::click()));
                place = r.rect;
                let r = r.explain("Reference image", "", "Lies over the world to build from. Drag it by its title, pull a corner for its size, right click for more.");
                egui::Popup::context_menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(230.0).show(|ui| {
                    ui.set_max_width(230.0);
                    if ui.button("Close").clicked() {
                        close = true;
                        ui.close();
                    }
                    ui.separator();
                    form::pick(ui, "Pixels", &mut self.nearest, &[(true, "Sharp"), (false, "Soft")]);
                    ui.separator();
                    form::check(ui, &mut self.in_game, "Show in game").hint("Also while the editor is closed");
                    form::check(ui, &mut self.borderless, "Borderless");
                    form::Number::new(&mut self.opacity, 0.05..=1.0, "Opacity").percent().hold().show(ui);
                });
            });
        });
        if self.nearest != before {
            let pixels = pixels.clone();
            let options = self.options();
            if let Some((t, _)) = &mut self.picture {
                t.set(pixels, options);
            }
        }
        close |= !open;
        if close {
            self.picture = None;
        }
        let all = ctx.content_rect().size();
        let shown = self.in_game && !close && place.is_positive();
        *IN_GAME.lock().unwrap_or_else(|e| e.into_inner()) = shown.then(|| {
            let place = [place.min.x / all.x, place.min.y / all.y, place.width() / all.x, place.height() / all.y];
            (paint::texture_name(id), whole.into(), place, self.opacity)
        });
    }
}
/// The windows' textures go with the world; the picture comes back when the editor opens again.
pub fn left_world() {
    *IN_GAME.lock().unwrap_or_else(|e| e.into_inner()) = None;
    IMAGE.with_borrow_mut(|i| i.kept = i.picture.take().map(|p| p.1).or(i.kept.take()));
}
/// The picture over the game while the editor is closed.
pub fn in_game(e: &mut mod_api::GuiRenderPostEvent<'_>) {
    let shown = IN_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some((texture, size, place, opacity)) = shown.as_ref().filter(|_| !e.gui_hidden) else { return };
    let all = e.batch.size();
    let to = [place[0] * all[0] as f32, place[1] * all[1] as f32, place[2] * all[0] as f32, place[3] * all[1] as f32];
    e.batch.sprite(texture, [0.0, 0.0, size[0], size[1]], to, Some(((opacity * 255.0) as u32) << 24 | 0xFF_FFFF));
}
pub fn show(ctx: &egui::Context) {
    IMAGE.with_borrow_mut(|i| {
        if let Some(p) = i.kept.take() {
            i.picture = Some((ctx.load_texture("buildedit reference", p.clone(), i.options()), p));
        }
        if i.asking {
            i.ask(ctx);
        }
        i.show(ctx);
    });
}

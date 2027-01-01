//! `tweakMapPreview` (`RenderUtils.renderMapPreview`: the map of a hovered item above its tooltip)
//! and `writeMapsAsImages`.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mod_api::client::hud_layout::{Blend, GuiDraw, PoseOp};
use mod_api::{ClientHost, DrawContext, HostBlockStates, Identifier, ItemStack, Text};

use crate::tools::{component, number};

/// A decoration with `showOnItemFrame`: sprite, place in map pixels, turn in degrees, name.
#[derive(Clone)]
pub struct Decoration {
    pub sprite: String,
    pub at: [f32; 2],
    pub turn: f32,
    pub name: Option<String>,
}

#[derive(Default)]
struct Held {
    /// The hovered map, and how many ticks ago.
    want: Option<(i32, u32)>,
    /// The map the texture shows, and its pixels.
    shown: Option<(i32, Vec<u8>)>,
    created: bool,
    decorations: Vec<Decoration>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Held) -> T) -> T {
    f(HELD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub fn wanted() -> Option<i32> {
    with(|h| h.want.map(|w| w.0))
}

pub fn put(decorations: Vec<Decoration>) {
    with(|h| h.decorations = decorations);
}

fn id() -> Option<Identifier> {
    Identifier::from_parts("tweakeroo", "map_preview").ok()
}

/// Keeps the texture at the hovered map's pixels.
pub fn tick(host: &mut dyn ClientHost) {
    let want = with(|h| {
        h.want = h.want.filter(|w| w.1 < 10).map(|w| (w.0, w.1 + 1));
        h.want
    });
    let Some((map, _)) = want else { return };
    let (Some(state), Some(id)) = (host.client_session().client_level().and_then(|l| l.map_data(host, map)), id()) else { return };
    let (created, same) = with(|h| (h.created, h.shown.as_ref().is_some_and(|s| s.0 == map && s.1 == state.colors)));
    if same {
        return;
    }
    let states = host.block_states();
    let table: Vec<[u8; 4]> = (0..=255).map(|c| states.map_color_rgba(c).unwrap_or([0; 4])).collect();
    let rgba: Vec<u8> = state.colors.iter().flat_map(|c| table[usize::from(*c)]).collect();
    let done = if created { host.update_dynamic_texture(&id, 128, 128, &rgba) } else { host.create_dynamic_texture(&id, 128, 128, &rgba) };
    if matches!(done, Ok(()) | Err(mod_api::DynamicTextureError::NameTaken)) {
        with(|h| {
            h.created = true;
            h.shown = done.is_ok().then_some((map, state.colors));
        });
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, stack: &ItemStack, at: (i32, i32), size: i32) {
    let map = component(host, stack, "minecraft:map_id").as_ref().and_then(number).map(|n| n as i32);
    let state = map.filter(|m| host.client_session().client_level().and_then(|l| l.map_data(host, *m)).is_some());
    let (x, y) = (at.0 + 8, at.1 - size - 20);
    let back = if state.is_none() { "map_background" } else { "map_background_checkerboard" };
    let texture = |id: Identifier, x: i32, y: i32, size: i32, tex: i32| GuiDraw::Texture {
        id,
        x,
        y,
        w: size,
        h: size,
        uv: [0.0, 0.0],
        src: [tex, tex],
        tex: [tex, tex],
        color: u32::MAX,
    };
    let Ok(back) = Identifier::from_parts("minecraft", &format!("textures/map/{back}.png")) else { return };
    let mut out = vec![texture(back, x, y, size, 64)];
    if let Some(map) = state {
        with(|h| h.want = Some((map, 0)));
        let (ready, decorations) = with(|h| (h.shown.as_ref().is_some_and(|s| s.0 == map), h.decorations.clone()));
        if let Some(id) = id().filter(|_| ready) {
            let _ = draw.gui_paint(&std::mem::take(&mut out));
            let side = (size - 16) as f32;
            draw.sprite(&id.to_string(), [0.0, 0.0, 128.0, 128.0], [(x + 8) as f32, (y + 8) as f32, side, side], None);
            let scale = side / 128.0;
            out.push(GuiDraw::Push(vec![PoseOp::Translate((x + 8) as f32, (y + 8) as f32), PoseOp::Scale(scale, scale)]));
            for d in decorations {
                // `GuiGraphicsExtractor.map`: an 8 by 8 sprite turned around its place.
                out.push(GuiDraw::Push(vec![
                    PoseOp::Translate(d.at[0], d.at[1]),
                    PoseOp::Rotate(d.turn.to_radians()),
                    PoseOp::Scale(4.0, 4.0),
                    PoseOp::Translate(-0.125, 0.125),
                    PoseOp::Scale(1.0, -1.0),
                ]));
                out.push(GuiDraw::Sprite { sprite: d.sprite.into(), x: -1, y: -1, w: 2, h: 2, region: None, color: u32::MAX, blend: Blend::Textured });
                out.push(GuiDraw::Pop);
                let Some(name) = d.name else { continue };
                let text = Text::literal(name);
                let width = host.text_width(&text).unwrap_or(0) as f32;
                if width > 0.0 {
                    let s = (25.0 / width).clamp(0.0, 6.0 / 9.0);
                    out.push(GuiDraw::Push(vec![PoseOp::Translate(d.at[0] - width * s / 2.0, d.at[1] + 4.0), PoseOp::Scale(s, s)]));
                    out.push(GuiDraw::Fill { x0: -1, y0: -1, x1: width as i32, y1: 9, color: 0x8000_0000 });
                    out.push(GuiDraw::Text { text, x: 0, y: 0, color: u32::MAX, shadow: false });
                    out.push(GuiDraw::Pop);
                }
            }
            out.push(GuiDraw::Pop);
        }
    }
    let _ = draw.gui_paint(&out);
}

/// `writeMapsAsImages`: whether the game should hand over its maps, and their pixels.
static EXPORT: Mutex<bool> = Mutex::new(false);
static MAPS: Mutex<Option<Vec<(i32, Vec<u8>)>>> = Mutex::new(None);

pub fn ask_export() {
    *EXPORT.lock().unwrap_or_else(|e| e.into_inner()) = true;
}
pub fn export_wanted() -> bool {
    std::mem::take(&mut *EXPORT.lock().unwrap_or_else(|e| e.into_inner()))
}
pub fn exported(maps: Vec<(i32, Vec<u8>)>) {
    *MAPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(maps);
}

/// `StringUtils.getWorldOrServerName`.
fn world_name(host: &dyn ClientHost) -> Option<String> {
    let server = host.client_session().client_server()?;
    if server.integrated_local {
        let level = server.name.or(server.save_folder)?;
        let safe: String = level.chars().filter(|c| !"\\/:*?\"<>|\0".contains(*c)).collect();
        return Some(safe.replace("COM", "").replace("PRN", ""));
    }
    Some(server.address.map_or_else(|| "multiplayer_fallback".into(), |a| a.replace(':', "_")))
}

/// `MiscUtils.writeAllMapsAsImages`.
pub fn write(host: &dyn ClientHost) {
    let Some(maps) = MAPS.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let Some(name) = world_name(host) else { return };
    let dir = PathBuf::from("config/tweakeroo/map_images").join(name);
    let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.into()).display().to_string();
    let _ = std::fs::create_dir_all(&dir);
    if !dir.is_dir() {
        show(true, format!("Failed to create directory: {}", full(&dir)));
        return;
    }
    let states = host.block_states();
    let table: Vec<[u8; 4]> = (0..=255).map(|c| states.map_color_rgba(c).unwrap_or([0; 4])).collect();
    let count = maps.len();
    for (id, colors) in maps {
        let file = dir.join(format!("{id}.png"));
        let rgba: Vec<u8> = colors.iter().flat_map(|c| table[usize::from(*c)]).collect();
        if !ENCODER.get().is_some_and(|encode| encode(&file, &rgba)) {
            show(true, format!("Failed to write image to file: {}", full(&file)));
        }
    }
    show(false, format!("Wrote {count} maps to image files"));
}

/// `ImageIO.write(image, "png", file)`: the game's own encoder, handed over by the mixin.
static ENCODER: std::sync::OnceLock<fn(&Path, &[u8]) -> bool> = std::sync::OnceLock::new();
pub fn encoder(encode: fn(&Path, &[u8]) -> bool) {
    let _ = ENCODER.set(encode);
}

/// `InfoUtils.showGuiOrInGameMessage`: the box over the hotbar, for five seconds.
static BOX: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn show(error: bool, text: String) {
    let text = format!("{}{text}\u{a7}r", if error { "\u{a7}c" } else { "\u{a7}f" });
    BOX.lock().unwrap_or_else(|e| e.into_inner()).push((text, Instant::now() + Duration::from_secs(5)));
}

/// `InfoUtils.renderInGameMessages`, `MessageRenderer.drawMessages`.
pub fn messages(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let list: Vec<String> = {
        let mut list = BOX.lock().unwrap_or_else(|e| e.into_inner());
        let out = list.iter().map(|m| m.0.clone()).collect();
        let now = Instant::now();
        list.retain(|m| m.1 > now);
        out
    };
    if list.is_empty() {
        return;
    }
    let split: Vec<Vec<Text>> =
        list.iter().map(|t| host.text_split(&Text::literal(t.clone()), 380).unwrap_or_default()).collect();
    let height = split.iter().map(|l| l.len() as i32 * 10 + 4).sum::<i32>() + 20;
    let [w, h] = draw.size().map(|v| v as i32);
    let (x, y) = (w / 2 - 200, h - 76 - height);
    let mut d = vec![
        GuiDraw::Blit {
            texture: "gui/inworld_menu_list_background".into(),
            blend: Blend::Textured,
            x,
            y,
            w: 400,
            h: height,
            uv: [0.0, 0.0],
            src: [400, height],
            tex: [256, 256],
            color: u32::MAX,
        },
        GuiDraw::Fill { x0: x, y0: y, x1: x + 400, y1: y + height, color: 0xa000_0000 },
    ];
    let mut at = y + 10;
    for lines in split {
        for text in lines {
            d.push(GuiDraw::Text { text, x: x + 10, y: at, color: u32::MAX, shadow: false });
            at += 10;
        }
        at += 3;
    }
    let _ = draw.gui_paint(&d);
}

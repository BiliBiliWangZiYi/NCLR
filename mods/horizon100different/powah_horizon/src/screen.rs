//! Upstream's `lib/client/screen`: `PowahBaseContainerScreen`,
//! `PowahBaseBlockEntityScreen`, `PowahBaseEnergyScreen`, `Texture`,
//! `IconButton`, plus `Util.numFormat`/`addCommas`.
//!
//! Positions are GUI pixels from the screen's top left (`leftPos`, `topPos`).
//! The side config and redstone buttons hang off the screen's right edge.

use mod_api::{ClientHost, DrawContext};

use crate::kit::gui_draw::{Rect, hit};
use crate::machine::{self, BTN_ALL_SIDES, BTN_REDSTONE, D_FLAGS, D_REDSTONE, data_side};

/// `lollipop:textures/gui/container/button_ov.png`, carried as powah's.
const BUTTON_OV: &str = "powah:gui/lollipop/button_ov";

/// `Texture`: a part of a 256x256 GUI texture.
#[derive(Clone, Copy)]
pub(crate) struct Tex {
    pub id: &'static str,
    pub w: f32,
    pub h: f32,
    pub u: f32,
    pub v: f32,
}

impl Tex {
    pub(crate) const fn new(id: &'static str, w: f32, h: f32, u: f32, v: f32) -> Self {
        Tex { id, w, h, u, v }
    }

    /// `Texture.draw`.
    pub(crate) fn draw(&self, draw: &mut dyn DrawContext, at: [f32; 2]) {
        draw.sprite(self.id, [self.u, self.v, self.w, self.h], [at[0], at[1], self.w, self.h], None);
    }

    /// `Texture.drawScalableW`: the left `size` (0..=1) of it.
    pub(crate) fn draw_scalable_w(&self, draw: &mut dyn DrawContext, size: f32, at: [f32; 2]) {
        let w = (size.clamp(0.0, 1.0) * self.w).floor();
        if w > 0.0 {
            draw.sprite(self.id, [self.u, self.v, w, self.h], [at[0], at[1], w, self.h], None);
        }
    }

    /// `Texture.drawScalableH`: the bottom `size` (0..=1) of it.
    pub(crate) fn draw_scalable_h(&self, draw: &mut dyn DrawContext, size: f32, at: [f32; 2]) {
        let h = (size.clamp(0.0, 1.0) * self.h).floor();
        if h > 0.0 {
            let off = self.h - h;
            draw.sprite(self.id, [self.u, self.v + off, self.w, h], [at[0], at[1] + off, self.w, h], None);
        }
    }
}

const CONFIG_BTN_BG: Tex = Tex::new(BUTTON_OV, 23.0, 25.0, 0.0, 0.0);
const CONFIG_BTN: Tex = Tex::new(BUTTON_OV, 5.0, 5.0, 23.0, 16.0);
/// `Texture.CONFIG` by transfer type: all, extract (out), receive (in), none.
const CONFIG: [Tex; 4] = [
    Tex::new(BUTTON_OV, 5.0, 5.0, 28.0, 16.0),
    Tex::new(BUTTON_OV, 5.0, 5.0, 33.0, 16.0),
    Tex::new(BUTTON_OV, 5.0, 5.0, 38.0, 16.0),
    Tex::new(BUTTON_OV, 5.0, 5.0, 43.0, 16.0),
];
const REDSTONE_BTN_BG: Tex = Tex::new(BUTTON_OV, 15.0, 16.0, 23.0, 0.0);
/// `Texture.REDSTONE` by mode: ignore, on, off.
const REDSTONE: [Tex; 3] = [
    Tex::new(BUTTON_OV, 9.0, 8.0, 38.0, 0.0),
    Tex::new(BUTTON_OV, 9.0, 8.0, 38.0, 8.0),
    Tex::new(BUTTON_OV, 9.0, 8.0, 47.0, 0.0),
];

/// `ARGB.black(0.4f)`, the screens' text.
pub(crate) const TEXT: u32 = 0x6600_0000;
/// `drawTitle`'s colour.
const TITLE: u32 = 0xFF99_9999;

/// `getSideButtonOffsets(6)`, by `Direction` (down, up, north, south, west, east).
const SIDE_OFFSETS: [[f32; 2]; 6] = [[0.0, 6.0], [0.0, -6.0], [0.0, 0.0], [6.0, 6.0], [-6.0, 0.0], [6.0, 0.0]];
pub(crate) const SIDE_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
pub(crate) const SIDE_FALLBACK: [&str; 6] = ["Down", "Up", "North", "South", "West", "East"];

/// Where `PowahBaseEnergyScreen` puts its buttons on a screen `width` wide.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub width: f32,
    pub config: bool,
    pub redstone: bool,
}

impl Layout {
    /// `addSideConfigButtons(0, 4)`: one side's button.
    fn side_button(&self, i: usize) -> Rect {
        let [dx, dy] = SIDE_OFFSETS[i];
        [self.width + 8.0 + dx, 4.0 + 10.0 + dy, 5.0, 5.0]
    }

    fn all_button(&self) -> Rect {
        [self.width + 14.0, 4.0 + 4.0, 5.0, 5.0]
    }

    /// `addRedstoneButton(0, 31)`.
    fn redstone_button(&self) -> Rect {
        [self.width + 2.0, 31.0 + 3.0, 9.0, 8.0]
    }

    /// `drawBackground`'s button backgrounds, then the buttons.
    pub(crate) fn draw(&self, draw: &mut dyn DrawContext, origin: [f32; 2], data: &[i32]) {
        let o = |r: Rect| [origin[0] + r[0], origin[1] + r[1]];
        if self.config {
            let up = self.side_button(1);
            CONFIG_BTN_BG.draw(draw, o([up[0] - 8.0, up[1] - 4.0, 0.0, 0.0]));
            for i in 0..6 {
                CONFIG[data_side(data, i) as usize].draw(draw, o(self.side_button(i)));
            }
            CONFIG_BTN.draw(draw, o(self.all_button()));
        }
        if self.redstone {
            let rs = self.redstone_button();
            REDSTONE_BTN_BG.draw(draw, o([rs[0] - 2.0, rs[1] - 4.0, 0.0, 0.0]));
            REDSTONE[redstone(data) as usize].draw(draw, o(rs));
        }
    }

    /// The menu button under `at`.
    pub(crate) fn click(&self, at: [f32; 2]) -> Option<i32> {
        if self.config {
            if let Some(i) = (0..6).find(|&i| hit(at, self.side_button(i))) {
                return Some(i as i32);
            }
            if hit(at, self.all_button()) {
                return Some(BTN_ALL_SIDES);
            }
        }
        if self.redstone && hit(at, self.redstone_button()) {
            return Some(BTN_REDSTONE);
        }
        None
    }

    /// The buttons' tooltips (`IconButton.setTooltipSupplier`).
    pub(crate) fn tooltip(&self, host: &dyn ClientHost, at: [f32; 2], data: &[i32]) -> Option<Vec<String>> {
        let facing = tr(host, "info.lollipop.facing", "Facing");
        if self.config {
            if let Some(i) = (0..6).find(|&i| hit(at, self.side_button(i))) {
                let side = tr(host, &format!("info.lollipop.side.{}", SIDE_NAMES[i]), SIDE_FALLBACK[i]);
                return Some(vec![format!("§7{facing}: §8{side}"), transfer_line(host, data_side(data, i))]);
            }
            if hit(at, self.all_button()) {
                let all = tr(host, "info.lollipop.all", "All");
                return Some(vec![format!("§7{facing}: §8{all}"), transfer_line(host, data_side(data, 1))]);
            }
        }
        if self.redstone && hit(at, self.redstone_button()) {
            let mode = redstone(data) as usize;
            let color = ["§8", "§c", "§4"][mode];
            let name = tr(host, machine::REDSTONE_KEYS[mode], machine::REDSTONE_FALLBACK[mode]);
            return Some(vec![format!("§7{}: {color}{name}", tr(host, "info.lollipop.redstone", "Redstone"))]);
        }
        None
    }
}

/// `Texture.REDSTONE` for the block's mode, where a screen puts it itself.
pub(crate) fn draw_redstone(draw: &mut dyn DrawContext, at: [f32; 2], data: &[i32]) {
    REDSTONE[redstone(data) as usize].draw(draw, at);
}

/// `RedstoneMode.getDisplayName`, a redstone button's tooltip.
pub(crate) fn redstone_line(host: &dyn ClientHost, data: &[i32]) -> String {
    let mode = redstone(data) as usize;
    let color = ["§8", "§c", "§4"][mode];
    let name = tr(host, machine::REDSTONE_KEYS[mode], machine::REDSTONE_FALLBACK[mode]);
    format!("§7{}: {color}{name}", tr(host, "info.lollipop.redstone", "Redstone"))
}

fn redstone(data: &[i32]) -> i32 {
    data.get(D_REDSTONE).copied().unwrap_or(0).clamp(0, 2)
}

pub(crate) fn creative(data: &[i32]) -> bool {
    data.get(D_FLAGS).copied().unwrap_or(0) & 1 != 0
}

/// `Transfer.getDisplayName`.
pub(crate) fn transfer_line(host: &dyn ClientHost, t: i32) -> String {
    let t = t.clamp(0, 3) as usize;
    let color = if t == machine::NONE as usize { "§4" } else { "§8" };
    let mode = tr(host, "info.lollipop.io.mode", "I/O Mode");
    format!("§7{mode}: {color}{}", tr(host, machine::TRANSFER_KEYS[t], machine::TRANSFER_FALLBACK[t]))
}

pub(crate) fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    crate::kit::lang::tr(host, key, fallback)
}

/// `PowahBaseContainerScreen.drawTitle(0, 0)`: the block's name centred
/// above the screen.
pub(crate) fn draw_title(host: &dyn ClientHost, draw: &mut dyn DrawContext, origin: [f32; 2], width: f32, block: &str) {
    let title = crate::kit::lang::name_of(host, block);
    let w = draw.text_width(&title);
    draw.text(&title, [origin[0] + (width / 2.0).floor() - (w / 2.0).floor(), origin[1] - 14.0], TITLE, true);
}

/// `Util.numFormat`: 1.2k, 45M, 2B.
pub(crate) fn num_format(value: i64) -> String {
    if value < 0 {
        return format!("-{}", num_format(value.saturating_neg()));
    }
    if value < 1000 {
        return value.to_string();
    }
    const SUFFIXES: [(i64, &str); 6] = [
        (1_000_000_000_000_000_000, "E"),
        (1_000_000_000_000_000, "P"),
        (1_000_000_000_000, "T"),
        (1_000_000_000, "B"),
        (1_000_000, "M"),
        (1_000, "k"),
    ];
    let (divide_by, suffix) = SUFFIXES.iter().find(|(d, _)| value >= *d).copied().unwrap_or((1000, "k"));
    let truncated = value / (divide_by / 10);
    let has_decimal = truncated < 100 && truncated % 10 != 0;
    if has_decimal {
        format!("{}{suffix}", truncated as f64 / 10.0)
    } else {
        format!("{}{suffix}", truncated / 10)
    }
}

/// `Util.addCommas`: `NumberFormat.getInstance(Locale.ROOT)`.
pub(crate) fn add_commas(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// The `powah:fluids` atlas (`assets/powah/atlases/fluids.json`): vanilla's fluid
/// textures by name, so none of the game's files travel with the mod.
pub(crate) fn register_fluid_atlas(event: &mut mod_api::RegisterTextureAtlasesEvent<'_>) {
    if let Ok(id) = mod_api::Identifier::parse("powah:fluids") {
        event.atlases.push(mod_api::TextureAtlasRegistration { atlas: id.clone(), definition: id });
    }
}

/// `Draw.gaugeV` with a fluid's still sprite: the bottom `fill` (0..=1) of a
/// `w`×`h` area at `at`, tiled 16×16 from the bottom up. `sprite` is the
/// game's own texture, through the `powah:fluids` atlas; `flat` fills in for it
/// when the atlas lacks it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_fluid(draw: &mut dyn DrawContext, sprite: &str, tint: Option<u32>, flat: u32, at: [f32; 2], w: f32, h: f32, fill: f32) {
    let filled = (fill.clamp(0.0, 1.0) * h).floor();
    let mut y = 0.0;
    while y < filled {
        let th = (filled - y).min(16.0);
        let mut x = 0.0;
        while x < w {
            let tw = (w - x).min(16.0);
            let top = at[1] + h - y - th;
            let dst = [at[0] + x, top, tw, th];
            if !draw.sprite(sprite, [0.0, 16.0 - th, tw, th], dst, tint) {
                draw.fill(dst, flat);
            }
            x += tw;
        }
        y += th;
    }
}

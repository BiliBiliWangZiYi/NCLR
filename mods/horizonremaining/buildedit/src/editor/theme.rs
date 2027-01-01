//! How everything looks: colours by their role and the few sizes there are. Nothing else in the
//! mod names a colour or a size of its own for windows; the Left Alt menu takes its colours here
//! too.
use super::config::{CLEAREST, Look};
use egui::{Color32, CornerRadius, Margin, Stroke, Visuals};
use std::sync::{Mutex, PoisonError};

/// The spacing step. Gaps are one, two or three of it.
pub const GAP: f32 = 4.0;
/// The height of every control in a row of a form; rows stand [`APART`] from each other.
pub const ROW: f32 = 24.0;
pub const APART: f32 = 6.0;
/// The height of buttons, of the preset list and of search fields.
pub const TALL: f32 = 28.0;
/// The room at the sides of a panel.
pub const SIDE: f32 = 16.0;
/// How far the rows of a group stand in.
pub const INSET: f32 = 15.0;
/// Text sizes. 17 are the values of main settings, 18 the name of the tool.
pub const BODY: f32 = 13.0;
pub const SMALL: f32 = 12.0;
pub const TITLE: f32 = 15.0;
pub const LARGE: f32 = 17.0;
pub const NAME: f32 = 18.0;
/// Pictures in rows of text, and in the tool rail.
pub const ICON: f32 = 17.0;
pub const TOOL: f32 = 22.0;
/// Corners of controls and of cards and windows.
pub const CARD: f32 = 7.0;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// The menu, the status bar, the bed of joined buttons; the world shows through
    /// a little, as in `ground`, which panels and windows are painted with.
    pub deep: Color32,
    pub ground: Color32,
    /// Menus, lists and windows that float: they often lie over text.
    pub float: Color32,
    /// The panels' colour without the world, to mix and measure with.
    pub panel: Color32,
    /// Buttons and other controls: a veil over what they stand on. `hover` is for the mouse and the
    /// chosen part of a group, `press` for one held down.
    pub field: Color32,
    pub hover: Color32,
    pub press: Color32,
    pub line: Color32,
    /// What a slider or a switch that is off runs in.
    pub track: Color32,
    pub text: Color32,
    pub weak: Color32,
    /// Pictures of tools and buttons.
    pub icon: Color32,
    /// Only for what is on, chosen, or the filled part of a slider; `on_accent` stands on it.
    pub accent: Color32,
    pub on_accent: Color32,
    /// Hover cards.
    pub card: Color32,
    pub error: Color32,
}
/// The place a block lies in: sunk in, with an edge; blue when it is the one in hand.
pub fn tile(ui: &egui::Ui, rect: egui::Rect, live: bool, on: bool) {
    let t = now();
    let ground = Color32::from_black_alpha(match (t.dark, live) { (true, false) => 84, (true, true) => 40, (false, false) => 20, (false, true) => 8 });
    let edge = if on { egui::Stroke::new(2.0, t.accent) } else { egui::Stroke::new(1.0, if live { t.weak } else { t.line }) };
    ui.painter().rect(rect, 4.0, ground, edge, egui::StrokeKind::Inside);
}
pub fn mix(a: Color32, b: Color32, part: f32) -> Color32 {
    let f = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * part).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
/// How far apart two colours are, 1 to 21 (WCAG); text needs 4.5.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let f = |v: u8| if v < 11 { f32::from(v) / 255.0 / 12.92 } else { ((f32::from(v) / 255.0 + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b()) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}
/// How much more solid than the panels the bars and the hover cards are.
const BARS: f32 = 0.04;
const CARDS: f32 = 0.06;
impl Theme {
    pub fn of(l: &Look) -> Self {
        let c = |v: [u8; 4]| Color32::from_rgb(v[0], v[1], v[2]);
        let (panel, text, accent) = (c(l.panel), c(l.text), c(l.accent));
        let solid = if l.solid.is_finite() { l.solid.clamp(CLEAREST, 1.0) } else { 1.0 };
        let see = |c: Color32, more: f32| c.gamma_multiply((solid + more).min(1.0));
        let veil = |part: f32| (if l.dark { Color32::WHITE } else { Color32::BLACK }).gamma_multiply(part);
        Self {
            dark: l.dark,
            deep: see(mix(panel, if l.dark { Color32::BLACK } else { Color32::WHITE }, 0.355), BARS),
            ground: see(panel, 0.0),
            float: see(panel, 0.08),
            panel,
            field: veil(0.09),
            hover: veil(0.17),
            press: veil(0.24),
            line: veil(0.1),
            track: veil(0.24),
            text,
            weak: mix(text, panel, if l.dark { 0.277 } else { 0.2 }),
            icon: mix(text, panel, 0.044),
            accent,
            on_accent: Color32::WHITE,
            card: see(if l.dark { mix(panel, Color32::BLACK, 0.484) } else { Color32::WHITE }, CARDS),
            error: if l.dark { Color32::from_rgb(240, 131, 113) } else { Color32::from_rgb(170, 40, 34) },
        }
    }
}
static NOW: Mutex<Option<Theme>> = Mutex::new(None);
/// The colours in use.
pub fn now() -> Theme {
    *NOW.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| Theme::of(&Look::dark()))
}
/// The colours of a script.
pub struct Code {
    pub comment: Color32,
    pub string: Color32,
    pub number: Color32,
    pub keyword: Color32,
    pub directive: Color32,
    pub known: Color32,
    /// Behind a line with a mistake.
    pub wrong: Color32,
}
pub fn code() -> Code {
    let t = now();
    let c = |r, g, b| if t.dark { Color32::from_rgb(r, g, b) } else { mix(Color32::from_rgb(r, g, b), Color32::BLACK, 0.55) };
    Code { comment: t.weak, string: c(160, 205, 160), number: c(150, 206, 206), keyword: c(200, 170, 226), directive: c(200, 170, 226), known: c(140, 190, 236), wrong: t.error.gamma_multiply(0.25) }
}
/// 0xAARRGGBB, as the game's own interface takes colours.
pub fn argb(c: Color32) -> u32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    u32::from_be_bytes([a, r, g, b])
}

/// Bold text: headings, values, what is chosen.
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bold".into()))
}
pub fn body(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}
/// Archivo in two weights (`fonts/`, OFL 1.1), its figures all equally wide; what it lacks comes
/// from Ubuntu Light and Hack, which the text tool uses too. egui's emoji fonts are left out.
pub fn fonts() -> egui::FontDefinitions {
    use egui::{FontData, FontFamily};
    let mut f = egui::FontDefinitions::empty();
    let others = ["light", "mono"].map(str::to_owned);
    for (name, data) in others.iter().zip([epaint_default_fonts::UBUNTU_LIGHT, epaint_default_fonts::HACK_REGULAR]) {
        f.font_data.insert(name.clone(), std::sync::Arc::new(FontData::from_static(data)));
    }
    f.families.insert(FontFamily::Monospace, others.iter().rev().cloned().collect());
    for (name, data) in [("medium", &include!("fonts/medium.rs")[..]), ("bold", &include!("fonts/bold.rs")[..])] {
        f.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(data)));
        let family = if name == "bold" { FontFamily::Name("bold".into()) } else { FontFamily::Proportional };
        f.families.insert(family, std::iter::once(name.to_owned()).chain(others.iter().cloned()).collect());
    }
    f
}

pub fn apply(ctx: &egui::Context, l: &Look) {
    let t = Theme::of(l);
    *NOW.lock().unwrap_or_else(PoisonError::into_inner) = Some(t);
    let mut v = if l.dark { Visuals::dark() } else { Visuals::light() };
    let round = CornerRadius::same(l.rounding);
    (v.window_fill, v.panel_fill, v.window_stroke) = (t.ground, t.ground, Stroke::NONE);
    (v.window_corner_radius, v.menu_corner_radius) = (CornerRadius::same(CARD as u8), CornerRadius::same(CARD as u8));
    let shadow = egui::Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(if l.dark { 150 } else { 60 }) };
    // A shadow would shine through a window and make it darker than the panels.
    (v.window_shadow, v.popup_shadow) = (egui::Shadow::NONE, shadow);
    (v.extreme_bg_color, v.faint_bg_color) = (t.deep, t.field);
    v.text_edit_bg_color = Some(t.deep);
    v.weak_text_color = Some(t.weak);
    (v.selection.bg_fill, v.selection.stroke) = (t.accent, Stroke::new(1.0, t.on_accent));
    (v.hyperlink_color, v.warn_fg_color, v.error_fg_color) = (t.text, t.error, t.error);
    // Coverage as it is: egui makes light text on dark bolder than the font.
    v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::Off;
    v.window_highlight_topmost = false;
    let w = &mut v.widgets;
    for (w, fill, line, text) in [
        (&mut w.noninteractive, t.field, Stroke::new(1.0, t.line), t.text),
        (&mut w.inactive, t.field, Stroke::NONE, t.text),
        (&mut w.hovered, t.hover, Stroke::NONE, t.text),
        (&mut w.active, t.press, Stroke::NONE, t.text),
        (&mut w.open, t.hover, Stroke::NONE, t.text),
    ] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke) = (fill, fill, line);
        (w.fg_stroke, w.corner_radius, w.expansion) = (Stroke::new(1.0, text), round, 0.0);
    }
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles = [
            (TextStyle::Body, body(BODY)),
            (TextStyle::Button, body(BODY)),
            (TextStyle::Heading, bold(TITLE)),
            (TextStyle::Small, body(SMALL)),
            (TextStyle::Monospace, FontId::new(BODY - 1.0, FontFamily::Monospace)),
        ].into();
        let p = &mut s.spacing;
        p.item_spacing = egui::vec2(APART, APART);
        p.button_padding = egui::vec2(10.0, 3.0);
        p.interact_size = egui::vec2(ROW, ROW);
        p.menu_margin = Margin::same(6);
        p.window_margin = Margin::symmetric(SIDE as i8, 13);
        p.indent = INSET;
        p.tooltip_width = 292.0;
        p.scroll = egui::style::ScrollStyle { bar_width: 5.0, floating_allocated_width: 0.0, ..egui::style::ScrollStyle::floating() };
        s.interaction.selectable_labels = false;
        s.animation_time = 0.08;
    });
}
pub fn dock(ui: &egui::Ui) -> egui_dock::Style {
    let t = now();
    let clear = Color32::TRANSPARENT;
    let mut s = egui_dock::Style::from_egui(ui.style());
    (s.separator.width, s.separator.extra, s.separator.extra_interact_width) = (1.0, 80.0, 6.0);
    (s.separator.color_idle, s.separator.color_hovered, s.separator.color_dragged) = (t.deep, t.track, t.accent);
    s.main_surface_border_stroke = Stroke::NONE;
    s.buttons.show_tab_bar_size = 0.0;
    s.buttons.show_tab_bar_hover_expand = 0.0;
    s.tab_bar.height = 38.0;
    s.tab_bar.inner_margin = Margin { left: 8, right: 0, top: 0, bottom: 0 };
    (s.tab_bar.bg_fill, s.tab_bar.hline_color, s.tab_bar.corner_radius) = (t.ground, t.line, CornerRadius::ZERO);
    // The names stand free; `Tabs::on_tab_button` marks the one in front.
    for (tab, text) in [
        (&mut s.tab.active, t.text),
        (&mut s.tab.focused, t.text),
        (&mut s.tab.active_with_kb_focus, t.accent),
        (&mut s.tab.focused_with_kb_focus, t.accent),
        (&mut s.tab.inactive, t.weak),
        (&mut s.tab.inactive_with_kb_focus, t.accent),
        (&mut s.tab.hovered, t.text),
    ] {
        (tab.bg_fill, tab.text_color, tab.outline_color, tab.corner_radius) = (clear, text, clear, CornerRadius::ZERO);
    }
    s.tab.spacing = 2.0;
    s.tab.hline_below_active_tab_name = true;
    s.tab.tab_body.inner_margin = Margin { left: SIDE as i8, right: SIDE as i8, top: 11, bottom: 8 };
    s.tab.tab_body.hidden_tab_bar_drag_height = Some(8.0);
    (s.tab.tab_body.bg_fill, s.tab.tab_body.stroke, s.tab.tab_body.corner_radius) = (t.ground, Stroke::NONE, CornerRadius::ZERO);
    s.overlay.selection_color = t.accent.gamma_multiply(0.35);
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_character_of_the_windows_has_a_picture() {
        use skrifa::MetadataProvider;
        let f = super::fonts();
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Name("bold".into()), egui::FontFamily::Monospace] {
            let has = |c: char| f.families[&family].iter().any(|n| skrifa::FontRef::new((*f.font_data[n].font).as_ref()).unwrap().charmap().map(c).is_some());
            // Not the arrow of a menu in a menu: egui draws it with its emoji font, and we have none such.
            for c in (' '..='~').chain("\u{2212}\u{b0}\u{b1}\u{e4}\u{f6}\u{fc}\u{df}\u{e9}\u{2026}".chars()) {
                assert!(has(c), "{family:?} lacks {c:?}");
            }
        }
    }
    use super::*;
    /// `over` painted on a solid colour.
    fn on(under: Color32, over: Color32) -> Color32 {
        let k = 1.0 - f32::from(over.a()) / 255.0;
        let f = |u: u8, o: u8| (f32::from(u) * k + f32::from(o)).round() as u8;
        Color32::from_rgb(f(under.r(), over.r()), f(under.g(), over.g()), f(under.b(), over.b()))
    }
    #[test]
    fn the_colours_are_the_approved_ones() {
        let t = Theme::of(&Look::dark());
        let near = |a: Color32, b: [u8; 4]| a.to_srgba_unmultiplied().iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        for (name, c, want) in [
            ("deep", t.deep, [20, 20, 20, 237]), ("panel", t.ground, [31, 31, 31, 227]), ("raise", t.field, [255, 255, 255, 23]), ("lift", t.hover, [255, 255, 255, 43]), ("line", t.line, [255, 255, 255, 26]),
            ("rail", t.track, [255, 255, 255, 61]), ("text", t.text, [237, 237, 237, 255]), ("weak", t.weak, [180, 180, 180, 255]), ("icon", t.icon, [228, 228, 228, 255]), ("blue", t.accent, [61, 127, 217, 255]), ("card", t.card, [16, 16, 16, 242]),
        ] {
            assert!(near(c, want), "{name}: {:?}", c.to_srgba_unmultiplied());
        }
    }
    #[test]
    fn text_can_be_read_over_snow_sky_and_night() {
        for l in [Look::dark(), Look::light()] {
            let t = Theme::of(&l);
            for (world, behind) in [("snow", Color32::from_rgb(249, 254, 254)), ("sky", Color32::from_rgb(122, 168, 255)), ("night", Color32::from_rgb(6, 6, 12))] {
                let (panel, deep, card) = (on(behind, t.ground), on(behind, t.deep), on(behind, t.card));
                for (name, text, on) in [
                    ("text", t.text, panel), ("weak", t.weak, panel), ("text on controls", t.text, on(panel, t.field)), ("text on chosen parts", t.text, on(panel, t.press)),
                    ("text on bars", t.text, deep), ("weak on bars", t.weak, deep), ("weak in fields", t.weak, on(panel, t.deep)), ("text on cards", t.text, card), ("weak on cards", t.weak, card), ("error", t.error, panel),
                ] {
                    assert!(contrast(text, on) >= 4.5, "{name} over {world}, dark {}: {:.1}", l.dark, contrast(text, on));
                }
            }
        }
    }
    #[test]
    fn chosen_text_can_be_read() {
        for dark in [true, false] {
            let ctx = egui::Context::default();
            apply(&ctx, &Look { dark, ..Look::default() });
            let s = ctx.global_style().visuals.selection;
            assert!(contrast(s.stroke.color, s.bg_fill) >= 3.9, "dark {dark}");
        }
    }
}

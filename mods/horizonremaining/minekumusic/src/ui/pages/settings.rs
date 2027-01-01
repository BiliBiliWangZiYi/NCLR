//! Port of upstream `SettingsPage.kt` (9 categories, live config bindings, hotkey capture, color picker helpers).

use std::collections::HashMap;

use super::super::action::{Action, DragState, FieldId};
use super::super::anim::{JellyPill, Spring};
use super::super::canvas::Ui;
use super::super::context::RenderCtx;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::textfield::TextField;
use super::super::theme::{self, ColorF};
use super::super::widgets::{labeled_slider, scrollbar};
use crate::config::catalog::{find_setting, ValueKind};
use crate::keys;
use crate::module_state::ModuleRegistry;

pub const CATEGORY_KEYS: [(&str, &str); 9] = [
    ("General", "通用"),
    ("Playback", "播放"),
    ("3D lyrics", "3D 歌词"),
    ("Lyric effects", "歌词特效"),
    ("Cockpit lyrics", "座舱歌词"),
    ("Dance", "跳舞律动"),
    ("On-screen", "屏幕组件"),
    ("Hotkeys", "快捷键"),
    ("About", "关于"),
];

pub const HOTKEY_ROWS: [(&'static str, &str, &str); 7] = [
    ("openKey", "Open / close player", "打开 / 关闭播放器"),
    ("keyPause", "Play / Pause", "播放 / 暂停"),
    ("keyPrev", "Previous track", "上一首"),
    ("keyNext", "Next track", "下一首"),
    ("keyVolUp", "Volume up", "增大音量"),
    ("keyVolDown", "Volume down", "减小音量"),
    ("keyLyrics", "Toggle 3D lyrics", "显示 / 隐藏歌词"),
];

pub struct ColorDialogState {
    pub module: &'static str,
    pub key: &'static str,
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl ColorDialogState {
    pub fn from_hex(module: &'static str, key: &'static str, hex: &str) -> Self {
        let (r, g, b) = hex_to_rgb8(hex).unwrap_or((0x8E, 0xC5, 0xFF));
        let (h, s, v) = rgb_to_hsv(r, g, b);
        Self { module, key, h, s, v }
    }

    pub fn rgb(&self) -> (u8, u8, u8) {
        hsv_to_rgb(self.h, self.s, self.v)
    }

    pub fn hex(&self) -> String {
        let (r, g, b) = self.rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    pub fn color(&self) -> ColorF {
        let (r, g, b) = self.rgb();
        ColorF::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }

    pub fn set_rgb(&mut self, r: u8, g: u8, b: u8) {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        self.h = h;
        self.s = s;
        self.v = v;
    }
}

pub fn hex_to_rgb8(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = (h - h.floor()).rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r1 + m) * 255.0).round() as u8, ((g1 + m) * 255.0).round() as u8, ((b1 + m) * 255.0).round() as u8)
}

pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - rf).abs() < 1e-6 {
        ((gf - bf) / d).rem_euclid(6.0) / 6.0
    } else if (max - gf).abs() < 1e-6 {
        ((bf - rf) / d + 2.0) / 6.0
    } else {
        ((rf - gf) / d + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

pub struct SettingsState {
    pub jelly: JellyPill,
    pub switches: HashMap<String, Spring>,
    pub edit_field: TextField,
    pub edit_target: Option<(&'static str, &'static str)>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            jelly: JellyPill::default(),
            switches: HashMap::new(),
            edit_field: TextField::new(120),
            edit_target: None,
        }
    }
}

pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut SettingsState,
    modules: &ModuleRegistry,
    area: Rect,
    settings_tab: usize,
    binding: Option<&'static str>,
    scroll: f32,
    version: &str,
    update_status: &str,
) -> f32 {
    let tab = settings_tab.min(CATEGORY_KEYS.len() - 1);
    let rail_w = 184.0f32;
    let rail = Rect::new(area.x + 12.0, area.y + 10.0, rail_w, area.h - 20.0);

    for (i, (en, zh)) in CATEGORY_KEYS.iter().enumerate() {
        if i == tab {
            st.jelly.aim(format!("st{i}"), Rect::new(rail.x, rail.y + i as f32 * 37.0, rail.w, 32.0));
        }
        let _ = (en, zh);
    }
    if let Some((jy, jh, ja)) = st.jelly.frame(ui.now_ms, ui.frame_dt_ms) {
        let r = Rect::new(rail.x, jy, rail.w, jh);
        ui.card(r, ColorF::new(1.0, 1.0, 1.0, 0.10 * ja), 8.0);
        ui.stroke_card(r, 8.0, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.10 * ja));
    }
    for (i, (en, zh)) in CATEGORY_KEYS.iter().enumerate() {
        let r = Rect::new(rail.x, rail.y + i as f32 * 37.0, rail.w, 32.0);
        let sel = i == tab;
        ui.text(lbl_for(ctx, en, zh), r.x + 13.0, r.y + 9.0, 12.0, if sel { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
        ui.hit(r, Action::OpenSettingsTab(i));
    }

    let content = Rect::new(area.x + rail_w + 24.0, area.y + 10.0, area.w - rail_w - 44.0, area.h - 20.0);
    let y_start = content.y + 4.0;
    ui.text(lbl_for(ctx, CATEGORY_KEYS[tab].0, CATEGORY_KEYS[tab].1), content.x + 4.0, content.y, 20.0, theme::TEXT_PRIMARY);
    let list_r = Rect::new(content.x, content.y + 34.0, content.w, (content.bottom() - content.y - 34.0).max(60.0));

    let mut max_content_h = 0.0f32;
    let mut virtual_end = list_r.y;
    let mut y = list_r.y + 6.0 - scroll.clamp(0.0, 1_000_000.0);
    let _ = y_start;
    if ui.begin_clip(list_r) {
        match tab {
            0 => tab_general(ui, ctx, st, modules, content, &mut y, &mut virtual_end, binding, version, update_status),
            1 => tab_playback(ui, ctx, st, content, &mut y, &mut virtual_end),
            2 => tab_3d_lyrics(ui, ctx, st, modules, content, &mut y, &mut virtual_end),
            3 => tab_effects(ui, ctx, st, content, &mut y, &mut virtual_end),
            4 => tab_cockpit(ui, ctx, st, content, &mut y, &mut virtual_end),
            5 => tab_dance(ui, ctx, st, content, &mut y, &mut virtual_end),
            6 => tab_onscreen(ui, ctx, st, modules, content, &mut y, &mut virtual_end),
            7 => tab_hotkeys(ui, ctx, content, &mut y, &mut virtual_end, binding),
            8 => tab_about(ui, ctx, content, &mut y, &mut virtual_end, version, update_status),
            _ => {}
        }
        ui.end_clip();
    }
    max_content_h = (virtual_end - list_r.y + scroll).max(list_r.h);
    let sc = scroll.clamp(0.0, (max_content_h - list_r.h).max(0.0));
    let sb = Rect::new(area.right() - 12.0, list_r.y, 6.0, list_r.h);
    scrollbar(ui, "settings", sb, sc, max_content_h, list_r.h);
    max_content_h
}

fn lbl_for<'a>(ctx: &RenderCtx<'_>, en: &'a str, zh: &'a str) -> &'a str {
    if ctx.zh() { zh } else { en }
}

fn push_virtual_end(y: f32, h: f32, content: Rect, virtual_end: &mut f32) -> (Rect, bool) {
    let r = Rect::new(content.x + 4.0, y, content.w - 14.0, h - 3.0);
    *virtual_end = (*virtual_end).max(y + h);
    (r, r.bottom() >= content.y + 30.0 && r.y <= content.bottom())
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, module: &str, key: &str, en: &str, zh: &str, content: Rect, y: &mut f32, vend: &mut f32) {
    let cur = ctx.tree.get_bool(module, key).unwrap_or(false);
    let (r, vis) = push_virtual_end(*y, 38.0, content, vend);
    *y += 38.0;
    if !vis {
        return;
    }
    if ui.hover(r) {
        ui.card(r, ColorF::new(1.0, 1.0, 1.0, 0.035), 8.0);
    }
    ui.text(lbl_for(ctx, en, zh), r.x + 10.0, r.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
    let sw = Rect::new(r.right() - 52.0, r.center_y() - 11.0, 38.0, 22.0);
    let sp = st.switches.entry(format!("{module}:{key}")).or_insert_with(|| Spring::new(420.0, 34.0, if cur { 1.0 } else { 0.0 }));
    let sx = sp.tick(if cur { 1.0 } else { 0.0 }, ui.now_ms);
    let sv = sp.v;
    ui.toggle_switch(sw, cur, sx, sv, Action::SettingToggle { module: module_static(module), key: key_static(key) });
}

fn module_static(m: &str) -> &'static str {
    match m {
        "Lyrics" => "Lyrics",
        "DynamicIsland" => "DynamicIsland",
        "SongCard" => "SongCard",
        _ => "NeteaseMusic",
    }
}
fn key_static(k: &str) -> &'static str {
    // All keys passed by callers are string literals; resolve against catalog to return &'static str.
    for m in ["NeteaseMusic", "Lyrics", "DynamicIsland", "SongCard"] {
        if let Some(meta) = find_setting(m, k) {
            if meta.key == k {
                return meta.key;
            }
        }
    }
    "volume"
}

fn master_toggle_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, modules: &ModuleRegistry, module: &'static str, en: &str, zh: &str, content: Rect, y: &mut f32, vend: &mut f32) {
    let on = modules.is_enabled(module);
    let (r, vis) = push_virtual_end(*y, 44.0, content, vend);
    *y += 46.0;
    ui.card(r, ColorF::new(1.0, 1.0, 1.0, if vis { 0.07 } else { 0.0 }), 10.0);
    if !vis {
        return;
    }
    ui.text(lbl_for(ctx, en, zh), r.x + 12.0, r.y + 8.0, 13.0, theme::TEXT_PRIMARY);
    ui.text(&format!("{}: {}", ctx.t2("Module master switch", "模组总开关"), module), r.x + 12.0, r.y + 25.0, 10.0, theme::TEXT_TERTIARY);
    let sw = Rect::new(r.right() - 54.0, r.center_y() - 11.0, 38.0, 22.0);
    let sp = st.switches.entry(format!("module:{module}")).or_insert_with(|| Spring::new(420.0, 34.0, if on { 1.0 } else { 0.0 }));
    let sx = sp.tick(if on { 1.0 } else { 0.0 }, ui.now_ms);
    ui.toggle_switch(sw, on, sx, sp.v, Action::ToggleModule { name: module });
}

fn slider_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, module: &'static str, key: &'static str, en: &str, zh: &str, content: Rect, y: &mut f32, vend: &mut f32) {
    let Some(meta) = find_setting(module, key) else { return };
    let (min, max, dec) = match meta.kind {
        ValueKind::Float { min, max, decimals } => (min, max, decimals),
        ValueKind::Int { min, max } => (min as f32, max as f32, 0),
        _ => return,
    };
    let cur = if dec == 0 { ctx.tree.get_int(module, key).unwrap_or(min as i32) as f32 } else { ctx.tree.get_float(module, key).unwrap_or(min) };
    let frac = ((cur - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
    let val_str = if dec == 0 { format!("{}", cur.round() as i32) } else { format!("{:.*}", dec as usize, cur) };
    let (r, vis) = push_virtual_end(*y, 46.0, content, vend);
    *y += 48.0;
    if !vis {
        return;
    }
    let track = Rect::new(r.x + 10.0, r.y + 29.0, r.w - 20.0, 5.0);
    labeled_slider(ui, r, lbl_for(ctx, en, zh), &val_str, frac, DragState::SettingSlider { module, key, track });
}

fn choice_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, module: &'static str, key: &'static str, en: &str, zh: &str, options: &[(i32, &str, &str)], content: Rect, y: &mut f32, vend: &mut f32) {
    let cur = ctx.tree.get_int(module, key).unwrap_or(options.first().map(|o| o.0).unwrap_or(0));
    let (r, vis) = push_virtual_end(*y, 42.0, content, vend);
    *y += 44.0;
    if !vis {
        return;
    }
    ui.text(lbl_for(ctx, en, zh), r.x + 10.0, r.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
    let bw = ((r.w * 0.55) / options.len().max(1) as f32 - 6.0).clamp(44.0, 116.0);
    let mut bx = r.right() - 10.0 - (bw + 6.0) * options.len() as f32 + 6.0;
    for (val, oen, ozh) in options {
        let b = Rect::new(bx, r.center_y() - 13.0, bw, 26.0);
        let sel = *val == cur;
        ui.card(b, if sel { ui.accent.scale_alpha(0.28) } else { theme::CARD }, b.h * 0.5);
        ui.stroke_card(b, b.h * 0.5, 1.0, if sel { ui.accent } else { theme::PANEL_BORDER });
        let lbl = ui.trim(lbl_for(ctx, oen, ozh), bw - 8.0, 10.5);
        ui.text_center(&lbl, b.center_x(), b.center_y() - 5.0, 10.5, if sel { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
        ui.hit(b, Action::SettingChoice { module, key, value: *val });
        bx += bw + 6.0;
    }
}

fn color_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, module: &'static str, key: &'static str, en: &str, zh: &str, content: Rect, y: &mut f32, vend: &mut f32) {
    let hex = ctx.tree.get_color_hex(module, key).unwrap_or_else(|| "#8EC5FF".to_owned());
    let col = super::super::widgets::text_of_color_hex(&hex, ColorF::new(0.55, 0.77, 1.0, 1.0));
    let (r, vis) = push_virtual_end(*y, 38.0, content, vend);
    *y += 40.0;
    if !vis {
        return;
    }
    ui.text(lbl_for(ctx, en, zh), r.x + 10.0, r.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
    let sw = Rect::new(r.right() - 122.0, r.center_y() - 11.0, 112.0, 22.0);
    ui.card(sw, theme::CARD_HOVER, sw.h * 0.5);
    ui.circle(sw.x + 13.0, sw.center_y(), 7.0, col);
    ui.text(&hex, sw.x + 26.0, sw.center_y() - 5.5, 11.0, theme::TEXT_PRIMARY);
    ui.hit(sw, Action::OpenColorPicker { module, key });
}

fn section_label(ui: &mut Ui<'_>, text: &str, content: Rect, y: &mut f32, vend: &mut f32) {
    let (_, vis) = push_virtual_end(*y, 30.0, content, vend);
    let yy = *y;
    *y += 30.0;
    if vis {
        ui.text(text, content.x + 8.0, yy + 7.0, 11.5, ui.accent);
    }
}

fn action_button(ui: &mut Ui<'_>, label: &str, w: f32, primary: bool, action: Action, content: Rect, y: &mut f32, vend: &mut f32) {
    let (r, vis) = push_virtual_end(*y, 36.0, content, vend);
    *y += 38.0;
    if !vis {
        return;
    }
    let b = Rect::new(r.x + 10.0, r.y + 2.0, w.min(r.w - 20.0), 30.0);
    ui.card(b, if primary { ui.accent.scale_alpha(if ui.hover(b) { 0.95 } else { 0.8 }) } else { theme::CARD_HOVER }, b.h * 0.5);
    ui.text_center(label, b.center_x(), b.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
    ui.hit(b, action);
}

fn tab_general(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, _m: &ModuleRegistry, c: Rect, y: &mut f32, vend: &mut f32, _binding: Option<&'static str>, version: &str, update_status: &str) {
    section_label(ui, &ctx.t("Language"), c, y, vend);
    let (lr, lvis) = push_virtual_end(*y, 40.0, c, vend);
    *y += 42.0;
    if lvis {
        ui.text(&ctx.t2("Interface language", "界面语言"), lr.x + 10.0, lr.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
        for (i, (lbl, zh_on)) in [("English", false), ("中文", true)].iter().enumerate() {
            let b = Rect::new(lr.right() - 226.0 + i as f32 * 108.0, lr.center_y() - 13.0, 100.0, 26.0);
            let sel = ctx.zh() == *zh_on;
            ui.card(b, if sel { ui.accent } else { theme::CARD_HOVER }, b.h * 0.5);
            ui.text_center(lbl, b.center_x(), b.center_y() - 5.5, 11.0, theme::TEXT_PRIMARY);
            ui.hit(b, Action::SetLanguageZh(*zh_on));
        }
    }

    slider_row(ui, ctx, "NeteaseMusic", "menuFontSize", "Menu font size (%)", "菜单字号 (%)", c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "reducedChannelMotion", "Reduced channel motion", "减少频道动画", c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "checkUpdates", "Check updates automatically", "自动检查更新", c, y, vend);
    action_button(ui, &ctx.t2("Check for updates now", "立即检查更新"), 200.0, false, Action::CheckUpdatesNow, c, y, vend);
    let uy = *y - 24.0;
    if uy < c.bottom() {
        let ver_line = if update_status.is_empty() { format!("{} v{}", ctx.t("Current version"), version) } else { update_status.to_owned() };
        ui.text(&ver_line, c.x + 16.0, uy, 11.0, theme::TEXT_TERTIARY);
        *vend = (*vend).max(uy + 24.0);
        *y += 10.0;
    }
}

fn tab_playback(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, c: Rect, y: &mut f32, vend: &mut f32) {
    section_label(ui, &ctx.t("Playback"), c, y, vend);
    slider_row(ui, ctx, "NeteaseMusic", "volume", "Volume", "音量", c, y, vend);
    choice_row(ui, ctx, "NeteaseMusic", "audioQuality", "Default audio quality", "默认音质", &[(0, "Standard", "标准"), (1, "High", "高品质"), (2, "Lossless", "无损")], c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "normalize", "Loudness normalization", "响度归一化", c, y, vend);

    section_label(ui, &ctx.t2("Environmental acoustics", "环境音与声学"), c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "envAudio", "Environmental audio", "环境声学", c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "envRain", "Rain ambience", "雨声氛围", c, y, vend);
    slider_row(ui, ctx, "NeteaseMusic", "envStrength", "Effect strength", "效果强度", c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "envRays", "Show acoustic rays", "显示声学射线", c, y, vend);

    section_label(ui, &ctx.t("System media"), c, y, vend);
    toggle_row(ui, ctx, st, "NeteaseMusic", "systemMedia", "System media control", "系统媒体控制", c, y, vend);
    slider_row(ui, ctx, "NeteaseMusic", "systemMediaOffset", "Sync offset (ms)", "同步偏移 (ms)", c, y, vend);
}

fn tab_3d_lyrics(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, modules: &ModuleRegistry, c: Rect, y: &mut f32, vend: &mut f32) {
    master_toggle_row(ui, ctx, st, modules, "Lyrics", "Lyrics module", "歌词模组模块", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "worldMode", "Show 3D lyrics in world", "在世界中显示 3D 歌词", c, y, vend);

    section_label(ui, &ctx.t("Position"), c, y, vend);
    slider_row(ui, ctx, "Lyrics", "scale", "Scale", "大小缩放", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "distance", "Distance", "距离", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "spread", "Spread angle", "展开间距", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "facePlayer", "Face player", "朝向玩家", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "keepAway", "Keep away from walls", "远离遮挡", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "stayOnScreen", "Stay on screen", "保持在屏幕内", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "aboveGround", "Above ground", "高于地面", c, y, vend);

    section_label(ui, &ctx.t2("Appearance & font", "外观与字体"), c, y, vend);
    choice_row(ui, ctx, "Lyrics", "lyricColors", "Lyric color mode", "歌词颜色模式", &[(0, "Fixed", "固定色"), (1, "Cover", "封面色"), (2, "Rainbow", "彩虹"), (3, "Accent", "主题色")], c, y, vend);
    color_row(ui, ctx, "Lyrics", "textColor", "Lyric text color", "歌词文字颜色", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "rainbowSpeed", "Rainbow speed", "彩虹速度", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "smoothFont", "Smooth font", "平滑字体", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "splitLines", "Split long lines", "拆分长句", c, y, vend);
    // lyricFont Text field
    let cur_font = ctx.tree.get_text("Lyrics", "lyricFont").unwrap_or_default();
    if !st.edit_target.map(|t| t.0 == "Lyrics" && t.1 == "lyricFont").unwrap_or(false) && !st.edit_field.focused {
        st.edit_field.set_text(&cur_font);
    }
    let (r, vis) = push_virtual_end(*y, 42.0, c, vend);
    *y += 44.0;
    if vis {
        let fb = Rect::new(r.x + 10.0, r.y + 4.0, r.w - 20.0, 32.0);
        let focused = st.edit_target == Some(("Lyrics", "lyricFont"));
        super::super::widgets::text_box(ui, fb, &st.edit_field.text, focused, "Default font", Action::FocusField(FieldId::SettingsEdit));
    }

    section_label(ui, &ctx.t("Translation"), c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "translation", "Show translation", "显示翻译", c, y, vend);
    color_row(ui, ctx, "Lyrics", "translationColor", "Translation color", "翻译颜色", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "translationAnimation", "Translation animation", "翻译动画", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "translationWiggle", "Translation wiggle", "翻译抖动", c, y, vend);
}

fn tab_effects(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, c: Rect, y: &mut f32, vend: &mut f32) {
    section_label(ui, &ctx.t2("Glow", "发光"), c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "glow", "Glow effect", "发光效果", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "glowNightOnly", "Only at night", "仅夜晚发光", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "customGlow", "Custom glow color", "自定义发光颜色", c, y, vend);
    color_row(ui, ctx, "Lyrics", "glowColor", "Glow color", "发光颜色", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "glowStrength", "Glow strength", "发光强度", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "glowRadius", "Glow radius", "发光半径", c, y, vend);

    section_label(ui, &ctx.t("Motion"), c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "wiggle", "Wiggle animation", "摆动动画", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "wiggleFps", "Wiggle FPS", "摆动帧率", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "wiggleAmount", "Wiggle amount", "摆动幅度", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "textFlash", "Text flash", "文字闪烁", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "wordPop", "Word pop", "逐字弹跳", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "flashSize", "Flash size", "闪烁大小", c, y, vend);
}

fn tab_cockpit(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, c: Rect, y: &mut f32, vend: &mut f32) {
    toggle_row(ui, ctx, st, "Lyrics", "cockpit", "Enable cockpit lyrics", "启用座舱歌词", c, y, vend);
    choice_row(ui, ctx, "Lyrics", "cockpitSide", "Side", "显示位置", &[(0, "Left", "左侧"), (1, "Right", "右侧")], c, y, vend);
    choice_row(ui, ctx, "Lyrics", "cockpitColors", "Color scheme", "配色方案", &[(0, "Cover", "封面色"), (1, "Custom", "自定义"), (2, "Mix", "双色渐变"), (3, "Rainbow", "彩虹")], c, y, vend);
    color_row(ui, ctx, "Lyrics", "cockpitColor", "Custom color", "自定义颜色", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "cockpitTint", "Background tint", "底色浓度", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "cockpitGlass", "Glass background", "毛玻璃背景", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "cockpitInertia", "Inertia scrolling", "惯性滚动", c, y, vend);
}

fn tab_dance(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, c: Rect, y: &mut f32, vend: &mut f32) {
    toggle_row(ui, ctx, st, "Lyrics", "dance", "Dance to the beat", "跟随节拍律动", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "danceAuto", "Auto start on music", "有音乐时自动律动", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "danceTap", "Tap left-click to tempo", "左键对拍", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "danceSpin", "Spin on beat", "节拍旋转", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "danceSpinSpeed", "Spin speed", "旋转速度", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "danceAmount", "Bounce intensity", "律动幅度", c, y, vend);
    slider_row(ui, ctx, "Lyrics", "danceOffset", "Timing offset (ms)", "节拍偏移 (ms)", c, y, vend);
}

fn tab_onscreen(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut SettingsState, modules: &ModuleRegistry, c: Rect, y: &mut f32, vend: &mut f32) {
    master_toggle_row(ui, ctx, st, modules, "SongCard", "Song card", "歌曲卡片", c, y, vend);
    slider_row(ui, ctx, "SongCard", "scale", "Card scale", "卡片缩放", c, y, vend);
    toggle_row(ui, ctx, st, "SongCard", "showPaused", "Show when paused", "暂停时仍显示", c, y, vend);
    slider_row(ui, ctx, "SongCard", "posX", "Position X", "水平位置", c, y, vend);
    slider_row(ui, ctx, "SongCard", "posY", "Position Y", "垂直位置", c, y, vend);

    section_label(ui, &ctx.t("Song info"), c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "nowPlaying", "Show song info HUD", "显示歌曲信息 HUD", c, y, vend);
    toggle_row(ui, ctx, st, "Lyrics", "showCover", "Show album cover", "显示专辑封面", c, y, vend);

    master_toggle_row(ui, ctx, st, modules, "DynamicIsland", "Dynamic Island", "灵动岛", c, y, vend);
    toggle_row(ui, ctx, st, "DynamicIsland", "glass", "Glass capsule", "玻璃质感胶囊", c, y, vend);
    toggle_row(ui, ctx, st, "DynamicIsland", "showMusic", "Show music capsule", "显示音乐胶囊", c, y, vend);
    toggle_row(ui, ctx, st, "DynamicIsland", "songNotify", "Expand on track change", "切歌时展开提醒", c, y, vend);
    slider_row(ui, ctx, "DynamicIsland", "scale", "Capsule scale", "胶囊缩放", c, y, vend);
    slider_row(ui, ctx, "DynamicIsland", "notifyTime", "Notify duration (s)", "展开时长 (秒)", c, y, vend);
    slider_row(ui, ctx, "DynamicIsland", "posX", "Position X", "水平位置", c, y, vend);
    slider_row(ui, ctx, "DynamicIsland", "posY", "Position Y", "垂直位置", c, y, vend);
    toggle_row(ui, ctx, st, "DynamicIsland", "avoidBoss", "Avoid boss bar", "避开 Boss 血条", c, y, vend);
}

fn tab_hotkeys(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, c: Rect, y: &mut f32, vend: &mut f32, binding: Option<&'static str>) {
    let hint = ctx.t2("Click a row then press a key or mouse button (Esc cancels). Mouse left/right are ignored.", "点击一行后按任意按键或鼠标侧键绑定（Esc 取消，忽略左/右键）。");
    for (i, line) in ui.wrap2(&hint, c.w - 30.0, 11.0).iter().enumerate() {
        let yy = *y + 4.0 + i as f32 * 16.0;
        ui.text(line, c.x + 10.0, yy, 11.0, theme::TEXT_TERTIARY);
        *vend = (*vend).max(yy + 20.0);
    }
    *y += 46.0;
    *vend = (*vend).max(*y);

    for (key, en, zh) in HOTKEY_ROWS {
        let (r, vis) = push_virtual_end(*y, 44.0, c, vend);
        *y += 46.0;
        if !vis {
            continue;
        }
        let cur_code = ctx.tree.get_int("NeteaseMusic", key).unwrap_or(0);
        let recording = binding == Some(key);
        if recording || ui.hover(r) {
            ui.card(r, if recording { ui.accent.scale_alpha(0.16) } else { ColorF::new(1.0, 1.0, 1.0, 0.04) }, 8.0);
        }
        ui.text(lbl_for(ctx, en, zh), r.x + 10.0, r.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
        let kb = Rect::new(r.right() - 236.0, r.center_y() - 13.0, 166.0, 26.0);
        ui.card(kb, if recording { ui.accent.scale_alpha(0.3) } else { theme::CARD_HOVER }, kb.h * 0.5);
        let txt = if recording { ctx.t2("Press a key...", "请按键...").to_owned() } else { keys::name(cur_code) };
        ui.text_center(&ui.trim(&txt, kb.w - 10.0, 11.0), kb.center_x(), kb.center_y() - 5.5, 11.0, if cur_code == 0 && !recording { theme::TEXT_TERTIARY } else { theme::TEXT_PRIMARY });
        ui.hit(kb, Action::StartKeyBind { module: "NeteaseMusic", key });

        let clr = Rect::new(r.right() - 62.0, r.center_y() - 12.0, 52.0, 24.0);
        ui.card(clr, theme::CARD, clr.h * 0.5);
        ui.text_center(&ctx.t("Clear"), clr.center_x(), clr.center_y() - 4.5, 10.0, theme::TEXT_TERTIARY);
        ui.hit(clr, Action::ClearKeyBind { module: "NeteaseMusic", key });
    }
}

fn tab_about(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, c: Rect, y: &mut f32, vend: &mut f32, version: &str, update_status: &str) {
    let lines = [
        (format!("MineKUmusic-rs  v{version}"), theme::TEXT_PRIMARY, 18.0),
        (ctx.t2("High-fidelity Rust port of MineKUmusic for Horizon (Minecraft 26.3)", "MineKUmusic 高保真 Rust 移植版（Horizon / Minecraft 26.3）"), theme::TEXT_SECONDARY, 12.0),
        (ctx.t2("Original author: kuxiaole / 小乐 (GPL-3.0-only)", "原作者：kuxiaole / 小乐（GPL-3.0-only 开源协议）"), theme::TEXT_SECONDARY, 12.0),
        (ctx.t2("Origins: Sorihiko DangoMusic + Coloryr AllMusic", "协议与曲库源流：Sorihiko DangoMusic + Coloryr AllMusic"), theme::TEXT_TERTIARY, 11.5),
        (format!("https://github.com/tianyasura8/MineKUmusic-Horizon"), ui.accent, 12.0),
    ];
    for (txt, col, sz) in lines {
        let (r, vis) = push_virtual_end(*y, 32.0, c, vend);
        *y += 30.0;
        if vis {
            ui.text(&ui.trim(&txt, r.w - 16.0, sz), r.x + 10.0, r.y + 4.0, sz, col);
        }
    }
    action_button(ui, &ctx.t2("Copy repository link", "复制仓库链接"), 210.0, false, Action::CopyRepoLink, c, y, vend);
    if !update_status.is_empty() {
        let (r, vis) = push_virtual_end(*y, 30.0, c, vend);
        *y += 30.0;
        if vis {
            ui.text(&ui.trim(update_status, r.w - 16.0, 11.5), r.x + 10.0, r.y + 5.0, 11.5, theme::TEXT_SECONDARY);
        }
    }
}

/// Color picker popup rendered at the center of the window.
#[allow(clippy::too_many_arguments)]
pub fn render_color_dialog(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut ColorDialogState,
    hex_edit: &mut TextField,
    win: Rect,
) -> (Vec<(Rect, u8, u8, u8)>, Rect, Rect, Rect, Rect) {
    let w = 304.0f32;
    let h = 348.0f32;
    let r = Rect::new(win.center_x() - w * 0.5, win.center_y() - h * 0.5, w, h);
    ui.occluder = Some(r);
    ui.popup = Some(r);
    ui.shadow(r, 16.0, 1.5);
    ui.card(r, theme::PANEL_RAISED, 16.0);
    ui.stroke_card(r, 16.0, 1.0, theme::PANEL_BORDER);

    ui.text(&ctx.t("Choose color"), r.x + 18.0, r.y + 14.0, 14.0, theme::TEXT_PRIMARY);
    let cb = Rect::new(r.right() - 38.0, r.y + 10.0, 26.0, 26.0);
    draw_icon(ui, IconKind::Close, cb.center_x(), cb.center_y(), 14.0, theme::TEXT_SECONDARY);
    ui.hit(cb, Action::CloseColorPicker);

    // Saturation-Value square at current Hue
    let sv_rect = Rect::new(r.x + 18.0, r.y + 44.0, 164.0, 150.0);
    ui.card(sv_rect, st.color(), 8.0);

    // Draw white base with 16 horizontal strips from white to pure hue
    ui.begin_clip(sv_rect);
    for i in 0..16 {
        let t = i as f32 / 15.0; // 0 = white (s=0), 1 = pure hue (s=1)
        let (rr, gg, bb) = hsv_to_rgb(st.h, t, 1.0);
        ui.card(Rect::new(sv_rect.x + t * sv_rect.w - 2.0, sv_rect.y, sv_rect.w / 15.0 + 4.0, sv_rect.h), ColorF::new(rr as f32 / 255.0, gg as f32 / 255.0, bb as f32 / 255.0, 1.0), 0.0);
    }
    // Black alpha gradient strips for brightness (approximate V shading via translucent black overlay bands)
    for j in 0..10 {
        let tv = j as f32 / 9.0; // 0 = bright, 1 = dark
        ui.card(Rect::new(sv_rect.x, sv_rect.y + tv * sv_rect.h - 2.0, sv_rect.w, sv_rect.h / 9.0 + 4.0), ColorF::new(0.0, 0.0, 0.0, (1.0 - tv) * 0.92), 0.0);
    }
    ui.end_clip();
    ui.stroke_card(sv_rect, 8.0, 1.0, theme::PANEL_BORDER);
    let ind_x = sv_rect.x + st.s * sv_rect.w;
    let ind_y = sv_rect.y + (1.0 - st.v) * sv_rect.h;
    ui.stroke_circle(ind_x, ind_y, 6.0, 2.0, ColorF::new(1.0, 1.0, 1.0, 1.0));

    // Current preview block on right
    let prev_r = Rect::new(sv_rect.right() + 14.0, sv_rect.y, r.right() - sv_rect.right() - 32.0, sv_rect.h);
    ui.card(prev_r, st.color(), 8.0);

    // Hue slider row
    let hue_r = Rect::new(r.x + 18.0, sv_rect.bottom() + 14.0, r.w - 36.0, 10.0);
    for i in 0..24 {
        let (rr, gg, bb) = hsv_to_rgb(i as f32 / 24.0, 1.0, 1.0);
        ui.card(Rect::new(hue_r.x + i as f32 * (hue_r.w / 24.0), hue_r.y, hue_r.w / 24.0 + 1.0, hue_r.h), ColorF::new(rr as f32 / 255.0, gg as f32 / 255.0, bb as f32 / 255.0, 1.0), 0.0);
    }
    ui.circle(hue_r.x + st.h * hue_r.w, hue_r.center_y(), 7.0, ColorF::new(1.0, 1.0, 1.0, 1.0));

    // Hex field + OK
    let hex_r = Rect::new(r.x + 18.0, hue_r.bottom() + 14.0, r.w - 104.0, 30.0);
    super::super::widgets::text_box(ui, hex_r, &hex_edit.text, hex_edit.focused, "#RRGGBB", Action::FocusField(FieldId::ColorHexEdit));
    let apply_b = Rect::new(hex_r.right() + 8.0, hex_r.y, 68.0, 30.0);
    ui.card(apply_b, ui.accent, apply_b.h * 0.5);
    ui.text_center(&ctx.t("OK"), apply_b.center_x(), apply_b.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
    ui.hit(apply_b, Action::ApplyColorFromDialog);

    // Presets
    let presets: [u32; 8] = [0xF7E1D7, 0x8EC5FF, 0xFF375F, 0x30D158, 0xFFD60A, 0xBF5AF2, 0x64D2FF, 0xFFFFFF];
    let py = hex_r.bottom() + 14.0;
    for (i, pr) in presets.iter().enumerate() {
        let pb = Rect::new(r.x + 18.0 + i as f32 * 34.0, py, 26.0, 26.0);
        ui.card(pb, ColorF::hex(*pr), 6.0);
        ui.stroke_card(pb, 6.0, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.2));
        ui.hit(pb, Action::PresetColorFromDialog(*pr));
    }

    (Vec::new(), sv_rect, hue_r, apply_b, r)
}

#[cfg(test)]
mod color_tests {
    use super::*;

    #[test]
    fn hsv_roundtrip_primaries() {
        for (r, g, b) in [(255u8, 0u8, 0u8), (0, 255, 0), (0, 0, 255), (18, 200, 130), (250, 220, 10)] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let (r2, g2, b2) = hsv_to_rgb(h, s, v);
            assert!(r.abs_diff(r2) <= 2 && g.abs_diff(g2) <= 2 && b.abs_diff(b2) <= 2, "roundtrip failed for {r},{g},{b}");
        }
    }

    #[test]
    fn hsv_wrap_and_bounds() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(1.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hex_to_rgb8("#8EC5FF"), Some((0x8E, 0xC5, 0xFF)));
        assert_eq!(hex_to_rgb8("invalid"), None);
    }
}

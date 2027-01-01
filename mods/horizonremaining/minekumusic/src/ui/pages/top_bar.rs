//! Port of upstream `TopBar.kt` (tabs + horizontal JellyPill, search box, account/source menu, settings gear).

use super::super::action::Action;
use super::super::anim::{JellyPill, Spring};
use super::super::canvas::{caret_visible, Ui};
use super::super::context::RenderCtx;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::nav::Page;
use super::super::textfield::TextField;
use super::super::theme::{self, ColorF};
use crate::music::model::MusicSource;

pub struct TopBarState {
    pub search: TextField,
    pub search_focus: Spring,
    pub tab_jelly: JellyPill,
}

impl Default for TopBarState {
    fn default() -> Self {
        Self {
            search: TextField::new(60),
            search_focus: Spring::new(300.0, 26.0, 0.0),
            tab_jelly: JellyPill::horizontal(),
        }
    }
}

pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut TopBarState,
    bar: Rect,
    page: Page,
    library_active: bool,
    back_page: Option<Page>,
    source_menu_open: bool,
) {
    let th = 34.0f32;
    let ty = bar.y + 5.0;
    let origin = if page == Page::Playlist && !library_active { back_page.unwrap_or(Page::Home) } else { page };

    let mut entries: Vec<(&str, String, bool, bool, Action)> = vec![
        ("home", ctx.t("Home"), origin == Page::Home, false, Action::GoPage(Page::Home)),
        ("rec", ctx.t("Recommended"), origin == Page::Recommend, false, Action::GoPage(Page::Recommend)),
        ("charts", ctx.t("Charts"), origin == Page::Charts, false, Action::GoPage(Page::Charts)),
        ("lib", ctx.t("Playlists"), page == Page::Playlist && library_active, false, Action::OpenLibrary),
    ];
    let channel_label = format!("{}{}", ctx.t("Server Music"), if ctx.server.joined { format!(" · {}", ctx.server.listeners) } else { String::new() });
    entries.push(("party", channel_label, origin == Page::Party, ctx.server.joined, Action::GoPage(Page::Party)));

    // Pass 1: measure & aim jelly
    let mut rects: Vec<Rect> = Vec::new();
    let mut x = bar.x + 10.0;
    for (key, label, active, _dot, _act) in &entries {
        let w = ui.width(label, 13.0) + 26.0 + if *_dot { 8.0 } else { 0.0 };
        let b = Rect::new(x, ty, w, th);
        if *active {
            st.tab_jelly.aim(*key, Rect::new(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0));
        }
        rects.push(b);
        x += w + 4.0;
    }
    if let Some((jx, jw, ja)) = st.tab_jelly.frame(ui.now_ms, ui.frame_dt_ms) {
        if jw > 2.0 && ja > 0.01 {
            ui.card(Rect::new(jx, ty + 2.0, jw, th - 4.0), ColorF::new(1.0, 1.0, 1.0, 0.10 * ja), (th - 4.0) * 0.5);
        }
    }

    // Pass 2: text + icons + hit regions
    for ((_, label, active, dot, act), b) in entries.into_iter().zip(rects.iter().copied()) {
        let col = if active { theme::TEXT_PRIMARY } else if ui.hover(b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY };
        ui.text(&label, b.x + 13.0, ty + th * 0.5 - 6.0, 13.0, col);
        if dot {
            ui.circle(b.right() - 9.0, ty + th * 0.5, 3.0, theme::GREEN);
        }
        ui.hit(b, act);
    }
    let tabs_right = x;

    // Right side: gear, account/source, search box (right-to-left).
    let gear = Rect::new(bar.right() - th - 10.0, ty, th, th);
    if ui.hover(gear) || page == Page::Settings {
        ui.card(gear, theme::CARD_HOVER, th * 0.5);
    }
    draw_icon(ui, IconKind::Gear, gear.center_x(), gear.center_y(), 18.0, if page == Page::Settings { ui.accent } else { theme::TEXT_PRIMARY });
    ui.tooltip_for(gear, &ctx.t("Settings"));
    ui.hit(gear, Action::OpenSettings);

    let wide = bar.w >= 900.0;
    let acc_w = if wide { 128.0 } else { th };
    let acc_b = Rect::new(gear.x - 8.0 - acc_w, ty, acc_w, th);
    let selected_src = ctx.source();
    let (logged, nick) = ctx.sources.account_summary(selected_src);
    if ui.hover(acc_b) || source_menu_open {
        ui.card(acc_b, theme::CARD_HOVER, th * 0.5);
    }
    ui.circle(acc_b.x + 17.0, acc_b.center_y(), 11.0, if logged { ui.accent } else { ColorF::new(1.0, 1.0, 1.0, 0.16) });
    let initial = selected_src.label().chars().next().unwrap_or('N').to_string();
    ui.text_center(&initial, acc_b.x + 17.0, acc_b.center_y() - 5.0, 11.0, theme::TEXT_PRIMARY);
    if wide {
        let label = if logged && !nick.is_empty() { nick } else { selected_src.label().to_owned() };
        let s = ui.trim(&label, acc_w - 48.0, 11.5);
        ui.text(&s, acc_b.x + 33.0, acc_b.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
        draw_icon(ui, if source_menu_open { IconKind::ChevronUp } else { IconKind::ChevronDown }, acc_b.right() - 11.0, acc_b.center_y(), 11.0, theme::TEXT_TERTIARY);
    }
    ui.tooltip_for(acc_b, &format!("{} · {}", ctx.t("Music source"), selected_src.label()));
    ui.hit(acc_b, Action::ToggleSourceMenu);

    // Search box
    let search_right = acc_b.x - 8.0;
    let f = st.search_focus.tick(if st.search.focused { 1.0 } else { 0.0 }, ui.now_ms).clamp(0.0, 1.0);
    let avail = (search_right - (tabs_right + 14.0)).max(0.0);
    let box_w = avail.min(170.0 + 80.0 * f).max(96.0).min(search_right - tabs_right - 8.0).max(0.0);
    if box_w >= 72.0 {
        let box_r = Rect::new(search_right - box_w, ty, box_w, th);
        if st.search.focused {
            ui.card(box_r.expand(3.0, 3.0), ui.accent.scale_alpha(0.12), (box_r.h + 6.0) * 0.5);
        }
        let bg = if st.search.focused { theme::CARD_HOVER } else { theme::CARD };
        ui.card(box_r, bg, box_r.h * 0.5);
        ui.stroke_card(box_r, box_r.h * 0.5, 1.0, if st.search.focused { ui.accent.scale_alpha(0.6) } else { theme::PANEL_BORDER });
        draw_icon(ui, IconKind::Search, box_r.x + 15.0, box_r.center_y(), 13.0, if st.search.focused { ui.accent } else { theme::TEXT_TERTIARY });
        let text_area_w = box_r.w - 44.0;
        let shown = ui.trim(&st.search.text, text_area_w, 12.0);
        if st.search.text.is_empty() && !st.search.focused {
            ui.text(&ctx.t("Search"), box_r.x + 29.0, box_r.center_y() - 5.5, 12.0, theme::TEXT_TERTIARY);
        } else {
            ui.text(&shown, box_r.x + 29.0, box_r.center_y() - 5.5, 12.0, theme::TEXT_PRIMARY);
            if st.search.focused && caret_visible(ui.now_ms) {
                let cx = box_r.x + 29.0 + ui.width(&shown, 12.0) + 1.0;
                ui.line(cx, box_r.center_y() - 6.0, cx, box_r.center_y() + 6.0, 1.4, ui.accent);
            }
        }
        ui.hit(box_r, Action::FocusField(super::super::action::FieldId::TopSearch));
    }
}

pub fn render_source_menu(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, bar: Rect) -> Rect {
    let mw = 248.0f32;
    let logged_cur = ctx.sources.account_summary(ctx.source()).0;
    let mh = 3.0 * 38.0 + 10.0 + 36.0 + if logged_cur { 38.0 } else { 8.0 } + 12.0;
    let r = Rect::new(bar.right() - mw - 50.0, bar.bottom() + 4.0, mw, mh);
    ui.popup = Some(r);
    ui.occluder = Some(r);
    ui.shadow(r, 12.0, 1.2);
    ui.card(r, theme::PANEL_RAISED, 12.0);
    ui.stroke_card(r, 12.0, 1.0, theme::PANEL_BORDER);
    let mut y = r.y + 8.0;
    for src in MusicSource::ALL {
        let row = Rect::new(r.x + 6.0, y, r.w - 12.0, 34.0);
        let sel = src == ctx.source();
        let (logged, nick) = ctx.sources.account_summary(src);
        if sel || ui.hover(row) {
            ui.card(row, if sel { theme::PANEL_SELECTION } else { theme::CARD_HOVER }, 8.0);
        }
        ui.text(src.label(), row.x + 10.0, row.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
        let sub = if logged && !nick.is_empty() { ui.trim(&nick, 92.0, 10.5) } else { ctx.t(if logged { "Logged in" } else { "Not logged in" }) };
        ui.text_right(&sub, row.right() - 26.0, row.center_y() - 5.0, 10.5, if logged { theme::GREEN } else { theme::TEXT_TERTIARY });
        if sel {
            draw_icon(ui, IconKind::Check, row.right() - 12.0, row.center_y(), 13.0, ui.accent);
        }
        ui.hit(row, Action::SetSource(src));
        y += 38.0;
    }
    ui.card(Rect::new(r.x + 12.0, y + 3.0, r.w - 24.0, 1.0), theme::SEPARATOR, 0.0);
    y += 9.0;
    let login_b = Rect::new(r.x + 10.0, y, r.w - 20.0, 32.0);
    ui.card(login_b, ColorF::new(ui.accent.r, ui.accent.g, ui.accent.b, 0.24), 8.0);
    ui.text_center(&ctx.t("Account & QR login"), login_b.center_x(), login_b.center_y() - 5.5, 12.0, theme::TEXT_PRIMARY);
    ui.hit(login_b, Action::OpenLogin);
    y += 36.0;
    if logged_cur {
        let out_b = Rect::new(r.x + 10.0, y, r.w - 20.0, 30.0);
        if ui.hover(out_b) {
            ui.card(out_b, theme::CARD_HOVER, 8.0);
        }
        ui.text_center(&ctx.t("Log out of current source"), out_b.center_x(), out_b.center_y() - 5.0, 11.5, theme::TEXT_SECONDARY);
        ui.hit(out_b, Action::LogoutSource(ctx.source()));
    }
    r
}

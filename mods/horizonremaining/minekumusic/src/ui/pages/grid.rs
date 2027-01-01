//! Recommend and Charts grid pages (`GridPage.kt`).

use super::super::action::{Action, DragState};
use super::super::canvas::Ui;
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::library::LibraryData;
use super::super::theme::{self};
use super::super::widgets;

pub fn render_grid(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    lib: &LibraryData,
    area: Rect,
    recommend: bool,
    scroll: f32,
) -> (f32, f32) {
    let (dy, a) = ui.header_shift();
    ui.push_translate(dy, 0.0);
    ui.push_opacity(a);
    let title = if recommend { ctx.t("Recommended") } else { ctx.t("Charts") };
    ui.text(&title, area.x + 20.0, area.y + 12.0, 22.0, theme::TEXT_PRIMARY);
    let sub = if ctx.zh() {
        if recommend { "为你精选的歌单与今日推荐" } else { "热门榜单与飙升排行" }
    } else if recommend {
        "Curated playlists picked for you"
    } else {
        "Trending and top charts"
    };
    ui.text(sub, area.x + 20.0, area.y + 40.0, 12.0, theme::TEXT_SECONDARY);

    let refresh_b = Rect::new(area.right() - 112.0, area.y + 14.0, 92.0, 32.0);
    ui.card(refresh_b, theme::CARD_HOVER, refresh_b.h * 0.5);
    draw_icon(ui, IconKind::Refresh, refresh_b.x + 20.0, refresh_b.center_y(), 14.0, theme::TEXT_PRIMARY);
    ui.text(&ctx.t("Refresh"), refresh_b.x + 33.0, refresh_b.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
    ui.hit(refresh_b, if recommend { Action::LoadRecommend } else { Action::LoadCharts });

    ui.pop_transform();
    ui.pop_opacity();

    let items = if recommend { &lib.recommend } else { &lib.charts };
    let list_top = area.y + 68.0;
    let view_h = (area.bottom() - list_top).max(40.0);
    let list_r = Rect::new(area.x, list_top, area.w, view_h);

    if items.is_empty() {
        ui.text_center(&ctx.t("Loading..."), area.center_x(), area.center_y() - 10.0, 14.0, theme::TEXT_TERTIARY);
        let pr = Rect::new(area.center_x() - 90.0, area.center_y() + 16.0, 180.0, 4.0);
        ui.progress_bar(pr, None);
        return (0.0, view_h);
    }

    let cols = ((list_r.w - 40.0) / 168.0).floor().clamp(2.0, 6.0) as usize;
    let gap = 12.0;
    let card_w = (list_r.w - 40.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let card_h = card_w + 44.0;
    let rows = (items.len() + cols - 1) / cols;
    let content_h = rows as f32 * (card_h + gap) + 20.0;
    let max_scroll = (content_h - view_h).max(0.0);
    let sc = scroll.clamp(0.0, max_scroll);

    if ui.begin_clip(list_r) {
        for (i, p) in items.iter().enumerate() {
            let col = (i % cols) as f32;
            let row = (i / cols) as f32;
            let x = list_r.x + 20.0 + col * (card_w + gap);
            let y = list_r.y + row * (card_h + gap) - sc;
            if y + card_h < list_r.y || y > list_r.bottom() {
                continue;
            }
            let r = Rect::new(x, y, card_w, card_h);
            widgets::playlist_card(ui, covers, ctx.pool, p, r, i, Action::OpenPlaylist { playlist: p.clone(), from_library: false, back_page: if recommend { super::super::nav::Page::Recommend } else { super::super::nav::Page::Charts } });
        }
        ui.end_clip();
    }
    let track = Rect::new(area.right() - 10.0, list_r.y, 6.0, list_r.h);
    widgets::scrollbar(ui, if recommend { "grid_rec" } else { "grid_charts" }, track, sc, content_h, view_h);
    let _ = DragState::None;
    (sc, content_h)
}

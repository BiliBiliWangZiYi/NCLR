//! Port of upstream `PlaylistRail.kt`: 3 library tabs, jelly pill, filter box and playlist list.

use super::super::action::{Action, FieldId};
use super::super::anim::JellyPill;
use super::super::canvas::{caret_visible, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::library::LibraryData;
use super::super::nav::Page;
use super::super::textfield::TextField;
use super::super::theme::{self, ColorF};

pub struct RailState {
    pub jelly: JellyPill,
    pub filter: TextField,
}

impl Default for RailState {
    fn default() -> Self {
        Self { jelly: JellyPill::default(), filter: TextField::new(40) }
    }
}

pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut RailState,
    covers: &mut CoverCache,
    lib: &LibraryData,
    rail: Rect,
    library_tab: usize,
    selected_id: Option<i64>,
    scroll: f32,
) -> f32 {
    let tab_bar = Rect::new(rail.x + 10.0, rail.y + 10.0, rail.w - 20.0, 30.0);
    let labels = [ctx.t2("Created", "我创建的"), ctx.t2("Collected", "我收藏的"), ctx.t("Albums")];
    let tw = tab_bar.w / 3.0;
    for (i, lbl) in labels.iter().enumerate() {
        let b = Rect::new(tab_bar.x + i as f32 * tw, tab_bar.y, tw, tab_bar.h);
        let col = if i == library_tab { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY };
        ui.text_center(&ui.trim(lbl, tw - 6.0, 10.5), b.center_x(), b.center_y() - 5.0, 10.5, col);
        ui.hit(b, Action::OpenLibraryTab(i));
    }
    // Underline indicator
    ui.card(Rect::new(tab_bar.x + library_tab as f32 * tw + 14.0, tab_bar.bottom() - 1.0, tw - 28.0, 2.5), ui.accent, 1.2);

    // Filter input
    let f_r = Rect::new(rail.x + 10.0, tab_bar.bottom() + 8.0, rail.w - 20.0, 30.0);
    let f_hov = ui.hover(f_r);
    ui.card(f_r, if st.filter.focused || f_hov { theme::CARD_HOVER } else { theme::CARD }, f_r.h * 0.5);
    if st.filter.focused {
        ui.stroke_card(f_r, f_r.h * 0.5, 1.0, ui.accent.scale_alpha(0.6));
    }
    let ft = ui.trim(&st.filter.text, f_r.w - 24.0, 11.0);
    if st.filter.text.is_empty() && !st.filter.focused {
        ui.text(&ctx.t("Filter playlists..."), f_r.x + 10.0, f_r.center_y() - 5.0, 10.5, theme::TEXT_TERTIARY);
    } else {
        ui.text(&ft, f_r.x + 10.0, f_r.center_y() - 5.5, 11.0, theme::TEXT_PRIMARY);
        if st.filter.focused && caret_visible(ui.now_ms) {
            ui.line(f_r.x + 11.0 + ui.width(&ft, 11.0), f_r.y + 7.0, f_r.x + 11.0 + ui.width(&ft, 11.0), f_r.bottom() - 7.0, 1.2, ui.accent);
        }
    }
    ui.hit(f_r, Action::FocusField(FieldId::RailFilter));

    let items: Vec<(usize, crate::music::model::Playlist)> = match library_tab {
        2 => lib.albums.iter().cloned().enumerate().collect(),
        _ => {
            let want_owned = library_tab == 0;
            lib.playlists.iter().filter(|p| p.owned == want_owned && !p.album).cloned().enumerate().collect()
        }
    };
    let flt = st.filter.text.trim().to_lowercase();
    let shown: Vec<(usize, crate::music::model::Playlist)> = items.into_iter().filter(|(_, p)| flt.is_empty() || p.name.to_lowercase().contains(&flt)).collect();

    let list_r = Rect::new(rail.x + 6.0, f_r.bottom() + 8.0, rail.w - 12.0, (rail.bottom() - f_r.bottom() - 14.0).max(30.0));
    let row_h = 46.0f32;
    let content_h = shown.len() as f32 * row_h + 8.0;
    let max_s = (content_h - list_r.h).max(0.0);
    let sc = scroll.clamp(0.0, max_s);

    // Jelly selection highlight for selected playlist in this tab
    for (idx, (_, p)) in shown.iter().enumerate() {
        if selected_id == Some(p.id) {
            st.jelly.aim(format!("pl:{}", p.id), Rect::new(list_r.x + 2.0, list_r.y + idx as f32 * row_h - sc, list_r.w - 4.0, row_h - 4.0));
        }
    }
    if let Some((jpos, jspan, ja)) = st.jelly.frame(ui.now_ms, ui.frame_dt_ms) {
        ui.card(Rect::new(list_r.x + 2.0, jpos, list_r.w - 4.0, jspan), ColorF::new(1.0, 1.0, 1.0, 0.10 * ja), 8.0);
    }

    if ui.begin_clip(list_r) {
        for (vis_i, (idx, p)) in shown.iter().enumerate() {
            let y = list_r.y + vis_i as f32 * row_h - sc;
            let rr = Rect::new(list_r.x + 2.0, y, list_r.w - 4.0, row_h - 4.0);
            if rr.bottom() < list_r.y || rr.y > list_r.bottom() {
                continue;
            }
            if selected_id != Some(p.id) && ui.hover(rr) {
                ui.card(rr, theme::CARD_HOVER, 8.0);
            }
            let tex = if p.cover_url.is_empty() { None } else { covers.texture_for(&p.cover_url, ctx.pool) };
            ui.draw_cover(tex.as_deref(), Rect::new(rr.x + 6.0, rr.y + 5.0, rr.h - 10.0, rr.h - 10.0), 6.0);
            let tx = rr.x + rr.h + 8.0;
            let tw2 = rr.right() - tx - 10.0;
            ui.text(&ui.trim(&p.name, tw2, 11.5), tx, rr.y + 8.0, 11.5, if selected_id == Some(p.id) { ui.accent } else { theme::TEXT_PRIMARY });
            let sub = if p.album { "Album".to_owned() } else { format!("{} songs", p.track_count.max(0)) };
            ui.text(&sub, tx, rr.y + 25.0, 10.0, theme::TEXT_TERTIARY);
            ui.hit(rr, Action::OpenPlaylist { playlist: p.clone(), from_library: true, back_page: Page::Playlist });
            let _ = idx;
        }
        ui.end_clip();
    }
    let sb_track = Rect::new(rail.right() - 7.0, list_r.y, 5.0, list_r.h);
    super::super::widgets::scrollbar(ui, "playlist_rail", sb_track, sc, content_h, list_r.h);
    max_s
}

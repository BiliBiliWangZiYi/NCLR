//! Shared entity radar helpers and rendering used by both the HUD minimap and the full-screen map.
use crate::compat::ClientCompat as _;

use std::cell::RefCell;
use std::collections::HashSet;

use mod_api::{ClientHost, DrawContext};

use crate::capture::{RadarCategory, RadarDot};
use crate::settings::Settings;

/// Visual and behavioral parameters differentiating minimap radar vs world-map radar.
#[derive(Clone, Copy)]
pub struct RadarDrawParams {
    /// Reference entity position (used for height fade and 3D model distance sorting).
    pub origin_pos: [f64; 3],
    /// Camera partial tick for smooth entity position interpolation.
    pub partial: f32,
    /// Whether the map is currently rendering a cave layer (uses alpha fade instead of darkening).
    pub is_cave: bool,
    /// Whether player dots are drawn on this surface.
    pub include_players: bool,
    /// Whether eligible nearby mobs may render as 3D entity models (minimap only).
    pub enable_models_3d: bool,
    /// Whether radar entity names may be rendered on this surface.
    pub show_names: bool,
    /// Extra zoom scale multiplier applied to `dot_scale` (world map scales down when zoomed out).
    pub zoom_factor: f32,
    /// Base icon pixel size before scaling.
    pub icon_base_px: f32,
    /// Minimum icon pixel size after rounding.
    pub icon_min_px: f32,
    /// Whether `icon_px` and item markers use unclamped `radar_icon_scale` (preserves minimap parity).
    pub icon_uses_raw_scale: bool,
    /// Base item marker size before scaling.
    pub item_base_px: f32,
    /// Dot size multiplier for modern dot style (`radar_dots_style == 0`).
    pub dot_style1_px: f32,
    /// Dot size multiplier for legacy dot style (`radar_dots_style != 0`).
    pub dot_legacy_px: f32,
    /// Base name label scale before `radar_name_scale`.
    pub label_base_scale: f32,
    /// Label vertical offset multiplier when an icon was drawn.
    pub label_icon_y_off: f32,
    /// Label vertical offset multiplier when a dot was drawn.
    pub label_dot_y_off: f32,
}

impl RadarDrawParams {
    pub fn minimap(origin_pos: [f64; 3], partial: f32, is_cave: bool, show_names: bool) -> Self {
        Self {
            origin_pos,
            partial,
            is_cave,
            include_players: true,
            enable_models_3d: true,
            show_names,
            zoom_factor: 1.0,
            icon_base_px: 9.0,
            icon_min_px: 6.0,
            icon_uses_raw_scale: true,
            item_base_px: 5.0,
            dot_style1_px: 4.5,
            dot_legacy_px: 4.0,
            label_base_scale: 0.7,
            label_icon_y_off: 5.5,
            label_dot_y_off: 3.5,
        }
    }

    pub fn world_map(
        origin_pos: [f64; 3],
        partial: f32,
        is_cave: bool,
        include_players: bool,
        bpp: f64,
        show_names: bool,
    ) -> Self {
        let zoom_factor = if bpp > 2.0 {
            (2.0 / bpp).sqrt().clamp(0.42, 1.0) as f32
        } else {
            1.0
        };
        Self {
            origin_pos,
            partial,
            is_cave,
            include_players,
            enable_models_3d: false,
            show_names,
            zoom_factor,
            icon_base_px: 12.0,
            icon_min_px: 5.0,
            icon_uses_raw_scale: false,
            item_base_px: 7.0,
            dot_style1_px: 6.0,
            dot_legacy_px: 8.5,
            label_base_scale: 0.8,
            label_icon_y_off: 7.0,
            label_dot_y_off: 5.0,
        }
    }
}

/// Stable world-space deduplication key for non-player radar entities.
///
/// Bucketing by `(category, kind_id_hash, 0.2-block world cell, 8-block Y bucket)` keeps
/// stacked mob farms and item piles from turning into a solid blob while keeping mobs at
/// different floors distinct. Players return `None` and are never deduplicated.
pub fn radar_dedup_key(dot: &RadarDot, pos: [f64; 3]) -> Option<(u8, u64, i32, i32, i32)> {
    let cat = match dot.category {
        RadarCategory::Player => return None,
        RadarCategory::Other => 0,
        RadarCategory::Item => 1,
        RadarCategory::Friendly => 2,
        RadarCategory::Hostile => 3,
    };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for b in dot.kind_id.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some((
        cat,
        hash,
        (pos[0] * 5.0).floor() as i32,
        (pos[1] / 8.0).floor() as i32,
        (pos[2] * 5.0).floor() as i32,
    ))
}

/// Whether a radar category shows rendered entity icons now: 0 off, 1 only while the vanilla
/// player-list key is held, 2 always.
pub fn radar_icons_visible(setting: u8, player_list_down: bool) -> bool {
    match setting {
        0 => false,
        1 => player_list_down,
        _ => true,
    }
}

pub fn radar_color(category: RadarCategory, settings: &Settings) -> Option<u32> {
    let (enabled, color) = match category {
        RadarCategory::Player => (settings.radar_players, settings.radar_players_color),
        RadarCategory::Hostile => (settings.radar_hostile, settings.radar_hostile_color),
        RadarCategory::Friendly => (settings.radar_friendly, settings.radar_friendly_color),
        RadarCategory::Item => (settings.radar_items, settings.radar_items_color),
        RadarCategory::Other => (settings.radar_other, settings.radar_other_color),
    };
    enabled.then_some(color & 0x00FF_FFFF)
}

/// Whether the vanilla player-list key is physically held down (respecting remaps).
pub fn player_list_down(host: &dyn ClientHost) -> bool {
    host.mapping_physical_down("key.playerlist")
        .ok()
        .flatten()
        .unwrap_or_else(|| host.is_key_down("key.keyboard.tab"))
}

/// Scalar height-fade factor (`0.25..=1.0`, continuous at the threshold).
/// `off_y` is `player_y - entity_y` (positive when the entity is *below* the player).
pub fn height_fade_factor(settings: &Settings, off_y: f64) -> f32 {
    if !settings.radar_height_fade || off_y <= 0.0 {
        return 1.0;
    }
    let limit = settings.radar_height_limit.max(1.0);
    let start = settings.radar_start_fading_at.max(0.0);
    let level = (limit - off_y as f32).max(0.0);
    let threshold = if start <= 0.0 {
        (limit * 0.75).max(1.0)
    } else {
        start.clamp(1.0, limit)
    };
    if level <= threshold {
        (0.25 + 0.75 * level / threshold).clamp(0.25, 1.0)
    } else {
        1.0
    }
}

/// Height-based radar color: darkens RGB (or fades alpha in cave maps) using the scalar fade.
pub fn height_faded_color(color: u32, settings: &Settings, off_y: f64, cave: bool) -> u32 {
    let fade = height_fade_factor(settings, off_y);
    let rgb = color & 0x00FF_FFFF;
    if cave {
        (((fade * 255.0).round() as u32) << 24) | rgb
    } else {
        let r = (((rgb >> 16) & 0xFF) as f32 * fade)
            .round()
            .clamp(0.0, 255.0) as u32;
        let g = (((rgb >> 8) & 0xFF) as f32 * fade)
            .round()
            .clamp(0.0, 255.0) as u32;
        let b = ((rgb & 0xFF) as f32 * fade).round().clamp(0.0, 255.0) as u32;
        0xFF00_0000 | (r << 16) | (g << 8) | b
    }
}

fn scalar_icon_tint(fade: f32, cave: bool) -> u32 {
    let v = (fade.clamp(0.25, 1.0) * 255.0).round() as u32;
    if cave {
        (v << 24) | 0x00FF_FFFF
    } else {
        0xFF00_0000 | (v << 16) | (v << 8) | v
    }
}

fn is_living_other(host: &dyn ClientHost, dot: &RadarDot) -> bool {
    if dot.category != RadarCategory::Other {
        return true;
    }
    dot.entity
        .is_some_and(|e| host.client_living_snapshot(e).is_some())
}

fn truncate_label(name: &str, max_chars: usize) -> std::borrow::Cow<'_, str> {
    if name.chars().count() <= max_chars {
        std::borrow::Cow::Borrowed(name)
    } else {
        let mut out: String = name.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        std::borrow::Cow::Owned(out)
    }
}

/// Select up to 12 eligible visible mob indices to render as 3D entity models, ordered by
/// category priority (hostile > friendly > other), distance ascending, then index ascending.
fn select_models_3d_into(
    visible: &[(usize, [f64; 3], [f32; 2], f32)],
    dots: &[RadarDot],
    origin_pos: [f64; 3],
    eligible: impl Fn(&RadarDot) -> bool,
    candidates: &mut Vec<(u8, u64, usize)>,
    out: &mut Vec<usize>,
) {
    candidates.clear();
    out.clear();
    for &(i, pos, _, _) in visible {
        let dot = &dots[i];
        if dot.entity.is_none() || !eligible(dot) {
            continue;
        }
        let priority = match dot.category {
            RadarCategory::Hostile => 3u8,
            RadarCategory::Friendly => 2,
            RadarCategory::Other => 1,
            RadarCategory::Player | RadarCategory::Item => continue,
        };
        let dx = pos[0] - origin_pos[0];
        let dz = pos[2] - origin_pos[2];
        let dist = (dx * dx + dz * dz).sqrt().min(u32::MAX as f64) as u64;
        candidates.push((priority, dist, i));
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    candidates.truncate(12);
    out.extend(candidates.iter().map(|&(_, _, i)| i));
}

/// Shared inputs for rendering a radar pass.
pub struct RadarInput<'a> {
    pub dots: &'a [RadarDot],
    pub settings: &'a Settings,
    pub params: &'a RadarDrawParams,
}

type VisibleList = Vec<(usize, [f64; 3], [f32; 2], f32)>;

/// Draw radar dots, optional entity icons/3D models, and optional entity name labels.
pub fn draw_radar(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    input: RadarInput<'_>,
    to_screen: impl Fn(f64, f64) -> [f32; 2],
    in_bounds: impl Fn([f32; 2]) -> bool,
    label_in_bounds: impl Fn([f32; 4]) -> bool,
) {
    let RadarInput {
        dots,
        settings,
        params,
    } = input;
    let list_down = player_list_down(host);
    let height_limit = settings.radar_height_limit as f64;
    let want_models = params.enable_models_3d
        && settings.radar_entity_models_3d
        && radar_icons_visible(settings.radar_mob_icons, list_down);

    type DedupKey = (u8, u64, i32, i32, i32);
    thread_local! {
        static OCCUPIED: RefCell<HashSet<DedupKey>> =
            RefCell::new(HashSet::with_capacity(64));
        static VISIBLE: RefCell<VisibleList> = RefCell::new(Vec::with_capacity(64));
        static CANDIDATES: RefCell<Vec<(u8, u64, usize)>> = RefCell::new(Vec::with_capacity(32));
        static MODELS: RefCell<Vec<usize>> = RefCell::new(Vec::with_capacity(12));
        static OCCUPIED_LABELS: RefCell<Vec<[f32; 4]>> =
            const { RefCell::new(Vec::new()) };
    }
    OCCUPIED.with(|occ_cell| {
        VISIBLE.with(|vis_cell| {
            CANDIDATES.with(|cand_cell| {
                MODELS.with(|mod_cell| {
                    OCCUPIED_LABELS.with(|lbl_cell| {
                        let mut occupied = occ_cell.borrow_mut();
                        let mut visible = vis_cell.borrow_mut();
                        let mut candidates = cand_cell.borrow_mut();
                        let mut model_selected = mod_cell.borrow_mut();
                        let mut occupied_labels = lbl_cell.borrow_mut();
                        occupied.clear();
                        visible.clear();
                        model_selected.clear();
                        occupied_labels.clear();

                        for (dot_idx, dot) in dots.iter().enumerate() {
                            if !params.include_players
                                && matches!(dot.category, RadarCategory::Player)
                            {
                                continue;
                            }
                            if settings.radar_hide_invisible && dot.hidden {
                                continue;
                            }
                            if radar_color(dot.category, settings).is_none() {
                                continue;
                            }
                            // Coarse pre-cull on cached tick position before paying FFI `position_at`.
                            let rough_off_y = params.origin_pos[1] - dot.pos[1];
                            if rough_off_y.abs() > height_limit + 4.0 {
                                continue;
                            }
                            let pos = dot
                                .entity
                                .and_then(|e| {
                                    e.position_at(host, params.partial)
                                        .or_else(|| e.position(host))
                                })
                                .unwrap_or(dot.pos);
                            let off_y = params.origin_pos[1] - pos[1];
                            if off_y.abs() > height_limit {
                                continue;
                            }
                            let pt = to_screen(pos[0], pos[2]);
                            if !in_bounds(pt) {
                                continue;
                            }
                            // Deduplicate only co-located entities of the same species in world space.
                            if let Some(key) = radar_dedup_key(dot, pos)
                                && !occupied.insert(key)
                            {
                                continue;
                            }
                            visible.push((dot_idx, pos, pt, off_y as f32));
                        }

                        if want_models {
                            select_models_3d_into(
                                &visible,
                                dots,
                                params.origin_pos,
                                |dot| is_living_other(host, dot),
                                &mut candidates,
                                &mut model_selected,
                            );
                        }

                        for &(dot_idx, _pos, pt, off_y) in visible.iter() {
                            let dot = &dots[dot_idx];
                            let Some(color) = radar_color(dot.category, settings) else {
                                continue;
                            };
                            let fade = height_fade_factor(settings, off_y as f64);
                            let dot_argb =
                                height_faded_color(color, settings, off_y as f64, params.is_cave);
                            let icon_tint = scalar_icon_tint(fade, params.is_cave);
                            let show_icon = match dot.category {
                                RadarCategory::Player => {
                                    radar_icons_visible(settings.radar_player_icons, list_down)
                                }
                                RadarCategory::Item => settings.radar_item_icons,
                                _ => radar_icons_visible(settings.radar_mob_icons, list_down),
                            };
                            let dot_scale =
                                settings.radar_icon_scale.clamp(0.5, 2.0) * params.zoom_factor;
                            let icon_scale = if params.icon_uses_raw_scale {
                                settings.radar_icon_scale
                            } else {
                                dot_scale
                            };
                            let icon_px = (params.icon_base_px * icon_scale)
                                .round()
                                .max(params.icon_min_px);
                            let mut drawn_icon = false;
                            let mut dot_px = params.dot_style1_px * dot_scale;
                            if show_icon {
                                match dot.category {
                                    RadarCategory::Player => {
                                        if let Some(uuid) = dot.uuid {
                                            drawn_icon = crate::ui::draw_player_head(
                                                draw, uuid, pt, icon_px, icon_tint,
                                            );
                                        }
                                        if !drawn_icon
                                            && let Some(src) =
                                                crate::render::mob_icons::mob_icon_src(
                                                    "minecraft:player",
                                                )
                                        {
                                            let half = icon_px * 0.5;
                                            draw.sprite(
                                                crate::render::texture::MOB_ICONS_TEXTURE_ID,
                                                src,
                                                [pt[0] - half, pt[1] - half, icon_px, icon_px],
                                                Some(icon_tint),
                                            );
                                            drawn_icon = true;
                                        }
                                    }
                                    RadarCategory::Item => {
                                        crate::ui::draw_item_marker(
                                            draw,
                                            pt,
                                            params.item_base_px * icon_scale,
                                            dot_argb,
                                        );
                                        drawn_icon = true;
                                    }
                                    _ => {
                                        if want_models
                                            && dot.entity.is_some()
                                            && model_selected.contains(&dot_idx)
                                        {
                                            let half = icon_px * 0.5;
                                            let g_ent = mod_api::GuiEntity::Kind {
                                                kind: dot.kind_id.clone(),
                                                data: mod_api::Compound::new(),
                                            };
                                            let view = mod_api::GuiEntityView::new(
                                                [
                                                    pt[0] - half,
                                                    pt[1] - half,
                                                    pt[0] + half,
                                                    pt[1] + half,
                                                ],
                                                icon_px * 0.48,
                                                0.0,
                                                mod_api::GuiEntityLook::Turned {
                                                    yaw: 0.0,
                                                    pitch: 0.0,
                                                },
                                            );
                                            if draw.entity(&g_ent, view).is_ok() {
                                                drawn_icon = true;
                                            }
                                        }
                                        if !drawn_icon
                                            && let Some(src) =
                                                crate::render::mob_icons::mob_icon_src(&dot.kind_id)
                                        {
                                            let half = icon_px * 0.5;
                                            draw.sprite(
                                                crate::render::texture::MOB_ICONS_TEXTURE_ID,
                                                src,
                                                [pt[0] - half, pt[1] - half, icon_px, icon_px],
                                                Some(icon_tint),
                                            );
                                            drawn_icon = true;
                                        }
                                    }
                                }
                            }
                            if !drawn_icon {
                                if settings.radar_dots_style == 0 {
                                    let src = if settings.radar_smooth_dots {
                                        crate::embedded_sheets::MARKER_DOT_SMOOTH
                                    } else {
                                        crate::embedded_sheets::MARKER_DOT_SQUARE
                                    };
                                    dot_px = params.dot_style1_px * dot_scale;
                                    draw.sprite(
                                        crate::render::texture::MARKERS_TEXTURE_ID,
                                        src,
                                        [
                                            pt[0] - dot_px * 0.5,
                                            pt[1] - dot_px * 0.5,
                                            dot_px,
                                            dot_px,
                                        ],
                                        Some(dot_argb),
                                    );
                                } else {
                                    dot_px = params.dot_legacy_px * dot_scale;
                                    draw.sprite(
                                        crate::render::texture::MARKERS_TEXTURE_ID,
                                        crate::embedded_sheets::MARKER_DOT_11,
                                        [
                                            pt[0] - dot_px * 0.5,
                                            pt[1] - dot_px * 0.5,
                                            dot_px,
                                            dot_px,
                                        ],
                                        Some(dot_argb),
                                    );
                                }
                            }
                            if params.show_names
                                && let Some(raw_name) = &dot.name
                                && !raw_name.is_empty()
                            {
                                let name = truncate_label(raw_name, 24);
                                let label_scale = params.label_base_scale
                                    * settings.radar_name_scale.clamp(0.5, 2.0);
                                let lw = draw.text_width(&name) * label_scale;
                                let lh = 8.0 * label_scale;
                                let y_off = if drawn_icon {
                                    (icon_px * 0.5 + 1.5).max(params.label_icon_y_off * dot_scale)
                                } else {
                                    (dot_px * 0.5 + 1.5).max(params.label_dot_y_off * dot_scale)
                                };
                                let lx = pt[0] - lw * 0.5;
                                let ly = pt[1] + y_off;
                                let label_rect = [lx - 1.0, ly - 1.0, lw + 2.0, lh + 1.5];
                                let collides = occupied_labels.iter().any(|r| {
                                    r[0] < label_rect[0] + label_rect[2]
                                        && label_rect[0] < r[0] + r[2]
                                        && r[1] < label_rect[1] + label_rect[3]
                                        && label_rect[1] < r[1] + r[3]
                                });
                                if !collides && label_in_bounds(label_rect) {
                                    draw.fill(label_rect, 0x5A00_0000);
                                    draw.text_scaled(
                                        &name,
                                        [lx, ly],
                                        0xFFFF_FFFF,
                                        false,
                                        label_scale,
                                    );
                                    occupied_labels.push(label_rect);
                                }
                            }
                        }
                    });
                });
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_fade_dims_below_only_and_preserves_cave_alpha() {
        let s = Settings {
            radar_height_fade: true,
            radar_height_limit: 20.0,
            radar_start_fading_at: 0.0,
            ..Settings::default()
        };
        // Entity below player (off_y = player_y - entity_y > 0) fades.
        let below = height_faded_color(0xFF8040, &s, 15.0, false);
        assert_eq!(below >> 24, 0xFF);
        assert!(((below >> 16) & 0xFF) < 0xFF);
        // Entity above player (off_y < 0) stays at full brightness.
        let above = height_faded_color(0xFF8040, &s, -15.0, false);
        assert_eq!(above, 0xFF00_0000 | 0xFF8040);

        let cave = height_faded_color(0xFF8040, &s, 15.0, true);
        let alpha = cave >> 24;
        assert!(
            alpha < 255 && alpha > 0,
            "expected translucent cave alpha, got {alpha}"
        );
        assert_eq!(cave & 0x00FF_FFFF, 0xFF8040);
    }

    #[test]
    fn radar_dedup_is_world_space_and_per_species() {
        let dot = |category, kind_id: &str| RadarDot {
            pos: [0.0, 64.0, 0.0],
            category,
            name: None,
            entity: None,
            uuid: None,
            kind_id: kind_id.to_owned(),
            hidden: false,
        };
        let player = dot(RadarCategory::Player, "minecraft:player");
        assert!(radar_dedup_key(&player, [10.1, 64.0, 10.1]).is_none());

        let cow_a = dot(RadarCategory::Friendly, "minecraft:cow");
        let cow_b = dot(RadarCategory::Friendly, "minecraft:cow");
        let creeper = dot(RadarCategory::Hostile, "minecraft:creeper");

        // Same species in the same 0.2-block world cell deduplicates.
        assert_eq!(
            radar_dedup_key(&cow_a, [10.02, 64.0, 20.02]),
            radar_dedup_key(&cow_b, [10.18, 64.0, 20.18])
        );
        // Same species 0.3 blocks apart stays distinct so walking mobs don't pop.
        assert_ne!(
            radar_dedup_key(&cow_a, [10.1, 64.0, 20.1]),
            radar_dedup_key(&cow_b, [10.4, 64.0, 20.1])
        );
        // Different species in the exact same block never suppress each other.
        assert_ne!(
            radar_dedup_key(&cow_a, [10.2, 64.0, 20.2]),
            radar_dedup_key(&creeper, [10.2, 64.0, 20.2])
        );
        // Different 8-block Y buckets remain distinct.
        assert_ne!(
            radar_dedup_key(&cow_a, [10.1, 64.0, 20.1]),
            radar_dedup_key(&cow_b, [10.1, 73.0, 20.1])
        );
    }

    #[test]
    fn height_fade_factor_and_models_3d_selection() {
        let s = Settings {
            radar_height_fade: true,
            radar_height_limit: 20.0,
            radar_start_fading_at: 5.0,
            ..Settings::default()
        };
        assert!((height_fade_factor(&s, -5.0) - 1.0).abs() < 1e-4);
        assert!((height_fade_factor(&s, 14.0) - 1.0).abs() < 1e-4);
        let mid = height_fade_factor(&s, 16.0);
        let low = height_fade_factor(&s, 19.0);
        assert!(mid < 1.0 && mid > low && low >= 0.25);

        let dummy_entity = || {
            let mut dots = Vec::new();
            let mut visible = Vec::new();
            for i in 0..16usize {
                let cat = if i < 6 {
                    RadarCategory::Hostile
                } else if i < 12 {
                    RadarCategory::Friendly
                } else {
                    RadarCategory::Other
                };
                dots.push(RadarDot {
                    pos: [i as f64, 64.0, 0.0],
                    category: cat,
                    name: None,
                    entity: None,
                    uuid: None,
                    kind_id: "minecraft:zombie".to_owned(),
                    hidden: false,
                });
                visible.push((i, [i as f64, 64.0, 0.0], [0.0, 0.0], 0.0));
            }
            (dots, visible)
        };
        let (dots, visible) = dummy_entity();
        let (mut cand, mut out) = (Vec::new(), Vec::new());
        // With entity == None, no dots qualify for 3D models.
        select_models_3d_into(
            &visible,
            &dots,
            [0.0, 64.0, 0.0],
            |_| true,
            &mut cand,
            &mut out,
        );
        assert!(out.is_empty());
    }
}

//! Vector icons drawn with `Ui` primitives (transport, media, UI controls) — no reliance
//! on non-ASCII glyph coverage in the game's font.

use super::canvas::Ui;
use super::theme::{ColorF, PANEL_RAISED, TEXT_PRIMARY};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Play,
    Pause,
    Prev,
    Next,
    Heart,
    HeartOutline,
    Search,
    Gear,
    Queue,
    Shuffle,
    RepeatAll,
    RepeatOne,
    Speaker,
    Muted,
    Eq,
    Tune,
    Plus,
    Minus,
    Check,
    Close,
    ChevronDown,
    ChevronUp,
    ChevronRight,
    ChevronLeft,
    Back,
    Refresh,
    Note,
    Cloud,
    Star,
    Download,
    Vote,
    Lock,
    Users,
    Globe,
    Crown,
    Album,
    List,
    Grid,
    More,
    Send,
    Copy,
    Trash,
}

pub fn draw_icon(ui: &mut Ui<'_>, kind: IconKind, cx: f32, cy: f32, size: f32, color: ColorF) {
    let s = size * 0.5;
    match kind {
        IconKind::Play => {
            ui.triangle([cx - s * 0.45, cy - s * 0.75], [cx + s * 0.8, cy], [cx - s * 0.45, cy + s * 0.75], color);
        }
        IconKind::Pause => {
            ui.card(super::geom::Rect::new(cx - s * 0.55, cy - s * 0.7, s * 0.36, s * 1.4), color, 1.2);
            ui.card(super::geom::Rect::new(cx + s * 0.19, cy - s * 0.7, s * 0.36, s * 1.4), color, 1.2);
        }
        IconKind::Prev => {
            ui.card(super::geom::Rect::new(cx - s * 0.75, cy - s * 0.65, 2.2, s * 1.3), color, 1.1);
            ui.triangle([cx + s * 0.55, cy - s * 0.65], [cx + s * 0.55, cy + s * 0.65], [cx - s * 0.45, cy], color);
        }
        IconKind::Next => {
            ui.card(super::geom::Rect::new(cx + s * 0.75 - 2.2, cy - s * 0.65, 2.2, s * 1.3), color, 1.1);
            ui.triangle([cx - s * 0.55, cy - s * 0.65], [cx - s * 0.55, cy + s * 0.65], [cx + s * 0.45, cy], color);
        }
        IconKind::Heart | IconKind::HeartOutline => {
            let filled = kind == IconKind::Heart;
            draw_heart(ui, cx, cy, s * 0.95, color, filled);
        }
        IconKind::Search => {
            ui.stroke_circle(cx - s * 0.15, cy - s * 0.15, s * 0.55, (size * 0.12).max(1.2), color);
            ui.line(cx + s * 0.25, cy + s * 0.25, cx + s * 0.75, cy + s * 0.75, (size * 0.12).max(1.2), color);
        }
        IconKind::Gear => {
            ui.stroke_circle(cx, cy, s * 0.42, (size * 0.14).max(1.2), color);
            for i in 0..8 {
                let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                let r0 = s * 0.5;
                let r1 = s * 0.85;
                ui.line(cx + a.cos() * r0, cy + a.sin() * r0, cx + a.cos() * r1, cy + a.sin() * r1, (size * 0.13).max(1.2), color);
            }
            ui.stroke_circle(cx, cy, s * 0.2, 1.1, color);
        }
        IconKind::Queue => {
            for i in 0..3 {
                let y = cy - s * 0.55 + i as f32 * s * 0.55;
                let w = if i == 2 { s * 0.7 } else { s * 1.3 };
                ui.line(cx - s * 0.65, y, cx - s * 0.65 + w, y, 1.6, color);
            }
            ui.triangle([cx + s * 0.25, cy + s * 0.2], [cx + s * 0.85, cy + s * 0.55], [cx + s * 0.25, cy + s * 0.9], color);
        }
        IconKind::Shuffle => {
            ui.line(cx - s * 0.75, cy - s * 0.5, cx - s * 0.2, cy - s * 0.5, 1.6, color);
            ui.line(cx - s * 0.2, cy - s * 0.5, cx + s * 0.35, cy + s * 0.5, 1.6, color);
            ui.line(cx + s * 0.35, cy + s * 0.5, cx + s * 0.7, cy + s * 0.5, 1.6, color);
            ui.line(cx - s * 0.75, cy + s * 0.5, cx - s * 0.2, cy + s * 0.5, 1.6, color);
            ui.line(cx - s * 0.2, cy + s * 0.5, cx + s * 0.35, cy - s * 0.5, 1.6, color);
            ui.line(cx + s * 0.35, cy - s * 0.5, cx + s * 0.7, cy - s * 0.5, 1.6, color);
            ui.triangle([cx + s * 0.6, cy - s * 0.75], [cx + s * 0.92, cy - s * 0.5], [cx + s * 0.6, cy - s * 0.25], color);
            ui.triangle([cx + s * 0.6, cy + s * 0.25], [cx + s * 0.92, cy + s * 0.5], [cx + s * 0.6, cy + s * 0.75], color);
        }
        IconKind::RepeatAll | IconKind::RepeatOne => {
            ui.line(cx - s * 0.6, cy - s * 0.5, cx + s * 0.55, cy - s * 0.5, 1.6, color);
            ui.line(cx + s * 0.55, cy - s * 0.5, cx + s * 0.65, cy - s * 0.25, 1.6, color);
            ui.line(cx + s * 0.65, cy - s * 0.5, cx + s * 0.65, cy + s * 0.5, 1.6, color);
            ui.line(cx + s * 0.65, cy + s * 0.5, cx - s * 0.6, cy + s * 0.5, 1.6, color);
            ui.line(cx - s * 0.65, cy + s * 0.5, cx - s * 0.65, cy - s * 0.3, 1.6, color);
            ui.triangle([cx - s * 0.45, cy - s * 0.75], [cx - s * 0.45, cy - s * 0.25], [cx - s * 0.8, cy - s * 0.5], color);
            ui.triangle([cx + s * 0.85, cy + s * 0.25], [cx + s * 0.45, cy + s * 0.5], [cx + s * 0.85, cy + s * 0.75], color);
            if kind == IconKind::RepeatOne {
                ui.text_center("1", cx, cy - 4.5, 8.5, color);
            }
        }
        IconKind::Speaker | IconKind::Muted => {
            ui.card(super::geom::Rect::new(cx - s * 0.75, cy - s * 0.28, s * 0.36, s * 0.56), color, 1.0);
            ui.triangle([cx - s * 0.4, cy - s * 0.35], [cx + s * 0.05, cy - s * 0.75], [cx + s * 0.05, cy + s * 0.75], color);
            ui.triangle([cx - s * 0.4, cy + s * 0.35], [cx + s * 0.05, cy + s * 0.75], [cx + s * 0.05, cy - s * 0.75], color);
            if kind == IconKind::Speaker {
                ui.line(cx + s * 0.3, cy - s * 0.35, cx + s * 0.55, cy - s * 0.6, 1.4, color);
                ui.line(cx + s * 0.3, cy + s * 0.35, cx + s * 0.55, cy + s * 0.6, 1.4, color);
                ui.line(cx + s * 0.42, cy - s * 0.45, cx + s * 0.78, cy - s * 0.62, 1.4, color);
                ui.line(cx + s * 0.42, cy + s * 0.45, cx + s * 0.78, cy + s * 0.62, 1.4, color);
                ui.line(cx + s * 0.78, cy - s * 0.62, cx + s * 0.85, cy, 1.4, color);
                ui.line(cx + s * 0.85, cy, cx + s * 0.78, cy + s * 0.62, 1.4, color);
            } else {
                ui.line(cx + s * 0.25, cy - s * 0.35, cx + s * 0.75, cy + s * 0.35, 1.5, color);
                ui.line(cx + s * 0.75, cy - s * 0.35, cx + s * 0.25, cy + s * 0.35, 1.5, color);
            }
        }
        IconKind::Eq => {
            for (i, h) in [0.5, 0.95, 0.65, 0.85].iter().enumerate() {
                let x = cx - s * 0.6 + i as f32 * s * 0.4;
                ui.card(super::geom::Rect::new(x, cy - s * h * 0.7, 1.8, s * h * 1.4), color, 0.9);
            }
        }
        IconKind::Tune => {
            for (i, yy) in [0.5, 0.0, -0.5].iter().enumerate() {
                let y = cy + yy * s * 1.4;
                ui.line(cx - s * 0.75, y, cx + s * 0.75, y, 1.4, color);
                let kx = cx + if i == 1 { -s * 0.3 } else { s * 0.25 };
                ui.circle(kx, y, s * 0.22, color);
            }
        }
        IconKind::Plus => {
            ui.line(cx - s * 0.65, cy, cx + s * 0.65, cy, 1.8, color);
            ui.line(cx, cy - s * 0.65, cx, cy + s * 0.65, 1.8, color);
        }
        IconKind::Minus => {
            ui.line(cx - s * 0.65, cy, cx + s * 0.65, cy, 1.8, color);
        }
        IconKind::Check => {
            ui.line(cx - s * 0.65, cy, cx - s * 0.15, cy + s * 0.5, 1.8, color);
            ui.line(cx - s * 0.15, cy + s * 0.5, cx + s * 0.7, cy - s * 0.5, 1.8, color);
        }
        IconKind::Close => {
            ui.line(cx - s * 0.55, cy - s * 0.55, cx + s * 0.55, cy + s * 0.55, 1.7, color);
            ui.line(cx + s * 0.55, cy - s * 0.55, cx - s * 0.55, cy + s * 0.55, 1.7, color);
        }
        IconKind::ChevronDown | IconKind::ChevronUp | IconKind::ChevronRight | IconKind::ChevronLeft => {
            // Simpler exact chevron segments:
            let (p1, tip, p2) = match kind {
                IconKind::ChevronDown => ([cx - s * 0.5, cy - s * 0.2], [cx, cy + s * 0.3], [cx + s * 0.5, cy - s * 0.2]),
                IconKind::ChevronUp => ([cx - s * 0.5, cy + s * 0.2], [cx, cy - s * 0.3], [cx + s * 0.5, cy + s * 0.2]),
                IconKind::ChevronRight => ([cx - s * 0.2, cy - s * 0.5], [cx + s * 0.3, cy], [cx - s * 0.2, cy + s * 0.5]),
                _ => ([cx + s * 0.2, cy - s * 0.5], [cx - s * 0.3, cy], [cx + s * 0.2, cy + s * 0.5]),
            };
            ui.line(p1[0], p1[1], tip[0], tip[1], 1.7, color);
            ui.line(tip[0], tip[1], p2[0], p2[1], 1.7, color);
        }
        IconKind::Back => {
            ui.line(cx - s * 0.65, cy, cx + s * 0.65, cy, 1.7, color);
            ui.line(cx - s * 0.65, cy, cx, cy - s * 0.55, 1.7, color);
            ui.line(cx - s * 0.65, cy, cx, cy + s * 0.55, 1.7, color);
        }
        IconKind::Refresh => {
            ui.stroke_circle(cx, cy, s * 0.62, 1.6, color);
            ui.triangle([cx + s * 0.3, cy - s * 0.85], [cx + s * 0.85, cy - s * 0.5], [cx + s * 0.2, cy - s * 0.35], color);
        }
        IconKind::Note => {
            ui.circle(cx - s * 0.35, cy + s * 0.45, s * 0.32, color);
            ui.circle(cx + s * 0.4, cy + s * 0.3, s * 0.32, color);
            ui.line(cx - s * 0.1, cy + s * 0.45, cx - s * 0.1, cy - s * 0.65, 1.7, color);
            ui.line(cx + s * 0.65, cy + s * 0.3, cx + s * 0.65, cy - s * 0.8, 1.7, color);
            ui.line(cx - s * 0.1, cy - s * 0.65, cx + s * 0.65, cy - s * 0.8, 1.9, color);
        }
        IconKind::Cloud => {
            ui.circle(cx - s * 0.35, cy + s * 0.15, s * 0.36, color);
            ui.circle(cx + s * 0.05, cy - s * 0.15, s * 0.45, color);
            ui.circle(cx + s * 0.45, cy + s * 0.15, s * 0.32, color);
            ui.card(super::geom::Rect::new(cx - s * 0.35, cy + s * 0.05, s * 0.8, s * 0.42), color, 3.0);
        }
        IconKind::Star | IconKind::Crown => {
            for i in 0..5 {
                let a = (i as f32 * 72.0 - 90.0).to_radians();
                let x = cx + a.cos() * s * 0.7;
                let y = cy + a.sin() * s * 0.7;
                ui.line(cx, cy, x, y, s * 0.36, color);
            }
            ui.circle(cx, cy, s * 0.45, color);
        }
        IconKind::Download => {
            ui.line(cx, cy - s * 0.7, cx, cy + s * 0.35, 1.7, color);
            ui.line(cx - s * 0.45, cy - s * 0.05, cx, cy + s * 0.4, 1.7, color);
            ui.line(cx + s * 0.45, cy - s * 0.05, cx, cy + s * 0.4, 1.7, color);
            ui.line(cx - s * 0.65, cy + s * 0.7, cx + s * 0.65, cy + s * 0.7, 1.7, color);
        }
        IconKind::Vote => {
            ui.triangle([cx, cy - s * 0.7], [cx + s * 0.7, cy + s * 0.2], [cx - s * 0.7, cy + s * 0.2], color);
            ui.card(super::geom::Rect::new(cx - s * 0.5, cy + s * 0.45, s, s * 0.22), color, 1.0);
        }
        IconKind::Lock => {
            ui.card(super::geom::Rect::new(cx - s * 0.55, cy - s * 0.05, s * 1.1, s * 0.8), color, 2.5);
            ui.stroke_circle(cx, cy - s * 0.2, s * 0.38, 1.6, color);
        }
        IconKind::Users => {
            ui.circle(cx - s * 0.3, cy - s * 0.3, s * 0.32, color);
            ui.circle(cx + s * 0.38, cy - s * 0.22, s * 0.26, color);
            ui.card(super::geom::Rect::new(cx - s * 0.72, cy + s * 0.1, s * 0.85, s * 0.55), color, 3.0);
            ui.card(super::geom::Rect::new(cx + s * 0.12, cy + s * 0.12, s * 0.62, s * 0.5), color, 3.0);
        }
        IconKind::Globe => {
            ui.stroke_circle(cx, cy, s * 0.75, 1.4, color);
            ui.stroke_circle(cx, cy, s * 0.4, 1.2, color);
            ui.line(cx - s * 0.72, cy, cx + s * 0.72, cy, 1.3, color);
        }
        IconKind::Album => {
            ui.card(super::geom::Rect::new(cx - s * 0.75, cy - s * 0.75, s * 1.5, s * 1.5), color, 2.5);
            ui.stroke_circle(cx, cy, s * 0.35, 1.2, PANEL_RAISED);
        }
        IconKind::List => {
            for i in 0..3 {
                let y = cy - s * 0.5 + i as f32 * s * 0.5;
                ui.line(cx - s * 0.7, y, cx + s * 0.7, y, 1.5, color);
            }
        }
        IconKind::Grid => {
            for r in 0..2 {
                for c in 0..2 {
                    let x = cx + (c as f32 - 0.5) * s * 0.78 - s * 0.28;
                    let y = cy + (r as f32 - 0.5) * s * 0.78 - s * 0.28;
                    ui.card(super::geom::Rect::new(x, y, s * 0.56, s * 0.56), color, 2.0);
                }
            }
        }
        IconKind::More => {
            for i in 0..3 {
                ui.circle(cx - s * 0.55 + i as f32 * s * 0.55, cy, 1.8, color);
            }
        }
        IconKind::Send => {
            ui.triangle([cx - s * 0.7, cy - s * 0.55], [cx + s * 0.75, cy], [cx - s * 0.7, cy + s * 0.55], color);
        }
        IconKind::Copy => {
            ui.stroke_card(super::geom::Rect::new(cx - s * 0.7, cy - s * 0.35, s * 1.05, s * 1.1), 2.0, 1.4, color);
            ui.stroke_card(super::geom::Rect::new(cx - s * 0.3, cy - s * 0.75, s * 1.05, s * 1.1), 2.0, 1.4, color);
        }
        IconKind::Trash => {
            ui.stroke_card(super::geom::Rect::new(cx - s * 0.45, cy - s * 0.3, s * 0.9, s * 1.0), 1.5, 1.4, color);
            ui.line(cx - s * 0.6, cy - s * 0.45, cx + s * 0.6, cy - s * 0.45, 1.5, color);
        }
    }
}

fn draw_heart(ui: &mut Ui<'_>, cx: f32, cy: f32, r: f32, color: ColorF, filled: bool) {
    if filled {
        ui.circle(cx - r * 0.44, cy - r * 0.2, r * 0.52, color);
        ui.circle(cx + r * 0.44, cy - r * 0.2, r * 0.52, color);
        ui.triangle([cx - r * 0.94, cy - r * 0.02], [cx + r * 0.94, cy - r * 0.02], [cx, cy + r * 0.95], color);
        ui.fill_convex(&[cx - r * 0.82, cy - r * 0.12, cx + r * 0.82, cy - r * 0.12, cx + r * 0.7, cy + r * 0.2, cx, cy + r * 0.85, cx - r * 0.7, cy + r * 0.2], color);
    } else {
        ui.stroke_circle(cx - r * 0.42, cy - r * 0.2, r * 0.5, 1.4, color);
        ui.stroke_circle(cx + r * 0.42, cy - r * 0.2, r * 0.5, 1.4, color);
        ui.line(cx - r * 0.88, cy, cx, cy + r * 0.92, 1.5, color);
        ui.line(cx + r * 0.88, cy, cx, cy + r * 0.92, 1.5, color);
    }
}

pub fn _unused_primary_marker() -> ColorF { TEXT_PRIMARY }

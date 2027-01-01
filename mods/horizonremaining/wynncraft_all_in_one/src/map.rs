//! Everything drawn from the map: the ground, icons, labels, territories, the minimap and the
//! markers in the world. Follows Wynntils' MainMapScreen, MinimapOverlay, MapRenderer,
//! WorldWaypointDistanceFeature and BeaconBeamFeature (LGPL-3.0).
use crate::owners;
use crate::mates::{GUILD, Mate};
use crate::paint::{GOLD, GREEN, Paint, Picture, WHITE, faded, outlined};
use crate::settings::{chosen, number, on};
use crate::waypoints::{Marker, Waypoint};
use crate::world::{self, Kind, View, icon_alpha, zoom_of};
use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, DrawContext, GuiVertex};
use std::collections::{BTreeSet, HashMap};

/// What the map shows but doesn't own.
pub struct Scene<'a> {
    pub waypoints: &'a [Waypoint],
    pub markers: &'a [Marker],
    /// Indices of the gathering resources to show.
    pub gather: &'a BTreeSet<usize>,
    /// Party and guild members whose place is known.
    pub friends: &'a [Mate],
    /// The tracked quest's name.
    pub tracked: Option<&'a str>,
    /// What the content book last said of each quest: whether it can be started or goes on.
    pub book: &'a HashMap<String, bool>,
    pub at: [f64; 3],
    pub yaw: f32,
    pub gui_scale: f32,
}

/// Which map pictures have been drawn before. The first draw of one decodes it, so at most one
/// new picture is drawn a frame, over the overview.
#[derive(Default)]
pub struct Seen(BTreeSet<usize>);

/// Tiles before this one are the mainland, which the overview also shows.
const MAINLAND_TILES: usize = 18;
/// Below this many screen pixels a block the overview is sharper than the tiles.
const OVERVIEW_ZOOM: f32 = 0.45;

fn ground(paint: &mut Paint, view: &View, gui_scale: f32, seen: &mut Seen) {
    let [mx, my] = view.middle();
    let origin = view.centre.map(|c| c.floor());
    let pose = vec![
        PoseOp::Translate(mx, my),
        PoseOp::Rotate(view.turn),
        PoseOp::Scale(view.zoom, view.zoom),
        PoseOp::Translate((origin[0] - view.centre[0]) as f32, (origin[1] - view.centre[1]) as f32),
    ];
    let place = |[x, z, w, h]: [i32; 4]| [x - origin[0] as i32, z - origin[1] as i32, w, h];
    let far = view.zoom * gui_scale < OVERVIEW_ZOOM;
    let mut fresh = false;
    paint.within(pose, |paint| {
        if view.sees(world::MAINLAND) {
            let [w, h] = world::OVERVIEW;
            let whole = Picture { path: "map/overview.png", size: [w, h], src: [0, 0, w, h] };
            paint.picture(&whole, place(world::MAINLAND));
        }
        for (i, tile) in world::tiles().iter().enumerate() {
            if far && i < MAINLAND_TILES || !view.sees(tile.rect) {
                continue;
            }
            if !seen.0.contains(&i) {
                if fresh {
                    continue;
                }
                fresh = true;
                seen.0.insert(i);
            }
            let [_, _, w, h] = tile.rect;
            let path = format!("map/{i}.png");
            paint.picture(&Picture { path: &path, size: [w, h], src: [0, 0, w, h] }, place(tile.rect));
        }
    });
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Marker(usize),
    Waypoint(usize),
    Place,
}

/// Something on the map with an icon.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub target: Target,
    pub at: [i32; 3],
    pub icon: usize,
    pub rgb: u32,
    pub name: String,
    pub level: i32,
}

impl Spot {
    pub fn marker(&self) -> Marker {
        Marker { at: self.at, name: self.name.clone(), icon: self.icon, colour: self.rgb }
    }
}

/// The spots in view with where they are on the screen and how opaque, topmost last.
fn spots(host: &dyn ClientHost, view: &View, scene: &Scene<'_>) -> Vec<(Spot, [f32; 2], f32)> {
    let mut found = Vec::new();
    let mut add = |full: f32, at: [i32; 3], spot: &dyn Fn() -> Spot| {
        let alpha = icon_alpha(view.zoom, full);
        let screen = view.to_screen(f64::from(at[0]) + 0.5, f64::from(at[2]) + 0.5);
        if alpha >= 0.1 && view.contains(screen) {
            found.push((spot(), screen, alpha));
        }
    };
    if view.zoom >= NODE_ICONS {
        for resource in scene.gather.iter().filter_map(|i| world::resources().get(*i)) {
            let icon = world::icon(resource.profession);
            for [x, z] in &resource.at {
                add(0.0, [*x, 0, *z], &|| Spot {
                    target: Target::Place,
                    at: [*x, 0, *z],
                    icon,
                    rgb: 0xFF_FFFF,
                    name: format!("{} ({})", resource.name, resource.profession),
                    level: resource.level,
                });
            }
        }
    }
    for kind in Kind::ALL {
        let quest = matches!(kind, Kind::Quest | Kind::Miniquest);
        if !quest && !on(host, kind.setting()) {
            continue;
        }
        let wanted = |m: &&world::Marker| m.kind == kind && (!quest || shows_quest(m.name, chosen(host, QUESTS), scene));
        for m in world::markers().iter().filter(wanted) {
            add(kind.zoom(), m.at, &|| Spot {
                target: Target::Place,
                at: m.at,
                icon: m.icon,
                rgb: 0xFF_FFFF,
                name: m.name.to_owned(),
                level: m.level,
            });
        }
    }
    for (i, w) in scene.waypoints.iter().enumerate() {
        if let Some(full) = w.zoom() {
            add(full, w.at, &|| Spot {
                target: Target::Waypoint(i),
                at: w.at,
                icon: w.icon,
                rgb: w.colour,
                name: w.name.clone(),
                level: 0,
            });
        }
    }
    found
}

/// Which quests the maps show: none, the selected ones, or also those that can be started.
pub const QUESTS: &str = "map_quests";

/// The selected quests are markers already, but the tracked one's step may not say where it is.
fn shows_quest(name: &str, which: usize, scene: &Scene<'_>) -> bool {
    let selected = scene.tracked == Some(name) && scene.markers.iter().all(|m| m.name != name);
    which > 0 && selected || which == 2 && scene.book.get(name) == Some(&true)
}

/// From this zoom on gathering nodes are icons; below it, dots.
const NODE_ICONS: f32 = 0.6;

fn node_dots(draw: &mut dyn DrawContext, view: &View, scene: &Scene<'_>) {
    if view.zoom >= NODE_ICONS || scene.gather.is_empty() {
        return;
    }
    let mut triangles = Vec::new();
    for resource in scene.gather.iter().filter_map(|i| world::resources().get(*i)) {
        let argb = match resource.profession {
            "mining" => 0xFFE8_EEF4,
            "woodcutting" => 0xFFFF_AA00,
            "farming" => 0xFFFF_FF55,
            _ => 0xFF55_FFFF,
        };
        for [x, z] in &resource.at {
            let [sx, sy] = view.to_screen(f64::from(*x), f64::from(*z));
            if view.contains([sx, sy]) {
                let corner = |dx: f32, dy: f32| GuiVertex { pos: [sx + dx, sy + dy], argb };
                triangles.push([corner(-1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0)]);
                triangles.push([corner(-1.0, -1.0), corner(1.0, 1.0), corner(1.0, -1.0)]);
            }
        }
    }
    draw.triangles(&triangles);
}

/// The names of places, with the level each is for. Answers the one under the mouse, if any.
fn labels(draw: &mut dyn DrawContext, view: &View, scene: &Scene<'_>, mouse: Option<[f32; 2]>) -> Option<Spot> {
    /// A name fainter than this can't be pressed.
    const CLEAR: f32 = 0.3;
    let mut hovered = None;
    for place in world::places() {
        let alpha = place.layer.alpha(view.zoom);
        let at = view.to_screen(f64::from(place.at[0]), f64::from(place.at[1]));
        if view.contains(at) {
            let level = (!place.level.is_empty()).then(|| {
                let open = if place.level.bytes().all(|b| b.is_ascii_digit()) { "+" } else { "" };
                format!("[Lvl {}{open}]", place.level)
            });
            let wide = draw.text_width(place.name) / 2.0 + 2.0;
            let tall = if level.is_some() { 14.0 } else { 5.0 };
            let under = place.layer != world::Layer::Province
                && alpha > CLEAR
                && mouse.is_some_and(|m| (m[0] - at[0]).abs() <= wide && (-5.0..=tall).contains(&(m[1] - at[1])));
            let colour = if under { GREEN & 0xFF_FFFF } else { place.layer.colour() };
            outlined(draw, place.name, at, 1.0, colour, alpha);
            if let Some(level) = level {
                outlined(draw, &level, [at[0], at[1] + 9.0], 0.8, colour, alpha);
            }
            if under {
                let at = [place.at[0], 0, place.at[1]];
                let target = scene.markers.iter().position(|m| m.at == at).map_or(Target::Place, Target::Marker);
                hovered = Some(Spot { target, at, icon: world::icon("waypoint"), rgb: 0xFF_FFFF, name: place.name.to_owned(), level: 0 });
            }
        }
    }
    hovered
}

fn territories(draw: &mut dyn DrawContext, view: &View, mouse: [f32; 2], held: bool) -> Option<&'static world::Territory> {
    let all = world::territories();
    let middle = |t: &world::Territory| {
        let [x, z] = t.centre();
        view.to_screen(x, z)
    };
    for t in all {
        for link in t.links.iter().filter(|l| **l > t.name) {
            if let Some(other) = all.iter().find(|o| o.name == *link) {
                line(draw, middle(t), middle(other), 1.0, 0x90FF_FFFF);
            }
        }
    }
    for t in all {
        let [west, north, east, south] = t.rect.map(f64::from);
        let ([x, y], [x2, y2]) = (view.to_screen(west, north), view.to_screen(east, south));
        let (w, h) = (x2 - x, y2 - y);
        let [left, top, width, height] = view.rect;
        if x2 < left || y2 < top || x > left + width || y > top + height {
            continue;
        }
        let owner = owners::of(t.name).filter(|_| held);
        let colour = owner.as_ref().map_or(t.colour(), |owner| owners::colour(&owner.prefix));
        draw.fill([x, y, w, h], faded(colour, 0.3));
        for edge in [[x, y, w, 1.0], [x, y2 - 1.0, w, 1.0], [x, y, 1.0, h], [x2 - 1.0, y, 1.0, h]] {
            draw.fill(edge, faded(colour, 0.9));
        }
        let named = draw.text_width(t.name) < w;
        if named {
            outlined(draw, t.name, middle(t), 1.0, 0xFF_FFFF, 1.0);
        }
        if let Some(owner) = owner.filter(|owner| draw.text_width(&owner.prefix) < w && h > 20.0) {
            let [x, y] = middle(t);
            outlined(draw, &owner.prefix, [x, if named { y + 10.0 } else { y }], 1.0, colour, 1.0);
        }
    }
    let at = view.to_world(mouse);
    all.iter().find(|t| view.contains(mouse) && t.contains(at))
}

pub fn line(draw: &mut dyn DrawContext, a: [f32; 2], b: [f32; 2], width: f32, argb: u32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy).max(0.01);
    let (nx, ny) = (-dy / length * width / 2.0, dx / length * width / 2.0);
    let points = [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]];
    draw.quad(points, argb);
}

fn pointer(host: &dyn ClientHost) -> usize {
    const NAMES: [&str; 6] = [
        "pointer_arrow", "pointer_cursor", "pointer_narrow", "pointer_round", "pointer_straight", "pointer_triangle",
    ];
    world::icon(NAMES[chosen(host, "pointer").min(5)])
}

/// Only the ground, for other screens with a map.
pub fn draw_ground(draw: &mut dyn DrawContext, view: &View, gui_scale: f32, seen: &mut Seen) {
    draw.fill(view.rect, 0xFF00_0000);
    if draw.push_clip(view.rect).is_err() {
        return;
    }
    let mut paint = Paint::new();
    ground(&mut paint, view, gui_scale, seen);
    paint.draw(draw);
    let _ = draw.pop_clip();
}

pub fn draw_pointer(host: &dyn ClientHost, draw: &mut dyn DrawContext, view: &View, at: [f64; 3], yaw: f32) {
    let mut paint = Paint::new();
    paint.icon(pointer(host), view.to_screen(at[0], at[2]), 1.5, (180.0 + yaw).to_radians(), WHITE);
    paint.draw(draw);
}

pub struct Shown {
    pub hovered: Option<Spot>,
    pub territory: Option<&'static world::Territory>,
}

/// The big map inside `view.rect`.
pub fn draw_map(host: &dyn ClientHost, draw: &mut dyn DrawContext, view: &View, scene: &Scene<'_>, seen: &mut Seen, mouse: [f32; 2], territory: bool) -> Shown {
    let mut shown = Shown { hovered: None, territory: None };
    draw.fill(view.rect, 0xFF00_0000);
    if draw.push_clip(view.rect).is_err() {
        return shown;
    }
    let mut paint = Paint::new();
    ground(&mut paint, view, scene.gui_scale, seen);
    paint.draw(draw);
    if territory {
        shown.territory = territories(draw, view, mouse, on(host, "map_owners"));
    }
    node_dots(draw, view, scene);

    let scale = number(host, "map_icons") as f32;
    let mut spots = spots(host, view, scene);
    let waypoint = world::icon("waypoint");
    for (i, m) in scene.markers.iter().enumerate() {
        let at = view.to_screen(f64::from(m.at[0]) + 0.5, f64::from(m.at[2]) + 0.5);
        let spot = Spot { target: Target::Marker(i), at: m.at, icon: waypoint, rgb: 0xFF_FFFF, name: m.name.clone(), level: 0 };
        spots.push((spot, at, 1.0));
    }
    let under = |(spot, at, _): &&(Spot, [f32; 2], f32)| {
        let [w, h] = world::icons()[spot.icon].size.map(|n| n as f32 * scale / 2.0);
        (mouse[0] - at[0]).abs() <= w && (mouse[1] - at[1]).abs() <= h
    };
    let hovered = spots.iter().rev().find(under).filter(|_| view.contains(mouse)).cloned();
    let mut paint = Paint::new();
    for (spot, at, alpha) in &spots {
        paint.icon(spot.icon, *at, scale, 0.0, faded(spot.rgb, *alpha));
    }
    paint.draw(draw);
    if on(host, "map_labels") {
        let free = hovered.is_none() && view.contains(mouse);
        shown.hovered = labels(draw, view, scene, free.then_some(mouse));
    }
    if let Some((spot, at, _)) = hovered {
        let mut paint = Paint::new();
        paint.icon(spot.icon, at, scale * 1.15, 0.0, faded(spot.rgb, 1.0));
        paint.draw(draw);
        outlined(draw, &spot.name, [at[0], at[1] + 15.0], 1.0, GREEN, 1.0);
        if spot.level > 0 {
            outlined(draw, &format!("[Lv. {}]", spot.level), [at[0], at[1] + 25.0], 1.0, GREEN, 1.0);
        }
        shown.hovered = Some(spot);
    }
    for mate in scene.friends {
        let at = view.to_screen(mate.at[0], mate.at[2]);
        draw.fill([at[0] - 3.0, at[1] - 3.0, 6.0, 6.0], 0xFF00_0000);
        draw.fill([at[0] - 2.0, at[1] - 2.0, 4.0, 4.0], faded(mate.colour(), 1.0));
        outlined(draw, &mate.name, [at[0], at[1] + 9.0], 1.0, mate.colour(), 1.0);
    }
    draw_pointer(host, draw, view, scene.at, scene.yaw);
    let _ = draw.pop_clip();
    shown
}

/// How far from the middle a line in direction `[x, y]` (length 1) meets the minimap's edge.
fn to_edge([x, y]: [f32; 2], half: f32, round: bool) -> f32 {
    if round { half } else { half / x.abs().max(y.abs()).max(0.001) }
}

/// Answers the first free line under the minimap, or None when it isn't shown.
pub fn draw_minimap(host: &dyn ClientHost, draw: &mut dyn DrawContext, scene: &Scene<'_>, seen: &mut Seen) -> Option<f32> {
    if on(host, "minimap_unmapped") && !world::mapped(scene.at[0], scene.at[2]) {
        return None;
    }
    let size = number(host, "minimap_size") as f32;
    let round = chosen(host, "minimap_shape") == 1;
    let camera = host.camera().map_or(scene.yaw, |c| c.yaw);
    let follow = on(host, "minimap_follow");
    let view = View {
        rect: [5.0, 5.0, size, size],
        centre: [scene.at[0], scene.at[2]],
        zoom: zoom_of(number(host, "minimap_zoom") as f32, scene.gui_scale),
        turn: if follow { (180.0 - camera).to_radians() } else { 0.0 },
    };
    let [mx, my] = view.middle();
    let half = size / 2.0;

    // The game can only cut to rectangles, so a round map is drawn in strips.
    let strips = if round { 32 } else { 1 };
    let tall = size / strips as f32;
    for strip in 0..strips {
        let y = view.rect[1] + strip as f32 * tall;
        let from_middle = (y + tall / 2.0 - my) / half;
        let wide = if round { half * (1.0 - from_middle * from_middle).max(0.0).sqrt() } else { half };
        let cut = [mx - wide, y, wide * 2.0, tall];
        if draw.push_clip(cut).is_ok() {
            draw.fill(cut, 0xFF00_0000);
            let mut paint = Paint::new();
            ground(&mut paint, &view, scene.gui_scale, seen);
            paint.draw(draw);
            let _ = draw.pop_clip();
        }
    }

    if draw.push_clip(view.rect).is_ok() {
        let scale = number(host, "minimap_icons") as f32;
        let visible = |at: [f32; 2]| !round || (at[0] - mx).hypot(at[1] - my) < half - 4.0;
        if !round {
            node_dots(draw, &view, scene);
        }
        let mut paint = Paint::new();
        for (spot, at, alpha) in spots(host, &view, scene) {
            if visible(at) {
                paint.icon(spot.icon, at, scale, 0.0, faded(spot.rgb, alpha));
            }
        }
        paint.draw(draw);
        for mate in scene.friends {
            let at = view.to_screen(mate.at[0], mate.at[2]);
            if visible(at) {
                draw.fill([at[0] - 2.0, at[1] - 2.0, 4.0, 4.0], 0xFF00_0000);
                draw.fill([at[0] - 1.0, at[1] - 1.0, 2.0, 2.0], faded(mate.colour(), 1.0));
            }
        }
        let mut distances = Vec::new();
        let mut paint = Paint::new();
        for marker in scene.markers {
            let at = view.to_screen(f64::from(marker.at[0]) + 0.5, f64::from(marker.at[2]) + 0.5);
            let (dx, dy) = (at[0] - mx, at[1] - my);
            let away = dx.hypot(dy).max(0.001);
            let edge = to_edge([dx / away, dy / away], half - 10.0, round);
            let at = if away > edge {
                let at = [mx + dx / away * edge, my + dy / away * edge];
                let turn = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                paint.icon(world::icon("pointer"), at, scale * 1.4, turn, WHITE);
                [at[0] - dx / away * 15.0, at[1] - dy / away * 11.0]
            } else {
                paint.icon(world::icon("waypoint"), at, scale, 0.0, WHITE);
                [at[0], at[1] + 11.0]
            };
            distances.push((at, format!("{}m", short(away / view.zoom))));
        }
        let turn = if follow { (scene.yaw - camera).to_radians() } else { (180.0 + scene.yaw).to_radians() };
        paint.icon(pointer(host), [mx, my], 0.8, turn, WHITE);
        paint.draw(draw);
        for (at, label) in distances {
            let wide = draw.text_width(&label) * 0.7;
            draw.fill([at[0] - wide / 2.0 - 1.5, at[1] - 4.0, wide + 3.0, 8.0], 0xB000_0000);
            draw.text_scaled(&label, [at[0] - wide / 2.0, at[1] - 2.8], WHITE, false, 0.7);
        }
        let _ = draw.pop_clip();
    }
    border(host, draw, view.rect, round);
    compass(host, draw, &view, half, round);

    let mut below = view.rect[1] + size + 6.0;
    if on(host, "place_name")
        && let Some(place) = world::territories().iter().find(|t| t.contains([scene.at[0], scene.at[2]]))
    {
        let owner = owners::of(place.name).filter(|_| on(host, "map_owners")).map(|owner| format!(" [{}]", owner.prefix));
        let line = format!("{}{}", place.name, owner.unwrap_or_default());
        draw.text(&line, [mx - draw.text_width(&line) / 2.0, below], WHITE, true);
        below += 11.0;
    }
    if on(host, "coords") {
        let [x, y, z] = scene.at.map(|v| v.floor());
        const FACING: [&str; 8] = ["S", "SW", "W", "NW", "N", "NE", "E", "SE"];
        let facing = FACING[(camera.rem_euclid(360.0) / 45.0).round() as usize % 8];
        let line = format!("{x} {y} {z} {facing}");
        draw.text(&line, [mx - draw.text_width(&line) / 2.0, below], WHITE, true);
        below += 11.0;
    }
    Some(below)
}

fn short(blocks: f32) -> String {
    if blocks >= 1000.0 { format!("{:.1}k", blocks / 1000.0) } else { format!("{blocks:.0}") }
}

fn border(host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], round: bool) {
    let (path, size, square, circle, groove) = match chosen(host, "minimap_border") {
        0 => ("border_wynn.png", [126, 256], [0, 0, 112, 112], [0, 112, 123, 123], 3.0),
        1 => ("border_gilded.png", [262, 524], [0, 262, 262, 262], [0, 0, 262, 262], 1.0),
        _ => ("border_paper.png", [256, 512], [0, 0, 217, 217], [0, 217, 217, 221], 3.0),
    };
    let groove = groove * w / 130.0;
    let picture = Picture { path, size, src: if round { circle } else { square } };
    let mut paint = Paint::new();
    paint.frame(&picture, [x - groove, y - groove, w + 2.0 * groove, h + 2.0 * groove]);
    paint.draw(draw);
}

fn compass(host: &dyn ClientHost, draw: &mut dyn DrawContext, view: &View, half: f32, round: bool) {
    let sides = match chosen(host, "minimap_compass") {
        0 => 4,
        1 => 1,
        _ => return,
    };
    let [mx, my] = view.middle();
    for (i, name) in ["N", "E", "S", "W"].into_iter().take(sides).enumerate() {
        let (sin, cos) = (view.turn + i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let edge = to_edge([sin, -cos], half, round);
        outlined(draw, name, [mx + sin * edge, my - cos * edge], 1.0, 0xFF_FFFF, 1.0);
    }
}

/// What the camera sees of a point: how far right, up and ahead of it the point is.
fn from_camera(offset: [f64; 3], yaw: f32, pitch: f32) -> [f64; 3] {
    let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
    let along = |v: [f64; 3]| offset[0] * v[0] + offset[1] * v[1] + offset[2] * v[2];
    [along([-cy, 0.0, -sy]), along([-sy * sp, cp, cy * sp]), along([-sy * cp, -sp, cy * cp])]
}

/// Which part of a line can be put on the screen, given how far ahead its two ends are.
fn in_front([a, b]: [f64; 2]) -> Option<[f64; 2]> {
    const NEAR: f64 = 0.5;
    let cut = (NEAR - a) / (b - a);
    match (a >= NEAR, b >= NEAR) {
        (true, true) => Some([0.0, 1.0]),
        (true, false) => Some([0.0, cut]),
        (false, true) => Some([cut, 1.0]),
        (false, false) => None,
    }
}

/// The part of a line from just above the screen to just below it: the game drops shapes whose
/// corners lie too far out.
fn near_screen(a: [f32; 2], b: [f32; 2], height: f32) -> Option<[[f32; 2]; 2]> {
    let (least, most) = (-height, height * 2.0);
    if a[1].max(b[1]) < least || a[1].min(b[1]) > most {
        return None;
    }
    let cut = |from: [f32; 2], to: [f32; 2]| {
        let y = from[1].clamp(least, most);
        if y == from[1] { from } else { [from[0] + (to[0] - from[0]) * (y - from[1]) / (to[1] - from[1]), y] }
    };
    Some([cut(a, b), cut(b, a)])
}

/// Each marker in the world: a beam where it stands, its icon and distance over it, or an arrow
/// at the edge of the screen towards it.
pub fn draw_world(host: &dyn ClientHost, draw: &mut dyn DrawContext, scene: &Scene<'_>) {
    let Some(camera) = host.camera() else { return };
    let [width, height] = draw.size();
    let eye = camera.position;
    let on_screen = |at: [f64; 3]| {
        let [x, y, _] = host.project(at)?;
        Some([(x + 1.0) / 2.0 * width, (1.0 - y) / 2.0 * height])
    };
    let scale = number(host, "beacon_scale") as f32;
    let reach = number(host, "beacon_reach");
    let beams = on(host, "beams");
    let stands = scene.markers.iter().map(|marker| {
        let [x, y, z] = marker.at.map(|v| f64::from(v) + 0.5);
        // A spot picked on the map has no height: show it level with the eye.
        let y = if marker.at[1] <= 0 || marker.at[1] > 255 { eye[1] } else { y };
        let rgb = if marker.colour == 0xFF_FFFF { 0xFF_4040 } else { marker.colour };
        (marker.clone(), [x, y, z], world::distance(marker.at, scene.at), rgb, false)
    });
    let shown = [on(host, "party_beacon"), on(host, "guild_beacon")];
    let icon = world::icon("waypoint");
    let mates = scene.friends.iter().filter(|mate| shown[usize::from(mate.guild)]).map(|mate| {
        let marker = Marker { at: mate.at.map(|v| v.floor() as i32), name: mate.name.clone(), icon, colour: mate.colour() };
        (marker, mate.at, mate.away(scene.at), mate.colour(), true)
    });
    for (marker, [x, y, z], away, rgb, mate) in stands.chain(mates) {
        // Above every world, so that no beam is seen to end.
        const SKY: f64 = 2000.0;
        let tall = SKY - (y - 0.5);
        if (beams || mate)
            && let Some([low, high]) = in_front(
                [y - 0.5, SKY].map(|y| from_camera([x - eye[0], y - eye[1], z - eye[2]], camera.yaw, camera.pitch)[2]),
            )
            && let (Some(foot), Some(top)) = (on_screen([x, y - 0.5 + low * tall, z]), on_screen([x, y - 0.5 + high * tall, z]))
            && let Some([foot, top]) = near_screen(foot, top, height)
        {
            let block = height / (2.0 * (camera.fov_degrees.to_radians() / 2.0).tan() * away.max(1.0) as f32);
            let alpha = ((away - 2.0) / 5.0).clamp(0.0, 1.0) as f32;
            line(draw, foot, top, (block * 0.66).max(3.0), faded(rgb, alpha * 0.25));
            line(draw, foot, top, (block * 0.33).max(1.0), faded(rgb, alpha * 0.8));
        }
        if !mate && (!on(host, "beacons") || reach > 0.0 && away > reach) {
            continue;
        }
        const SIDE: f32 = 30.0;
        const TOP: f32 = 40.0;
        // Clear of the class bars.
        let bottom = (number(host, "middle_y") as f32 + 30.0).min(height / 3.0);
        let seen = on_screen([x, y, z]).filter(|at| {
            (SIDE..width - SIDE).contains(&at[0]) && (TOP..height - bottom).contains(&at[1])
        });
        let [_, icon_height] = world::icons()[marker.icon].size.map(|n| n as f32);
        let mut paint = Paint::new();
        if let Some(at) = seen {
            // The pin is red, which no tint turns yellow; the beam is their mark.
            if !mate {
                paint.icon(marker.icon, [at[0], at[1] - scale * (icon_height / 2.0 + 7.5)], scale, 0.0, faded(marker.colour, 1.0));
                paint.draw(draw);
            }
            let shade = if mate { faded(rgb, 1.0) } else { WHITE };
            let mut y = at[1];
            let distance = format!("{away:.0}m");
            let name = (mate || on(host, "beacon_names")).then_some(marker.name.as_str()).filter(|n| !n.is_empty());
            for label in name.into_iter().chain([distance.as_str()]) {
                let wide = draw.text_width(label) * scale;
                draw.fill([at[0] - wide / 2.0 - 2.0, y - 4.5 * scale, wide + 3.0, 11.0 * scale], 0x3300_0000);
                draw.text_scaled(label, [at[0] - wide / 2.0, y - 3.0 * scale], shade, true, scale);
                y += 11.0 * scale;
            }
        } else if !(mate && marker.colour == GUILD) {
            let [right, up, _] = from_camera([x - eye[0], y - eye[1], z - eye[2]], camera.yaw, camera.pitch);
            let long = right.hypot(up).max(0.001);
            let (dx, dy) = ((right / long) as f32, (-up / long) as f32);
            let (cx, cy) = (width / 2.0, height / 2.0);
            let room = if dy > 0.0 { cy - bottom } else { cy - TOP };
            let far = ((cx - SIDE) / dx.abs().max(0.001)).min(room / dy.abs().max(0.001));
            let at = [cx + dx * far, cy + dy * far];
            let turn = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
            if mate {
                let wide = draw.text_width(&marker.name) * scale;
                let left = (at[0] - wide / 2.0).clamp(4.0, width - wide - 4.0);
                draw.text_scaled(&marker.name, [left, at[1] + 14.0 * scale], faded(rgb, 1.0), true, scale);
            } else {
                paint.icon(marker.icon, at, scale, 0.0, faded(marker.colour, 1.0));
            }
            paint.icon(world::icon("pointer"), [at[0] + dx * 17.0, at[1] + dy * 17.0], scale, turn, WHITE);
            paint.draw(draw);
        }
    }
}

/// The big map's frame around `rect`.
pub fn frame(draw: &mut dyn DrawContext, rect: [f32; 4]) {
    let mut paint = Paint::new();
    paint.frame(&Picture { path: "border_full.png", size: [510, 254], src: [0, 0, 510, 254] }, rect);
    paint.draw(draw);
}

/// Where the map is seen through that frame.
pub fn inner([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let (dx, dy) = (6.0 * w / 510.0, 6.0 * h / 254.0);
    [x + dx, y + dy, w - 2.0 * dx, h - 2.0 * dy]
}

pub fn gold_if(yes: bool) -> u32 {
    if yes { GOLD } else { WHITE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_knows_right_from_left() {
        // Looking south, west is to the right.
        let [right, up, ahead] = from_camera([-3.0, 2.0, 5.0], 0.0, 0.0);
        assert!((right - 3.0).abs() < 1e-9 && (up - 2.0).abs() < 1e-9 && (ahead - 5.0).abs() < 1e-9);
        // Looking straight down, what is ahead of the feet is at the top.
        let [_, up, ahead] = from_camera([0.0, -4.0, 1.0], 0.0, 90.0);
        assert!((up - 1.0).abs() < 1e-9 && (ahead - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_beam_is_cut_where_it_passes_the_camera() {
        assert_eq!(in_front([10.0, 5.0]), Some([0.0, 1.0]));
        assert_eq!(in_front([10.5, -9.5]), Some([0.0, 0.5]));
        assert_eq!(in_front([-9.5, 10.5]), Some([0.5, 1.0]));
        assert_eq!(in_front([-1.0, -2.0]), None);
        assert_eq!(near_screen([50.0, 60.0], [50.0, 10.0], 100.0), Some([[50.0, 60.0], [50.0, 10.0]]));
        assert_eq!(near_screen([0.0, 0.0], [1000.0, -1000.0], 100.0), Some([[0.0, 0.0], [100.0, -100.0]]));
        assert_eq!(near_screen([0.0, 300.0], [0.0, 900.0], 100.0), None);
    }

    #[test]
    fn arrows_stop_at_the_minimaps_edge() {
        assert_eq!(to_edge([1.0, 0.0], 50.0, false), 50.0);
        let corner = std::f32::consts::FRAC_1_SQRT_2;
        assert!((to_edge([corner, corner], 50.0, false) - 70.71).abs() < 0.01);
        assert_eq!(to_edge([corner, corner], 50.0, true), 50.0);
    }

    #[test]
    fn quests_show_by_choice() {
        let book = HashMap::from([("Open".to_owned(), true), ("Locked".to_owned(), false)]);
        let mut scene = Scene {
            waypoints: &[], markers: &[], gather: &BTreeSet::new(), friends: &[], tracked: Some("Tracked"), book: &book,
            at: [0.0; 3], yaw: 0.0, gui_scale: 1.0,
        };
        let shown = |scene: &Scene<'_>, which| ["Tracked", "Open", "Locked", "Unread"].map(|name| shows_quest(name, which, scene));
        assert_eq!(shown(&scene, 0), [false; 4]);
        assert_eq!(shown(&scene, 1), [true, false, false, false]);
        assert_eq!(shown(&scene, 2), [true, true, false, false]);
        let marker = [Marker { at: [0; 3], name: "Tracked".to_owned(), icon: 0, colour: 0 }];
        scene.markers = &marker;
        assert_eq!(shown(&scene, 1), [false; 4]);
    }
}

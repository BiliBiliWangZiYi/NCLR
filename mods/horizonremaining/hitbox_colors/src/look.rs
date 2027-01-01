//! What each box looks like and the lines it is made of, as plain values.
use crate::config::{Config, ReachFor, Show};

/// The game's own colours: the eye-height line, the view arrow, the slab under a rider and an
/// ender dragon's parts.
const EYE: u32 = 0xFF_0000;
const ARROW: u32 = 0x00_00FF;
const SEAT: u32 = 0xFF_FF00;
const DRAGON_PART: u32 = 0x3F_FF00;

/// What a mob's or player's box belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Player,
    Hostile,
    /// One part of the ender dragon, a hostile mob with a colour of its own.
    DragonPart,
    Mob,
}

/// Where an entity stands against the player's reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Out,
    In,
    /// In reach and under the crosshair: the game would hit it.
    Aimed,
}

/// How to draw one box, as ARGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub outline: u32,
    pub eye: Option<u32>,
    pub arrow: Option<u32>,
    pub seat: u32,
    pub width: f32,
}

/// Whether boxes of `kind` are drawn; `None` is an item, an arrow, a boat...
pub fn shown(cfg: &Config, kind: Option<Kind>) -> bool {
    match cfg.show {
        Show::All => true,
        Show::Mobs => kind.is_some(),
        Show::Players => kind == Some(Kind::Player),
    }
}

/// Whether a box of `kind` takes the reach colours.
pub fn reach_applies(cfg: &Config, kind: Option<Kind>) -> bool {
    cfg.reach_colors
        && kind.is_some_and(|kind| match cfg.reach_for {
            ReachFor::Players => kind == Kind::Player,
            ReachFor::Hostile => kind != Kind::Mob,
            ReachFor::Mobs => true,
        })
}

/// How to draw a box of `kind` standing at `reach`, `time` seconds in.
pub fn look(cfg: &Config, kind: Option<Kind>, reach: Reach, time: f64) -> Look {
    let color = match reach {
        Reach::In if reach_applies(cfg, kind) => cfg.in_reach_color.rgb(time),
        Reach::Aimed if reach_applies(cfg, kind) => cfg.aim_color.unwrap_or(cfg.in_reach_color).rgb(time),
        _ if kind == Some(Kind::DragonPart) => DRAGON_PART,
        _ => cfg.box_color.rgb(time),
    };
    let argb = |rgb| argb(rgb, cfg.opacity);
    Look {
        outline: argb(color),
        eye: cfg.eye_line.then(|| argb(EYE)),
        arrow: cfg.view_arrow.then(|| argb(ARROW)),
        seat: argb(SEAT),
        width: cfg.line_width,
    }
}

fn argb(rgb: u32, opacity: u8) -> u32 {
    let a = (u32::from(opacity.min(100)) * 255 + 50) / 100;
    a << 24 | (rgb & 0xFF_FFFF)
}

/// The distance from `point` to the nearest point of the box `min`..`max`
/// (0 inside it). The game's attack reach is measured this way
/// (`Player.isWithinEntityInteractionRange`).
pub fn box_distance(point: [f64; 3], [min, max]: [[f64; 3]; 2]) -> f64 {
    (0..3)
        .map(|i| (min[i] - point[i]).max(point[i] - max[i]).max(0.0).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Where a box stands: `distance` from the eyes against `limit`, and whether
/// the crosshair is on it.
pub fn reach(distance: f64, limit: f64, aimed: bool) -> Reach {
    match (distance <= limit, aimed) {
        (false, _) => Reach::Out,
        (true, false) => Reach::In,
        (true, true) => Reach::Aimed,
    }
}

/// A line's two ends.
pub type Segment = [[f64; 3]; 2];

/// The twelve edges of a box.
pub fn edges([[x0, y0, z0], [x1, y1, z1]]: [[f64; 3]; 2]) -> [Segment; 12] {
    [
        [[x0, y0, z0], [x1, y0, z0]],
        [[x0, y0, z0], [x0, y1, z0]],
        [[x0, y0, z0], [x0, y0, z1]],
        [[x1, y0, z0], [x1, y1, z0]],
        [[x1, y1, z0], [x0, y1, z0]],
        [[x0, y1, z0], [x0, y1, z1]],
        [[x0, y1, z1], [x0, y0, z1]],
        [[x0, y0, z1], [x1, y0, z1]],
        [[x1, y0, z1], [x1, y0, z0]],
        [[x0, y1, z1], [x1, y1, z1]],
        [[x1, y0, z1], [x1, y1, z1]],
        [[x1, y1, z0], [x1, y1, z1]],
    ]
}

/// The flat box the game draws at a living entity's eye height, around its hitbox.
pub fn eye_line([min, max]: [[f64; 3]; 2], eye_height: f64) -> [Segment; 12] {
    let eye = min[1] + eye_height;
    edges([[min[0], eye - 0.01, min[2]], [max[0], eye + 0.01, max[2]]])
}

/// The flat box the game draws where a rider sits: centred on its vehicle's box, as wide as the
/// narrower of the two.
pub fn seat(seat_y: f64, vehicle: [[f64; 3]; 2], rider: [[f64; 3]; 2]) -> [Segment; 12] {
    let width = |b: [[f64; 3]; 2]| b[1][0] - b[0][0];
    let half = width(vehicle).min(width(rider)) / 2.0;
    let [x, z] = [0, 2].map(|i| (vehicle[0][i] + vehicle[1][i]) / 2.0);
    edges([[x - half, seat_y, z - half], [x + half, seat_y + 0.0625, z + half]])
}

/// The two-block arrow from an entity's eyes along the unit vector `look`: the shaft, then the
/// four strokes of its tip.
pub fn arrow(eye: [f64; 3], look: [f64; 3]) -> [Segment; 5] {
    const LENGTH: f64 = 2.0;
    const TIP: f64 = LENGTH * 0.1;
    let end: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * LENGTH);
    let [up, side] = across(look);
    let stroke = |out: [f64; 3], sign: f64| {
        [std::array::from_fn(|i| end[i] + (sign * out[i] - look[i]) * TIP), end]
    };
    [[eye, end], stroke(up, 1.0), stroke(side, 1.0), stroke(up, -1.0), stroke(side, -1.0)]
}

/// Where the shortest turn from +X to the unit vector `[x, y, z]` takes +Y and +Z.
fn across([x, y, z]: [f64; 3]) -> [[f64; 3]; 2] {
    let k = 1.0 + x;
    if k < 1e-6 {
        // Straight back: any half turn does.
        return [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    [[-y, x + z * z / k, -y * z / k], [-z, -y * z / k, x + y * y / k]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Color, VANILLA_WIDTH};

    #[test]
    fn distance_is_to_the_nearest_point_of_the_box() {
        let b = [[0.0, 0.0, 0.0], [1.0, 2.0, 1.0]];
        assert_eq!(box_distance([0.5, 1.0, 0.5], b), 0.0);
        assert_eq!(box_distance([4.0, 1.0, 0.5], b), 3.0);
        assert_eq!(box_distance([4.0, 6.0, 0.5], b), 5.0);
        assert_eq!(reach(3.0, 3.0, false), Reach::In);
        assert_eq!(reach(3.01, 3.0, true), Reach::Out);
        assert_eq!(reach(2.0, 3.0, true), Reach::Aimed);
    }

    #[test]
    fn a_player_in_reach_turns_the_reach_colour() {
        let cfg = Config::default();
        let player = Some(Kind::Player);
        let out = look(&cfg, player, Reach::Out, 0.0);
        assert_eq!(out.outline, 0xFFFF_FFFF);
        assert_eq!(out.eye, Some(0xFFFF_0000));
        assert_eq!(out.width, VANILLA_WIDTH);
        assert_eq!(look(&cfg, player, Reach::In, 0.0).outline, 0xFFFF_2020);
        assert_eq!(look(&cfg, player, Reach::Aimed, 0.0).outline, 0xFFFF_2020);
        let cfg = Config { aim_color: Some(Color::Rgb(0x55_FF55)), ..cfg };
        assert_eq!(look(&cfg, player, Reach::Aimed, 0.0).outline, 0xFF55_FF55);
    }

    #[test]
    fn reach_colours_follow_reach_for() {
        let mut cfg = Config::default();
        let outline = |cfg: &Config, kind| look(cfg, kind, Reach::In, 0.0).outline;
        let (zombie, pig, item) = (Some(Kind::Hostile), Some(Kind::Mob), None);
        assert_eq!(outline(&cfg, zombie), 0xFFFF_FFFF);
        cfg.reach_for = ReachFor::Hostile;
        assert_eq!(outline(&cfg, zombie), 0xFFFF_2020);
        assert_eq!(outline(&cfg, Some(Kind::DragonPart)), 0xFFFF_2020);
        assert_eq!(outline(&cfg, pig), 0xFFFF_FFFF);
        cfg.reach_for = ReachFor::Mobs;
        assert_eq!(outline(&cfg, pig), 0xFFFF_2020);
        assert_eq!(outline(&cfg, item), 0xFFFF_FFFF);
        cfg.reach_colors = false;
        assert_eq!(outline(&cfg, pig), 0xFFFF_FFFF);
        assert_eq!(outline(&cfg, Some(Kind::DragonPart)), 0xFF3F_FF00, "the game's own colour");
    }

    #[test]
    fn show_filters_boxes() {
        let mut cfg = Config::default();
        let drawn = |cfg: &Config| [None, Some(Kind::Mob), Some(Kind::Player)].map(|k| shown(cfg, k));
        assert_eq!(drawn(&cfg), [true, true, true]);
        cfg.show = Show::Mobs;
        assert_eq!(drawn(&cfg), [false, true, true]);
        cfg.show = Show::Players;
        assert_eq!(drawn(&cfg), [false, false, true]);
    }

    #[test]
    fn opacity_and_extras() {
        let cfg = Config { opacity: 50, eye_line: false, view_arrow: false, ..Config::default() };
        let l = look(&cfg, None, Reach::Out, 0.0);
        assert_eq!(l.outline, 0x80FF_FFFF);
        assert_eq!((l.eye, l.arrow), (None, None));
    }

    #[test]
    fn a_seat_is_centred_on_the_vehicle_and_as_wide_as_the_narrower_box() {
        let boat = [[0.0, 64.0, 0.0], [1.4, 64.5, 1.4]];
        let pig = [[0.0, 64.2, 0.0], [0.9, 65.1, 0.9]];
        let [corner, _] = seat(64.2, boat, pig)[0];
        assert!((corner[0] - 0.25).abs() < 1e-9 && (corner[2] - 0.25).abs() < 1e-9, "{corner:?}");
        assert_eq!(corner[1], 64.2);
    }

    #[test]
    fn the_arrow_tip_is_square_to_every_look() {
        let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
        let s = 3f64.sqrt().recip();
        for look in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-s, s, -s]] {
            let [up, side] = across(look);
            for (a, b, want) in [(up, up, 1.0), (side, side, 1.0), (up, side, 0.0), (up, look, 0.0), (side, look, 0.0)] {
                assert!((dot(a, b) - want).abs() < 1e-9, "{look:?}: {up:?} {side:?}");
            }
            let lines = arrow([5.0, 70.0, 5.0], look);
            assert!(lines.iter().all(|l| l[1] == lines[0][1]), "every stroke ends at the point");
        }
    }
}

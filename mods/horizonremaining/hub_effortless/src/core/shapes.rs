//! Build modes: the blocks of each shape, and where the second and third click land.
//!
//! A port of Effortless Building's `buildmode` package (`Line`, `Wall`, `Floor`, `Cube`,
//! `DiagonalLine`, `DiagonalWall`, `SlopeFloor`, `Circle`, `Cylinder`, `Sphere`,
//! `TwoClicksBuildMode`, `ThreeClicksBuildMode`, `BuildModes.find*Bound`), LGPL-3.0 like the
//! original. Pure math: no Horizon types, so it is tested with plain `rustc --test`.
//!
//! The client and the server both call [`blocks`] with the same clicks, so the server never
//! trusts a list of positions from the client: it gets the clicks and works the shape out itself.

/// A block position.
pub type P = [i32; 3];
/// A point or direction in world space.
pub type V = [f64; 3];

/// Build modes, in the radial menu's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Vanilla placing: the mod does nothing.
    Disabled,
    Single,
    Line,
    Wall,
    Floor,
    Cube,
    DiagonalLine,
    DiagonalWall,
    SlopeFloor,
    Circle,
    Cylinder,
    Sphere,
}

impl Mode {
    pub const ALL: [Mode; 12] = [
        Mode::Disabled,
        Mode::Single,
        Mode::Line,
        Mode::Wall,
        Mode::Floor,
        Mode::Cube,
        Mode::DiagonalLine,
        Mode::DiagonalWall,
        Mode::SlopeFloor,
        Mode::Circle,
        Mode::Cylinder,
        Mode::Sphere,
    ];

    /// The id on the wire and in permission lists.
    pub fn id(self) -> &'static str {
        match self {
            Mode::Disabled => "disabled",
            Mode::Single => "single",
            Mode::Line => "line",
            Mode::Wall => "wall",
            Mode::Floor => "floor",
            Mode::Cube => "cube",
            Mode::DiagonalLine => "diagonal_line",
            Mode::DiagonalWall => "diagonal_wall",
            Mode::SlopeFloor => "slope_floor",
            Mode::Circle => "circle",
            Mode::Cylinder => "cylinder",
            Mode::Sphere => "sphere",
        }
    }

    pub fn from_id(id: &str) -> Option<Mode> {
        Mode::ALL.iter().copied().find(|m| m.id() == id)
    }

    /// The label in the menu and the HUD.
    pub fn label(self) -> &'static str {
        crate::words::t(self.name_uk())
    }

    pub fn name_uk(self) -> &'static str {
        match self {
            Mode::Disabled => "Вимкнено",
            Mode::Single => "Один блок",
            Mode::Line => "Лінія",
            Mode::Wall => "Стіна",
            Mode::Floor => "Підлога",
            Mode::Cube => "Куб",
            Mode::DiagonalLine => "Діагональна лінія",
            Mode::DiagonalWall => "Діагональна стіна",
            Mode::SlopeFloor => "Схил",
            Mode::Circle => "Коло",
            Mode::Cylinder => "Циліндр",
            Mode::Sphere => "Сфера",
        }
    }

    /// Clicks that finish the shape (0 for Disabled: vanilla places).
    pub fn clicks(self) -> usize {
        match self {
            Mode::Disabled => 0,
            Mode::Single => 1,
            Mode::Line | Mode::Wall | Mode::Floor | Mode::Circle => 2,
            Mode::Cube
            | Mode::DiagonalLine
            | Mode::DiagonalWall
            | Mode::SlopeFloor
            | Mode::Cylinder
            | Mode::Sphere => 3,
        }
    }

    /// The options the menu shows for this mode (`BuildModeEnum`'s `options`).
    pub fn options(self) -> &'static [OptionKind] {
        match self {
            Mode::Wall | Mode::Floor => &[OptionKind::Fill],
            Mode::Cube => &[OptionKind::CubeFill],
            Mode::SlopeFloor => &[OptionKind::RaisedEdge],
            Mode::Circle | Mode::Cylinder | Mode::Sphere => &[OptionKind::CircleStart, OptionKind::Fill],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionKind {
    Fill,
    CubeFill,
    RaisedEdge,
    CircleStart,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    Full,
    Hollow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CubeFill {
    #[default]
    Full,
    Hollow,
    Skeleton,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RaisedEdge {
    #[default]
    Short,
    Long,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CircleStart {
    #[default]
    Corner,
    Center,
}

/// The mode options (`ModeOptions`), sent with each build so the server makes the same shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub fill: Fill,
    pub cube_fill: CubeFill,
    pub raised_edge: RaisedEdge,
    pub circle_start: CircleStart,
}

impl Options {
    /// Four digits: fill, cube fill, raised edge, circle start.
    pub fn encode(&self) -> String {
        let f = self.fill as u8;
        let c = self.cube_fill as u8;
        let r = self.raised_edge as u8;
        let s = self.circle_start as u8;
        format!("{f}{c}{r}{s}")
    }

    pub fn decode(s: &str) -> Option<Options> {
        let d: Vec<u32> = s.chars().map(|c| c.to_digit(10)).collect::<Option<_>>()?;
        if d.len() != 4 {
            return None;
        }
        Some(Options {
            fill: [Fill::Full, Fill::Hollow].get(d[0] as usize).copied()?,
            cube_fill: [CubeFill::Full, CubeFill::Hollow, CubeFill::Skeleton].get(d[1] as usize).copied()?,
            raised_edge: [RaisedEdge::Short, RaisedEdge::Long].get(d[2] as usize).copied()?,
            circle_start: [CircleStart::Corner, CircleStart::Center].get(d[3] as usize).copied()?,
        })
    }

    /// The next value of an option (a click on its button in the menu).
    pub fn cycle(&mut self, kind: OptionKind) {
        match kind {
            OptionKind::Fill => {
                self.fill = if self.fill == Fill::Full { Fill::Hollow } else { Fill::Full }
            }
            OptionKind::CubeFill => {
                self.cube_fill = match self.cube_fill {
                    CubeFill::Full => CubeFill::Hollow,
                    CubeFill::Hollow => CubeFill::Skeleton,
                    CubeFill::Skeleton => CubeFill::Full,
                }
            }
            OptionKind::RaisedEdge => {
                self.raised_edge =
                    if self.raised_edge == RaisedEdge::Short { RaisedEdge::Long } else { RaisedEdge::Short }
            }
            OptionKind::CircleStart => {
                self.circle_start =
                    if self.circle_start == CircleStart::Corner { CircleStart::Center } else { CircleStart::Corner }
            }
        }
    }

    pub fn label(&self, kind: OptionKind) -> &'static str {
        crate::words::t(match kind {
            OptionKind::Fill => match self.fill {
                Fill::Full => "Заповнено",
                Fill::Hollow => "Порожнисто",
            },
            OptionKind::CubeFill => match self.cube_fill {
                CubeFill::Full => "Куб: суцільний",
                CubeFill::Hollow => "Куб: порожній",
                CubeFill::Skeleton => "Куб: каркас",
            },
            OptionKind::RaisedEdge => match self.raised_edge {
                RaisedEdge::Short => "Підйом: коротке ребро",
                RaisedEdge::Long => "Підйом: довге ребро",
            },
            OptionKind::CircleStart => match self.circle_start {
                CircleStart::Corner => "Від кута",
                CircleStart::Center => "Від центру",
            },
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Shapes from the clicks.

/// `for (int x = a; a < b ? x <= b : x >= b; x += a < b ? 1 : -1)`: a to b inclusive, either way.
fn span(a: i32, b: i32) -> impl Iterator<Item = i32> {
    let step = if a < b { 1 } else { -1 };
    let n = (b - a).unsigned_abs() + 1;
    (0..n as i32).map(move |i| a + i * step)
}

fn x_line(out: &mut Vec<P>, x1: i32, x2: i32, y: i32, z: i32) {
    out.extend(span(x1, x2).map(|x| [x, y, z]));
}
fn y_line(out: &mut Vec<P>, y1: i32, y2: i32, x: i32, z: i32) {
    out.extend(span(y1, y2).map(|y| [x, y, z]));
}
fn z_line(out: &mut Vec<P>, z1: i32, z2: i32, x: i32, y: i32) {
    out.extend(span(z1, z2).map(|z| [x, y, z]));
}

/// `Line.getLineBlocks`: along the one axis the two points differ in.
pub fn line(a: P, b: P) -> Vec<P> {
    let mut out = Vec::new();
    if a[0] != b[0] {
        x_line(&mut out, a[0], b[0], a[1], a[2]);
    } else if a[1] != b[1] {
        y_line(&mut out, a[1], b[1], a[0], a[2]);
    } else {
        z_line(&mut out, a[2], b[2], a[0], a[1]);
    }
    out
}

/// `Wall.getWallBlocks`: a wall across X (x1 == x2) or across Z.
pub fn wall(a: P, b: P, fill: Fill) -> Vec<P> {
    let mut out = Vec::new();
    let [x1, y1, z1] = a;
    let [x2, y2, z2] = b;
    if x1 == x2 {
        match fill {
            Fill::Full => {
                for z in span(z1, z2) {
                    for y in span(y1, y2) {
                        out.push([x1, y, z]);
                    }
                }
            }
            Fill::Hollow => {
                z_line(&mut out, z1, z2, x1, y1);
                z_line(&mut out, z1, z2, x1, y2);
                y_line(&mut out, y1, y2, x1, z1);
                y_line(&mut out, y1, y2, x1, z2);
            }
        }
    } else {
        match fill {
            Fill::Full => {
                for x in span(x1, x2) {
                    for y in span(y1, y2) {
                        out.push([x, y, z1]);
                    }
                }
            }
            Fill::Hollow => {
                x_line(&mut out, x1, x2, y1, z1);
                x_line(&mut out, x1, x2, y2, z1);
                y_line(&mut out, y1, y2, x1, z1);
                y_line(&mut out, y1, y2, x2, z1);
            }
        }
    }
    out
}

/// `Floor.getFloorBlocks`: at the first click's height.
pub fn floor(a: P, b: P, fill: Fill) -> Vec<P> {
    let mut out = Vec::new();
    let y = a[1];
    match fill {
        Fill::Full => {
            for x in span(a[0], b[0]) {
                for z in span(a[2], b[2]) {
                    out.push([x, y, z]);
                }
            }
        }
        Fill::Hollow => {
            x_line(&mut out, a[0], b[0], y, a[2]);
            x_line(&mut out, a[0], b[0], y, b[2]);
            z_line(&mut out, a[2], b[2], a[0], y);
            z_line(&mut out, a[2], b[2], b[0], y);
        }
    }
    out
}

/// `Cube.getCubeBlocks`, between two opposite corners.
pub fn cube(a: P, b: P, fill: CubeFill) -> Vec<P> {
    let [x1, y1, z1] = a;
    let [x2, y2, z2] = b;
    let mut out = Vec::new();
    match fill {
        CubeFill::Full => {
            for x in span(x1, x2) {
                for z in span(z1, z2) {
                    for y in span(y1, y2) {
                        out.push([x, y, z]);
                    }
                }
            }
        }
        CubeFill::Hollow => {
            out.extend(wall([x1, y1, z1], [x1, y2, z2], Fill::Full));
            out.extend(wall([x2, y1, z1], [x2, y2, z2], Fill::Full));
            out.extend(wall_z(x1, x2, y1, y2, z1));
            out.extend(wall_z(x1, x2, y1, y2, z2));
            out.extend(floor([x1, y1, z1], [x2, y1, z2], Fill::Full));
            out.extend(floor([x1, y2, z1], [x2, y2, z2], Fill::Full));
        }
        CubeFill::Skeleton => {
            for (y, z) in [(y1, z1), (y1, z2), (y2, z1), (y2, z2)] {
                x_line(&mut out, x1, x2, y, z);
            }
            for (x, z) in [(x1, z1), (x1, z2), (x2, z1), (x2, z2)] {
                y_line(&mut out, y1, y2, x, z);
            }
            for (x, y) in [(x1, y1), (x1, y2), (x2, y1), (x2, y2)] {
                z_line(&mut out, z1, z2, x, y);
            }
        }
    }
    out
}

/// `Wall.addZWallBlocks`: a full wall along X at `z` (also when x1 == x2).
fn wall_z(x1: i32, x2: i32, y1: i32, y2: i32, z: i32) -> Vec<P> {
    let mut out = Vec::new();
    for x in span(x1, x2) {
        for y in span(y1, y2) {
            out.push([x, y, z]);
        }
    }
    out
}

/// `DiagonalLine.getDiagonalLineBlocks`: samples along the segment between block centres.
pub fn diagonal_line(a: P, b: P, sample_multiplier: f64) -> Vec<P> {
    let first = [a[0] as f64 + 0.5, a[1] as f64 + 0.5, a[2] as f64 + 0.5];
    let second = [b[0] as f64 + 0.5, b[1] as f64 + 0.5, b[2] as f64 + 0.5];
    let d = sub(second, first);
    let iterations = (len(d) * sample_multiplier).ceil();
    let mut out: Vec<P> = Vec::new();
    if iterations <= 0.0 {
        out.push(a);
        return out;
    }
    let step = 1.0 / iterations;
    let mut t = 0.0;
    while t <= 1.0 {
        let p = containing(add(first, scale(d, t)));
        if out.last() != Some(&p) {
            out.push(p);
        }
        t += step;
    }
    out
}

/// `DiagonalWall.getDiagonalWallBlocks`: the line a→b copied from y1 to y3.
pub fn diagonal_wall(a: P, b: P, c: P) -> Vec<P> {
    let line = diagonal_line(a, b, 1.0);
    let (lo, hi) = (a[1].min(c[1]), a[1].max(c[1]));
    let mut out = Vec::new();
    for y in lo..=hi {
        out.extend(line.iter().map(|p| [p[0], y, p[2]]));
    }
    out
}

/// `SlopeFloor.getSlopeFloorBlocks`: a floor a→b raised to c's height along one edge.
pub fn slope_floor(a: P, b: P, c: P, edge: RaisedEdge, axis_limit: i32) -> Vec<P> {
    let [x1, y1, z1] = a;
    let [x2, _, z2] = b;
    let y3 = c[1];
    let x_len = (x2 - x1).abs();
    let z_len = (z2 - z1).abs();
    let mut on_x = true;
    match edge {
        RaisedEdge::Short => {
            if z_len > x_len {
                on_x = false
            }
        }
        RaisedEdge::Long => {
            if z_len <= x_len {
                on_x = false
            }
        }
    }
    let mut out = Vec::new();
    if on_x {
        let line = diagonal_line([x1, y1, z1], [x2, y3, z1], 1.0);
        let lo = z1.min(z2);
        let mut hi = z1.max(z2);
        if hi - lo >= axis_limit {
            hi = lo + axis_limit - 1;
        }
        for z in lo..=hi {
            out.extend(line.iter().map(|p| [p[0], p[1], z]));
        }
    } else {
        let line = diagonal_line([x1, y1, z1], [x1, y3, z2], 1.0);
        let lo = x1.min(x2);
        let mut hi = x1.max(x2);
        if hi - lo >= axis_limit {
            hi = lo + axis_limit - 1;
        }
        for x in lo..=hi {
            out.extend(line.iter().map(|p| [x, p[1], p[2]]));
        }
    }
    out
}

/// `Circle.calculateEllipseRadius`.
fn ellipse_radius(cx: f32, cz: f32, rx: f32, rz: f32, x: i32, z: i32) -> f32 {
    let theta = (z as f32 - cz).atan2(x as f32 - cx);
    let p1 = rx * rx * theta.sin() * theta.sin();
    let p2 = rz * rz * theta.cos() * theta.cos();
    rx * rz / (p1 + p2).sqrt()
}

fn dist2(x1: f32, z1: f32, x2: f32, z2: f32) -> f32 {
    ((x2 - x1) * (x2 - x1) + (z2 - z1) * (z2 - z1)).sqrt()
}

/// `Circle.getCircleBlocks`: an ellipse in the floor's plane at the first click's height.
pub fn circle(a: P, b: P, start: CircleStart, fill: Fill) -> Vec<P> {
    let [mut x1, y1, mut z1] = a;
    let [x2, _, z2] = b;
    let mut cx = x1 as f32;
    let mut cz = z1 as f32;
    match start {
        CircleStart::Corner => {
            cx = x1 as f32 + (x2 - x1) as f32 / 2.0;
            cz = z1 as f32 + (z2 - z1) as f32 / 2.0;
        }
        CircleStart::Center => {
            x1 = (cx - (x2 as f32 - cx)) as i32;
            z1 = (cz - (z2 as f32 - cz)) as i32;
        }
    }
    let rx = (x2 as f32 - cx).abs();
    let rz = (z2 as f32 - cz).abs();
    let mut out = Vec::new();
    for x in span(x1, x2) {
        for z in span(z1, z2) {
            let d = dist2(x as f32, z as f32, cx, cz);
            let r = ellipse_radius(cx, cz, rx, rz, x, z);
            let inside = match fill {
                Fill::Full => d < r + 0.4,
                Fill::Hollow => d < r + 0.4 && d > r - 0.6,
            };
            if inside {
                out.push([x, y1, z]);
            }
        }
    }
    out
}

/// `Cylinder.getCylinderBlocks`: the circle copied from y1 to y3.
pub fn cylinder(a: P, b: P, c: P, start: CircleStart, fill: Fill) -> Vec<P> {
    let base = circle(a, b, start, fill);
    let (lo, hi) = (a[1].min(c[1]), a[1].max(c[1]));
    let mut out = Vec::new();
    for y in lo..=hi {
        out.extend(base.iter().map(|p| [p[0], y, p[2]]));
    }
    out
}

/// `Sphere.getSphereBlocks`: a spheroid in the box the three clicks span.
pub fn sphere(a: P, b: P, c: P, start: CircleStart, fill: Fill) -> Vec<P> {
    let [mut x1, mut y1, mut z1] = a;
    let [x2, _, z2] = b;
    let [x3, y3, z3] = c;
    let (mut cx, mut cy, mut cz) = (x1 as f32, y1 as f32, z1 as f32);
    match start {
        CircleStart::Corner => {
            cx = x1 as f32 + (x2 - x1) as f32 / 2.0;
            cy = y1 as f32 + (y3 - y1) as f32 / 2.0;
            cz = z1 as f32 + (z2 - z1) as f32 / 2.0;
        }
        CircleStart::Center => {
            x1 = (cx - (x2 as f32 - cx)) as i32;
            y1 = (cy - (y3 as f32 - cy)) as i32;
            z1 = (cz - (z2 as f32 - cz)) as i32;
        }
    }
    let rx = (x2 as f32 - cx).abs();
    let ry = (y3 as f32 - cy).abs();
    let rz = (z2 as f32 - cz).abs();
    let mut out = Vec::new();
    // As the original: the loop runs to the third click's x and z (which equal the second's
    // after `findHeight`).
    for x in span(x1, x3) {
        for z in span(z1, z3) {
            for y in span(y1, y3) {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2) + (z as f32 - cz).powi(2)).sqrt();
                let rxz = ellipse_radius(cx, cz, rx, rz, x, z);
                let r = ellipse_radius(cx, cy, rxz, ry, x, y);
                let inside = match fill {
                    Fill::Full => d < r + 0.4,
                    Fill::Hollow => d < r + 0.4 && d > r - 0.6,
                };
                if inside {
                    out.push([x, y, z]);
                }
            }
        }
    }
    out
}

/// Keeps `b` within `limit` blocks of `a` on each axis (`axisLimit`).
pub fn clamp_axis(a: P, mut b: P, limit: i32) -> P {
    let limit = limit.max(1);
    for i in 0..3 {
        if b[i] - a[i] >= limit {
            b[i] = a[i] + limit - 1;
        }
        if a[i] - b[i] >= limit {
            b[i] = a[i] - limit + 1;
        }
    }
    b
}

/// Each position once, in first-seen order (`BlockSet` skips positions it has).
pub fn dedup(v: Vec<P>) -> Vec<P> {
    let mut seen = std::collections::HashSet::with_capacity(v.len());
    v.into_iter().filter(|p| seen.insert(*p)).collect()
}

/// The blocks of `mode` for the clicks so far: the finished shape when all clicks are given,
/// and for a three-click mode with two clicks its intermediate shape (the floor a cube stands
/// on). The second and third clicks are kept within `axis_limit` of the first.
pub fn blocks(mode: Mode, opts: &Options, clicks: &[P], axis_limit: i32) -> Vec<P> {
    let Some(&a) = clicks.first() else {
        return Vec::new();
    };
    let out = match (mode, clicks.len()) {
        (Mode::Disabled, _) => Vec::new(),
        (Mode::Single, _) | (_, 1) => vec![a],
        (m, 2) => {
            let b = clamp_axis(a, clicks[1], axis_limit);
            match m {
                Mode::Line => line(a, b),
                Mode::Wall => wall(a, b, opts.fill),
                Mode::Floor => floor(a, b, opts.fill),
                Mode::Circle => circle(a, b, opts.circle_start, opts.fill),
                // The intermediate shapes of `ThreeClicksBuildMode.getIntermediateBlocks`.
                Mode::Cube => match opts.cube_fill {
                    CubeFill::Skeleton => floor(a, b, Fill::Hollow),
                    _ => floor(a, b, Fill::Full),
                },
                Mode::DiagonalLine => diagonal_line(a, b, 10.0),
                Mode::DiagonalWall => diagonal_line(a, b, 1.0),
                Mode::SlopeFloor => floor(a, b, opts.fill),
                Mode::Cylinder | Mode::Sphere => circle(a, b, opts.circle_start, opts.fill),
                _ => vec![a],
            }
        }
        (m, _) => {
            let b = clamp_axis(a, clicks[1], axis_limit);
            let c = clamp_axis(a, clicks[2], axis_limit);
            match m {
                Mode::Cube => cube(a, c, opts.cube_fill),
                Mode::DiagonalLine => diagonal_line(a, c, 10.0),
                Mode::DiagonalWall => diagonal_wall(a, b, c),
                Mode::SlopeFloor => slope_floor(a, b, c, opts.raised_edge, axis_limit),
                Mode::Cylinder => cylinder(a, b, c, opts.circle_start, opts.fill),
                Mode::Sphere => sphere(a, b, c, opts.circle_start, opts.fill),
                // Two-click modes given three clicks: the first two.
                Mode::Line => line(a, b),
                Mode::Wall => wall(a, b, opts.fill),
                Mode::Floor => floor(a, b, opts.fill),
                Mode::Circle => circle(a, b, opts.circle_start, opts.fill),
                _ => vec![a],
            }
        }
    };
    dedup(out)
}

// ---------------------------------------------------------------------------------------------
// Where the next click lands, from the eye and the look (`BuildModes`, `Line.findLine`...).

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len_sq(a: V) -> f64 {
    dot(a, a)
}
fn len(a: V) -> f64 {
    len_sq(a).sqrt()
}
/// `BlockPos.containing`.
pub fn containing(v: V) -> P {
    [v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32]
}
fn corner(p: P) -> V {
    [p[0] as f64, p[1] as f64, p[2] as f64]
}

/// The view vector of a yaw and pitch in degrees, as `Entity.calculateViewVector`, then nudged
/// off 0 and ±1 on each axis as `BuildModes.getPlayerLookVec` does (the bounds divide by them).
pub fn look_vec(yaw: f32, pitch: f32) -> V {
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let raw = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let mut v = raw;
    for c in v.iter_mut() {
        if c.abs() < 0.0001 {
            *c = 0.0001;
        }
        if (*c - 1.0).abs() < 0.0001 {
            *c = 0.9999;
        }
        if (*c + 1.0).abs() < 0.0001 {
            *c = -0.9999;
        }
    }
    v
}

/// Where the look line crosses the plane x = `x`.
pub fn x_bound(x: f64, s: V, l: V) -> V {
    [x, (x - s[0]) / l[0] * l[1] + s[1], (x - s[0]) / l[0] * l[2] + s[2]]
}
pub fn y_bound(y: f64, s: V, l: V) -> V {
    [(y - s[1]) / l[1] * l[0] + s[0], y, (y - s[1]) / l[1] * l[2] + s[2]]
}
pub fn z_bound(z: f64, s: V, l: V) -> V {
    [(z - s[2]) / l[2] * l[0] + s[0], (z - s[2]) / l[2] * l[1] + s[1], z]
}

/// `BuildModes.isCriteriaValid` without the ray trace (the client passes `skipRaytrace`): in
/// front of the eye, not closer than √2 and within `reach`.
fn valid(start: V, look: V, reach: f64, plane: V, dist_sq: f64) -> bool {
    dot(sub(plane, start), look) > 0.0 && dist_sq > 2.0 && dist_sq < reach * reach
}

/// `Line.findLine`.
pub fn find_line(first: P, eye: V, look: V, reach: f64) -> Option<P> {
    struct C {
        line: V,
        to_line: f64,
        to_player: f64,
        plane: V,
    }
    let make = |plane: V| -> Option<C> {
        let bound = containing(plane);
        let d = [(bound[0] - first[0]).abs(), (bound[1] - first[1]).abs(), (bound[2] - first[2]).abs()];
        let longest = d[0].max(d[1]).max(d[2]);
        let line = if longest == d[0] {
            [bound[0] as f64, first[1] as f64, first[2] as f64]
        } else if longest == d[1] {
            [first[0] as f64, bound[1] as f64, first[2] as f64]
        } else {
            [first[0] as f64, first[1] as f64, bound[2] as f64]
        };
        let c = C { line, to_line: len_sq(sub(line, plane)), to_player: len_sq(sub(plane, eye)), plane };
        valid(eye, look, reach, c.plane, c.to_player).then_some(c)
    };
    let f = corner(first);
    let list: Vec<C> =
        [x_bound(f[0], eye, look), y_bound(f[1], eye, look), z_bound(f[2], eye, look)].into_iter().filter_map(make).collect();
    let mut it = list.into_iter();
    let mut sel = it.next()?;
    for c in it {
        if c.to_line < 2.0 && sel.to_line < 2.0 {
            if c.to_player < sel.to_player {
                sel = c;
            }
        } else if c.to_line < sel.to_line {
            sel = c;
        }
    }
    Some(containing(sel.line))
}

/// `Wall.findWall`.
pub fn find_wall(first: P, eye: V, look: V, reach: f64) -> Option<P> {
    let f = corner(first);
    let list: Vec<(V, f64, f64)> = [x_bound(f[0], eye, look), z_bound(f[2], eye, look)]
        .into_iter()
        .map(|plane| {
            let to_player = len_sq(sub(plane, eye));
            let w = sub(plane, f);
            let angle = w[0] * look[0] + w[2] * look[2];
            (plane, to_player, angle)
        })
        .filter(|(plane, d, _)| valid(eye, look, reach, *plane, *d))
        .collect();
    let mut it = list.into_iter();
    let mut sel = it.next()?;
    for c in it {
        if c.1 < sel.1 && c.2.abs() - sel.2.abs() < 3.0 {
            sel = c;
        }
    }
    Some(containing(sel.0))
}

/// `Floor.findFloor`.
pub fn find_floor(first: P, eye: V, look: V, reach: f64) -> Option<P> {
    let plane = y_bound(first[1] as f64, eye, look);
    let d = len_sq(sub(plane, eye));
    valid(eye, look, reach, plane, d).then(|| containing(plane))
}

/// `ThreeClicksBuildMode.findHeight`: the height above or below the second click.
pub fn find_height(second: P, eye: V, look: V, reach: f64) -> Option<P> {
    let s = corner(second);
    // (line point, distance² plane→line, distance² eye→plane)
    let list: Vec<(V, f64, f64)> = [x_bound(s[0], eye, look), z_bound(s[2], eye, look)]
        .into_iter()
        .filter_map(|plane| {
            let b = containing(plane);
            let line = [second[0] as f64, b[1] as f64, second[2] as f64];
            let to_player = len_sq(sub(plane, eye));
            valid(eye, look, reach, plane, to_player).then_some((line, len_sq(sub(line, plane)), to_player))
        })
        .collect();
    let mut it = list.into_iter();
    let mut sel = it.next()?;
    for c in it {
        if c.1 < 2.0 && sel.1 < 2.0 {
            if c.2 < sel.2 {
                sel = c;
            }
        } else if c.1 < sel.1 {
            sel = c;
        }
    }
    Some(containing(sel.0))
}

/// The position the next click would take, given the clicks so far (`findSecondPos`,
/// `findThirdPos`). None when the look doesn't cross the plane in reach.
pub fn next_click(mode: Mode, clicks: &[P], eye: V, look: V, reach: f64) -> Option<P> {
    match clicks.len() {
        1 => match mode {
            Mode::Line => find_line(clicks[0], eye, look, reach),
            Mode::Wall => find_wall(clicks[0], eye, look, reach),
            Mode::Disabled | Mode::Single => None,
            _ => find_floor(clicks[0], eye, look, reach),
        },
        2 if mode.clicks() == 3 => find_height(clicks[1], eye, look, reach),
        _ => None,
    }
}

/// The face of `block` the ray hit at `point`, as a unit offset (`[0, 1, 0]` the top): the face
/// whose plane the point lies closest to.
pub fn hit_face(block: P, point: V) -> P {
    let local = sub(point, corner(block));
    let mut best = ([0, 1, 0], f64::MAX);
    for axis in 0..3 {
        for (edge, sign) in [(0.0, -1), (1.0, 1)] {
            let d = (local[axis] - edge).abs();
            if d < best.1 {
                let mut f = [0, 0, 0];
                f[axis] = sign;
                best = (f, d);
            }
        }
    }
    best.0
}

/// The bounding box of the positions, `min` and `max` inclusive.
pub fn bounds(v: &[P]) -> Option<(P, P)> {
    let first = *v.first()?;
    Some(v.iter().fold((first, first), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut v: Vec<P>) -> Vec<P> {
        v.sort();
        v
    }

    #[test]
    fn mode_ids_round_trip() {
        for m in Mode::ALL {
            assert_eq!(Mode::from_id(m.id()), Some(m));
        }
        assert_eq!(Mode::from_id("nope"), None);
    }

    #[test]
    fn options_round_trip() {
        let o = Options { fill: Fill::Hollow, cube_fill: CubeFill::Skeleton, raised_edge: RaisedEdge::Long, circle_start: CircleStart::Center };
        assert_eq!(o.encode(), "1211");
        assert_eq!(Options::decode("1211"), Some(o));
        assert_eq!(Options::decode("0000"), Some(Options::default()));
        assert_eq!(Options::decode("0300"), None);
        assert_eq!(Options::decode("000"), None);
        assert_eq!(Options::decode("00a0"), None);
    }

    #[test]
    fn line_goes_both_ways() {
        assert_eq!(line([0, 0, 0], [3, 0, 0]), vec![[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0]]);
        assert_eq!(line([0, 5, 0], [0, 3, 0]), vec![[0, 5, 0], [0, 4, 0], [0, 3, 0]]);
        assert_eq!(line([1, 1, 1], [1, 1, 1]), vec![[1, 1, 1]]);
    }

    #[test]
    fn wall_full_and_hollow() {
        let full = wall([0, 0, 0], [0, 2, 3], Fill::Full);
        assert_eq!(full.len(), 3 * 4);
        assert!(full.iter().all(|p| p[0] == 0));
        let hollow = dedup(wall([0, 0, 0], [4, 4, 0], Fill::Hollow));
        assert_eq!(hollow.len(), 16); // 5x5 ring
        assert!(!hollow.contains(&[2, 2, 0]));
    }

    #[test]
    fn floor_stays_at_first_height() {
        let f = floor([0, 10, 0], [2, 99, 2], Fill::Full);
        assert_eq!(f.len(), 9);
        assert!(f.iter().all(|p| p[1] == 10));
        assert_eq!(dedup(floor([0, 0, 0], [2, 0, 2], Fill::Hollow)).len(), 8);
    }

    #[test]
    fn cube_fills() {
        assert_eq!(cube([0, 0, 0], [2, 2, 2], CubeFill::Full).len(), 27);
        assert_eq!(dedup(cube([0, 0, 0], [2, 2, 2], CubeFill::Hollow)).len(), 26);
        assert_eq!(dedup(cube([0, 0, 0], [2, 2, 2], CubeFill::Skeleton)).len(), 20);
        assert_eq!(dedup(cube([0, 0, 0], [3, 3, 3], CubeFill::Skeleton)).len(), 32);
    }

    #[test]
    fn diagonal_line_is_connected() {
        let l = diagonal_line([0, 0, 0], [5, 0, 3], 10.0);
        assert_eq!(l.first(), Some(&[0, 0, 0]));
        assert_eq!(l.last(), Some(&[5, 0, 3]));
        for w in l.windows(2) {
            let d: i32 = (0..3).map(|i| (w[0][i] - w[1][i]).abs()).max().unwrap();
            assert_eq!(d, 1, "{w:?}");
        }
        assert_eq!(diagonal_line([2, 2, 2], [2, 2, 2], 10.0), vec![[2, 2, 2]]);
    }

    #[test]
    fn diagonal_wall_repeats_line() {
        let w = diagonal_wall([0, 0, 0], [3, 0, 3], [3, 2, 3]);
        let line = diagonal_line([0, 0, 0], [3, 0, 3], 1.0);
        assert_eq!(w.len(), line.len() * 3);
    }

    #[test]
    fn slope_rises_along_short_edge() {
        // 4 long in x, 2 in z: short edge -> rises along x? (`zLength > xLength` false -> on X)
        let s = dedup(slope_floor([0, 0, 0], [3, 0, 1], [3, 3, 1], RaisedEdge::Short, 64));
        assert!(s.contains(&[0, 0, 0]) && s.contains(&[3, 3, 0]) && s.contains(&[3, 3, 1]));
        let t = dedup(slope_floor([0, 0, 0], [3, 0, 1], [3, 3, 1], RaisedEdge::Long, 64));
        assert!(t.contains(&[0, 0, 0]) && t.contains(&[0, 3, 1]));
    }

    #[test]
    fn circle_is_symmetric() {
        let c = sorted(circle([0, 0, 0], [6, 0, 6], CircleStart::Corner, Fill::Full));
        assert!(c.contains(&[3, 0, 3]));
        assert!(!c.contains(&[0, 0, 0]));
        for p in &c {
            assert!(c.contains(&[6 - p[0], 0, p[2]]) && c.contains(&[p[0], 0, 6 - p[2]]));
        }
        let ring = circle([0, 0, 0], [6, 0, 6], CircleStart::Corner, Fill::Hollow);
        assert!(!ring.contains(&[3, 0, 3]) && ring.len() < c.len());
        let centre = circle([10, 0, 10], [13, 0, 13], CircleStart::Center, Fill::Full);
        assert!(centre.contains(&[7, 0, 10]) && centre.contains(&[13, 0, 10]) && centre.contains(&[10, 0, 10]));
    }

    #[test]
    fn cylinder_and_sphere() {
        let c = cylinder([0, 0, 0], [4, 0, 4], [4, 3, 4], CircleStart::Corner, Fill::Full);
        let base = circle([0, 0, 0], [4, 0, 4], CircleStart::Corner, Fill::Full);
        assert_eq!(c.len(), base.len() * 4);
        let s = sphere([0, 0, 0], [6, 0, 6], [6, 6, 6], CircleStart::Corner, Fill::Full);
        assert!(s.contains(&[3, 3, 3]) && !s.contains(&[0, 0, 0]) && s.contains(&[3, 0, 3]));
        let h = sphere([0, 0, 0], [6, 0, 6], [6, 6, 6], CircleStart::Corner, Fill::Hollow);
        assert!(!h.contains(&[3, 3, 3]) && h.len() < s.len());
    }

    #[test]
    fn axis_limit_clamps_second_click() {
        assert_eq!(clamp_axis([0, 0, 0], [100, -100, 5], 10), [9, -9, 5]);
        let b = blocks(Mode::Line, &Options::default(), &[[0, 0, 0], [100, 0, 0]], 10);
        assert_eq!(b.len(), 10);
    }

    #[test]
    fn blocks_by_mode() {
        let o = Options::default();
        assert_eq!(blocks(Mode::Single, &o, &[[1, 2, 3]], 64), vec![[1, 2, 3]]);
        assert_eq!(blocks(Mode::Floor, &o, &[[0, 0, 0], [2, 0, 1]], 64).len(), 6);
        // A cube with two clicks shows its floor, with three its body.
        assert_eq!(blocks(Mode::Cube, &o, &[[0, 0, 0], [1, 0, 1]], 64).len(), 4);
        assert_eq!(blocks(Mode::Cube, &o, &[[0, 0, 0], [1, 0, 1], [1, 2, 1]], 64).len(), 12);
        assert!(blocks(Mode::Disabled, &o, &[[0, 0, 0]], 64).is_empty());
        assert!(blocks(Mode::Wall, &o, &[], 64).is_empty());
    }

    #[test]
    fn look_vector_is_nudged() {
        let l = look_vec(0.0, 0.0); // south
        assert!(l[2] > 0.99 && l[0].abs() > 0.0 && l[1].abs() > 0.0);
        let down = look_vec(0.0, 90.0);
        assert!(down[1] < -0.99);
    }

    #[test]
    fn floor_click_follows_the_look() {
        // Standing at (0.5, 65.62, 0.5) looking south and down at 45°: the floor at y=64 is
        // crossed about 1.62 blocks ahead.
        let eye = [0.5, 65.62, 0.5];
        let look = look_vec(0.0, 45.0);
        let p = find_floor([0, 64, 0], eye, look, 32.0).unwrap();
        assert_eq!(p[1], 64);
        assert!(p[2] >= 1 && p[2] <= 3, "{p:?}");
        // Looking up never reaches a floor below.
        assert_eq!(find_floor([0, 64, 0], eye, look_vec(0.0, -45.0), 32.0), None);
    }

    #[test]
    fn line_click_picks_the_axis_looked_along() {
        let eye = [0.5, 65.62, 0.5];
        // Looking east (yaw -90) slightly down from a block at feet level ahead.
        // Looking east and down: the result lies on one of the three axis lines through the
        // first block (two of its coordinates are the first block's).
        let first = [2, 64, 0];
        let p = find_line(first, eye, look_vec(-90.0, 20.0), 32.0).unwrap();
        assert_eq!((0..3).filter(|&i| p[i] == first[i]).count(), 2, "{p:?}");
        // Looking straight down the x axis from above, far ahead: a line along x.
        let p = find_line([0, 64, 0], [0.5, 80.0, 0.5], look_vec(-90.0, 30.0), 64.0).unwrap();
        assert_eq!((p[1], p[2]), (64, 0));
        assert!(p[0] > 10, "{p:?}");
    }

    #[test]
    fn wall_and_height_clicks() {
        let eye = [0.5, 65.62, 0.5];
        let w = find_wall([0, 64, 5], eye, look_vec(-60.0, 0.0), 32.0).unwrap();
        assert!(w[0] == 0 || w[2] == 5);
        let h = find_height([0, 64, 5], eye, look_vec(0.0, -30.0), 32.0).unwrap();
        assert_eq!((h[0], h[2]), (0, 5));
        assert!(h[1] > 64);
    }

    #[test]
    fn next_click_by_mode() {
        let eye = [0.5, 65.62, 0.5];
        let look = look_vec(0.0, 45.0);
        assert!(next_click(Mode::Floor, &[[0, 64, 0]], eye, look, 32.0).is_some());
        assert!(next_click(Mode::Single, &[[0, 64, 0]], eye, look, 32.0).is_none());
        assert!(next_click(Mode::Floor, &[[0, 64, 0], [1, 64, 1]], eye, look, 32.0).is_none());
    }

    #[test]
    fn faces_from_hit_points() {
        assert_eq!(hit_face([0, 0, 0], [0.5, 1.0, 0.5]), [0, 1, 0]);
        assert_eq!(hit_face([0, 0, 0], [0.5, 0.0, 0.5]), [0, -1, 0]);
        assert_eq!(hit_face([4, 0, 0], [4.0, 0.3, 0.6]), [-1, 0, 0]);
        assert_eq!(hit_face([0, 0, -3], [0.2, 0.3, -2.0]), [0, 0, 1]);
    }

    #[test]
    fn bounds_of_positions() {
        assert_eq!(bounds(&[[1, 5, -2], [3, 0, 4]]), Some(([1, 0, -2], [3, 5, 4])));
        assert_eq!(bounds(&[]), None);
    }
}

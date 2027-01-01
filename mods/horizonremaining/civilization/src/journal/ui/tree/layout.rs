//! The global map is a plan of skills. It holds no recipes, method indices
//! or access rights. Personal evidence is overlaid on this fixed drawing.
use super::{
    Guide, Link,
    Skill::{self, *},
};

pub(super) type Point = [f32; 2];
pub(super) const CARD: Point = [76., 44.];
pub(super) const SIZE: Point = [660. + CARD[0], 296. + CARD[1]];

// Coordinates are measured from the first column and top row of centres.
// Return points relative to the centre of the entire drawing for the camera.
const fn point(x: f32, y: f32) -> Point {
    [x - 330., y - 148.]
}

pub(super) const fn center(s: Skill) -> Point {
    match s {
        Stone => point(0., 50.),
        Carve => point(132., 0.),
        Cord => point(132., 100.),
        Hearth => point(132., 296.),
        Haft => point(264., 50.),
        Fire => point(264., 246.),
        Hunt => point(396., 0.),
        Keep => point(396., 188.),
        Butcher => point(528., 0.),
        Cook => point(528., 296.),
        Sew => point(660., 0.),
        Fish => point(660., 63.),
        Gear => point(660., 126.),
        Bind => point(660., 206.),
        Light => point(660., 296.),
    }
}

pub(super) struct Branch {
    pub ends: [Skill; 2],
    pub path: [Point; 6],
    pub main: bool,
}

impl Branch {
    const fn extra(mut self) -> Self {
        self.main = false;
        self
    }
}

// Start and end at distinct heights on the card edges. A short link has
// one vertical turn. Longer connections can take their own horizontal lane.
const fn elbow(from: Skill, out: f32, x: f32, to: Skill, entry: f32) -> Branch {
    lane((from, out), [x, 0., x], (to, entry))
}

const fn lane((from, out): (Skill, f32), [x, y, u]: [f32; 3], (to, entry): (Skill, f32)) -> Branch {
    let a = center(from);
    let b = center(to);
    let start = a[1] + out;
    let end = b[1] + entry;
    let track = if x == u { end } else { point(0., y)[1] };
    let left = point(x, 0.)[0];
    let right = point(u, 0.)[0];
    Branch {
        ends: [from, to],
        path: [
            [a[0] + CARD[0] / 2., start],
            [left, start],
            [left, track],
            [right, track],
            [right, end],
            [b[0] - CARD[0] / 2., end],
        ],
        main: true,
    }
}

// The tests compare these routes to the complete method graph and check
// that even with every link shown, no two lines run on top of one another.
pub(super) const BRANCHES: &[Branch] = &[
    elbow(Stone, -7., 64., Carve, 0.),
    elbow(Stone, 7., 64., Cord, 0.),
    elbow(Carve, 0., 202., Haft, -12.),
    elbow(Cord, -18., 202., Haft, 12.),
    elbow(Haft, -10., 330., Hunt, 0.),
    elbow(Hunt, 0., 462., Butcher, 0.),
    elbow(Butcher, 0., 592., Sew, 0.),
    elbow(Butcher, -6., 616., Fish, -16.),
    elbow(Butcher, 6., 600., Gear, -14.),
    elbow(Butcher, 12., 588., Bind, -15.),
    elbow(Butcher, 18., 576., Light, -15.),
    elbow(Hearth, 0., 196., Fire, 7.),
    elbow(Cord, 16., 208., Fire, -7.),
    elbow(Fire, -15., 330., Keep, 0.),
    elbow(Fire, 15., 460., Cook, 0.),
    elbow(Fire, -5., 480., Bind, 15.),
    elbow(Fire, 5., 610., Light, 15.),
    // Cross-branch uses and alternate inputs.
    elbow(Stone, 0., 64., Haft, 0.).extra(),
    elbow(Carve, -10., 330., Hunt, -10.).extra(),
    elbow(Cord, -12., 346., Hunt, 10.).extra(),
    elbow(Cord, -6., 568., Fish, 16.).extra(),
    lane((Carve, -16.), [174., 76., 562.], (Fish, 7.)).extra(),
    elbow(Haft, -2., 542., Fish, 0.).extra(),
    elbow(Cord, 6., 462., Gear, -2.).extra(),
    elbow(Haft, -18., 474., Butcher, 10.).extra(),
    elbow(Haft, 6., 610., Sew, 10.).extra(),
    lane((Carve, 8.), [192., 130., 570.], (Bind, 5.)).extra(),
    lane((Carve, 16.), [180., 154., 594.], (Light, -5.)).extra(),
    lane((Cord, 0.), [218., 118., 602.], (Light, 5.)).extra(),
    lane((Haft, 16.), [314., 142., 582.], (Bind, -5.)).extra(),
];

// A possibility cannot be followed into a recipe. Only the personal links in
// the details view carry guide indices or a reason for the relationship.
pub(super) struct Line {
    pub branch: &'static Branch,
    pub done: Option<bool>,
    pub secondary: bool,
}

pub(super) fn overlay(guides: &[Guide], links: &[Link]) -> Vec<Line> {
    let mut lines: Vec<_> = BRANCHES
        .iter()
        .map(|branch| {
            let done = links
                .iter()
                .find(|l| [guides[l.from].skill, guides[l.to].skill] == branch.ends.map(Some))
                .map(|l| guides[l.to].done);
            Line {
                branch,
                done,
                secondary: !branch.main,
            }
        })
        .collect();
    // Keep an alternate route on the main map when it is the player's only
    // way into a skill. Prefer a proven link, then the shorter main branch.
    for i in 0..lines.len() {
        let line = &lines[i];
        let Some(done) = line.done else { continue };
        lines[i].secondary = lines.iter().any(|other| {
            other.branch.ends[1] == line.branch.ends[1]
                && ((!done && other.done == Some(true))
                    || (!line.branch.main && other.branch.main && other.done == Some(done)))
        });
    }
    lines
}

//! How the player's hand and body look: the held weapon's place and size, and a pose for each spell.
//! Written for this mod; it takes over nothing from WynnHandScale or WynnAnimated.
use crate::settings::number;
use mod_api::{BlockEntityDrawContext, ClientHost, ItemDisplayContext, ItemStack, FrameModelPoseEdit, HandRender, PartPose};

/// Moves the held weapon as the settings say. False when they leave it alone.
pub fn moved(host: &dyn ClientHost) -> bool {
    number(host, "hand_scale") != 100.0
        || ["hand_x", "hand_y", "hand_z", "hand_pitch", "hand_yaw", "hand_roll"].iter().any(|key| number(host, key) != 0.0)
}

pub fn hand(host: &dyn ClientHost, render: &mut HandRender<'_>, (tilt, shift): ([f32; 3], [f32; 3])) {
    let read = |key: &str| number(host, key) as f32;
    let mut turn = ["hand_pitch", "hand_yaw", "hand_roll"].map(read);
    turn.iter_mut().zip(tilt).for_each(|(turn, tilt)| *turn += tilt);
    let scale = read("hand_scale") / 100.0;
    // The game turns and scales about the eye, where a change of size can't be seen.
    let moved = turned_about(HAND, turn, scale);
    render.scale *= scale;
    for (i, key) in ["hand_x", "hand_y", "hand_z"].iter().enumerate() {
        render.translation[i] += read(key) / 100.0 + shift[i] + HAND[i] - moved[i];
        render.rotation[i] += turn[i];
    }
}

/// Where the game holds an item before the eye, in blocks.
const HAND: [f32; 3] = [0.56, -0.52, -0.72];

/// Where `at` ends up when scaled and then turned by roll, yaw and pitch in degrees.
fn turned_about(at: [f32; 3], [pitch, yaw, roll]: [f32; 3], scale: f32) -> [f32; 3] {
    let [x, y, z] = at.map(|v| v * scale);
    let (s, c) = roll.to_radians().sin_cos();
    let (x, y) = (x * c - y * s, x * s + y * c);
    let (s, c) = yaw.to_radians().sin_cos();
    let (x, z) = (x * c + z * s, z * c - x * s);
    let (s, c) = pitch.to_radians().sin_cos();
    [x, y * c - z * s, y * s + z * c]
}

/// Draws a dropped item lying on the ground, turned its own way.
pub fn lie(draw: &mut dyn BlockEntityDrawContext, stack: &ItemStack, turn: f32) -> bool {
    draw.push();
    draw.translate([0.0, 0.03, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], turn.to_degrees(), [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
    let drawn = draw.item(stack, ItemDisplayContext::Ground, None, 0);
    draw.pop();
    drawn
}

/// How far the right arm, the left arm and the body turn: x, y and z, in radians.
pub type Body = [[f32; 3]; 3];

fn turned(pose: &mut PartPose, turn: &[f32; 3], much: f32) {
    pose.x_rot += turn[0] * much;
    pose.y_rot += turn[1] * much;
    pose.z_rot += turn[2] * much;
}

/// The weapon types, which each move in their own way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arm {
    Spear,
    Dagger,
    Bow,
    Wand,
    Relik,
}

pub fn arm(lore: &[String]) -> Option<Arm> {
    const CLASSES: [(&str, Arm); 5] =
        [("Warrior", Arm::Spear), ("Assassin", Arm::Dagger), ("Archer", Arm::Bow), ("Mage", Arm::Wand), ("Shaman", Arm::Relik)];
    let line = lore.iter().find(|line| line.contains("Class Type"))?;
    CLASSES.iter().find(|(class, _)| line.contains(class)).map(|(_, arm)| *arm)
}

/// When, from 0 to 1; how far turned, by pitch, yaw and roll in degrees; how far moved, in blocks
/// to the right, up and towards the eye.
pub type Key = (f32, [f32; 3], [f32; 3]);
/// Seconds a move takes, and what it passes through between rest and rest.
pub type Move = (f32, &'static [Key]);

const THRUST: Move = (0.45, &[(0.25, [-35.0, 6.0, 0.0], [0.05, 0.02, 0.22]), (0.5, [-72.0, 10.0, 0.0], [-0.25, 0.12, -0.55]), (0.65, [-68.0, 10.0, 0.0], [-0.22, 0.1, -0.42])]);
const SWEEP: Move = (0.5, &[(0.25, [-20.0, -35.0, -40.0], [0.18, 0.1, 0.05]), (0.55, [-55.0, 60.0, 65.0], [-0.55, 0.0, -0.25]), (0.7, [-45.0, 55.0, 55.0], [-0.5, -0.05, -0.15])]);
const SLASH: Move = (0.3, &[(0.2, [-10.0, -25.0, -35.0], [0.1, 0.12, 0.0]), (0.55, [-45.0, 45.0, 70.0], [-0.45, -0.08, -0.25])]);
const BACKHAND: Move = (0.3, &[(0.2, [-25.0, 45.0, 50.0], [-0.4, 0.05, -0.1]), (0.55, [-45.0, -30.0, -45.0], [0.15, 0.05, -0.3])]);
const SHOT: Move = (0.4, &[(0.2, [-4.0, 4.0, -4.0], [-0.06, 0.03, -0.12]), (0.4, [9.0, -3.0, 5.0], [0.03, 0.05, 0.16])]);
const FLICK: Move = (0.4, &[(0.28, [22.0, 0.0, -10.0], [0.04, 0.12, 0.1]), (0.52, [-55.0, 8.0, 8.0], [-0.12, -0.02, -0.3])]);
const SWIRL: Move = (0.4, &[(0.25, [5.0, -30.0, -25.0], [0.12, 0.08, 0.05]), (0.55, [-40.0, 35.0, 35.0], [-0.25, 0.08, -0.28])]);
const TWIST: Move = (0.55, &[(0.3, [0.0, -50.0, 0.0], [-0.04, 0.16, 0.05]), (0.6, [-18.0, 70.0, 0.0], [-0.12, 0.14, -0.28])]);

impl Arm {
    /// Two attacks that take turns; a bow only has one.
    fn attacks(self) -> [Move; 2] {
        match self {
            Self::Spear => [THRUST, SWEEP],
            Self::Dagger => [SLASH, BACKHAND],
            Self::Bow => [SHOT, SHOT],
            Self::Wand => [FLICK, SWIRL],
            Self::Relik => [TWIST, FLICK],
        }
    }
    /// How it is held at rest, and how much it floats.
    fn rest(self) -> ([f32; 3], f32) {
        match self {
            Self::Spear => ([-7.0, 3.0, 4.0], 1.0),
            Self::Dagger => ([-12.0, 8.0, 10.0], 0.8),
            Self::Bow => ([0.0, 0.0, -7.0], 0.8),
            Self::Wand => ([4.0, 0.0, -3.0], 1.2),
            Self::Relik => ([0.0, 0.0, 0.0], 2.8),
        }
    }
    /// The arms and the body at the height of an attack, wound up and then let go.
    fn body(self, second: bool) -> [Body; 2] {
        let side = if second { -1.0 } else { 1.0 };
        match self {
            Self::Spear => [[[0.5, 0.0, 0.2], [-0.5, 0.4, 0.0], [0.0, 0.35 * side, 0.0]], [[-0.7, -0.2 * side, 0.0], [-0.9, 0.3, 0.0], [0.15, -0.35 * side, 0.0]]],
            Self::Dagger => [[[-0.4, 0.5 * side, 0.4], [0.3, 0.0, -0.3], [0.1, 0.3 * side, 0.0]], [[-0.7, -0.7 * side, 0.0], [0.5, 0.0, -0.4], [0.2, -0.4 * side, 0.0]]],
            Self::Bow => [[[-1.4, -0.2, 0.0], [-1.4, 0.5, 0.0], [0.0, 0.25, 0.0]], [[-1.5, -0.1, 0.1], [-0.8, 0.9, 0.0], [-0.08, 0.15, 0.0]]],
            Self::Wand => [[[-1.7, 0.0, 0.2], [0.1, 0.0, -0.1], [-0.08, 0.1, 0.0]], [[-0.9, -0.15 * side, 0.0], [0.2, 0.0, -0.2], [0.12, -0.15, 0.0]]],
            Self::Relik => [[[-1.0, 0.3, 0.3], [-1.0, -0.3, -0.3], [-0.05, 0.0, 0.0]], [[-1.5, -0.2, 0.2], [-1.5, 0.2, -0.2], [0.12, 0.0, 0.0]]],
        }
    }
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Where a move is after `seconds`. None once it is over.
fn along((lasts, keys): Move, seconds: f32) -> Option<([f32; 3], [f32; 3])> {
    let done = seconds / lasts;
    if !(0.0..1.0).contains(&done) {
        return None;
    }
    let mut from: Key = (0.0, [0.0; 3], [0.0; 3]);
    // A whole turn is rest again, so it needn't be unwound.
    let last = keys.last().map_or([0.0; 3], |(_, turn, _)| turn.map(|v| if v == 360.0 { v } else { 0.0 }));
    let end: Key = (1.0, last, [0.0; 3]);
    for to in keys.iter().chain([&end]) {
        if done < to.0 {
            let share = smooth((done - from.0) / (to.0 - from.0));
            let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share);
            return Some((mix(from.1, to.1), mix(from.2, to.2)));
        }
        from = *to;
    }
    None
}

/// What the player's weapon is doing.
#[derive(Default)]
pub struct Moves {
    pub arm: Option<Arm>,
    attack: Option<u64>,
    /// How many attacks so far: every other one is the second kind.
    count: usize,
    swing: f32,
    /// How fast the player walks, 0 to 1.
    pace: f32,
    /// The last spell, and when it was cast.
    spell: Option<(usize, u64)>,
    /// A spell cast with a key that the server hasn't told of yet.
    told: Option<(usize, u64)>,
    /// Whether the action bar tells of a spell now.
    telling: bool,
    pub body_spells: bool,
    /// Whether the body attacks and how it stands at rest, for where settings can't be read.
    pub body: bool,
    pub idle: bool,
}

/// Two signs of one attack, the click and the arm's swing, come this close together.
const ONE_ATTACK: u64 = 200;

impl Moves {
    /// A spell key was pressed: the move starts at once.
    pub fn cast(&mut self, spell: usize, now: u64) {
        (self.spell, self.told) = (Some((spell, now)), Some((spell, now)));
    }

    /// The action bar tells of a spell, however it was cast, or of none.
    pub fn told(&mut self, spell: Option<usize>, now: u64) {
        /// The server's word on a spell comes this soon after its key.
        const SOON: u64 = 1500;
        let new = !std::mem::replace(&mut self.telling, spell.is_some());
        let Some(spell) = spell.filter(|_| new) else { return };
        if self.told.take().is_none_or(|(before, at)| before != spell || now > at + SOON) {
            self.spell = Some((spell, now));
        }
    }

    /// Whether a spell's move goes on.
    pub fn casts(&self, now: u64) -> bool {
        let spell = self.arm.zip(self.spell).and_then(|(arm, (spell, at))| Some((crate::spells::of(arm, spell)?.hand.0, at)));
        spell.is_some_and(|(lasts, at)| now.saturating_sub(at) as f32 / 1000.0 < lasts)
    }

    pub fn strike(&mut self, now: u64) {
        if self.arm.is_some() && self.attack.is_none_or(|at| now > at + ONE_ATTACK) {
            self.attack = Some(now);
            self.count += 1;
        }
    }

    /// Starts an attack when the game's own swing starts.
    pub fn swung(&mut self, swing: f32, now: u64) {
        if swing > 0.0 && (self.swing == 0.0 || swing < self.swing) {
            self.strike(now);
        }
        self.swing = swing;
    }

    pub fn walk(&mut self, blocks: f32) {
        self.pace += ((blocks / 0.28).min(1.0) - self.pace) * 0.2;
    }

    /// How the weapon is turned and moved now.
    pub fn weapon(&self, now: u64, spells: bool, attacks: bool, idle: bool) -> ([f32; 3], [f32; 3]) {
        let (mut turn, mut shift) = ([0.0; 3], [0.0; 3]);
        let Some(arm) = self.arm else { return (turn, shift) };
        let since = |at: u64| now.saturating_sub(at) as f32 / 1000.0;
        let cast = self.spell.filter(|_| spells).and_then(|(spell, at)| along(crate::spells::of(arm, spell)?.hand, since(at)));
        let attack = || self.attack.filter(|_| attacks).and_then(|at| along(arm.attacks()[(self.count + 1) % 2], since(at)));
        let mut add = |(t, s): ([f32; 3], [f32; 3])| {
            for i in 0..3 {
                turn[i] += t[i];
                shift[i] += s[i];
            }
        };
        if let Some(pose) = cast.or_else(attack) {
            add(pose);
        }
        if idle {
            let (rest, float) = arm.rest();
            // Cut to a day, so the waves stay exact.
            let time = (now % 86_400_000) as f64 / 1000.0;
            let wave = |speed: f64| (time * speed).sin() as f32;
            let pace = self.pace;
            add((rest, [0.0; 3]));
            add(([wave(1.3) * float, wave(0.9) * float, wave(1.1) * float * 0.8], [0.0, wave(1.7) * 0.007 * float, 0.0]));
            add(([pace * (wave(9.0) * 3.0 - 5.0), wave(4.5) * pace * 3.0, wave(4.5) * pace * 4.0], [wave(4.5) * pace * 0.02, -(wave(9.0).abs()) * pace * 0.025, 0.03 * pace]));
        }
        (turn, shift)
    }

    /// Poses the player's own body.
    pub fn pose(&self, model: &mut FrameModelPoseEdit, now: u64) {
        let Some(arm) = self.arm else { return };
        let mut turns: Body = [[0.0; 3]; 3];
        let mut add = |by: Body, much: f32| {
            for (turn, by) in turns.iter_mut().zip(by) {
                for i in 0..3 {
                    turn[i] += by[i] * much;
                }
            }
        };
        if self.idle {
            let wave = ((now % 86_400_000) as f64 / 1000.0 * 1.7).sin() as f32;
            add([[-0.18, 0.0, 0.04], [0.0; 3], [0.0; 3]], 1.0);
            add([[0.03, 0.0, 0.02], [-0.03, 0.0, -0.02], [0.0; 3]], wave);
        }
        let since = |at: u64| now.saturating_sub(at) as f32 / 1000.0;
        let spell = self.spell.filter(|_| self.body_spells).and_then(|(spell, at)| {
            let spell = crate::spells::of(arm, spell)?;
            Some((spell.body, since(at) / spell.hand.0))
        });
        const ATTACK: f32 = 0.5;
        let attack = || self.attack.filter(|_| self.body).map(|at| (arm.body(self.count.is_multiple_of(2)), since(at) / ATTACK));
        if let Some((peaks, done)) = spell.filter(|(_, done)| *done < 1.0).or_else(attack) {
            const PEAKS: [f32; 2] = [0.25, 0.55];
            if done < PEAKS[0] {
                add(peaks[0], smooth(done / PEAKS[0]));
            } else if done < PEAKS[1] {
                let share = smooth((done - PEAKS[0]) / (PEAKS[1] - PEAKS[0]));
                add(peaks[0], 1.0 - share);
                add(peaks[1], share);
            } else if done < 1.0 {
                add(peaks[1], 1.0 - smooth((done - PEAKS[1]) / (1.0 - PEAKS[1])));
            }
        }
        for (part, turn) in ["right_arm", "left_arm", "body"].into_iter().zip(&turns) {
            let Some(mut pose) = model.pose_by_name(part) else { continue };
            turned(&mut pose, turn, 1.0);
            model.set_pose_by_name(part, pose);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn turning_keeps_the_distance_from_the_eye() {
        let length = |v: [f32; 3]| v.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((length(turned_about(HAND, [30.0, -50.0, 170.0], 0.5)) - length(HAND) * 0.5).abs() < 1e-5);
        assert_eq!(turned_about([0.0, 1.0, 0.0], [90.0, 0.0, 0.0], 1.0).map(f32::round), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_spell_poses_the_arms_and_lets_go() {
        let rest = PartPose::default();
        let mut moves = Moves { arm: Some(Arm::Spear), body_spells: true, ..Moves::default() };
        moves.cast(0, 1000);
        let turn = |moves: &Moves, now| {
            let mut model = FrameModelPoseEdit::new(vec![("right_arm".to_owned(), rest, rest)]);
            moves.pose(&mut model, now);
            model.pose_by_name("right_arm").unwrap().x_rot
        };
        assert!(turn(&moves, 1163) < -2.5);
        assert_eq!(turn(&moves, 1700), 0.0);
    }

    #[test]
    fn a_spell_moves_once_however_it_was_cast() {
        let mut moves = Moves::default();
        moves.cast(1, 1000);
        moves.told(Some(1), 1400);
        assert_eq!(moves.spell, Some((1, 1000)));
        moves.told(Some(1), 1900);
        moves.told(None, 2000);
        moves.told(Some(1), 2300);
        assert_eq!(moves.spell, Some((1, 2300)));
    }

    pub fn rests((lasts, keys): Move) {
        assert!(keys.windows(2).all(|pair| pair[0].0 < pair[1].0) && keys[0].0 > 0.0 && keys[keys.len() - 1].0 < 1.0);
        let near = |seconds: f32| {
            let (turn, shift) = along((lasts, keys), seconds).unwrap();
            turn.iter().all(|v| v.abs() < 0.5 || (v - 360.0).abs() < 0.5) && shift.iter().all(|v| v.abs() < 0.01)
        };
        assert!(near(0.0) && near(lasts * 0.999) && along((lasts, keys), lasts).is_none());
    }

    #[test]
    fn a_move_starts_and_ends_at_rest() {
        [THRUST, SWEEP, SLASH, BACKHAND, SHOT, FLICK, SWIRL, TWIST].into_iter().for_each(rests);
    }

    #[test]
    fn one_click_is_one_attack_and_attacks_take_turns() {
        let mut moves = Moves { arm: arm(&["Class Type Warrior/Knight".to_owned()]), ..Moves::default() };
        assert_eq!(moves.arm, Some(Arm::Spear));
        moves.strike(1000);
        moves.swung(0.1, 1020);
        moves.swung(0.6, 1100);
        let first = moves.weapon(1225, true, true, false);
        assert_eq!((moves.count, first), (1, along(THRUST, 0.225).unwrap()));
        moves.swung(0.0, 1400);
        moves.swung(0.2, 1500);
        assert_eq!(moves.weapon(1750, true, true, false), along(SWEEP, 0.25).unwrap());
        moves.cast(2, 1700);
        assert_eq!(moves.weapon(1750, true, true, false), along(crate::spells::of(Arm::Spear, 2).unwrap().hand, 0.05).unwrap());
        assert_eq!(moves.weapon(5000, true, true, false), ([0.0; 3], [0.0; 3]));
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! The animations: the paraglider unfolds over half a second and then rocks gently, the X-Wing
//! spreads its wings, and the pilot swings under it. The keyframes are the original's; this only
//! samples them, so it is unit tested without the game.

/// A keyframe: seconds since the glider opened, and the value there.
type Frame = (f32, f32);

const CENTRE_BRACE_Y: &[Frame] = &[
    (0.125, -17.0),
    (0.166_667, -15.35),
    (0.208_333, -10.46),
    (0.25, -3.21),
    (0.291_667, 2.4),
    (0.333_333, 4.0),
    (0.375, 3.66),
    (0.416_667, 2.29),
    (0.458_333, 0.76),
    (0.5, -0.1),
];
const GLIDER_Y: &[Frame] = &[(0.125, 9.0), (0.291_667, 1.78), (0.5, 1.78)];
const GLIDER_PITCH: &[Frame] = &[
    (0.125, 0.0),
    (0.5, -5.0),
    (1.0, -5.0),
    (2.291_667, 0.0),
    (5.25, -2.5),
    (9.583_333, 5.0),
    (13.666_667, -2.5),
    (18.0, 5.0),
    (22.75, -2.5),
    (27.083_334, 5.0),
    (30.0, -2.5),
    (34.333_332, 5.0),
];
const LEFT_ARM: &[Frame] = &[(0.125, -85.0), (0.291_667, -5.0), (0.5, 0.0)];
const LEFT_BRACE: &[Frame] = &[(0.125, -87.5), (0.291_667, 20.0), (0.5, 0.0)];
const RIGHT_ARM: &[Frame] = &[(0.125, 85.0), (0.291_667, 5.0), (0.5, 0.0)];
const RIGHT_BRACE: &[Frame] = &[(0.125, 87.5), (0.291_667, -20.0), (0.5, 0.0)];
const LEFT_MAIN: &[Frame] = &[(0.125, 60.0), (0.291_667, 0.0), (0.5, 0.0)];
const RIGHT_MAIN: &[Frame] = &[(0.125, -60.0), (0.291_667, 0.0), (0.5, 0.0)];
const LEFT_STRUT: &[Frame] = &[(0.125, -132.5), (0.291_667, 12.5), (0.5, 0.0)];
const RIGHT_STRUT: &[Frame] = &[(0.125, 132.5), (0.291_667, -12.5), (0.5, 0.0)];

/// The gentle rocking repeats between these two moments, where its value is the same.
const ROCK_FROM: f32 = 13.666_667;
const ROCK_TO: f32 = 22.75;

/// The value of `frames` at `t` seconds, along the Catmull-Rom curve through them, as vanilla's
/// keyframe animations read them. Before the first frame and after the last it holds still.
fn sample(frames: &[Frame], t: f32) -> f32 {
    let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
        return 0.0;
    };
    if t <= first.0 {
        return first.1;
    }
    if t >= last.0 {
        return last.1;
    }
    let next = frames.partition_point(|frame| frame.0 <= t);
    let at = next - 1;
    let f = (t - frames[at].0) / (frames[next].0 - frames[at].0);
    let p0 = frames[at.saturating_sub(1)].1;
    let p1 = frames[at].1;
    let p2 = frames[next].1;
    let p3 = frames[(next + 1).min(frames.len() - 1)].1;
    0.5 * (2.0 * p1
        + (p2 - p0) * f
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * f * f * f)
}

/// How the paraglider's parts are moved from their resting pose. Offsets are in texels of the
/// model's frame (y down), turns in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanopyPose {
    pub glider_drop: f32,
    pub glider_pitch: f32,
    pub centre_brace_drop: f32,
    pub left_main: f32,
    pub right_main: f32,
    pub left_strut: f32,
    pub right_strut: f32,
    pub left_arm: f32,
    pub right_arm: f32,
    pub left_brace: f32,
    pub right_brace: f32,
}

/// The paraglider `seconds` after it opened.
pub fn canopy(seconds: f32) -> CanopyPose {
    let t = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    let rock = if t > ROCK_TO {
        ROCK_FROM + (t - ROCK_FROM) % (ROCK_TO - ROCK_FROM)
    } else {
        t
    };
    let turn = |frames: &[Frame]| sample(frames, t).to_radians();
    // The keyframes say how far up a part moves; a model's y points down.
    CanopyPose {
        glider_drop: -sample(GLIDER_Y, t),
        glider_pitch: sample(GLIDER_PITCH, rock).to_radians(),
        centre_brace_drop: -sample(CENTRE_BRACE_Y, t),
        left_main: turn(LEFT_MAIN),
        right_main: turn(RIGHT_MAIN),
        left_strut: turn(LEFT_STRUT),
        right_strut: turn(RIGHT_STRUT),
        left_arm: turn(LEFT_ARM),
        right_arm: turn(RIGHT_ARM),
        left_brace: turn(LEFT_BRACE),
        right_brace: turn(RIGHT_BRACE),
    }
}

/// The X-Wing's four wings, `seconds` after it opened: their turns about z, in radians, added to
/// how they rest (left upper, left lower, right upper, right lower). The original's `OPEN_XWING`.
pub fn xwing(seconds: f32) -> [f32; 4] {
    const LW1: &[Frame] = &[(0.0, 2.5), (0.416_667, -17.66), (0.708_333, -17.5)];
    const LW2: &[Frame] = &[(0.0, -5.0), (0.416_667, 17.66), (0.666_667, 15.0)];
    const RW1: &[Frame] = &[(0.0, -2.5), (0.416_667, 18.27), (0.666_667, 15.0)];
    const RW2: &[Frame] = &[(0.0, 5.0), (0.416_667, -17.66), (0.708_333, -15.0)];
    let t = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    [LW1, LW2, RW1, RW2].map(|frames| sample(frames, t).to_radians())
}

/// A keyframe of the pilot's animation: the second it is at, and its x, y and z.
type Key = (f32, [f32; 3]);

/// One channel of the original's `player_animations/gliding.json`, as playerAnimator plays it:
/// straight lines between the keyframes, from the part's rest at the start, holding the last.
/// Keyframe times are whole ticks.
fn track(keys: &[Key], rest: [f32; 3], seconds: f32) -> [f32; 3] {
    let tick = seconds * 20.0;
    let at = |key: &Key| (key.0 * 20.0).round();
    let mut before = (0.0, rest);
    for key in keys {
        let (when, value) = (at(key), key.1);
        if tick < when {
            let span = when - before.0;
            let f = if span > 0.0 { (tick - before.0) / span } else { 1.0 };
            return std::array::from_fn(|i| before.1[i] + (value[i] - before.1[i]) * f);
        }
        before = (when, value);
    }
    before.1
}

const HEAD_TURN: &[Key] = &[
    (0.083_3, [-5.0, 0.0, 0.0]),
    (0.5, [-10.57, 0.0, 0.0]),
    (0.708_3, [-8.69, 0.0, 0.0]),
    (1.0, [52.43, 0.0, 0.0]),
    (1.541_7, [-15.0, 0.0, 0.0]),
    (2.375, [7.8, 0.0, 0.0]),
    (2.791_7, [16.24, 0.0, 0.0]),
    (3.5, [5.57, 0.0, 0.0]),
    (4.333_3, [7.5, 0.0, 0.0]),
    (5.291_7, [-1.17, 0.0, 0.0]),
    (9.041_7, [0.0, 0.0, 0.0]),
    (13.958_3, [7.5, 0.0, 0.0]),
    (18.208_3, [0.0, 0.0, 0.0]),
    (21.208_3, [7.5, 0.0, 0.0]),
    (25.708_3, [0.0, 0.0, 0.0]),
];
const HEAD_MOVE: &[Key] = &[(0.041_7, [0.0; 3]), (0.291_7, [0.0, -1.5, 0.0]), (1.0, [0.0; 3])];
const BODY_TURN: &[Key] = &[
    (0.041_7, [-5.0, 0.0, 0.0]),
    (0.166_7, [-42.5, 0.0, 0.0]),
    (0.541_7, [-77.5, 0.0, 0.0]),
    (1.0, [31.41, 0.0, 0.0]),
    (1.583_3, [-10.0, 0.0, 0.0]),
    (2.375, [10.0, 0.0, 0.0]),
    (3.083_3, [-5.0, 0.0, 0.0]),
    (4.25, [0.0, 0.0, 0.0]),
    (7.375, [-5.0, 0.0, 0.0]),
    (12.0, [0.0, 0.0, 0.0]),
    (16.0, [-5.0, 0.0, 0.0]),
    (19.291_7, [0.0, 0.0, 0.0]),
    (23.125, [-5.0, 0.0, 0.0]),
    (26.791_7, [0.0, 0.0, 0.0]),
];
const BODY_MOVE: &[Key] = &[
    (0.041_7, [0.0; 3]),
    (0.166_7, [0.0, -1.6, 0.24]),
    (0.291_7, [0.0, -2.0, 0.0]),
    (0.708_3, [0.0, -1.4, 0.8]),
    (1.041_7, [0.0, -0.6, -0.9]),
    (1.583_3, [0.0, 0.0, -0.7]),
];
const RIGHT_ARM_TURN: &[Key] = &[
    (0.0, [-27.5, 0.0, 112.5]),
    (0.125, [0.0, 0.0, 165.0]),
    (0.541_7, [0.0, 0.0, 162.5]),
    (1.0, [0.0, 0.0, 165.0]),
];
const LEFT_ARM_TURN: &[Key] = &[
    (0.0, [-19.842_3, 2.558_68, -112.947_61]),
    (0.125, [0.0, 0.0, -165.0]),
    (0.541_7, [0.0, 0.0, -162.5]),
    (1.0, [0.0, 0.0, -165.0]),
];
const RIGHT_LEG_TURN: &[Key] = &[
    (0.083_3, [5.0, 0.0, 0.0]),
    (0.458_3, [-110.0, 0.0, 0.0]),
    (1.041_7, [42.42, 0.0, 0.0]),
    (1.25, [27.5, 0.0, 0.0]),
    (1.375, [22.5, 0.0, 0.0]),
    (1.583_3, [-20.0, 0.0, 0.0]),
    (2.166_7, [10.0, 0.0, 0.0]),
    (2.958_3, [-2.5, 0.0, 0.0]),
    (4.375, [10.0, 0.0, 0.0]),
    (7.375, [-5.0, 0.0, 0.0]),
    (12.0, [2.5, 0.0, 0.0]),
    (16.0, [-12.5, 0.0, 0.0]),
    (19.291_7, [2.5, 0.0, 0.0]),
    (23.125, [5.0, 0.0, 0.0]),
    (26.791_7, [2.5, 0.0, 0.0]),
];
const RIGHT_LEG_MOVE: &[Key] = &[
    (0.041_7, [0.0, 0.0, -1.0]),
    (0.083_3, [0.0, 0.53, -2.95]),
    (0.125, [0.0, 1.0, -5.3]),
    (0.166_7, [0.0, 2.4, -7.37]),
    (0.208_3, [0.0, 2.26, -8.34]),
    (0.25, [0.0, 3.13, -9.22]),
    (0.291_7, [0.0, 4.13, -9.99]),
    (0.458_3, [0.0, 8.22, -11.7]),
    (0.5, [0.0, 8.22, -11.92]),
    (0.541_7, [0.0, 7.7, -11.55]),
    (0.625, [0.0, 5.16, -10.35]),
    (0.75, [0.0, 0.38, -5.11]),
    (0.875, [0.0, -0.5, 1.66]),
    (1.0, [0.0, 1.6, 5.2]),
    (1.041_7, [0.0, 1.7, 5.36]),
    (1.125, [0.0, 1.81, 5.06]),
    (1.333_3, [0.0, 0.37, 1.34]),
    (1.583_3, [0.0, 0.25, -2.8]),
    (2.375, [0.0, 0.25, 1.4]),
    (3.083_3, [0.0, 0.25, -1.7]),
    (4.375, [0.0, 0.25, -0.7]),
    (7.375, [0.0, 0.25, -1.8]),
    (12.0, [0.0, 0.25, -0.8]),
    (16.0, [0.0, 0.25, -1.7]),
    (19.291_7, [0.0, 0.25, -0.8]),
    (23.083_3, [0.0, 0.25, -1.7]),
    (26.791_7, [0.0, 0.25, -0.7]),
];
const LEFT_LEG_TURN: &[Key] = &[
    (0.041_7, [2.497_62, -0.109_01, -0.002_38]),
    (0.166_7, [-41.009, -0.089_07, -0.459_38]),
    (0.458_3, [-125.0, 0.0, -2.5]),
    (0.833_3, [57.5, 0.0, -2.5]),
    (1.125, [45.741_95, 0.0, -2.5]),
    (1.583_3, [-29.258_05, 0.0, -2.5]),
    (2.166_7, [15.741_95, 0.0, -2.5]),
    (2.958_3, [-6.758_05, 0.0, -2.5]),
    (4.375, [5.741_95, 0.0, -2.5]),
    (7.375, [-1.758_05, 0.0, -2.5]),
    (12.0, [-4.258_05, 0.0, -2.5]),
    (16.0, [8.241_95, 0.0, -2.5]),
    (19.291_7, [5.832_51, 0.0, -2.5]),
    (23.125, [-6.758_05, 0.0, -2.5]),
    (26.791_7, [8.241_95, 0.0, -2.5]),
];
const LEFT_LEG_MOVE: &[Key] = &[
    (0.041_7, [0.0, 0.0, -1.0]),
    (0.083_3, [0.0, 0.6, -2.8]),
    (0.125, [0.0, 1.04, -5.31]),
    (0.166_7, [0.1, 1.6, -7.8]),
    (0.208_3, [0.2, 2.44, -8.28]),
    (0.25, [0.3, 2.81, -9.97]),
    (0.291_7, [0.2, 3.92, -10.67]),
    (0.375, [0.2, 6.53, -11.63]),
    (0.458_3, [0.2, 7.92, -11.7]),
    (0.5, [0.2, 8.22, -11.32]),
    (0.541_7, [0.2, 7.5, -10.95]),
    (0.625, [0.0, 5.36, -9.85]),
    (0.75, [0.0, 1.18, -5.21]),
    (0.875, [0.0, -0.2, 1.56]),
    (1.0, [0.0, 1.7, 5.05]),
    (1.125, [0.0, 1.61, 5.06]),
    (1.25, [0.0, 0.71, 3.16]),
    (1.333_3, [0.0, 0.37, 1.34]),
    (1.458_3, [0.0, -0.08, -1.37]),
    (1.583_3, [0.0, 0.05, -3.0]),
    (1.875, [0.0, 0.25, -1.79]),
    (2.375, [0.0, 0.25, 1.4]),
    (3.083_3, [0.0, 0.25, -1.7]),
    (4.375, [0.0, 0.25, -0.7]),
    (7.375, [0.0, 0.25, -1.8]),
    (12.0, [0.0, 0.25, -0.8]),
    (16.0, [0.0, 0.25, -1.8]),
    (19.291_7, [0.0, 0.25, -0.7]),
    (23.083_3, [0.0, 0.25, -1.7]),
    (26.791_7, [0.0, 0.25, -0.7]),
];

/// The animation's length, `ceil(999 * 20) + 3` ticks: then the player stands as usual again.
pub const POSE_ENDS: f32 = 19_983.0 / 20.0;

/// Where one part of the pilot's model is: its offset from its parent in texels (y down) and its
/// turns about x, y and z in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    pub at: [f32; 3],
    pub turn: [f32; 3],
}

/// The pilot hanging from the glider, as the original's animation poses them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotPose {
    pub head: Limb,
    pub body: Limb,
    pub right_arm: Limb,
    pub left_arm: Limb,
    pub right_leg: Limb,
    pub left_leg: Limb,
}

/// A part the animation moves: its turn is the keyframes' degrees; its offset is where the part
/// rests plus the keyframes' texels, with y the other way round (playerAnimator's reading of a
/// Bedrock file).
fn limb(turn: &[Key], moves: &[Key], rest: [f32; 3], seconds: f32) -> Limb {
    let [x, y, z] = track(moves, [0.0; 3], seconds);
    Limb {
        at: [rest[0] + x, rest[1] - y, rest[2] + z],
        turn: track(turn, [0.0; 3], seconds).map(f32::to_radians),
    }
}

/// The pilot `seconds` after the glider opened, or None once the animation is over.
pub fn pilot(seconds: f32) -> Option<PilotPose> {
    let t = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    if t >= POSE_ENDS {
        return None;
    }
    // Where playerAnimator rests each part; the arms do not move, the legs do.
    Some(PilotPose {
        head: limb(HEAD_TURN, HEAD_MOVE, [0.0; 3], t),
        body: limb(BODY_TURN, BODY_MOVE, [0.0; 3], t),
        right_arm: limb(RIGHT_ARM_TURN, &[], [-5.0, 2.0, 0.0], t),
        left_arm: limb(LEFT_ARM_TURN, &[], [5.0, 2.0, 0.0], t),
        right_leg: limb(RIGHT_LEG_TURN, RIGHT_LEG_MOVE, [-1.9, 12.0, 0.1], t),
        left_leg: limb(LEFT_LEG_TURN, LEFT_LEG_MOVE, [1.9, 12.0, 0.1], t),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn starts_folded() {
        let pose = canopy(0.0);
        assert!(near(pose.centre_brace_drop, 17.0));
        assert!(near(pose.glider_drop, -9.0));
        assert!(near(pose.left_strut, (-132.5f32).to_radians()));
        assert!(near(pose.right_strut, 132.5f32.to_radians()));
    }

    #[test]
    fn is_open_after_half_a_second() {
        let pose = canopy(0.5);
        for turn in [
            pose.left_main,
            pose.right_main,
            pose.left_strut,
            pose.right_strut,
            pose.left_arm,
            pose.right_arm,
            pose.left_brace,
            pose.right_brace,
        ] {
            assert!(near(turn, 0.0));
        }
        assert!(near(pose.centre_brace_drop, 0.1));
        assert!(near(pose.glider_drop, -1.78));
    }

    #[test]
    fn passes_through_its_keyframes() {
        assert!(near(sample(CENTRE_BRACE_Y, 0.25), -3.21));
        assert!(near(sample(GLIDER_PITCH, 9.583_333), 5.0));
        assert!(near(sample(LEFT_BRACE, 0.291_667), 20.0));
    }

    #[test]
    fn rocks_within_its_range_for_an_hour() {
        let mut t = 0.0;
        while t < 3600.0 {
            let pitch = canopy(t).glider_pitch.to_degrees();
            assert!((-7.0..=7.0).contains(&pitch), "{pitch} at {t}");
            t += 0.37;
        }
    }

    #[test]
    fn the_rocking_loops_without_a_jump() {
        let before = canopy(ROCK_TO - 0.001).glider_pitch;
        let after = canopy(ROCK_TO + 0.001).glider_pitch;
        assert!((before - after).abs() < 0.01);
    }

    #[test]
    fn nonsense_time_is_the_start() {
        assert_eq!(canopy(f32::NAN), canopy(0.0));
        assert_eq!(canopy(-3.0), canopy(0.0));
        assert_eq!(pilot(f32::NAN), pilot(0.0));
    }

    #[test]
    fn the_x_wing_spreads_its_wings() {
        let start = xwing(0.0);
        assert!(near(start[0], 2.5f32.to_radians()));
        let open = xwing(5.0);
        assert!(near(open[0], (-17.5f32).to_radians()));
        assert!(near(open[3], (-15f32).to_radians()));
    }

    #[test]
    fn tracks_go_straight_between_whole_ticks() {
        // 0.0833 s is tick 2: halfway there at tick 1, from rest.
        let head = track(HEAD_TURN, [0.0; 3], 0.05);
        assert!(near(head[0], -2.5));
        assert!(near(track(HEAD_TURN, [0.0; 3], 0.1)[0], -5.0));
        // After the last keyframe it holds.
        assert!(near(track(BODY_TURN, [0.0; 3], 600.0)[0], 0.0));
        assert_eq!(track(&[], [1.0, 2.0, 3.0], 5.0), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn arms_go_up_and_stay_up() {
        let pose = pilot(5.0).unwrap();
        assert!(near(pose.right_arm.turn[2], 165f32.to_radians()));
        assert!(near(pose.left_arm.turn[2], (-165f32).to_radians()));
        assert_eq!(pose.right_arm.at, [-5.0, 2.0, 0.0]);
    }

    #[test]
    fn the_body_swings_forward_as_it_opens() {
        let pose = pilot(0.55).unwrap();
        assert!(pose.body.turn[0].to_degrees() < -70.0);
        // The legs follow the hips up and forward.
        assert!(pose.right_leg.at[1] < 5.0 && pose.right_leg.at[2] < -10.0);
    }

    #[test]
    fn settles_into_a_gentle_sway() {
        let mut t = 5.0;
        while t < 900.0 {
            let pose = pilot(t).unwrap();
            for turn in [pose.body.turn[0], pose.right_leg.turn[0], pose.left_leg.turn[0]] {
                assert!(turn.to_degrees().abs() < 14.0, "{t}");
            }
            t += 0.73;
        }
    }

    #[test]
    fn the_pose_ends_with_the_animation() {
        assert!(pilot(998.0).is_some());
        assert!(pilot(1000.0).is_none());
    }

    #[test]
    fn y_moves_are_turned_over() {
        let pose = pilot(0.3).unwrap();
        assert!(near(pose.head.at[1], 1.5));
        assert!(near(pose.body.at[1], 2.0));
    }
}

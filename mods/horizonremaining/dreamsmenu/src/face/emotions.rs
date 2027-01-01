// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! How each emotion sets the eyes, brows and mouth.

/// Each of these for the left side of the picture, then the right.
pub const BROW_Y: usize = 0;
pub const BROW_TURN: usize = 1;
pub const UPPER_Y: usize = 2;
pub const UPPER_TURN: usize = 3;
pub const LOWER_Y: usize = 4;
pub const LOWER_TURN: usize = 5;
pub const PUPIL_X: usize = 6;
pub const PUPIL_Y: usize = 7;
pub const PUPIL_WIDE: usize = 8;
pub const PUPIL_TALL: usize = 9;
pub const MOUTH_OPEN: usize = 10;

pub type Params = [[f32; 2]; 11];

const NEUTRAL: Params = {
    let mut p = [[0.0; 2]; 11];
    p[PUPIL_WIDE] = [1.0; 2];
    p[PUPIL_TALL] = [1.0; 2];
    p
};

/// The parameters of an emotion, by any of its names; neutral ones for a name unknown.
pub fn params(emotion: &str) -> Params {
    let same = |set: &[(usize, f32)]| set.iter().fold(NEUTRAL, |p, &(at, v)| with(p, at, [v; 2]));
    match emotion {
        "joy" | "happy" | "laugh" | "giggle" | "pride" | "cute" => {
            same(&[(PUPIL_WIDE, 2.0), (LOWER_Y, 0.1), (BROW_Y, 0.5), (BROW_TURN, 5.0)])
        }
        "sad" | "shame" | "shy" | "offended" => {
            same(&[(PUPIL_Y, -0.3), (PUPIL_WIDE, 1.2), (UPPER_TURN, 7.5), (UPPER_Y, -0.3), (BROW_Y, -0.25), (BROW_TURN, 10.0)])
        }
        "anger" | "angry" | "mild_anger" => same(&[(UPPER_TURN, -5.0), (UPPER_Y, -0.5), (BROW_Y, -0.25), (BROW_TURN, -7.5)]),
        "shock" | "gasp" | "fear" | "scared" => same(&[(PUPIL_WIDE, 0.8), (PUPIL_TALL, 0.8), (BROW_Y, 0.25), (BROW_TURN, 5.0)]),
        "disgust" | "thought" | "thinking" => same(&[(UPPER_Y, -0.75), (BROW_Y, -0.75)]),
        "distrust" | "issue" | "confused" | "surprise" | "surprised" | "curiosity" | "curious" | "realization" | "realize" => [
            (UPPER_TURN, [-2.5, 0.0]),
            (UPPER_Y, [-0.5, 0.0]),
            (LOWER_TURN, [2.5, 0.0]),
            (LOWER_Y, [0.05, 0.0]),
            (BROW_TURN, [-5.0, -7.5]),
            (BROW_Y, [-0.3, 0.25]),
        ]
        .into_iter()
        .fold(same(&[(PUPIL_WIDE, 0.9), (PUPIL_TALL, 0.9)]), |p, (at, v)| with(p, at, v)),
        "very_sad" => same(&[
            (PUPIL_WIDE, 2.0),
            (PUPIL_TALL, 0.8),
            (UPPER_TURN, 10.5),
            (UPPER_Y, -0.5),
            (LOWER_Y, 0.5),
            (BROW_Y, -0.5),
            (BROW_TURN, 15.0),
        ]),
        "suspicion" => same(&[(UPPER_Y, -0.3), (BROW_Y, -0.25), (BROW_TURN, -2.5)]),
        "resentment" => with(same(&[(PUPIL_Y, 0.25), (UPPER_Y, -0.75), (BROW_Y, -0.75)]), PUPIL_X, [-1.0, 0.0]),
        "playful" => same(&[(UPPER_Y, -0.5), (LOWER_Y, 0.5), (BROW_Y, -0.25), (BROW_TURN, -5.0)]),
        "mad" => same(&[
            (PUPIL_WIDE, 0.9),
            (PUPIL_TALL, 0.9),
            (UPPER_TURN, -10.0),
            (UPPER_Y, -1.0),
            (LOWER_TURN, 2.5),
            (LOWER_Y, 0.05),
            (BROW_Y, -0.75),
            (BROW_TURN, -20.0),
        ]),
        "brows_up" => same(&[(BROW_Y, 0.6)]),
        "scream" => same(&[(MOUTH_OPEN, 1.0), (BROW_Y, 0.3), (BROW_TURN, 12.0), (PUPIL_WIDE, 0.7), (PUPIL_TALL, 0.7)]),
        _ => NEUTRAL,
    }
}

fn with(mut params: Params, at: usize, value: [f32; 2]) -> Params {
    params[at] = value;
    params
}

/// The emotion of a gesture, or else of a pose, that the style itself gives none.
pub fn of(gesture: Option<&str>, pose: &str) -> &'static str {
    let gesture = gesture.and_then(|g| {
        Some(match g {
            "wave" | "cheer" | "clap" | "nod" => "joy",
            "laugh" => "laugh",
            "bow" => "pride",
            "shrug" => "brows_up",
            "scratch_head" => "thought",
            "facepalm" => "mild_anger",
            "shake_head" => "sad",
            "point" => "curiosity",
            _ => return None,
        })
    });
    gesture.unwrap_or(match pose {
        "thinking" => "thought",
        "arms_crossed" => "suspicion",
        "hands_on_hips" => "pride",
        "lookout" => "curiosity",
        _ => "neutral",
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_every_emotion_of_the_styles() {
        for (style, json) in crate::moves::STYLES {
            for piece in json.split("emotion\":\"").skip(1) {
                let emotion = piece.split('"').next().unwrap();
                assert!(emotion == "neutral" || super::params(emotion) != super::NEUTRAL, "{style}: {emotion}");
            }
        }
    }
}

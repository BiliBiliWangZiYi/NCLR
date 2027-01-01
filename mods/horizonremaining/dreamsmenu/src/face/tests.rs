// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
use super::{*, rig::{Hat, LEFT_EYE}};

const SKIN: Color = [200, 150, 120, 255];
const HAIR: Color = [60, 40, 20, 255];
const WHITE: Color = [250, 250, 250, 255];
const BLUE: Color = [40, 60, 160, 255];
const LIPS: Color = [150, 80, 70, 255];

/// A plain face like the game's own: hair on top, eyes of a white and a blue pixel.
fn skin(hat: &[([usize; 2], Color)]) -> Vec<u8> {
    let mut out = vec![[0u8; 4]; 64 * 64];
    for y in 0..8 {
        for x in 0..8 {
            out[(8 + y) * 64 + 8 + x] = match (x, y) {
                (_, 0..2) => HAIR,
                (1 | 6, 4) => WHITE,
                (2 | 5, 4) => BLUE,
                (3 | 4, 6) => LIPS,
                _ => SKIN,
            };
        }
    }
    for &([x, y], color) in hat {
        out[(8 + y) * 64 + 40 + x] = color;
    }
    out.concat()
}

/// The drawn face's colour at a place in the skin's pixels.
fn at(shown: &[u8], x: f32, y: f32) -> Color {
    let i = ((y * SCALE as f32) as usize * DRAWN + (x * SCALE as f32) as usize) * 4;
    shown[i..i + 4].try_into().unwrap()
}

fn calm(face: &Face, blink: f32) -> Shown {
    face.draw(&emotions::params("neutral"), [0.0; 2], blink)
}

#[test]
fn a_calm_face_looks_like_the_skin() {
    let skin = skin(&[]);
    let face = Face::new(&skin, &Rig::default()).unwrap();
    let shown = calm(&face, 0.0);
    for y in 0..8 {
        for x in 0..8 {
            let i = ((8 + y) * 64 + 8 + x) * 4;
            for [dx, dy] in [[0.1, 0.1], [0.9, 0.9], [0.5, 0.5]] {
                assert_eq!(at(&shown.face, x as f32 + dx, y as f32 + dy), skin[i..i + 4], "{x} {y}");
            }
        }
    }
    assert!(shown.raised.is_none() && shown.brows.len() == 2);
}

#[test]
fn the_skin_below_has_holes_only_for_what_moves() {
    let face = Face::new(&skin(&[]), &Rig::default()).unwrap();
    let holes = (0..64).filter(|i| face.skin()[((8 + i / 8) * 64 + 8 + i % 8) * 4 + 3] == 0).count();
    assert_eq!(holes, 6);
}

#[test]
fn blinking_covers_the_eyes_with_skin() {
    let face = Face::new(&skin(&[]), &Rig::default()).unwrap();
    let shown = calm(&face, 1.0);
    for x in [1.5, 2.5, 5.5, 6.5] {
        assert_eq!(at(&shown.face, x, 4.2), SKIN);
        assert_eq!(at(&shown.face, x, 4.8), SKIN);
    }
    let most = (0..4000).map(|i| blink(SEED, i as f32 / 4.0)).fold(0.0, f32::max);
    let open = (0..4000).filter(|&i| blink(SEED, i as f32 / 4.0) == 0.0).count();
    assert!(most > 0.9 && open > 3600, "{most} {open}");
}

#[test]
fn joy_lifts_the_brows_and_widens_the_pupils() {
    let face = Face::new(&skin(&[]), &Rig::default()).unwrap();
    let mut mood = Mood::default();
    let top = |s: &Shown| s.brows[0].corners.iter().map(|c| c[1]).fold(9.0, f32::min);
    let before = mood.show(&face, "neutral", 0.0);
    let on_the_way = mood.show(&face, "joy", 0.05);
    let after = (2..40).map(|i| mood.show(&face, "joy", i as f32 * 0.05)).last().unwrap();
    assert!(top(&before) > top(&on_the_way) && top(&on_the_way) > top(&after));
    let joy = face.draw(&emotions::params("joy"), [0.0; 2], 0.0);
    assert_eq!((at(&calm(&face, 0.0).face, 1.8, 4.5), at(&joy.face, 1.8, 4.5)), (WHITE, BLUE));
}

#[test]
fn a_scream_opens_the_mouth() {
    let face = Face::new(&skin(&[]), &Rig::default()).unwrap();
    let mut mood = Mood::default();
    let shown = (0..40).map(|i| mood.show(&face, "scream", i as f32 * 0.05)).last().unwrap();
    assert_ne!(at(&shown.face, 4.0, 6.5), LIPS);
}

#[test]
fn takes_a_brow_from_the_skin_and_leaves_skin_behind() {
    let mut skin = skin(&[]);
    for x in [1, 2] {
        let i = ((8 + 3) * 64 + 8 + x) * 4;
        skin[i..i + 4].copy_from_slice(&HAIR);
    }
    let shown = calm(&Face::new(&skin, &Rig::default()).unwrap(), 0.0);
    assert_eq!(at(&shown.face, 1.5, 3.5), SKIN);
    assert_eq!(shown.brows[0].color, HAIR);
    let [low, high] = [f32::min, f32::max].map(|f| shown.brows[0].corners.iter().map(|c| c[0]).reduce(f).unwrap());
    assert_eq!((low, high), (1.0, 3.0));
    let none = Rig { brows: rig::Brows::None, ..Rig::default() };
    assert!(calm(&Face::new(&skin, &none).unwrap(), 0.0).brows.is_empty());
}

#[test]
fn eyes_on_the_hat_move_there() {
    let eyes = skin(&[([1, 4], WHITE), ([2, 4], HAIR), ([7, 0], HAIR)]);
    let face = Face::new(&eyes, &Rig::default()).unwrap();
    let hat = |x: usize, y: usize| face.skin()[((8 + y) * 64 + 40 + x) * 4 + 3];
    assert_eq!((hat(1, 4), hat(2, 4), hat(7, 0)), (0, 0, 255));
    let top = calm(&face, 0.0).raised.unwrap();
    assert_eq!((at(&top, 2.5, 4.5), at(&top, 5.5, 4.5)), (HAIR, [0; 4]));
    let hidden = Face::new(&eyes, &Rig { hat: Hat::Hide, ..Rig::default() }).unwrap();
    assert!(calm(&hidden, 0.0).raised.is_none());
    assert_eq!(hidden.skin()[(8 * 64 + 47) * 4 + 3], 0);
}

#[test]
fn draws_any_face_without_trouble() {
    let mut dice = 1u32;
    let mut roll = || {
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        dice >> 16
    };
    for _ in 0..200 {
        let noise: Vec<u8> = (0..64 * 64 * 4).map(|_| roll() as u8).collect();
        let mut rig = Rig::default();
        for zone in &mut rig.zones {
            let (x, y) = ((roll() % 8) as i32, (roll() % 8) as i32);
            *zone = Rect::new(x, y, 1 + roll() as i32 % (8 - x), 1 + roll() as i32 % (8 - y));
        }
        rig.brows = [rig::Brows::Zone, rig::Brows::Auto][roll() as usize % 2];
        let face = Face::new(&noise, &rig).unwrap();
        for emotion in ["very_sad", "mad", "scream", "resentment"] {
            Mood::default().show(&face, emotion, 1.0);
        }
    }
    assert!(Face::new(&[0; 100], &Rig::default()).is_none());
    assert_eq!(Rig::default().zones[LEFT_EYE], Rect::new(1, 4, 2, 1));
}

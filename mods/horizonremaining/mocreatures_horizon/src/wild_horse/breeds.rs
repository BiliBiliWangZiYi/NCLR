pub struct Breed {
    pub number: u8,
    pub path: &'static str,
    pub coat: u32,
    pub mane: u32,
}

impl Breed {
    pub fn health(&self) -> f64 {
        match self.number {
            1..=5 => 25.,
            6..=10 | 60..=67 => 30.,
            11..=15 | 21..=29 => 35.,
            16..=20 | 48..=59 => 40.,
            _ => 50.,
        }
    }

    pub fn ride_stats(&self) -> (f64, f64) {
        let (speed, jump) = match self.number {
            1..=5 => (0.9, 0.35),
            6..=10 => (1., 0.40),
            11..=15 => (1.1, 0.45),
            16..=20 => (1.2, 0.50),
            21..=25 => (0.8, 0.45),
            26..=29 => (1., 0.50),
            32..=39 => (1.2, 0.55),
            40..=59 => (1.3, 0.60),
            65 | 67 => (0.8, 0.40),
            _ => (1.1, 0.40),
        };
        (speed, jump)
    }

    pub fn flies(&self) -> bool {
        matches!(self.number, 21 | 25 | 28 | 32 | 39 | 40 | 48..=59)
    }

    pub fn is_horned(&self) -> bool { matches!(self.number, 24 | 27 | 36 | 45..=59) }

    pub fn is_nightmare(&self) -> bool { self.number == 38 }

    pub fn floats(&self) -> bool { matches!(self.number, 22 | 24 | 27 | 36) }

    pub fn magic(&self) -> bool { matches!(self.number, 21 | 22 | 32 | 36 | 39 | 40 | 48..=59) }

    pub fn bags(&self) -> bool { matches!(self.number, 25 | 28 | 39 | 40 | 48..=59 | 65..=67) }

    pub fn normal_food(&self) -> bool { !self.magic() && !matches!(self.number, 23..=28) }

    pub fn size(&self) -> f32 { if self.number > 64 { 0.9 } else { 1.0 } }
}

pub fn kind(id: &str) -> Option<&'static Breed> {
    let name = id.strip_prefix("mocreatures_horizon:")?;
    BREEDS.iter().find(|breed| breed.path == name)
}

pub fn by_number(number: u8) -> Option<&'static Breed> {
    BREEDS.iter().find(|breed| breed.number == number)
}

pub fn offspring(parent_a: u8, parent_b: u8, roll: i32) -> u8 {
    if parent_a == parent_b { return parent_a; }
    let (a, b) = (parent_a.min(parent_b), parent_a.max(parent_b));
    match (a, b) {
        (1..=20, 60) => return 61,
        (1..=20, 65) => return 66,
        (60, 65) => return 67,
        (1..=20, 21..) => return a,
        (36, 39) => return 50,
        (36, 40) => return 54,
        (21.., 21..) => return (roll as u8 % 5) + 1,
        _ => {},
    }
    match roll {
        0..=4 => return parent_a,
        5..=9 => return parent_b,
        _ => {},
    }
    match (a,b) {
        (1, 2) => 6,
        (1, 3) => 2,
        (1, 4) => 7,
        (1, 5) => 9,
        (1, 7) => 12,
        (1, 8) => 7,
        (1, 9) => 13,
        (1, 11) => 12,
        (1, 12) => 13,
        (1, 17) => 16,
        (2, 4) => 3,
        (2, 5) => 4,
        (2, 7) => 8,
        (2, 8) => 3,
        (2, 12) => 6,
        (2, 16) => 13,
        (2, 17) => 12,
        (3, 4) => 8,
        (3, 5) => 8,
        (3, 6) => 2,
        (3, 7) => 11,
        (3, 9) => 8,
        (3, 12) => 11,
        (3, 16) => 11,
        (3, 17) => 11,
        (4, 6) => 3,
        (4, 7) => 8,
        (4, 9) => 7,
        (4, 11) => 7,
        (4, 12) => 7,
        (4, 13) => 7,
        (4, 16) => 13,
        (4, 17) => 5,
        (5, 6) => 4,
        (5, 7) => 4,
        (5, 8) => 4,
        (5, 11) => 17,
        (5, 12) => 13,
        (5, 13) => 16,
        (5, 16) => 17,
        (6, 8) => 2,
        (6, 17) => 7,
        (7, 16) => 13,
        (8, 11) => 7,
        (8, 12) => 7,
        (8, 13) => 7,
        (8, 16) => 7,
        (8, 17) => 7,
        (9, 16) => 13,
        (11, 16) => 13,
        (11, 17) => 7,
        (12, 16) => 13,
        (13, 17) => 9,
        _ => parent_a,
    }
}

pub const BREEDS: &[Breed] = &[
    Breed { number: 1, path: "white_horse", coat: 0xe4dccb, mane: 0x777271 },
    Breed { number: 2, path: "cream_horse", coat: 0xd9bb88, mane: 0xc7a576 },
    Breed { number: 3, path: "brown_horse", coat: 0x94623d, mane: 0x452f25 },
    Breed { number: 4, path: "dark_brown_horse", coat: 0x573724, mane: 0x322924 },
    Breed { number: 5, path: "black_horse", coat: 0x302b29, mane: 0x1b191a },
    Breed { number: 6, path: "bright_cream_horse", coat: 0xeed39f, mane: 0xf3e4c1 },
    Breed { number: 7, path: "speckled_horse", coat: 0x93614a, mane: 0xe0c7a9 },
    Breed { number: 8, path: "pale_brown_horse", coat: 0xa9825e, mane: 0x62482d },
    Breed { number: 9, path: "gray_horse", coat: 0x9e9c9a, mane: 0x646464 },
    Breed { number: 11, path: "pinto_horse", coat: 0x71492f, mane: 0xece3d5 },
    Breed { number: 12, path: "bright_pinto_horse", coat: 0xad744e, mane: 0xefe4c8 },
    Breed { number: 13, path: "pale_speckled_horse", coat: 0xd4c2ad, mane: 0x7e6357 },
    Breed { number: 16, path: "spotted_horse", coat: 0xe5c9a3, mane: 0x593c29 },
    Breed { number: 17, path: "paint_horse", coat: 0xd9c4ab, mane: 0x342d2b },
    Breed { number: 21, path: "winged_ghost_horse", coat: 0xa2c4ba, mane: 0xdbe7cc },
    Breed { number: 22, path: "ghost_horse", coat: 0x9db6ae, mane: 0xe1e8ce },
    Breed { number: 23, path: "tamed_undead_horse", coat: 0x657a4b, mane: 0x343e2a },
    Breed { number: 24, path: "undead_unicorn", coat: 0x6e824e, mane: 0x4d5439 },
    Breed { number: 25, path: "undead_pegasus", coat: 0x6a7b56, mane: 0x4a543e },
    Breed { number: 26, path: "tamed_skeleton_horse", coat: 0xd5cbb2, mane: 0x5b5853 },
    Breed { number: 27, path: "skeleton_unicorn", coat: 0xe0d5c1, mane: 0x6b6256 },
    Breed { number: 28, path: "skeleton_pegasus", coat: 0xe1d8c3, mane: 0x726a59 },
    Breed { number: 32, path: "tamed_bat_horse", coat: 0x4b3b53, mane: 0x806382 },
    Breed { number: 36, path: "unicorn", coat: 0xe4d8c1, mane: 0xeadc9c },
    Breed { number: 38, path: "tamed_nightmare", coat: 0x39292b, mane: 0xb74921 },
    Breed { number: 39, path: "pegasus", coat: 0xefeadb, mane: 0xf1ddbb },
    Breed { number: 40, path: "dark_pegasus", coat: 0x44344b, mane: 0x987490 },
    Breed { number: 48, path: "yellow_fairy_horse", coat: 0xd6b853, mane: 0xf2e9a8 },
    Breed { number: 49, path: "purple_fairy_horse", coat: 0x8b5aad, mane: 0xcaa1e0 },
    Breed { number: 50, path: "white_fairy_horse", coat: 0xe9e2d5, mane: 0xfff0bb },
    Breed { number: 51, path: "blue_fairy_horse", coat: 0x5e91be, mane: 0xa6d9e6 },
    Breed { number: 52, path: "pink_fairy_horse", coat: 0xcd7399, mane: 0xffd3e6 },
    Breed { number: 53, path: "lime_fairy_horse", coat: 0x9dab55, mane: 0xc9e69a },
    Breed { number: 54, path: "black_fairy_horse", coat: 0x35303a, mane: 0x9b799c },
    Breed { number: 55, path: "red_fairy_horse", coat: 0xa44543, mane: 0xed8775 },
    Breed { number: 56, path: "dark_blue_fairy_horse", coat: 0x414c90, mane: 0x8299cd },
    Breed { number: 57, path: "cyan_fairy_horse", coat: 0x3c9297, mane: 0x9ddbd6 },
    Breed { number: 58, path: "green_fairy_horse", coat: 0x4e8959, mane: 0x9ec687 },
    Breed { number: 59, path: "orange_fairy_horse", coat: 0xd7823c, mane: 0xf4ba7d },
    Breed { number: 60, path: "zebra", coat: 0xdad5c9, mane: 0x343234 },
    Breed { number: 61, path: "zorse", coat: 0xa68555, mane: 0x483831 },
    Breed { number: 65, path: "moc_donkey", coat: 0x847368, mane: 0xb0a08d },
    Breed { number: 66, path: "mule_horse", coat: 0x675247, mane: 0x382d29 },
    Breed { number: 67, path: "zonkey", coat: 0x918676, mane: 0x46403a },
];

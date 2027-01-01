//! Lightweight 2D pixel-art mob head icon atlas (`160×160` RGBA8, 10×10 grid of `16×16` cells).
//!
//! Each icon is a crisp `8×8` Minecraft-style face drawn centered in a `10×10` slot with a
//! 1-pixel dark outline, rendered via a single `DrawContext::sprite` call with full ARGB tinting
//! (preserving cave-mode height-fade alpha). Zero 3D `draw.entity` calls per frame means no FPS
//! drops or shader stalls even with dozens of mobs on screen.

use std::sync::OnceLock;

pub const ATLAS_SIDE: u32 = 160;
pub const CELL_SIDE: u32 = 16;
const GRID_COLS: u32 = ATLAS_SIDE / CELL_SIDE; // 10

/// One `8×8` face palette definition (`'.'` = transparent).
struct MobFace {
    slot: u32,
    rows: [&'static str; 8],
    palette: &'static [(u8, [u8; 3])],
}

#[inline]
const fn rgb(hex: u32) -> [u8; 3] {
    [
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    ]
}

const FACES: &[MobFace] = &[
    // 0: Steve / Player fallback
    MobFace {
        slot: 0,
        rows: [
            "HHHHHHHH", "HHHHHHHH", "HSSSSSSH", "SSSSSSSS", "SWBSSWBS", "SSSMMSSS", "SSBBBBSS",
            "SSMMMMSS",
        ],
        palette: &[
            (b'H', rgb(0x3B2514)),
            (b'S', rgb(0xC69372)),
            (b'W', rgb(0xFFFFFF)),
            (b'B', rgb(0x493B9E)),
            (b'M', rgb(0x8E563B)),
        ],
    },
    // 1: Zombie
    MobFace {
        slot: 1,
        rows: [
            "GGGGGGGG", "GGgGGgGG", "GgGGGGgG", "GGGGGGGG", "GBBGGGBB", "GGgDDgGG", "GGgMMgGG",
            "GgGGGGgG",
        ],
        palette: &[
            (b'G', rgb(0x4F7D43)),
            (b'g', rgb(0x3E6434)),
            (b'B', rgb(0x141414)),
            (b'D', rgb(0x314F29)),
            (b'M', rgb(0x2A3F24)),
        ],
    },
    // 2: Husk
    MobFace {
        slot: 2,
        rows: [
            "GGGGGGGG", "GGgGGgGG", "GgGGGGgG", "GGGGGGGG", "GBBGGGBB", "GGgDDgGG", "GGgMMgGG",
            "GgGGGGgG",
        ],
        palette: &[
            (b'G', rgb(0x9E8D63)),
            (b'g', rgb(0x7C6B47)),
            (b'B', rgb(0x1D1910)),
            (b'D', rgb(0x685838)),
            (b'M', rgb(0x52452B)),
        ],
    },
    // 3: Drowned
    MobFace {
        slot: 3,
        rows: [
            "GGGGGGGG", "GGgGGgGG", "GgGGGGgG", "GCCCCCCg", "GBBGGGBB", "GGgCCgGG", "GGgDDgGG",
            "GgGGGGgG",
        ],
        palette: &[
            (b'G', rgb(0x4D8070)),
            (b'g', rgb(0x365C50)),
            (b'C', rgb(0x72E4C8)),
            (b'B', rgb(0x0E1B18)),
            (b'D', rgb(0x28453C)),
        ],
    },
    // 4: Skeleton
    MobFace {
        slot: 4,
        rows: [
            "WWWWWWWW", "WWwWWwWW", "WWWWWWWW", "WwWWWWwW", "WBBWWBBW", "WWWBBWWW", "WBBBBBBW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0xC8C8C8)),
            (b'w', rgb(0xA6A6A6)),
            (b'B', rgb(0x2B2B2B)),
        ],
    },
    // 5: Wither Skeleton
    MobFace {
        slot: 5,
        rows: [
            "WWWWWWWW", "WWwWWwWW", "WWWWWWWW", "WwWWWWwW", "WBBWWBBW", "WWWBBWWW", "WBBBBBBW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0x434343)),
            (b'w', rgb(0x313131)),
            (b'B', rgb(0x141414)),
        ],
    },
    // 6: Stray
    MobFace {
        slot: 6,
        rows: [
            "CCCCCCCC", "CCcCCcCC", "WWWWWWWW", "WwWWWWwW", "WBBWWBBW", "WWWBBWWW", "WBBBBBBW",
            "CCCCCCCC",
        ],
        palette: &[
            (b'C', rgb(0x5B6F7A)),
            (b'c', rgb(0x445660)),
            (b'W', rgb(0xBDD2DC)),
            (b'w', rgb(0x95AEBB)),
            (b'B', rgb(0x1B262C)),
        ],
    },
    // 7: Creeper
    MobFace {
        slot: 7,
        rows: [
            "GgGgGGgG", "GGgGGgGG", "GBBGGGBB", "GBBGGGBB", "GGGBBGGG", "GGBBBBGG", "GGBBBBGG",
            "GGBGGBGG",
        ],
        palette: &[
            (b'G', rgb(0x5DB34F)),
            (b'g', rgb(0x458E39)),
            (b'B', rgb(0x111811)),
        ],
    },
    // 8: Spider / Cave Spider
    MobFace {
        slot: 8,
        rows: [
            "DDDDDDDD", "DdDDDDdD", "DDDDDDDD", "DReReReD", "DRDRRDRD", "DdDDDDdD", "DDMNNMDD",
            "DDDDDDDD",
        ],
        palette: &[
            (b'D', rgb(0x342B27)),
            (b'd', rgb(0x221C19)),
            (b'R', rgb(0xE01B1B)),
            (b'e', rgb(0x7A0C0C)),
            (b'M', rgb(0x554740)),
            (b'N', rgb(0x111111)),
        ],
    },
    // 9: Cave Spider
    MobFace {
        slot: 9,
        rows: [
            "DDDDDDDD", "DdDDDDdD", "DDDDDDDD", "DReReReD", "DRDRRDRD", "DdDDDDdD", "DDMNNMDD",
            "DDDDDDDD",
        ],
        palette: &[
            (b'D', rgb(0x1A3D3E)),
            (b'd', rgb(0x102829)),
            (b'R', rgb(0xE01B1B)),
            (b'e', rgb(0x7A0C0C)),
            (b'M', rgb(0x2F5F60)),
            (b'N', rgb(0x0D1617)),
        ],
    },
    // 10: Enderman
    MobFace {
        slot: 10,
        rows: [
            "BBBBBBBB", "BbBBBBbB", "BBBBBBBB", "BBBBBBBB", "PMPBBPMP", "BBBBBBBB", "BbBBBBbB",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x161616)),
            (b'b', rgb(0x242424)),
            (b'P', rgb(0xCC33FF)),
            (b'M', rgb(0xF5B8FF)),
        ],
    },
    // 11: Pig
    MobFace {
        slot: 11,
        rows: [
            "PPPPPPPP", "PPpPPpPP", "PPPPPPPP", "BWPPPPWB", "PPNNNNPP", "PNnNNnNP", "PPNNNNPP",
            "PPPPPPPP",
        ],
        palette: &[
            (b'P', rgb(0xF0A5A2)),
            (b'p', rgb(0xDF8E8B)),
            (b'N', rgb(0xD87A7A)),
            (b'n', rgb(0x8C4343)),
            (b'B', rgb(0x181818)),
            (b'W', rgb(0xFFFFFF)),
        ],
    },
    // 12: Cow
    MobFace {
        slot: 12,
        rows: [
            "HWWBBWWH", "BBBBBWWB", "BBBBBBBB", "BWBBBBWB", "BBBBWWBB", "BMmmmmmB", "BMnMMnMB",
            "BMMMMMMB",
        ],
        palette: &[
            (b'B', rgb(0x4A3A2E)),
            (b'W', rgb(0xD6D2CA)),
            (b'H', rgb(0x9C948A)),
            (b'M', rgb(0xB9A99B)),
            (b'm', rgb(0x9E8E81)),
            (b'n', rgb(0x302620)),
        ],
    },
    // 13: Mooshroom
    MobFace {
        slot: 13,
        rows: [
            "HRRWWWRH", "RRRRRWRR", "RRRRRRRR", "RWRRRRWR", "RRRRWWRR", "RMmmmmmR", "RMnMMnMR",
            "RMMMMMMR",
        ],
        palette: &[
            (b'R', rgb(0x9C1F1F)),
            (b'W', rgb(0xE8E4DF)),
            (b'H', rgb(0xB2ABA4)),
            (b'M', rgb(0xC9B4AA)),
            (b'm', rgb(0xAD9488)),
            (b'n', rgb(0x331111)),
        ],
    },
    // 14: Sheep
    MobFace {
        slot: 14,
        rows: [
            "WWWWWWWW", "WwWWWWwW", "WSFFFFSW", "WFBFFBFW", "WWFFFFWW", "WWFPPFWW", "WWfPPfWW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0xEAEAEA)),
            (b'w', rgb(0xCECECE)),
            (b'S', rgb(0xD6C8BB)),
            (b'F', rgb(0xE0C6B2)),
            (b'f', rgb(0xC2A690)),
            (b'P', rgb(0xEAA4A4)),
            (b'B', rgb(0x202020)),
        ],
    },
    // 15: Chicken
    MobFace {
        slot: 15,
        rows: [
            "WWWWWWWW", "WwWWWWwW", "WWWWWWWW", "WBWWWWBW", "WWYYYYWW", "WWyyyyWW", "WWWRRWWW",
            "WWWRRWWW",
        ],
        palette: &[
            (b'W', rgb(0xF2F2F2)),
            (b'w', rgb(0xD8D8D8)),
            (b'B', rgb(0x181818)),
            (b'Y', rgb(0xE8B923)),
            (b'y', rgb(0xC69718)),
            (b'R', rgb(0xD62A2A)),
        ],
    },
    // 16: Villager
    MobFace {
        slot: 16,
        rows: [
            "SSSSSSSS", "SsSSSSsS", "SSSSSSSS", "BBBBBBBB", "SWGNNWGS", "SSSNnSSS", "SSSNnSSS",
            "SsMMMMsS",
        ],
        palette: &[
            (b'S', rgb(0xBC8A66)),
            (b's', rgb(0x9E6F4E)),
            (b'B', rgb(0x4A2E19)),
            (b'W', rgb(0xFFFFFF)),
            (b'G', rgb(0x2D8A38)),
            (b'N', rgb(0xA4704D)),
            (b'n', rgb(0x8B5A3B)),
            (b'M', rgb(0x74472D)),
        ],
    },
    // 17: Pillager / Vindicator / Evoker
    MobFace {
        slot: 17,
        rows: [
            "SSSSSSSS", "SsSSSSsS", "SSSSSSSS", "BBBBBBBB", "SWENNWES", "SSSNnSSS", "SSSNnSSS",
            "SsMMMMsS",
        ],
        palette: &[
            (b'S', rgb(0x949A99)),
            (b's', rgb(0x787E7D)),
            (b'B', rgb(0x303030)),
            (b'W', rgb(0xFFFFFF)),
            (b'E', rgb(0x385866)),
            (b'N', rgb(0x7B8180)),
            (b'n', rgb(0x636968)),
            (b'M', rgb(0x4E5352)),
        ],
    },
    // 18: Witch
    MobFace {
        slot: 18,
        rows: [
            "DDDDDDDD", "GGGGGGGG", "DDDDDDDD", "BBBBBBBB", "SWPNNWPS", "SSSNnSSS", "SSWNnSSS",
            "SsMMMMsS",
        ],
        palette: &[
            (b'D', rgb(0x2A2330)),
            (b'G', rgb(0x4E7A45)),
            (b'S', rgb(0xB48668)),
            (b's', rgb(0x966A4F)),
            (b'B', rgb(0x3D2618)),
            (b'W', rgb(0xFFFFFF)),
            (b'P', rgb(0x9C44C4)),
            (b'N', rgb(0x9E6F52)),
            (b'n', rgb(0x845940)),
            (b'M', rgb(0x694630)),
        ],
    },
    // 19: Slime
    MobFace {
        slot: 19,
        rows: [
            "GGGGGGGG", "GgGgGGgG", "GGgGGgGG", "GBBGGGBB", "GBBGGGBB", "GGGGGGGG", "GGgBBgGG",
            "GGGGGGGG",
        ],
        palette: &[
            (b'G', rgb(0x72C45B)),
            (b'g', rgb(0x52A03D)),
            (b'B', rgb(0x264A1E)),
        ],
    },
    // 20: Magma Cube
    MobFace {
        slot: 20,
        rows: [
            "DDDDDDDD", "DdDDDDdD", "DDDDDDDD", "DYYDDYYD", "DOODDOOD", "DDDDDDDD", "DDdDDdDD",
            "DDDDDDDD",
        ],
        palette: &[
            (b'D', rgb(0x3B1D14)),
            (b'd', rgb(0x240F0A)),
            (b'Y', rgb(0xFFDC3B)),
            (b'O', rgb(0xFF6A14)),
        ],
    },
    // 21: Blaze
    MobFace {
        slot: 21,
        rows: [
            "YYYYYYYY", "YyyyyyyY", "YYYYYYYY", "YOYYYYOY", "WBYYYYBW", "YYYYYYYY", "YYOOYYOO",
            "YYYYYYYY",
        ],
        palette: &[
            (b'Y', rgb(0xF5C232)),
            (b'y', rgb(0xE09C1E)),
            (b'O', rgb(0xC96612)),
            (b'W', rgb(0xFFF6C2)),
            (b'B', rgb(0x361E08)),
        ],
    },
    // 22: Ghast
    MobFace {
        slot: 22,
        rows: [
            "WWWWWWWW", "WwWWWWwW", "WWWWWWWW", "WDDWWDDW", "WCCWWCCW", "WCCDDCCW", "WCCDDCCW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0xECECEC)),
            (b'w', rgb(0xCFCFCF)),
            (b'D', rgb(0x3B3B3B)),
            (b'C', rgb(0x9BA9B2)),
        ],
    },
    // 23: Piglin
    MobFace {
        slot: 23,
        rows: [
            "PPPPPPPP", "PPpPPpPP", "PPPPPPPP", "BWPPPPWB", "PPNNNNPP", "WNnNNnNW", "PPNNNNPP",
            "PPPPPPPP",
        ],
        palette: &[
            (b'P', rgb(0xD99679)),
            (b'p', rgb(0xC07B5F)),
            (b'N', rgb(0xE4A58A)),
            (b'n', rgb(0x7A3D31)),
            (b'B', rgb(0x1E1816)),
            (b'W', rgb(0xFFF4DC)),
        ],
    },
    // 24: Zombified Piglin
    MobFace {
        slot: 24,
        rows: [
            "PPPGGGGG", "PPpGGgGG", "PPGGGGGG", "BWPGGGBB", "PPNNNNGG", "WNnNNnGG", "PPNNNNGG",
            "PPPGGGGG",
        ],
        palette: &[
            (b'P', rgb(0xD48A87)),
            (b'p', rgb(0xB86E6B)),
            (b'G', rgb(0x5B8646)),
            (b'g', rgb(0x3E5E30)),
            (b'N', rgb(0xBA726E)),
            (b'n', rgb(0x5E2E2B)),
            (b'B', rgb(0x181818)),
            (b'W', rgb(0xFFF2D6)),
        ],
    },
    // 25: Wolf
    MobFace {
        slot: 25,
        rows: [
            "WGGWWGGW", "GGGGGGGG", "GGgGGgGG", "BWGGGGWB", "GGWWWWGG", "GGWNNWGG", "GGWWWWGG",
            "GGWMMWGG",
        ],
        palette: &[
            (b'G', rgb(0xCFCBC7)),
            (b'g', rgb(0xABA6A1)),
            (b'W', rgb(0xECE9E6)),
            (b'B', rgb(0x1C1C1C)),
            (b'N', rgb(0x1E1E1E)),
            (b'M', rgb(0x6E6A66)),
        ],
    },
    // 26: Fox
    MobFace {
        slot: 26,
        rows: [
            "OOWWWWOO", "OOOOOOOO", "OoOOOOoO", "OOOOOOOO", "BWOOOOOW", "WWONNOWW", "WWONNOWW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'O', rgb(0xDC6B27)),
            (b'o', rgb(0xB8531A)),
            (b'W', rgb(0xEDE6DE)),
            (b'B', rgb(0x1E1E1E)),
            (b'N', rgb(0x2B221D)),
        ],
    },
    // 27: Cat
    MobFace {
        slot: 27,
        rows: [
            "PGGGGGPP", "GGGGGGGG", "GgGGGGgG", "GGGGGGGG", "BGPPPPGB", "GGPPPPGG", "GGPNNPGG",
            "GGGGGGGG",
        ],
        palette: &[
            (b'G', rgb(0xE0A24C)),
            (b'g', rgb(0xB87E34)),
            (b'P', rgb(0xF5E6D3)),
            (b'B', rgb(0x2A8A3C)),
            (b'N', rgb(0xE38B8B)),
        ],
    },
    // 28: Horse / Donkey / Mule
    MobFace {
        slot: 28,
        rows: [
            "HBBWWBBH", "BBBBWBBB", "BBBBBBBB", "BWBBWBBW", "BBBBBBBB", "BMMNNMMB", "BMMNNMMB",
            "BMMMMMMB",
        ],
        palette: &[
            (b'B', rgb(0x7A4B2A)),
            (b'H', rgb(0x52311A)),
            (b'W', rgb(0xE8E2DA)),
            (b'M', rgb(0xA67550)),
            (b'N', rgb(0x2B1D14)),
        ],
    },
    // 29: Iron Golem
    MobFace {
        slot: 29,
        rows: [
            "WWWWWWWW", "WwWGgWwW", "WWWWWWWW", "BBBBBBBB", "WRRNNRRW", "WWWNnWWW", "WWWNnWWW",
            "WwMMMMwW",
        ],
        palette: &[
            (b'W', rgb(0xD8D8D8)),
            (b'w', rgb(0xB8B8B8)),
            (b'G', rgb(0x5B8C41)),
            (b'g', rgb(0x456B31)),
            (b'B', rgb(0x4A4A4A)),
            (b'R', rgb(0xC92A2A)),
            (b'N', rgb(0xC4C4C4)),
            (b'n', rgb(0x9E9E9E)),
            (b'M', rgb(0x787878)),
        ],
    },
    // 30: Bee
    MobFace {
        slot: 30,
        rows: [
            "YYYYYYYY", "YyyyyyyY", "YYYYYYYY", "BBYYYYBB", "BBYYYYBB", "CYYYYYYC", "YYYYYYYY",
            "DDDDDDDD",
        ],
        palette: &[
            (b'Y', rgb(0xF0C030)),
            (b'y', rgb(0xD9A420)),
            (b'B', rgb(0x1E1E1E)),
            (b'C', rgb(0x63C5E8)),
            (b'D', rgb(0x3D2E18)),
        ],
    },
    // 31: Squid / Glow Squid
    MobFace {
        slot: 31,
        rows: [
            "BBBBBBBB", "BbBBBBbB", "BBBBBBBB", "BWBWWBWB", "BWBWWBWB", "BBBBBBBB", "BbBBBBbB",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x223B4D)),
            (b'b', rgb(0x33536B)),
            (b'W', rgb(0xD4E2EA)),
        ],
    },
    // 32: Glow Squid
    MobFace {
        slot: 32,
        rows: [
            "BBBBBBBB", "BbBBBBbB", "BBBBBBBB", "BWBWWBWB", "BWBWWBWB", "BBBBBBBB", "BbBBBBbB",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x2FA89B)),
            (b'b', rgb(0x52D9C4)),
            (b'W', rgb(0xB8FFF2)),
        ],
    },
    // 33: Salmon / Cod
    MobFace {
        slot: 33,
        rows: [
            "..BBBB..", ".BRRRRB.", "BRWRRWRB", "BRRRRRRB", "BRGGGGGB", ".BGGGGB.", "..BBBB..",
            "........",
        ],
        palette: &[
            (b'B', rgb(0x213630)),
            (b'R', rgb(0xC25B4A)),
            (b'G', rgb(0x4F7A70)),
            (b'W', rgb(0x1A1A1A)),
        ],
    },
    // 34: Warden
    MobFace {
        slot: 34,
        rows: [
            "DDDDDDDD", "DdDDDDdD", "DCCCCCCD", "DCcCCcCD", "DDDDDDDD", "DMMMMMMD", "DMMmmMMD",
            "DDDDDDDD",
        ],
        palette: &[
            (b'D', rgb(0x0E2B33)),
            (b'd', rgb(0x091D24)),
            (b'C', rgb(0x29DFEB)),
            (b'c', rgb(0x188B99)),
            (b'M', rgb(0x133842)),
            (b'm', rgb(0x9EC2BD)),
        ],
    },
    // 35: Bat
    MobFace {
        slot: 35,
        rows: [
            "D.DDDD.D", "DDdDDdDD", "DDDDDDDD", "DYDDDDYD", "DDDDDDDD", "DDNNNNDD", "DDDDDDDD",
            "........",
        ],
        palette: &[
            (b'D', rgb(0x4A3A33)),
            (b'd', rgb(0x2E231F)),
            (b'Y', rgb(0x1A1A1A)),
            (b'N', rgb(0x7A5854)),
        ],
    },
    // 36: Rabbit
    MobFace {
        slot: 36,
        rows: [
            ".P.PP.P.", ".B.BB.B.", "BBBBBBBB", "BbBBBBbB", "BWBBBBWB", "BBBPPBBB", "BBBBBBBB",
            ".BBBBBB.",
        ],
        palette: &[
            (b'B', rgb(0x9E7A56)),
            (b'b', rgb(0x7E5E40)),
            (b'P', rgb(0xE8B4B4)),
            (b'W', rgb(0x1F1F1F)),
        ],
    },
    // 37: Axolotl
    MobFace {
        slot: 37,
        rows: [
            "R.PPPP.R", "RRPPPPPP", ".PPPPPP.", "PPBPPBPP", "PPpPPpPP", "PPPMMPPP", ".PPPPPP.",
            "........",
        ],
        palette: &[
            (b'P', rgb(0xF5B5D5)),
            (b'p', rgb(0xE396BC)),
            (b'R', rgb(0xDE4B8C)),
            (b'B', rgb(0x1F1824)),
            (b'M', rgb(0xB85C84)),
        ],
    },
    // 38: Turtle
    MobFace {
        slot: 38,
        rows: [
            "GGGGGGGG", "GgGGGGgG", "GGGGGGGG", "GBGGGGBG", "GGGGGGGG", "GgGGGGgG", "GYGGGGYG",
            "YYYYYYYY",
        ],
        palette: &[
            (b'G', rgb(0x459A42)),
            (b'g', rgb(0x31732E)),
            (b'B', rgb(0x1A1A1A)),
            (b'Y', rgb(0xA69C5E)),
        ],
    },
    // 39: Dolphin
    MobFace {
        slot: 39,
        rows: [
            ".BBBBBB.", "BBBBBBBB", "BbBBBBbB", "BWBBBBWB", "BBBBBBBB", "BWWWWWWB", ".WWWWWW.",
            "........",
        ],
        palette: &[
            (b'B', rgb(0x788DA3)),
            (b'b', rgb(0x5E7287)),
            (b'W', rgb(0xCFDCE6)),
        ],
    },
    // 40: Panda
    MobFace {
        slot: 40,
        rows: [
            "DWWWWWWd", "WWWWWWWW", "WDDWWDDW", "WDWDDWDW", "WWWDDWWW", "WWDDDDWW", "WWWWWWWW",
            "WwWWWWwW",
        ],
        palette: &[
            (b'W', rgb(0xEBEBEB)),
            (b'w', rgb(0xC8C8C8)),
            (b'D', rgb(0x232323)),
            (b'd', rgb(0x3A3A3A)),
        ],
    },
    // 41: Polar Bear
    MobFace {
        slot: 41,
        rows: [
            "wWWWWWWw", "WWWWWWWW", "WwWWWWwW", "WBWWWWBW", "WWWWWWWW", "WWWBBWWW", "WWwBBwWW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0xEFEFEF)),
            (b'w', rgb(0xC9CFD4)),
            (b'B', rgb(0x222222)),
        ],
    },
    // 42: Goat
    MobFace {
        slot: 42,
        rows: [
            "H.WWWW.H", "HWWWWWWd", "WWWWWWWW", "WBWWWWBW", "WwWWWWwW", "WWDDDDWW", "WWWWWWWW",
            "..WWWW..",
        ],
        palette: &[
            (b'W', rgb(0xDFDCD5)),
            (b'w', rgb(0xBDB8AE)),
            (b'H', rgb(0x5C5349)),
            (b'd', rgb(0x5C5349)),
            (b'B', rgb(0x2B241E)),
            (b'D', rgb(0x9E978C)),
        ],
    },
    // 43: Frog
    MobFace {
        slot: 43,
        rows: [
            ".BB..BB.", "BWB..BWB", "OOOOOOOO", "OoOOOOoO", "OOOOOOOO", "OYYYYYYO", "OYYYYYYO",
            ".YYYYYY.",
        ],
        palette: &[
            (b'O', rgb(0xC78A47)),
            (b'o', rgb(0xA66E32)),
            (b'Y', rgb(0xE8CF96)),
            (b'B', rgb(0x241B14)),
            (b'W', rgb(0xF5D98E)),
        ],
    },
    // 44: Allay
    MobFace {
        slot: 44,
        rows: [
            "CCCCCCCC", "CcCCCCcC", "CCCCCCCC", "CWWCCWWC", "CWWCCWWC", "CCCCCCCC", "CcCCCCcC",
            "CCCCCCCC",
        ],
        palette: &[
            (b'C', rgb(0x47CBE8)),
            (b'c', rgb(0x2A9EC2)),
            (b'W', rgb(0xD8FFFF)),
        ],
    },
    // 45: Camel
    MobFace {
        slot: 45,
        rows: [
            "T.TTTT.T", "TTTTTTTT", "TtTTTTtT", "TBTTTTBT", "TTTTTTTT", "TTDDDDTT", "TTdDDdTT",
            "TTTTTTTT",
        ],
        palette: &[
            (b'T', rgb(0xCFA05B)),
            (b't', rgb(0xB38340)),
            (b'B', rgb(0x211910)),
            (b'D', rgb(0x8C622B)),
            (b'd', rgb(0x6E4B1E)),
        ],
    },
    // 46: Sniffer
    MobFace {
        slot: 46,
        rows: [
            "GGGGGGGG", "RRRRRRRR", "RrRRRRrR", "RBYYYYBR", "RRYYYYRR", "RYYYYYYR", "RYYyyYYR",
            "RRRRRRRR",
        ],
        palette: &[
            (b'G', rgb(0x4E7D4A)),
            (b'R', rgb(0x8F352E)),
            (b'r', rgb(0x6E241E)),
            (b'Y', rgb(0xD9B95B)),
            (b'y', rgb(0xB3933E)),
            (b'B', rgb(0x1D1A18)),
        ],
    },
    // 47: Armadillo
    MobFace {
        slot: 47,
        rows: [
            "B.BBBB.B", "BBBBBBBB", "BbBBBBbB", "BWBBBBWB", "BBBBBBBB", "BPPPPPPB", ".PPPPPP.",
            "........",
        ],
        palette: &[
            (b'B', rgb(0x9E7B6A)),
            (b'b', rgb(0x7D5E4F)),
            (b'P', rgb(0xC29D8C)),
            (b'W', rgb(0x1D1715)),
        ],
    },
    // 48: Breeze
    MobFace {
        slot: 48,
        rows: [
            "CCCCCCCC", "CWWWWWWC", "CCCCCCCC", "BBCCCCBB", "BWCCCCWB", "CCCCCCCC", "CcCCCCcC",
            "CCCCCCCC",
        ],
        palette: &[
            (b'C', rgb(0xA4B5DE)),
            (b'c', rgb(0x7C90C2)),
            (b'W', rgb(0xE6ECFF)),
            (b'B', rgb(0x2F3B66)),
        ],
    },
    // 49: Phantom
    MobFace {
        slot: 49,
        rows: [
            "BBBBBBBB", "BbBBBBbB", "BBBBBBBB", "BGGWWGGB", "BGGWWGGB", "BBBBBBBB", "BbBBBBbB",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x3D4C8A)),
            (b'b', rgb(0x2A3566)),
            (b'G', rgb(0x5AE632)),
            (b'W', rgb(0xC6FFA8)),
        ],
    },
    // 50: Shulker
    MobFace {
        slot: 50,
        rows: [
            "PPPPPPPP", "PpPPPPpP", "YYYYYYYY", "YBYBBYBY", "YYYYYYYY", "YyYYYYyY", "PpPPPPpP",
            "PPPPPPPP",
        ],
        palette: &[
            (b'P', rgb(0x8E5A8E)),
            (b'p', rgb(0x6E416E)),
            (b'Y', rgb(0xD8D2B8)),
            (b'y', rgb(0xB8B094)),
            (b'B', rgb(0x1E1A18)),
        ],
    },
    // 51: Guardian
    MobFace {
        slot: 51,
        rows: [
            "OTTTTTOO", "TTTTTTTT", "TtWWTWtT", "TTRRWRTT", "TtWWTWtT", "TTTTTTTT", "OOTTTTOO",
            "TTTTTTTT",
        ],
        palette: &[
            (b'T', rgb(0x4D8A7D)),
            (b't', rgb(0x34665C)),
            (b'O', rgb(0xD97830)),
            (b'W', rgb(0xEFECE4)),
            (b'R', rgb(0xE03A24)),
        ],
    },
    // 52: Elder Guardian
    MobFace {
        slot: 52,
        rows: [
            "PWWWWWWP", "WWWWWWWW", "WwBBWBwW", "WWBBWBWW", "WwWWWWwW", "WWWWWWWW", "PPWWWWPP",
            "WWWWWWWW",
        ],
        palette: &[
            (b'W', rgb(0xC7C2B8)),
            (b'w', rgb(0x9E988E)),
            (b'P', rgb(0x7C6B94)),
            (b'B', rgb(0x4F78B8)),
        ],
    },
    // 53: Wither
    MobFace {
        slot: 53,
        rows: [
            "BBBBBBBB", "BbBBBBbB", "BBBBBBBB", "BWWBBWWB", "BBBBBBBB", "BbBBBBbB", "BMMMMMMB",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x2B2B2B)),
            (b'b', rgb(0x3F3F3F)),
            (b'W', rgb(0xB8F0FF)),
            (b'M', rgb(0x181818)),
        ],
    },
    // 54: Ender Dragon
    MobFace {
        slot: 54,
        rows: [
            "D.BBBB.D", "BBBBBBBB", "BbBBBBbB", "BPMPPMBB", "BBBBBBBB", "BbBBBBbB", "BBBBBBBB",
            "DDDDDDDD",
        ],
        palette: &[
            (b'B', rgb(0x1A1A1A)),
            (b'b', rgb(0x2A2A2A)),
            (b'D', rgb(0x3E3E3E)),
            (b'P', rgb(0xC83EFF)),
            (b'M', rgb(0xF0A8FF)),
        ],
    },
    // 55: Snow Golem
    MobFace {
        slot: 55,
        rows: [
            "OOOOOOOO", "OoOOOOoO", "OBBOOBBO", "OBBOOBBO", "OOOOOOOO", "OBBBBBBO", "OoBOOBoO",
            "OOOOOOOO",
        ],
        palette: &[
            (b'O', rgb(0xE07B1E)),
            (b'o', rgb(0xB85F12)),
            (b'B', rgb(0x2B1908)),
        ],
    },
    // 56: Silverfish
    MobFace {
        slot: 56,
        rows: [
            "........", ".GGGGGG.", "GgGGGGgG", "GRGGGGRG", "GGGGGGGG", ".GgGGgG.", "........",
            "........",
        ],
        palette: &[
            (b'G', rgb(0x8E8E8E)),
            (b'g', rgb(0x636363)),
            (b'R', rgb(0x1D1D1D)),
        ],
    },
    // 57: Endermite
    MobFace {
        slot: 57,
        rows: [
            "........", ".PPPPPP.", "PpPPPPpP", "PRPPPPRP", "PPPPPPPP", ".PpPPpP.", "........",
            "........",
        ],
        palette: &[
            (b'P', rgb(0x4B2B5C)),
            (b'p', rgb(0x331B40)),
            (b'R', rgb(0xD8243E)),
        ],
    },
    // 58: Zombie Villager
    MobFace {
        slot: 58,
        rows: [
            "GGgGGgGG", "GGGGGGGG", "GgWWWWgG", "GBGRRGSB", "GGGBBGGG", "GgBNNBgG", "GGBNNBGG",
            "GGGGGGGG",
        ],
        palette: &[
            (b'G', rgb(0x567B42)),
            (b'g', rgb(0x3D592E)),
            (b'W', rgb(0xFFFFFF)),
            (b'R', rgb(0xC92A2A)),
            (b'B', rgb(0x3A2E20)),
            (b'S', rgb(0x4A6B38)),
            (b'N', rgb(0x7B5A3A)),
        ],
    },
    // 59: Vex
    MobFace {
        slot: 59,
        rows: [
            "GGgGGgGG", "GGGGGGGG", "GGBGGGGB", "GBWGGWBG", "GGGGGGGG", "GgGGGGgG", "GGBBBBGG",
            "GGGGGGGG",
        ],
        palette: &[
            (b'G', rgb(0x88A0B0)),
            (b'g', rgb(0x637A8A)),
            (b'B', rgb(0x4A6070)),
            (b'W', rgb(0xE8F8FF)),
        ],
    },
    // 60: Parrot
    MobFace {
        slot: 60,
        rows: [
            "..RRRR..", ".RRRRRR.", "RRrRRrRR", "RWBRRBWR", "RRBBBBrr", "RRBBBBrr", ".RRYYRR.",
            "..YYYY..",
        ],
        palette: &[
            (b'R', rgb(0xD92828)),
            (b'r', rgb(0xA81818)),
            (b'W', rgb(0xF5F5F5)),
            (b'B', rgb(0x1C1C1C)),
            (b'Y', rgb(0xE8C838)),
        ],
    },
    // 61: Strider
    MobFace {
        slot: 61,
        rows: [
            "RRRRRRRR", "RrRRRRrR", "RRRRRRRR", "RBBrrBBR", "RrRRRRrR", "RRRRRRRR", "rWWWWWWw",
            "RrRRRRrR",
        ],
        palette: &[
            (b'R', rgb(0xA23A42)),
            (b'r', rgb(0x7A262D)),
            (b'B', rgb(0x2B1A1C)),
            (b'W', rgb(0xD8A8A8)),
            (b'w', rgb(0xB88888)),
        ],
    },
    // 62: Hoglin
    MobFace {
        slot: 62,
        rows: [
            "HHP..PHH", "PPPPPPPP", "PPpPPpPP", "PBWPPWBP", "PPPNNPPP", "WPNNNNPW", "WPPNNPPW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'P', rgb(0xC6866A)),
            (b'p', rgb(0x9C634B)),
            (b'H', rgb(0x6E4234)),
            (b'B', rgb(0x30201C)),
            (b'W', rgb(0xF0E6D2)),
            (b'N', rgb(0x8C5642)),
        ],
    },
    // 63: Zoglin
    MobFace {
        slot: 63,
        rows: [
            "GGP..PGG", "PPGGGGPP", "PPgGGgPP", "PWWRRWWP", "PPPNNPPP", "WPNNNNPW", "WPPNNPPW",
            "WWWWWWWW",
        ],
        palette: &[
            (b'P', rgb(0xB87E6B)),
            (b'G', rgb(0x5E7A48)),
            (b'g', rgb(0x465C36)),
            (b'W', rgb(0xE8DEC8)),
            (b'R', rgb(0xD9C8B8)),
            (b'N', rgb(0x7E5242)),
        ],
    },
    // 64: Ravager
    MobFace {
        slot: 64,
        rows: [
            "HGGGGGGH", "HGGggGGH", "GGBBGBBG", "GGWWGWWG", "GGGGGggg", "GGBBBBGG", "GGGGGGGG",
            "GgGGGGgG",
        ],
        palette: &[
            (b'G', rgb(0x686868)),
            (b'g', rgb(0x4C4C4C)),
            (b'H', rgb(0xD4C8A8)),
            (b'B', rgb(0x2B2B2B)),
            (b'W', rgb(0x88E0B8)),
        ],
    },
    // 65: Creaking
    MobFace {
        slot: 65,
        rows: [
            "BBBBbBBB", "BbBOOBbB", "BBOOBBBB", "BBBbbBBB", "BBBBOBbB", "BbBBOBBB", "BBbBBBbb",
            "BBBBBBBB",
        ],
        palette: &[
            (b'B', rgb(0x4A4644)),
            (b'b', rgb(0x322E2C)),
            (b'O', rgb(0xFF8C24)),
        ],
    },
];

/// Map a Minecraft entity type id to its cell index in the `128×128` icon atlas.
pub fn mob_slot(kind_id: &str) -> Option<u32> {
    let base = kind_id.strip_prefix("minecraft:").unwrap_or(kind_id);
    let slot = match base {
        "player" => 0,
        "zombie" | "giant" => 1,
        "husk" => 2,
        "drowned" => 3,
        "skeleton" | "bogged" => 4,
        "wither_skeleton" => 5,
        "stray" => 6,
        "creeper" => 7,
        "spider" => 8,
        "cave_spider" => 9,
        "enderman" => 10,
        "pig" => 11,
        "cow" => 12,
        "mooshroom" => 13,
        "sheep" => 14,
        "chicken" => 15,
        "villager" | "wandering_trader" => 16,
        "zombie_villager" => 58,
        "pillager" | "vindicator" | "evoker" | "illusioner" => 17,
        "witch" => 18,
        "slime" => 19,
        "magma_cube" => 20,
        "blaze" => 21,
        "ghast" => 22,
        "piglin" | "piglin_brute" => 23,
        "zombified_piglin" => 24,
        "wolf" => 25,
        "fox" => 26,
        "cat" | "ocelot" => 27,
        "horse" | "donkey" | "mule" | "skeleton_horse" | "zombie_horse" | "llama"
        | "trader_llama" => 28,
        "iron_golem" => 29,
        "bee" => 30,
        "squid" => 31,
        "glow_squid" => 32,
        "salmon" | "cod" | "tropical_fish" | "pufferfish" => 33,
        "warden" => 34,
        "bat" => 35,
        "rabbit" => 36,
        "axolotl" => 37,
        "turtle" => 38,
        "dolphin" => 39,
        "panda" => 40,
        "polar_bear" => 41,
        "goat" => 42,
        "frog" | "tadpole" => 43,
        "allay" => 44,
        "vex" => 59,
        "parrot" => 60,
        "strider" => 61,
        "hoglin" => 62,
        "zoglin" => 63,
        "ravager" => 64,
        "creaking" => 65,
        "camel" => 45,
        "sniffer" => 46,
        "armadillo" => 47,
        "breeze" => 48,
        "phantom" => 49,
        "shulker" => 50,
        "guardian" => 51,
        "elder_guardian" => 52,
        "wither" => 53,
        "ender_dragon" => 54,
        "snow_golem" => 55,
        "silverfish" => 56,
        "endermite" => 57,
        _ => return None,
    };
    Some(slot)
}

/// Source rectangle `[u, v, w, h]` (10×10 with 1px outline) in the `128×128` atlas for `kind_id`.
pub fn mob_icon_src(kind_id: &str) -> Option<[f32; 4]> {
    let slot = mob_slot(kind_id)?;
    let col = slot % GRID_COLS;
    let row = slot / GRID_COLS;
    Some([
        (col * CELL_SIDE + 3) as f32,
        (row * CELL_SIDE + 3) as f32,
        10.0,
        10.0,
    ])
}

/// Build (once) the `160×160` RGBA8 atlas containing every 2D mob head icon with a 1px dark outline.
pub fn mob_icons_pixels() -> &'static [u8] {
    static CELL: OnceLock<Vec<u8>> = OnceLock::new();
    CELL.get_or_init(|| {
        let mut rgba = vec![0u8; (ATLAS_SIDE * ATLAS_SIDE * 4) as usize];
        let set_px = |buf: &mut [u8], x: u32, y: u32, c: [u8; 4]| {
            if x < ATLAS_SIDE && y < ATLAS_SIDE {
                let idx = ((y * ATLAS_SIDE + x) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&c);
            }
        };
        let is_opaque = |buf: &[u8], x: u32, y: u32| -> bool {
            if x >= ATLAS_SIDE || y >= ATLAS_SIDE {
                return false;
            }
            buf[((y * ATLAS_SIDE + x) * 4 + 3) as usize] > 0
        };
        for face in FACES {
            let col = face.slot % GRID_COLS;
            let row = face.slot / GRID_COLS;
            let ox = col * CELL_SIDE + 4;
            let oy = row * CELL_SIDE + 4;
            // Draw 8x8 face pixels.
            for (dy, line) in face.rows.iter().enumerate() {
                for (dx, ch) in line.bytes().enumerate() {
                    if ch == b'.' {
                        continue;
                    }
                    if let Some(&(_, color)) = face.palette.iter().find(|(k, _)| *k == ch) {
                        set_px(
                            &mut rgba,
                            ox + dx as u32,
                            oy + dy as u32,
                            [color[0], color[1], color[2], 255],
                        );
                    }
                }
            }
            // Add crisp 1px dark outline around the 8x8 icon inside the 10x10 region (ox-1..ox+9, oy-1..oy+9).
            let mut outline_pts = Vec::new();
            for y in (oy - 1)..=(oy + 8) {
                for x in (ox - 1)..=(ox + 8) {
                    if is_opaque(&rgba, x, y) {
                        continue;
                    }
                    let adj = (x > 0 && is_opaque(&rgba, x - 1, y))
                        || is_opaque(&rgba, x + 1, y)
                        || (y > 0 && is_opaque(&rgba, x, y - 1))
                        || is_opaque(&rgba, x, y + 1);
                    if adj {
                        outline_pts.push((x, y));
                    }
                }
            }
            for (x, y) in outline_pts {
                set_px(&mut rgba, x, y, [16, 16, 16, 255]);
            }
        }
        rgba
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_atlas_has_valid_size_and_opaque_icons() {
        let px = mob_icons_pixels();
        assert_eq!(px.len(), (ATLAS_SIDE * ATLAS_SIDE * 4) as usize);
        for name in [
            "minecraft:creeper",
            "minecraft:zombie",
            "minecraft:pig",
            "minecraft:cow",
            "minecraft:sheep",
            "minecraft:villager",
            "minecraft:enderman",
        ] {
            let src = mob_icon_src(name).unwrap_or_else(|| panic!("missing icon for {name}"));
            assert_eq!(src[2], 10.0);
            assert_eq!(src[3], 10.0);
            let cx = (src[0] + 5.0) as usize;
            let cy = (src[1] + 5.0) as usize;
            assert_eq!(
                px[(cy * ATLAS_SIDE as usize + cx) * 4 + 3],
                255,
                "center transparent for {name}"
            );
        }
        assert!(mob_icon_src("unknown:foo").is_none());
    }
}

//! Small helpers shared by both mods.
use mod_api::*;
use mod_api::text::TextStyle;

pub fn lit(s: impl Into<String>) -> Text {
    Text::literal(s)
}
pub fn tr(key: &str) -> Text {
    Text::translate(key, Vec::new())
}
pub fn tr_with(key: &str, args: impl IntoIterator<Item = Text>) -> Text {
    Text::translate(key, args.into_iter().collect())
}
/// `Component.withStyle`.
pub fn styled(mut text: Text, f: impl FnOnce(&mut TextStyle)) -> Text {
    f(&mut text.style);
    text
}

pub type Pos = [i32; 3];

/// `BlockPos.asLong`.
pub fn as_long([x, y, z]: Pos) -> i64 {
    (i64::from(x) & 0x3ff_ffff) << 38 | (i64::from(z) & 0x3ff_ffff) << 12 | (i64::from(y) & 0xfff)
}
/// `BlockPos.of`.
pub fn from_long(v: i64) -> Pos {
    [(v >> 38) as i32, (v << 52 >> 52) as i32, (v << 26 >> 38) as i32]
}
/// `Vec3i.toShortString`.
pub fn short(p: Pos) -> String {
    format!("{}, {}, {}", p[0], p[1], p[2])
}

/// `ThreadLocalRandom`-like `Math.random()`.
pub fn random() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(0);
    (h.finish() >> 11) as f64 / (1u64 << 53) as f64
}

/// `Sanitizer.sanitize` and `Strings.sanitizeForPath`.
pub fn sanitize(text: &str) -> String {
    // `SharedConstants.ILLEGAL_FILE_CHARACTERS`, and `[./"]`.
    const ILLEGAL: &str = "/\n\r\t\0\u{c}`?*\\<>|\":.";
    let out: String = text.chars().map(|c| if ILLEGAL.contains(c) { '_' } else { c }).collect();
    let upper = out.to_uppercase();
    let numbered = |name: &str| {
        upper.strip_prefix(name).is_some_and(|n| n.len() == 1 && ('1'..='9').contains(&n.chars().next().unwrap_or('0')))
    };
    let reserved = ["COM", "CLOCK$", "CON", "PRN", "AUX", "NUL"].contains(&upper.as_str());
    if reserved || numbered("COM") || numbered("LPT") { format!("_{out}_") } else { out }
}

/// `Strings.magnitudeSpace`.
pub fn magnitude_space(n: u64, places: usize) -> String {
    magnitude(n, places, " ")
}
pub fn magnitude(n: u64, places: usize, space: &str) -> String {
    let mut total = n as f64;
    let mut index = None;
    while total >= 1000.0 {
        total /= 1000.0;
        index = Some(index.map_or(0, |i: usize| i + 1));
    }
    match index {
        None => format!("{n}{space}"),
        Some(i) => format!("{total:.places$}{space}{}", ["k", "M", "G", "T", "P", "E", "Z", "Y", "R", "Q"][i.min(9)]),
    }
}

/// A block's id and the value of one of its properties.
pub fn block_id(h: &dyn mod_api::Host, state: mod_api::BlockState) -> String {
    let name = h.block_state_string(state).unwrap_or_default();
    name.split('[').next().unwrap_or_default().to_owned()
}
pub fn block_property(h: &dyn mod_api::Host, state: mod_api::BlockState, key: &str) -> Option<String> {
    let name = h.block_state_string(state)?;
    let props = name.split_once('[')?.1.trim_end_matches(']').to_owned();
    props.split(',').find_map(|p| p.split_once('=').filter(|p| p.0 == key).map(|p| p.1.to_owned()))
}
/// `instanceof ChestBlock`: the only blocks with a type of single, left or right.
pub fn is_chest(h: &dyn mod_api::Host, state: mod_api::BlockState) -> bool {
    matches!(block_property(h, state, "type").as_deref(), Some("single" | "left" | "right"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_files() {
        assert_eq!(sanitize("play.example.net:25565"), "play_example_net_25565");
        assert_eq!((sanitize("con").as_str(), sanitize("COM7").as_str()), ("_con_", "_COM7_"));
        assert_eq!((magnitude_space(1_234_567, 2).as_str(), magnitude_space(12, 2).as_str()), ("1.23 M", "12 "));
    }

    #[test]
    fn positions_pack_as_in_java() {
        for p in [[0, 0, 0], [-1, -64, 1], [30_000_000, 319, -30_000_000]] {
            assert_eq!(from_long(as_long(p)), p);
        }
        assert_eq!(as_long([1, 2, 3]), (1 << 38) | (3 << 12) | 2);
    }
}

/// `Level.getGameTime` of the level the client shows.
pub fn game_time(h: &dyn ClientHost) -> i64 {
    h.client_session().client_level().and_then(|l| l.game_time(h)).unwrap_or(0)
}

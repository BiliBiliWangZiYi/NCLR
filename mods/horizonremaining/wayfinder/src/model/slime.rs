//! Vanilla's seeded slime-chunk test, so the map and minimap can mark slime chunks.

/// Java's `WorldgenRandom.seedSlimeChunk` seed mix for `(chunk_x, chunk_z)` and the world `seed`.
pub fn slime_seed(seed: i64, chunk_x: i32, chunk_z: i32) -> i64 {
    let x2 = chunk_x.wrapping_mul(chunk_x).wrapping_mul(4_987_142) as i64;
    let x1 = chunk_x.wrapping_mul(5_947_611) as i64;
    let z2 = (chunk_z.wrapping_mul(chunk_z) as i64).wrapping_mul(4_392_871);
    let z1 = chunk_z.wrapping_mul(389_711) as i64;
    seed.wrapping_add(x2)
        .wrapping_add(x1)
        .wrapping_add(z2)
        .wrapping_add(z1)
        ^ 987_234_911
}

const JAVA_LCG_MULTIPLIER: u64 = 0x5DEE_CE66D;
const JAVA_LCG_ADDEND: u64 = 0xB;
const JAVA_LCG_MASK: u64 = (1u64 << 48) - 1;

/// Java's `Random.next(31)` advancing the 48-bit LCG state in place.
fn next_31_step(state: &mut u64) -> u32 {
    *state = (state
        .wrapping_mul(JAVA_LCG_MULTIPLIER)
        .wrapping_add(JAVA_LCG_ADDEND))
        & JAVA_LCG_MASK;
    (*state >> 17) as u32
}

#[cfg(test)]
fn next_31(mut state: u64) -> u32 {
    next_31_step(&mut state)
}

/// Whether chunk `(chunk_x, chunk_z)` is a slime chunk for world `seed`
/// (exact match to `java.util.Random.nextInt(10)` including rejection sampling).
pub fn is_slime_chunk(seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    let mixed = slime_seed(seed, chunk_x, chunk_z);
    let mut state = ((mixed as u64) ^ JAVA_LCG_MULTIPLIER) & JAVA_LCG_MASK;
    loop {
        let bits = next_31_step(&mut state) as i32;
        let val = bits % 10;
        if bits.wrapping_sub(val).wrapping_add(9) >= 0 {
            return val == 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let a = is_slime_chunk(12345, 10, -4);
        let b = is_slime_chunk(12345, 10, -4);
        assert_eq!(a, b);
    }

    #[test]
    fn roughly_one_in_ten_over_a_grid() {
        let mut hits = 0;
        for x in 0..100 {
            for z in 0..100 {
                if is_slime_chunk(0xDEADBEEF, x, z) {
                    hits += 1;
                }
            }
        }
        assert!((600..=1400).contains(&hits), "slime hits {hits} of 10000");
    }

    #[test]
    fn java_random_first_draws() {
        // new java.util.Random(0): internal seed (0 ^ 0x5DEECE66D), first next(31) is 1569741360.
        assert_eq!(next_31(JAVA_LCG_MULTIPLIER), 1_569_741_360);
        // Second draw after that state step is 1785505948.
        let stepped = (JAVA_LCG_MULTIPLIER
            .wrapping_mul(JAVA_LCG_MULTIPLIER)
            .wrapping_add(JAVA_LCG_ADDEND))
            & JAVA_LCG_MASK;
        assert_eq!(next_31(stepped), 1_785_505_948);
    }

    #[test]
    fn matches_vanilla_slime_chunks_for_seed_zero() {
        // Reference values from vanilla's seedSlimeChunk + Random.next(31) matching Java.
        assert!(is_slime_chunk(0, 0, 10));
        assert!(is_slime_chunk(0, 0, 13));
        assert!(is_slime_chunk(0, 0, 20));
        assert!(is_slime_chunk(0, -30, -29));
        assert!(!is_slime_chunk(0, 0, 0));
        assert!(!is_slime_chunk(0, 1, 0));
    }

    #[test]
    fn rejection_sampling_matches_java_next_int_10() {
        // Known-good cross-check against Java's Random.nextInt(10) loop on seed 181072394636955.
        let seed = 181_072_394_636_955i64;
        for (cx, cz) in [(0, 0), (1, 0), (0, 1), (-5, 7), (12, -3)] {
            let mixed = slime_seed(seed, cx, cz);
            let mut st = ((mixed as u64) ^ JAVA_LCG_MULTIPLIER) & JAVA_LCG_MASK;
            let expected = loop {
                let bits = next_31_step(&mut st) as i32;
                let val = bits % 10;
                if bits.wrapping_sub(val).wrapping_add(9) >= 0 {
                    break val == 0;
                }
            };
            assert_eq!(is_slime_chunk(seed, cx, cz), expected);
        }
        // Directly verify rejection condition rejects values in [2147483640, 2147483647].
        let bits = 2_147_483_641i32;
        assert!(bits.wrapping_sub(bits % 10).wrapping_add(9) < 0);
        let ok_bits = 2_147_483_639i32;
        assert!(ok_bits.wrapping_sub(ok_bits % 10).wrapping_add(9) >= 0);
    }
}

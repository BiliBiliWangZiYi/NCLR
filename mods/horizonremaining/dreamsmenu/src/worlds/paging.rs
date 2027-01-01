// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Which worlds are on which page, and how big a world's planet is.
pub const PER_PAGE: usize = 7;

pub fn count(worlds: usize) -> usize {
    worlds.div_ceil(PER_PAGE).max(1)
}

/// The page so much further, if there is one.
pub fn further(page: usize, by: isize, worlds: usize) -> usize {
    page.saturating_add_signed(by).min(count(worlds) - 1)
}

pub fn page<T>(worlds: &[T], page: usize) -> &[T] {
    worlds.chunks(PER_PAGE).nth(page).unwrap_or_default()
}

/// From 0 for a new world to 1 for one played for 399 days.
pub fn size(days: i64) -> f32 {
    ((days.max(0) as f64 + 1.0).ln() / 400f64.ln()).min(1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_go_seven_to_a_page() {
        let worlds: Vec<_> = (0..15).collect();
        assert_eq!([0, 1, 7, 8, 15].map(count), [1, 1, 1, 2, 3]);
        assert_eq!(page(&worlds, 2), [14]);
        assert!(page(&worlds, 3).is_empty() && page::<i32>(&[], 0).is_empty());
        assert_eq!([further(0, -1, 15), further(1, 1, 15), further(2, 1, 15), further(5, 0, 3)], [0, 2, 2, 0]);
    }

    #[test]
    fn old_worlds_are_bigger() {
        assert_eq!([size(-5), size(0), size(399), size(90_000)], [0.0, 0.0, 1.0, 1.0]);
        assert!(size(10) < size(100));
    }
}

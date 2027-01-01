//! The title on screen, the one waiting behind it, and how opaque the first one is.
//!
//! Opacity is the state; a phase only says which way it moves, so nothing on screen can jump. A
//! title always fades all the way in and all the way out. Meeting another title ends only its
//! hold, and never before its least time on screen.
use std::collections::HashMap;

use crate::Title;
use crate::settings::Settings;

/// The pause between a dimension's title and the biome title behind it.
const AFTER_DIMENSION_TICKS: u32 = 10;
/// Fades made faster stay long enough to be seen as fades.
const MIN_FADE_TICKS: u32 = 3;
const MIN_PACE: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dimension,
    Biome,
}

/// A title to show. Places that display the same name are one place.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// None is drawn as plain text.
    pub art: Option<&'static Title>,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Gone,
    FadeIn,
    Hold,
    FadeOut,
}

#[derive(Debug, Default)]
pub struct TitleState {
    phase: Phase,
    /// The title on screen, or the last one that was.
    current: Option<Entry>,
    /// One title at most, and how long its fades are, 1 being whole. A newer arrival replaces
    /// it, so nobody is shown places left behind.
    waiting: Option<(Entry, f32)>,
    alpha: f32,
    /// Last tick's opacity, so a frame between two ticks can sit between them.
    previous: f32,
    step: f32,
    held: u32,
    /// Set when the hold should end early, to how long the fade out is then.
    cut: Option<f32>,
    pause: u32,
    clock: u64,
    /// When the last title started, and each one by name.
    last_start: Option<u64>,
    started: HashMap<String, u64>,
}

impl TitleState {
    /// A new title: at once when the screen is free, else behind the one showing.
    pub fn show(&mut self, entry: Entry, set: &Settings) {
        let pace = self.pace(set);
        if self.is_current(&entry.name) && (self.phase != Phase::Gone || self.waiting.is_some()) {
            self.return_to(&entry.name, set);
        } else if self.phase == Phase::Gone && self.pause == 0 && self.waiting.is_none() {
            self.begin(entry, pace, set);
        } else {
            // A dimension introduces the biome behind it: neither is hurried.
            let introduced = self.current_is(Kind::Dimension);
            self.waiting = Some((
                entry,
                if introduced || self.pause > 0 {
                    1.0
                } else {
                    pace
                },
            ));
            if !introduced {
                self.cut = Some(pace);
            }
        }
    }

    /// The player is back somewhere that is not announced again: nothing follows, and a title
    /// of this very place plays on.
    pub fn return_to(&mut self, name: &str, set: &Settings) {
        self.waiting = None;
        let elsewhere = self.phase != Phase::Gone && !self.is_current(name);
        self.cut = (elsewhere && set.end_when_leaving && !self.current_is(Kind::Dimension))
            .then(|| self.pace(set));
    }

    /// The player moved on, so a biome still waiting names a place already left.
    pub fn drop_waiting(&mut self, set: &Settings) {
        if self
            .waiting
            .as_ref()
            .is_some_and(|(entry, _)| entry.kind == Kind::Biome)
        {
            self.waiting = None;
            if !set.end_when_leaving {
                self.cut = None;
            }
        }
    }

    /// Whether this name's title started in the last `ticks` ticks.
    pub fn started_within(&self, name: &str, ticks: u64) -> bool {
        self.started
            .get(name)
            .is_some_and(|start| self.clock - start <= ticks)
    }

    pub fn clear(&mut self) {
        *self = Self {
            clock: self.clock,
            ..Self::default()
        };
    }

    pub fn tick(&mut self, set: &Settings) {
        self.clock += 1;
        self.previous = self.alpha;
        match self.phase {
            Phase::Gone => {
                if self.pause > 0 {
                    self.pause -= 1;
                } else if let Some((entry, pace)) = self.waiting.take() {
                    self.begin(entry, pace, set);
                }
            }
            Phase::FadeIn => {
                self.alpha += self.step;
                if self.alpha >= 1.0 {
                    self.hold();
                }
            }
            Phase::Hold => {
                self.held += 1;
                match self.cut {
                    Some(pace) if self.held >= set.min_hold.min(set.hold) => {
                        self.fade_out(pace, set);
                    }
                    _ if self.held >= set.hold => self.fade_out(1.0, set),
                    _ => {}
                }
            }
            Phase::FadeOut => {
                self.alpha -= self.step;
                if self.alpha <= 0.0 {
                    self.end();
                }
            }
        }
    }

    fn is_current(&self, name: &str) -> bool {
        self.current
            .as_ref()
            .is_some_and(|entry| entry.name == name)
    }

    fn current_is(&self, kind: Kind) -> bool {
        self.current
            .as_ref()
            .is_some_and(|entry| entry.kind == kind)
    }

    /// How much of a whole title fits since the last one started, when fades may be hurried.
    fn pace(&self, set: &Settings) -> f32 {
        match self.last_start {
            Some(start) if set.faster_fades => {
                let whole = (set.fade_in + set.hold + set.fade_out).max(1);
                ((self.clock - start) as f32 / whole as f32).clamp(MIN_PACE, 1.0)
            }
            _ => 1.0,
        }
    }

    fn begin(&mut self, entry: Entry, pace: f32, set: &Settings) {
        eprintln!("[wanderingtraveler] title: {}", entry.id);
        self.started.insert(entry.name.clone(), self.clock);
        self.last_start = Some(self.clock);
        self.current = Some(entry);
        self.waiting = None;
        self.cut = None;
        self.pause = 0;
        self.alpha = 0.0;
        self.previous = 0.0;
        match scaled(set.fade_in, pace) {
            0 => self.hold(),
            ticks => {
                self.phase = Phase::FadeIn;
                self.step = 1.0 / ticks as f32;
            }
        }
    }

    fn hold(&mut self) {
        self.alpha = 1.0;
        self.phase = Phase::Hold;
        self.held = 0;
    }

    fn fade_out(&mut self, pace: f32, set: &Settings) {
        match scaled(set.fade_out, pace) {
            0 => self.end(),
            ticks => {
                self.phase = Phase::FadeOut;
                self.step = 1.0 / ticks as f32;
            }
        }
    }

    fn end(&mut self) {
        self.phase = Phase::Gone;
        self.alpha = 0.0;
        self.previous = 0.0;
        self.cut = None;
        if self.current_is(Kind::Dimension) {
            self.pause = AFTER_DIMENSION_TICKS;
        }
    }

    /// The title to draw and its opacity `partial` of the way from the last tick to this one.
    pub fn visible(&self, partial: f32) -> Option<(&Entry, f32)> {
        let entry = self
            .current
            .as_ref()
            .filter(|_| self.phase != Phase::Gone)?;
        let alpha = self.previous + (self.alpha - self.previous) * partial.clamp(0.0, 1.0);
        Some((entry, alpha.clamp(0.0, 1.0)))
    }
}

fn scaled(ticks: u32, pace: f32) -> u32 {
    if ticks == 0 || pace >= 1.0 {
        return ticks;
    }
    ((ticks as f32 * pace).round() as u32).max(MIN_FADE_TICKS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: Kind) -> Entry {
        Entry {
            id: name.into(),
            name: name.into(),
            art: None,
            kind,
        }
    }

    /// Titles by name, under settings a test may change.
    #[derive(Default)]
    struct Display {
        titles: TitleState,
        set: Settings,
    }

    impl Display {
        fn biome(&mut self, name: &str) {
            self.titles.show(entry(name, Kind::Biome), &self.set);
        }

        fn dimension(&mut self, name: &str) {
            self.titles.show(entry(name, Kind::Dimension), &self.set);
        }

        fn now(&self) -> (String, f32) {
            self.titles
                .visible(1.0)
                .map_or((String::new(), 0.0), |(entry, alpha)| {
                    (entry.name.clone(), alpha)
                })
        }

        /// `ticks` ticks from now: what shows, and how opaque it is.
        fn play(&mut self, ticks: usize) -> Vec<(String, f32)> {
            let play = |_| {
                self.titles.tick(&self.set);
                self.now()
            };
            (0..ticks).map(play).collect()
        }
    }

    fn at(name: &str, alpha: f32) -> (String, f32) {
        (name.into(), alpha)
    }

    fn smooth(played: &[(String, f32)]) -> bool {
        played
            .windows(2)
            .all(|pair| (pair[1].1 - pair[0].1).abs() <= 0.125)
    }

    fn count(played: &[(String, f32)], name: &str, alpha: f32) -> usize {
        played.iter().filter(|p| **p == at(name, alpha)).count()
    }

    #[test]
    fn a_title_fades_in_holds_and_fades_out() {
        let mut screen = Display::default();
        screen.biome("a");
        assert_eq!(screen.now(), at("a", 0.0));
        let played = screen.play(70);
        assert!(smooth(&played));
        assert_eq!(played[3], at("a", 0.5));
        assert!(played[7..=47].iter().all(|p| *p == at("a", 1.0)));
        assert_eq!(played[55], at("a", 0.5));
        assert_eq!(played[62], at("a", 0.0625));
        assert!(played[63..].iter().all(|p| *p == at("", 0.0)));
    }

    #[test]
    fn a_frame_sits_between_its_two_ticks() {
        let mut screen = Display::default();
        screen.biome("a");
        screen.play(1);
        assert_eq!(screen.titles.visible(0.5).unwrap().1, 0.0625);
    }

    #[test]
    fn a_waiting_biome_shortens_the_hold_and_the_newest_one_wins() {
        let mut screen = Display::default();
        for name in ["a", "b", "c"] {
            screen.biome(name);
        }
        let played = screen.play(120);
        assert!(smooth(&played));
        // The tick that reaches full opacity, then the least a hold can be.
        assert_eq!(count(&played, "a", 1.0), 21);
        assert_eq!(count(&played, "a", 0.0625), 1, "the fade out is whole");
        assert!(played.iter().all(|p| p.0 != "b"));
        assert_eq!(count(&played, "c", 1.0), 41);
    }

    #[test]
    fn a_dimension_plays_whole_and_the_biome_follows_after_a_pause() {
        let mut screen = Display::default();
        screen.dimension("a");
        screen.biome("b");
        let played = screen.play(140);
        assert_eq!(count(&played, "a", 1.0), 41);
        let gone = played.iter().position(|p| p.0.is_empty()).unwrap();
        let next = played.iter().position(|p| p.0 == "b").unwrap();
        assert_eq!(next - gone, 11);
        assert_eq!(count(&played, "b", 1.0), 41);
    }

    #[test]
    fn coming_back_lets_the_title_play_on_alone() {
        let mut screen = Display::default();
        screen.biome("a");
        screen.play(4);
        screen.biome("b");
        screen.biome("a");
        assert_eq!(screen.now(), at("a", 0.5), "not restarted");
        let played = screen.play(120);
        assert_eq!(count(&played, "a", 1.0), 41);
        assert!(played.iter().all(|p| p.0 != "b"));
    }

    #[test]
    fn only_a_waiting_biome_is_dropped() {
        let mut screen = Display::default();
        screen.biome("a");
        screen.biome("b");
        screen.titles.drop_waiting(&screen.set);
        assert!(screen.play(120).iter().all(|p| p.0 != "b"));
        screen.biome("a");
        screen.dimension("b");
        screen.titles.drop_waiting(&screen.set);
        assert!(screen.play(120).iter().any(|p| p.0 == "b"));
    }

    #[test]
    fn the_times_are_the_players() {
        let mut screen = Display::default();
        (screen.set.fade_in, screen.set.hold, screen.set.fade_out) = (4, 10, 2);
        screen.biome("a");
        let played = screen.play(30);
        assert_eq!(played[1], at("a", 0.5));
        assert_eq!(count(&played, "a", 1.0), 11);
        assert_eq!(count(&played, "a", 0.5), 2);
        (screen.set.fade_in, screen.set.fade_out) = (0, 0);
        screen.biome("b");
        assert_eq!(screen.now(), at("b", 1.0));
        assert_eq!(count(&screen.play(30), "b", 1.0), 9);
    }

    #[test]
    fn fades_are_hurried_only_when_asked() {
        for (faster, in_and_out) in [(false, [8, 16]), (true, [3, 6])] {
            let mut screen = Display::default();
            screen.set.faster_fades = faster;
            screen.biome("a");
            screen.play(20);
            screen.biome("b");
            let played = screen.play(120);
            let part = |name: &str| played.iter().filter(|p| p.0 == name && p.1 < 1.0).count();
            // Each fade has one end that is not partly opaque, and b still fades out whole.
            assert_eq!(part("a"), in_and_out[1] - 1);
            assert_eq!(part("b"), in_and_out[0] + 15);
        }
    }

    #[test]
    fn leaving_for_a_place_not_announced_ends_the_title_only_when_asked() {
        for (ends, full) in [(false, 41), (true, 21)] {
            let mut screen = Display::default();
            screen.set.end_when_leaving = ends;
            screen.biome("a");
            screen.titles.return_to("b", &screen.set);
            assert_eq!(count(&screen.play(100), "a", 1.0), full);
        }
    }

    #[test]
    fn a_hurried_fade_is_still_a_fade() {
        assert_eq!(
            [(8, 1.0), (8, 0.5), (4, 0.4), (0, 0.4)].map(|(t, p)| scaled(t, p)),
            [8, 4, 3, 0]
        );
    }

    #[test]
    fn a_hold_shorter_than_the_least_one_is_cut_like_any_other() {
        let mut screen = Display::default();
        (screen.set.faster_fades, screen.set.hold) = (true, 5);
        screen.biome("a");
        screen.play(10);
        screen.biome("b");
        let played = screen.play(60);
        assert_eq!(played.iter().filter(|p| p.0 == "a" && p.1 < 1.0).count(), 5);
    }

    #[test]
    fn a_biome_behind_a_dimension_is_never_hurried() {
        let mut screen = Display::default();
        screen.set.faster_fades = true;
        screen.dimension("a");
        screen.biome("b");
        let played = screen.play(140);
        assert_eq!(
            played.iter().filter(|p| p.0 == "b" && p.1 < 1.0).count(),
            8 + 15
        );
    }
}

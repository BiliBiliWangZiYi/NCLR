// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The bar and the words under a world that loads, and how the world comes into view after it.
use crate::{SCENE, config, lang::tr};
use mod_api::DrawContext;
use std::{sync::Mutex, time::Instant};

pub const TEXT: u32 = 0xFFF0_F0F0;
const JOKES: u32 = 18;
/// The bar says that loading goes on, and why it is slow, after so long without a change.
const SLOW: f32 = 15.0;
/// The game's own loading screen takes over after so long without a change.
const GIVE_UP: f32 = 90.0;
/// Frames that take so long crawl, once they have for so many seconds.
const CRAWL: f32 = 0.2;
const CRAWLS: f32 = 4.0;
/// How often the computer's memory is looked at.
const MEMORY_EVERY: f32 = 2.0;
/// Memory runs low when less than this share of it is left.
const MEMORY_LEFT: f64 = 0.06;
const TO_WHITE: f32 = 0.9;
const FROM_WHITE: f32 = 1.2;
/// How long the bar waits for the player to stand, so that the cutscene can start.
const WAIT: f32 = 12.0;

/// Whether the mod's loading screen takes the place of the game's.
pub fn wanted() -> bool {
    config::read(|c| c.enabled && c.space_menus)
}

/// What is drawn of the bar, as rectangles in ARGB and white texts.
pub struct Bar {
    pub fills: Vec<([f32; 4], u32)>,
    pub texts: [(String, [f32; 2]); 2],
}

pub fn bar([w, h]: [f32; 2], progress: f32, status: &str, width: impl Fn(&str) -> f32) -> Bar {
    let progress = progress.clamp(0.0, 1.0);
    let wide = (w / 2.0).floor().clamp(220.0, 420.0).min(w - 16.0);
    let (x, y, tall) = (((w - wide) / 2.0).floor(), h - 26.0, 9.0);
    let done = (wide * progress).round();
    let mut fills = vec![([x, y, wide, tall], 0xFF32_3232)];
    if done > 0.0 {
        fills.extend([
            ([x, y, done, tall], 0xFF40_8850),
            ([x, y, done, 2.0], 0xFF60_C870),
            ([x, y + tall - 2.0, done, 2.0], 0xFF20_5828),
        ]);
    }
    let percent = format!("{}%", (progress * 100.0).round());
    let right = x + wide - width(&percent);
    Bar { fills, texts: [(status.to_owned(), [x, y - 13.0]), (percent, [right, y - 13.0])] }
}

/// The words for the load going on: the plain ones once in four times, else one of the jokes.
struct Words {
    status: String,
    watch: Watch,
    seen: Instant,
    gave_up: bool,
}

static WORDS: Mutex<Option<Words>> = Mutex::new(None);

/// Why loading is slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slow {
    Stalled,
    Memory,
    Frames,
}

impl Slow {
    fn words(self) -> String {
        tr(match self {
            Self::Stalled => "port.loading.stalled",
            Self::Memory => "port.loading.memory",
            Self::Frames => "port.loading.frames",
        })
    }
}

/// How the load gets on.
#[derive(Default)]
struct Watch {
    percent: i32,
    /// Since the last change, since frames began to crawl, and since memory was looked at.
    still: f32,
    crawls: f32,
    looked: f32,
    low: bool,
}

impl Watch {
    /// A frame that took `dt` later.
    fn goes_on(&mut self, dt: f32, percent: i32, is_low: impl FnOnce() -> bool) {
        self.still = if self.percent == percent { self.still + dt } else { 0.0 };
        self.percent = percent;
        self.crawls = if dt >= CRAWL { self.crawls + dt } else { (self.crawls - dt * 4.0).max(0.0) }.min(CRAWLS * 1.5);
        self.looked -= dt;
        if self.looked <= 0.0 {
            (self.looked, self.low) = (MEMORY_EVERY, is_low());
        }
    }

    fn slow(&self) -> Option<Slow> {
        if self.low {
            Some(Slow::Memory)
        } else if self.crawls >= CRAWLS {
            Some(Slow::Frames)
        } else {
            (self.still > SLOW).then_some(Slow::Stalled)
        }
    }
}

/// What the loading screen says at a frame, and the reason and its age if loading is slow.
pub struct Told {
    pub status: String,
    pub slow: Option<(String, f32)>,
}

/// Follows the load for a frame. None once the game's own screen is to take over.
pub fn follow(progress: f32) -> Option<Told> {
    let mut words = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    let percent = (progress * 100.0) as i32;
    let words = words.get_or_insert_with(|| Words {
        status: pick(chance()),
        watch: Watch { percent, looked: MEMORY_EVERY, ..Watch::default() },
        seen: Instant::now(),
        gave_up: false,
    });
    let dt = std::mem::replace(&mut words.seen, Instant::now()).elapsed().as_secs_f32();
    // The game may have shown another screen in between.
    words.watch.goes_on(dt.min(1.0), percent, memory_is_low);
    words.gave_up |= words.watch.still > GIVE_UP;
    if words.gave_up {
        return None;
    }
    let slow = words.watch.slow().map(Slow::words);
    let status = if slow.is_some() { tr("space.loading_slow") } else { words.status.clone() };
    Some(Told { status, slow: slow.map(|why| (why, words.seen.duration_since(*start()).as_secs_f32())) })
}

/// The moving cubes' clock.
fn start() -> &'static Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now)
}

/// Whether the game's own loading screen has taken over for the load going on.
pub fn gave_up() -> bool {
    WORDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|w| w.gave_up)
}

/// Nothing loads.
pub fn idle() {
    *WORDS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether the computer has hardly any memory left, where the system tells it in a file.
fn memory_is_low() -> bool {
    std::fs::read_to_string("/proc/meminfo").is_ok_and(|text| low_in(&text))
}

fn low_in(meminfo: &str) -> bool {
    let kib = |name: &str| meminfo.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next()?.parse::<f64>().ok());
    matches!((kib("MemAvailable:"), kib("MemTotal:")), (Some(left), Some(all)) if left < all * MEMORY_LEFT)
}

/// Three small cubes that hop one after the other over the words, and why loading is slow.
/// `width` measures a text.
pub fn slow([w, h]: [f32; 2], why: &str, time: f32, width: impl Fn(&str) -> f32) -> (Vec<([f32; 4], u32)>, [f32; 2]) {
    const SIDE: f32 = 7.0;
    let y = h - 64.0;
    let left = ((w - 3.0 * SIDE - 8.0) / 2.0).floor();
    let mut fills = Vec::new();
    for i in 0..3u8 {
        let turn = (time * 0.9 - f32::from(i) * 0.16).rem_euclid(1.0);
        let up = (std::f32::consts::PI * (turn / 0.45).min(1.0)).sin() * 7.0;
        let (x, y) = (left + f32::from(i) * (SIDE + 4.0), (y - up).round());
        fills.extend([
            ([x, y, SIDE, SIDE], 0xFF40_8850),
            ([x, y, SIDE, 2.0], 0xFF60_C870),
            ([x, y + SIDE - 2.0, SIDE, 2.0], 0xFF20_5828),
        ]);
    }
    (fills, [((w - width(why)) / 2.0).floor().max(4.0), h - 52.0])
}

fn chance() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_micros())
}

fn pick(any: u32) -> String {
    if any % 4 == 0 { tr("space.building") } else { tr(&format!("port.loading.{}", any / 4 % JOKES + 1)) }
}

/// How the world comes into view.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// The loading screen's last picture stays.
    Loader,
    ToWhite,
    FromWhite,
}

static ENTRY: Mutex<Option<(Phase, Instant, Instant)>> = Mutex::new(None);

/// The world has loaded, and its first frame comes.
pub fn joined() {
    let now = Instant::now();
    *WORDS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ENTRY.lock().unwrap_or_else(|e| e.into_inner()) = Some((Phase::Loader, now, now));
}

/// The player is away: the loading screen's picture stays until they are back.
pub fn wait() {
    if let Some((Phase::Loader, since, _)) = ENTRY.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        *since = Instant::now();
    }
}

/// Nothing is over the world any more.
pub fn left() {
    *ENTRY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether the world can't be seen yet.
pub fn covers_world() -> bool {
    ENTRY.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(phase, ..)| phase != Phase::FromWhite)
}

/// Draws what is over the world, `scene` being the picture's size. `expects` tells whether a
/// cutscene is still to start, `plays` whether it has: it goes on from white by itself.
pub fn draw(out: &mut dyn DrawContext, scene: [u32; 2], expects: bool, plays: bool) {
    let mut entry = ENTRY.lock().unwrap_or_else(|e| e.into_inner());
    let Some((phase, since, joined)) = *entry else { return };
    let [w, h] = out.size();
    let t = since.elapsed().as_secs_f32();
    if phase != Phase::FromWhite {
        let drift = 1.0 - (-joined.elapsed().as_secs_f32() / 8.0 * 2.5).exp();
        draw_loader(out, scene, 1.0 + 0.07 * drift);
    }
    let (white, next) = match phase {
        Phase::Loader => (0.0, (plays || !expects || t >= WAIT).then_some(Some(Phase::ToWhite))),
        Phase::ToWhite => (smooth(t / TO_WHITE), (t >= TO_WHITE).then_some((!plays).then_some(Phase::FromWhite))),
        Phase::FromWhite => (1.0 - smooth(t / FROM_WHITE), (t >= FROM_WHITE).then_some(None)),
    };
    if white > 0.002 {
        out.fill([0.0, 0.0, w, h], ((white * 255.0) as u32) << 24 | 0xFF_FFFF);
    }
    if let Some(next) = next {
        *entry = next.map(|phase| (phase, Instant::now(), joined));
    }
}

fn draw_loader(out: &mut dyn DrawContext, [across, down]: [u32; 2], scale: f32) {
    let [w, h] = out.size();
    out.fill([0.0, 0.0, w, h], 0xFF07_0A14);
    let (sw, sh) = (w * scale, h * scale);
    out.sprite(SCENE, [0.0, 0.0, across as f32, down as f32], [(w - sw) / 2.0, (h - sh) / 2.0, sw, sh], None);
    draw_bar(out, 1.0, &tr("space.entering"));
}

pub fn draw_bar(out: &mut dyn DrawContext, progress: f32, words: &str) {
    let bar = bar(out.size(), progress, words, |text| out.text_width(text));
    for (rect, argb) in bar.fills {
        out.fill(rect, argb);
    }
    for (text, at) in bar.texts {
        out.text(&text, at, TEXT, true);
    }
}

/// 0 below 0, 1 above 1, and a soft curve between.
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_is_in_the_middle_and_fills_up() {
        let bar = bar([640.0, 360.0], 0.5, "Loading", |text| text.len() as f32 * 6.0);
        assert_eq!(bar.fills[0].0, [160.0, 334.0, 320.0, 9.0]);
        assert_eq!(bar.fills[1].0, [160.0, 334.0, 160.0, 9.0]);
        assert_eq!(bar.texts[1], ("50%".to_owned(), [462.0, 321.0]));
    }

    #[test]
    fn an_empty_bar_has_nothing_in_it_and_fits_a_small_window() {
        let bar = bar([200.0, 120.0], 0.0, "", |_| 0.0);
        assert_eq!(bar.fills.len(), 1);
        assert_eq!(bar.fills[0].0[2], 184.0);
    }

    fn after(seconds: u32, dt: f32, mut percent: impl FnMut(f32) -> i32, low: bool) -> Watch {
        let mut watch = Watch::default();
        (0..(seconds as f32 / dt) as u32).for_each(|i| watch.goes_on(dt, percent(i as f32 * dt), || low));
        watch
    }

    #[test]
    fn a_load_that_stands_still_says_so() {
        assert_eq!(after(10, 0.05, |_| 40, false).slow(), None);
        assert_eq!(after(20, 0.05, |_| 40, false).slow(), Some(Slow::Stalled));
        assert!(after(80, 0.05, |_| 40, false).still < GIVE_UP);
        assert!(after(95, 0.05, |_| 40, false).still > GIVE_UP);
        assert!(after(200, 0.05, |t| (t / 10.0) as i32, false).still < SLOW);
    }

    #[test]
    fn low_memory_and_crawling_frames_are_told_at_once() {
        assert_eq!(after(5, 0.05, |t| t as i32, true).slow(), Some(Slow::Memory));
        assert_eq!(after(6, 0.5, |t| t as i32, false).slow(), Some(Slow::Frames));
        let mut watch = after(6, 0.5, |t| t as i32, false);
        // One long frame is nothing.
        (0..40).for_each(|i| watch.goes_on(0.05, i, || false));
        watch.goes_on(1.0, 50, || false);
        assert_eq!(watch.slow(), None);
        assert!(low_in("MemTotal: 8000 kB\nMemFree: 9 kB\nMemAvailable: 300 kB\n"));
        assert!(!low_in("MemTotal: 8000 kB\nMemAvailable: 900 kB\n") && !low_in(""));
    }

    #[test]
    fn every_joke_has_words() {
        let words = include_str!("../assets/dreamsmenu/lang/en_us.json");
        assert!((1..=JOKES).all(|i| words.contains(&format!("\"dreamsmenu.port.loading.{i}\""))));
        assert_eq!(pick(0), "dreamsmenu.space.building");
        assert_eq!(pick(4 * JOKES + 1), "dreamsmenu.port.loading.1");
    }
}

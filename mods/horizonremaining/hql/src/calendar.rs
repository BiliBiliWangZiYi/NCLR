//! SkyBlock's calendar: when each event that comes back starts, told by the clock alone.

use crate::paint::{self, Painter, Rect, overlaps};
use crate::ui::{Action, World};

/// The events to come that have their popup, or all of them when none has.
fn listed(world: &dyn World, unix: u64) -> Vec<(usize, u64)> {
    let some = coming(unix, |n| world.is(EVENTS[n].key));
    if some.is_empty() { coming(unix, |_| true) } else { some }
}
/// The next event, in a box over the inventory at `panel`, smaller where one of `taken` is near.
pub fn draw(p: &mut Painter<'_, Action>, world: &dyn World, unix: u64, panel: Rect, taken: &[Rect]) {
    let Some(&(n, left)) = listed(world, unix).first() else { return };
    let left = countdown(left, &world.say("hql.day"));
    let x = (panel[0] + (panel[2] - 170.0) / 2.0).floor();
    let whole = [x, 4.0, 170.0, 28.0];
    let small = panel[1] < 36.0 || taken.iter().any(|&t| overlaps(t, whole));
    let rect = if small { [x, 1.0, 170.0, 14.0] } else { whole };
    p.framed(rect, paint::ORANGE, if p.hover(rect) { paint::RAISED } else { paint::WINDOW });
    if small {
        p.centred(&format!("{} : {left}", EVENTS[n].name), rect, paint::WHITE);
    } else {
        p.centred(EVENTS[n].name, [x, 7.0, 170.0, 11.0], paint::ORANGE);
        p.centred(&world.say("hql.hud.auction").replace("{}", &left), [x, 18.0, 170.0, 11.0], paint::WHITE);
    }
    p.zone(rect, Action::Calendar);
}
/// What comes after it.
pub fn tip(world: &dyn World, unix: u64) -> Vec<String> {
    let day = world.say("hql.day");
    let all = listed(world, unix);
    all.iter().map(|&(n, left)| format!("§6{} §7: §f{}", EVENTS[n].name, countdown(left, &day))).collect()
}

/// When SkyBlock's first year began, and how long its day, month and year last, in seconds.
const BEGAN: u64 = 1_560_275_700;
pub const DAY: u64 = 1200;
const MONTH: u64 = 31 * DAY;
const YEAR: u64 = 12 * MONTH;

/// An event: the setting of its popup, its name, how often it comes and when in that time.
pub struct Event {
    pub key: &'static str,
    pub name: &'static str,
    every: u64,
    at: &'static [u64],
}
/// Day `day`, from 1, of month `month`, from 0: Early Spring.
const fn date(month: u64, day: u64) -> u64 {
    month * MONTH + (day - 1) * DAY
}
pub const AUCTION: usize = 0;
pub const EVENTS: [Event; 10] = [
    // Every hour at :55, and :15.
    Event { key: "pop_auction", name: "Dark Auction", every: 3 * DAY, at: &[0] },
    Event { key: "pop_jacob", name: "Jacob's Farming Contest", every: 3 * DAY, at: &[DAY] },
    Event { key: "pop_cult", name: "Cult of the Fallen Star", every: MONTH, at: &[6 * DAY, 13 * DAY, 20 * DAY, 27 * DAY] },
    Event { key: "pop_zoo", name: "Traveling Zoo", every: YEAR, at: &[date(3, 1), date(9, 1)] },
    Event { key: "pop_spooky", name: "Spooky Festival", every: YEAR, at: &[date(7, 29)] },
    Event { key: "pop_jerry", name: "Season of Jerry", every: YEAR, at: &[date(11, 24)] },
    Event { key: "pop_year", name: "New Year Celebration", every: YEAR, at: &[date(11, 29)] },
    Event { key: "pop_hoppity", name: "Hoppity's Hunt", every: YEAR, at: &[date(0, 1)] },
    Event { key: "pop_election", name: "Election Booth Opens", every: YEAR, at: &[date(5, 27)] },
    Event { key: "pop_mayor", name: "Election Over", every: YEAR, at: &[date(2, 27)] },
];
impl Event {
    /// How many seconds after `unix` it starts next, never 0.
    pub fn left(&self, unix: u64) -> u64 {
        let now = unix.saturating_sub(BEGAN) % self.every;
        let left = self.at.iter().map(|&at| match (at + self.every - now) % self.every {
            0 => self.every,
            left => left,
        });
        left.min().unwrap_or(self.every)
    }
    /// Whether it started after `from`, and by `to`.
    pub fn starts(&self, from: u64, to: u64) -> bool {
        from < to && self.left(from) <= to - from
    }
}
/// How many of SkyBlock's days went by since its first.
pub fn day(unix: u64) -> u64 {
    unix.saturating_sub(BEGAN) / DAY
}
/// When the month of SkyBlock ends.
pub fn month_ends(unix: u64) -> u64 {
    unix + MONTH - unix.saturating_sub(BEGAN) % MONTH
}
/// How far into its day it is, in seconds; six in the morning comes after 300.
pub fn clock(unix: u64) -> u64 {
    unix.saturating_sub(BEGAN) % DAY
}
/// Which mayor's year this is: it changes as each election ends.
pub fn reign(unix: u64) -> u64 {
    unix.saturating_sub(BEGAN + date(2, 27)) / YEAR
}
/// The events to come, `wanted` ones, the nearest first: which, and in how many seconds.
pub fn coming(unix: u64, wanted: impl Fn(usize) -> bool) -> Vec<(usize, u64)> {
    let mut all: Vec<_> = (0..EVENTS.len()).filter(|&n| wanted(n)).map(|n| (n, EVENTS[n].left(unix))).collect();
    all.sort_by_key(|e| e.1);
    all
}
/// "04:59", "2h 05m" or "3j 04h", `day` being the letter of a day.
pub fn countdown(seconds: u64, day: &str) -> String {
    let (minutes, hours) = (seconds / 60, seconds / 3600);
    match hours {
        0 => format!("{minutes:02}:{:02}", seconds % 60),
        1..24 => format!("{hours}h {:02}m", minutes % 60),
        _ => format!("{}{day} {:02}h", hours / 24, hours % 24),
    }
}

//! The places of the Crystal Hollows the players of HQL tell each other, by the small server of
//! `/pv`. It is told the code of the lobby and where a place is, never who found it.

use crate::hollows::{Found, PLACES};
use crate::json::Json;
use std::collections::BTreeSet;

/// The number of its questions, among those of the web.
pub const TOKEN: u64 = 77_001;
/// Between two questions, in milliseconds: until the server says, at least, and when it fails.
const WAIT: u64 = 15_000;
const LEAST: u64 = 3000;
const FAILED: u64 = 120_000;

#[derive(Default)]
pub struct Online {
    next: u64,
    /// The last question, and what the player found that it told.
    asked: u64,
    sent: Option<(String, Found)>,
    queue: Vec<(String, Found)>,
    /// What the server has already, or was told.
    known: BTreeSet<(String, usize)>,
}
fn word(which: usize) -> &'static str {
    PLACES[which].share.trim_start_matches("share_")
}
impl Online {
    /// The player found a place.
    pub fn found(&mut self, lobby: &str, found: Found) {
        if !lobby.is_empty() && self.known.insert((lobby.to_owned(), found.which)) {
            self.queue.push((lobby.to_owned(), found));
        }
    }
    /// What to ask now, if it is time.
    pub fn ask(&mut self, base: &str, lobby: &str, now: u64) -> Option<String> {
        let soon = !self.queue.is_empty() && self.next != u64::MAX && self.next.saturating_sub(now) <= WAIT && now >= self.asked + LEAST;
        if lobby.is_empty() || !lobby.bytes().all(|b| b.is_ascii_alphanumeric()) || now < self.next && !soon {
            return None;
        }
        (self.asked, self.next) = (now, now + WAIT);
        // One that got no answer goes again.
        self.queue.extend(self.sent.take());
        self.sent = (!self.queue.is_empty()).then(|| self.queue.remove(0));
        let about = self.sent.as_ref().map(|(lobby, f)| format!("{lobby}&place={}&x={}&y={}&z={}", word(f.which), f.at[0], f.at[1], f.at[2]));
        Some(format!("{base}/places?lobby={}", about.unwrap_or_else(|| lobby.to_owned())))
    }
    /// The server answered with `status`, 0 when it couldn't be reached: the lobby and its places.
    pub fn hear(&mut self, status: u16, body: &str, now: u64) -> Option<(String, Vec<Found>)> {
        let json = Json::parse(body).filter(|_| status == 200);
        let Some(json) = json.filter(|j| j.get("places").is_some()) else {
            // What it refuses would be refused again.
            if (400..500).contains(&status) && status != 429 {
                self.sent = None;
            }
            self.next = now + FAILED;
            return None;
        };
        self.sent = None;
        let wait = json.get("wait").and_then(Json::number).map_or(WAIT, |s| s.clamp(5.0, 3600.0) as u64 * 1000);
        self.next = now + wait;
        let lobby = json.get("lobby")?.text()?.to_owned();
        let read = |one: &Json| {
            let one = one.list()?;
            let name = one.first()?.text()?;
            let which = (0..PLACES.len()).find(|n| word(*n) == name)?;
            let at = |n: usize| one.get(n)?.number().map(|n| n as i32);
            Some(Found { which, at: [at(1)?, at(2)?, at(3)?] })
        };
        let all: Vec<Found> = json.get("places")?.list()?.iter().filter_map(read).collect();
        self.known.extend(all.iter().map(|f| (lobby.clone(), f.which)));
        Some((lobby, all))
    }
}
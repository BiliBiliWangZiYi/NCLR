//! Status effects by the tick they end on, so one that merely counts down has not changed.

/// Bodies count an effect down at slightly different moments; closer than this is the same end.
const SLACK: i64 = 10;
/// The end of an effect that never ends.
pub const NEVER: i64 = i64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub amplifier: i32,
    /// The soul's tick this ends on, or [`NEVER`].
    pub ends: i64,
    pub ambient: bool,
    pub visible: bool,
    pub show_icon: bool,
}

impl Effect {
    /// Whether both are the same effect, countdown aside.
    pub fn same(&self, other: &Self) -> bool {
        self.amplifier == other.amplifier && self.ends.abs_diff(other.ends) <= SLACK as u64
    }
    fn over(&self, now: i64) -> bool {
        self.ends <= now + SLACK
    }
    /// Whether vanilla's `addEffect` would let this one replace `other` outright.
    pub fn beats(&self, other: &Self) -> bool {
        self.amplifier > other.amplifier
            || self.amplifier == other.amplifier && self.ends > other.ends
    }
}

/// Effects by kind; players have a handful, so a list beats a map.
pub type Effects<K> = Vec<(K, Effect)>;

pub fn get<K: PartialEq>(effects: &Effects<K>, key: &K) -> Option<Effect> {
    effects.iter().find(|(k, _)| k == key).map(|(_, e)| *e)
}

fn set<K: PartialEq + Clone>(effects: &mut Effects<K>, key: &K, effect: Option<Effect>) {
    effects.retain(|(k, _)| k != key);
    effects.extend(effect.map(|effect| (key.clone(), effect)));
}

/// Applies a body's changes from `base` to `cur` to `shared`. Whether anything changed.
pub fn merge<K: PartialEq + Clone>(
    shared: &mut Effects<K>,
    base: &Effects<K>,
    cur: &Effects<K>,
    now: i64,
) -> bool {
    let mut changed = false;
    for (key, now_has) in cur {
        let held = get(shared, key);
        let news = match get(base, key) {
            Some(had) => !had.same(now_has),
            None => held.is_none_or(|held| now_has.beats(&held)),
        };
        if news && held.is_none_or(|held| !held.same(now_has)) {
            set(shared, key, Some(*now_has));
            changed = true;
        }
    }
    for (key, had) in base {
        // Ran out by itself: the shared one does too. Otherwise it was cured (milk, a command).
        if get(cur, key).is_none()
            && !had.over(now)
            && get(shared, key).is_some_and(|held| held.same(had))
        {
            set(shared, key, None);
            changed = true;
        }
    }
    let before = shared.len();
    shared.retain(|(_, effect)| effect.ends > now);
    changed || shared.len() != before
}

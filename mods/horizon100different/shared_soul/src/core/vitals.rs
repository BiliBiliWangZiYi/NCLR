//! Health, hunger and experience: every body's changes added up on one shared set of numbers.

/// The vital numbers of one body, or the shared ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vitals {
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    /// Experience in points, levels included.
    pub xp: i64,
}

impl Vitals {
    /// What vanilla gives a player who respawns, with `xp` points.
    pub fn fresh(xp: i64) -> Self {
        Self {
            health: 20.0,
            max_health: 20.0,
            absorption: 0.0,
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            xp,
        }
    }
}

/// Changes a body went through that must not count for everyone: the same poison, regeneration or
/// natural healing runs in every body, and only one of them stands for all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Echo {
    /// Health gained (above 0) or lost (below 0).
    pub health: f32,
    pub exhaustion: f32,
    /// A repeated hit landed: absorption it took does not count either.
    pub hit: bool,
}

/// Applies a body's changes from `base` to `cur` to `shared`. Whether anything changed.
pub fn merge(shared: &mut Vitals, base: &Vitals, cur: &Vitals, echo: Echo) -> bool {
    let before = *shared;
    // Losing a health boost cuts every body's health on its own; that is not damage.
    let was = base.health.min(cur.max_health);
    let mut health = cur.health - was - echo.health;
    if cur.health >= cur.max_health {
        // Full: an echoed heal may have been cut short, but nothing was lost.
        health = health.max(0.0);
    }
    if health.abs() > 1e-3 {
        shared.health += health;
    }
    if health > 0.0 {
        shared.health = shared.health.min(cur.max_health.max(before.health));
    }
    if cur.max_health < base.max_health {
        shared.health = shared.health.min(cur.max_health);
    }

    let absorption = cur.absorption - base.absorption;
    if absorption > 0.0 || !echo.hit {
        shared.absorption = (shared.absorption + absorption).max(0.0);
    }

    let food = cur.food - base.food;
    let saturation = cur.saturation - base.saturation;
    shared.food += food;
    shared.saturation += saturation;
    shared.exhaustion += cur.exhaustion - base.exhaustion - echo.exhaustion;
    if shared.exhaustion < 0.0 {
        // Vanilla turns 4 points of exhaustion into one of saturation or food. Another body already
        // turned these same 4 points, so this body's turn is taken back.
        let turns = (-shared.exhaustion / 4.0).ceil();
        shared.exhaustion += 4.0 * turns;
        if food < 0 {
            shared.food += (turns as i32).min(-food);
        } else if saturation < 0.0 {
            shared.saturation += turns.min(-saturation);
        }
    }
    shared.food = shared.food.clamp(0, 20);
    shared.saturation = shared.saturation.clamp(0.0, shared.food as f32);
    shared.exhaustion = shared.exhaustion.clamp(0.0, 40.0);

    shared.xp = (shared.xp + cur.xp - base.xp).max(0);
    *shared != before
}

/// Points the bar of `level` holds (`Player.getXpNeededForNextLevel`).
pub fn xp_needed(level: i64) -> i64 {
    match level {
        30.. => 112 + (level - 30) * 9,
        15.. => 37 + (level - 15) * 5,
        _ => 7 + level * 2,
    }
}

/// Points it takes to reach `level` from nothing.
pub fn xp_of_level(level: i64) -> i64 {
    match level {
        32.. => (9 * level * level - 325 * level) / 2 + 2220,
        17.. => (5 * level * level - 81 * level) / 2 + 360,
        _ => level * level + 6 * level,
    }
}

/// The points of a level and the share of its bar that is full.
pub fn xp_points(level: i32, progress: f32) -> i64 {
    let level = i64::from(level.max(0));
    let bar = xp_needed(level);
    let points = (f64::from(progress) * bar as f64).round() as i64;
    xp_of_level(level) + points.clamp(0, bar - 1)
}

/// The level of `points`, and the points into its bar.
pub fn xp_level(points: i64) -> (i32, i32) {
    let points = points.max(0);
    let (mut low, mut high) = (0i64, 1_000_000i64);
    while low < high {
        let middle = (low + high + 1) / 2;
        if xp_of_level(middle) <= points {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let into = (points - xp_of_level(low)).min(xp_needed(low) - 1);
    (low as i32, into as i32)
}

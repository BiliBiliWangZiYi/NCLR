//! Decisions are staggered, pathfinding and collision remain the mob's own.
//! The selector locks keep the template's taming, pack retaliation and hunting
//! goals from overriding a retreat or giving herbivores a wolf attack.
use super::*;
mod calls;
mod crocodile;
mod mind;
mod movement;
mod sense;
use mind::{Action, Mind, Scene};

type Point = [f64; 3];
const THINK_INTERVAL: i64 = 5;
pub struct Wild(pub Species);
pub struct Wary;
struct Control(GoalFlags);
impl Goal for Control {
    fn flags(&self) -> GoalFlags {
        self.0
    }
    fn can_use(&mut self, _: &mut GoalContext) -> bool {
        true
    }
}
#[mod_api::horizon_part]
impl EntityPart for Wild {
    fn register_goals(&self, g: &mut GoalRegistrar) {
        g.add_goal(0, Control(GoalFlags::MOVE.union(GoalFlags::LOOK)));
        g.add_target_goal(0, Control(GoalFlags::TARGET));
    }
    fn general_entity_tick(&self, h: &mut dyn ServerHost, e: &mut GeneralEntityTickEvent) {
        let _ = think(h, e.entity, self.0);
    }
}
#[mod_api::horizon_part]
impl EntityPart for Wary {
    fn register_goals(&self, g: &mut GoalRegistrar) {
        g.add_goal(
            1,
            Flight {
                escape: None,
                ticks: 0,
            },
        );
    }
}
struct Flight {
    escape: Option<Point>,
    ticks: u8,
}
impl Goal for Flight {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn can_use(&mut self, c: &mut GoalContext) -> bool {
        let h = c.host();
        let a = c.mob().entity();
        self.escape = a.level(h).and_then(|l| {
            let pos = a.position(h)?;
            let (p, target, d) = nearest(h, l, pos)?;
            if d > if p.entity().is_shift_key_down(h) == Some(true) {
                3.
            } else {
                8.
            } {
                return None;
            }
            Some(offset(pos, target, 8.))
        });
        self.escape.is_some()
    }
    fn start(&mut self, c: &mut GoalContext) {
        self.ticks = 12;
        if let Some(at) = self.escape {
            c.move_to(at, 1.55);
        }
    }
    fn can_continue(&mut self, _: &mut GoalContext) -> bool {
        self.ticks > 0
    }
    fn tick(&mut self, _: &mut GoalContext) {
        self.ticks = self.ticks.saturating_sub(1);
    }
}
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}
fn offset(mut pos: Point, from: Point, n: f64) -> Point {
    let dx = pos[0] - from[0];
    let dz = pos[2] - from[2];
    let d = dx.hypot(dz);
    if d < 0.01 {
        pos[0] += n;
    } else {
        pos[0] += n * dx / d;
        pos[2] += n * dz / d;
    }
    pos
}
fn players(h: &dyn Host, l: LevelRef, pos: Point) -> impl Iterator<Item = (PlayerRef, Point, f64)> {
    l.online_players(h)
        .unwrap_or_default()
        .into_iter()
        .filter_map(move |p| {
            if p.is_creative(h)? || p.is_spectator(h)? || !p.entity().is_alive(h)? {
                return None;
            }
            let at = p.entity().position(h)?;
            Some((p, at, distance(pos, at)))
        })
}
fn nearest(h: &dyn Host, l: LevelRef, pos: Point) -> Option<(PlayerRef, Point, f64)> {
    players(h, l, pos).min_by(|a, b| a.2.total_cmp(&b.2))
}
fn radius(stage: &str, angry: bool) -> f64 {
    match stage {
        "roaring" => 14.,
        "coals" => 11.,
        "small" if !angry => 3.,
        _ => 0.,
    }
}
fn fire(
    h: &dyn Host,
    l: LevelRef,
    pos: Point,
    target: Point,
    angry: bool,
    submerged: bool,
) -> Option<(Point, f64)> {
    let at = pos.map(|x| x.floor() as i32);
    l.block_entities(h, at.map(|x| x - 17), at.map(|x| x + 18))?
        .into_iter()
        .filter(|b| b.id == "civilization:hearth")
        .filter_map(|b| {
            let state = l.block_state(h, b.pos)?;
            let r = radius(state.property(&h.block_states(), "stage").ok()??, angry);
            let r = if submerged { r * 0.3 } else { r };
            if r == 0. {
                return None;
            }
            let center = b.pos.map(|x| x as f64 + 0.5);
            let d = distance(pos, center);
            if d < r + 1.5 || (d < r + 3. && distance(target, center) < r) {
                Some((center, r - d))
            } else {
                None
            }
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

const MEMORY: AttachmentType<Mind> = AttachmentType {
    namespace: "civilization",
    name: "wildlife_mind",
    default: Mind::default,
    copy_on_death: false,
    sync: false,
    codec: None,
};

fn memory(h: &mut dyn ServerHost, a: EntityRef) -> Mind {
    MEMORY
        .get_existing(h.attachments(), Holder::Entity(a.id()))
        .ok()
        .flatten()
        .unwrap_or_default()
}

// Notify actual neighbours once, irrespective of loot rules. Seeing another
// animal flee never rebroadcasts the alarm or renews the group's fear.
fn alarm(h: &mut dyn ServerHost, a: EntityRef, kind: Species, duration: i64) -> Option<()> {
    if !matches!(kind, Wolf | Hyena | Ox | Boar) {
        return None;
    }
    let l = a.level(h)?;
    let until = l.game_time(h)? + duration;
    let pos = a.position(h)?;
    for other in l.entities_in(h, pos.map(|v| v - 14.), pos.map(|v| v + 14.))? {
        if other != a
            && other.is_alive(h) == Some(true)
            && other.kind(h).and_then(|k| animal(&k.id(h))) == Some(kind)
            && other.position(h).is_some_and(|p| distance(p, pos) <= 14.)
        {
            let mut mind = memory(h, other);
            mind.frighten(until);
            let _ = MEMORY.set(h.attachments(), Holder::Entity(other.id()), mind);
        }
    }
    Some(())
}

pub(crate) fn death(h: &mut dyn ServerHost, id: u32) {
    if let Some(a) = h.entity(id)
        && let Some(kind) = a.kind(h).and_then(|k| animal(&k.id(h)))
    {
        let _ = alarm(h, a, kind, 180);
    }
}

fn think(h: &mut dyn ServerHost, a: EntityRef, kind: Species) -> Option<()> {
    let l = a.level(h)?;
    let now = l.game_time(h)?;
    let scheduled = (now + i64::from(a.id())) % THINK_INTERVAL == 0;
    if !scheduled && !matches!(kind, Boar | Ox | Croc) {
        return None;
    }
    let before = memory(h, a);
    // A player running into a charge can pass through its entire forward
    // reach between decisions. Recheck contact, without accelerating the rush.
    if !scheduled
        && before.bank.is_none()
        && (before.action != Action::Charge || now < before.next_hit)
    {
        return None;
    }
    if !a.is_alive(h)? {
        return None;
    }
    let m = h.mob(a)?;
    if m.no_ai(h) == Some(true) || m.ai_paused(h) == Some(true) {
        return None;
    }
    if kind == Croc && a.air_supply(h).is_some_and(|n| n < 250) {
        a.set_air_supply(h, 300);
    }
    let pos = a.position(h)?;
    if let Some(bank) = before.bank {
        crocodile::climb(h, a, pos, bank);
        if !scheduled {
            return None;
        }
    }
    if !scheduled && distance(pos, h.entity(before.target?)?.position(h)?) >= movement::reach(kind)
    {
        return None;
    }
    let mut mind = before;
    mind.bank = None;
    let hp = m.living().health(h)? / m.living().max_health(h)?.max(1.);
    if mind.injury(now, hp, a.hurt_time(h).unwrap_or(0) > 0) {
        let _ = alarm(h, a, kind, 80);
    }
    let wet = kind == Croc && a.is_in_water(h) == Some(true);
    if wet && !matches!(mind.action, Action::Drag | Action::Bask) && crocodile::water(h, l, pos) {
        mind.home = Some(pos);
    }
    let Some(mut target) = sense::select(h, l, a, kind, pos, &mind, now) else {
        if mind.target.take().is_some() {
            let resting = if kind == Croc && mind.home.is_some() {
                Action::Recover
            } else {
                Action::Idle
            };
            mind.switch(resting, now);
            m.set_aggressive(h, false);
            m.stop(h);
        }
        if kind == Croc {
            crocodile::rest(h, m, pos, &mut mind, wet, now);
        }
        // Remember off-screen damage as well. A single injury must not
        // keep renewing nearby animals' alarms after the player leaves.
        if before != mind {
            let _ = MEMORY.set(h.attachments(), Holder::Entity(a.id()), mind);
        }
        return None;
    };
    let id = target.player.entity().id();
    if mind.target != Some(id) {
        if mind.action.attacking() || mind.action == Action::Windup {
            mind.switch(Action::Recover, now);
        } else if mind.action != Action::Recover {
            mind.switch(Action::Idle, now);
        }
        mind.target = Some(id);
    }
    let den = if kind == Bear {
        refuge::entrance(h, a)
    } else {
        None
    };
    let s = &mut target.scene;
    s.baby = m.living().baby(h) == Some(true);
    s.night = (11000..23500).contains(&l.day_time(h)?.rem_euclid(24000));
    s.peaceful = l.difficulty(h) == Some("peaceful");
    s.cover = kind == Cat && sense::cover(h, l, pos);
    if let Some(home) = den {
        mind.home = Some(home.point(6.));
        s.guarding = distance(target.at, home.point(2.)) < 8. && s.d < 14.;
    } else if kind == Croc {
        s.water = wet;
        s.over_bank = !s.visible
            && (wet || (mind.action == Action::Chase && mind.home.is_some()))
            && crocodile::over_bank(h, l, pos, target.at);
        if !wet && let Some(home) = mind.home {
            s.inland = distance(pos, home);
        }
    }
    let dangerous = !matches!(kind, Deer | Sheep) && !s.baby;
    if scheduled && dangerous && !s.peaceful {
        calls::warn(h, l, a, kind, now, pos, s.d);
    }
    let angry =
        now < mind.hurt_until || matches!(kind, Bear | Boar | Ox) && mind.action.attacking();
    let submerged = s.water && a.is_under_water(h) == Some(true);
    let hazard = if !matches!(kind, Deer | Sheep) {
        fire(h, l, pos, target.at, angry, submerged)
            .or_else(|| (target.flame && !angry && !submerged).then_some((target.at, 1.)))
    } else {
        None
    };
    if let Some((source, depth)) = hazard {
        mind.switch(Action::Flee, now);
        m.set_aggressive(h, false);
        movement::avoid_fire(h, m, pos, target.at, den, source, depth);
    } else {
        let near = if mind.afraid(now) {
            sense::Nearby::default()
        } else {
            sense::nearby(h, l, a, pos, kind, &mut target)
        };
        movement::act(h, m, kind, pos, &target, &near, &mut mind);
    }
    if before != mind {
        let _ = MEMORY.set(h.attachments(), Holder::Entity(a.id()), mind);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_open_fire_holds_angry_predators_at_range() {
        for stage in ["unlit", "ash", "hot_ash", "banked", "stack_1"] {
            assert_eq!(radius(stage, false), 0.);
        }
        assert_eq!(radius("small", true), 0.);
        for stage in ["roaring", "coals"] {
            assert!((10.0..=14.0).contains(&radius(stage, true)));
        }
    }
}

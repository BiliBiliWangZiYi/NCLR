//! A retreat can turn into self-defence if the same player keeps closing
//! without letting the animal gain ground.
use super::*;

const PURSUIT_TICKS: i64 = 15;
const STALLED_TICKS: i64 = 10;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Pursuit {
    player: u32,
    at: Point,
    last: i64,
    since: i64,
    last_gain: i64,
    gap: f64,
    paused: bool,
}

impl Pursuit {
    fn followed(&self, pos: Point, at: Point) -> bool {
        // Measure the player's own approach to the animal's current position.
        // Being approached, jumping or passing across its path doesn't count.
        let horizontal = |a: Point, b: Point| (a[0] - b[0]).hypot(a[2] - b[2]);
        let step = horizontal(self.at, at);
        let advance = horizontal(self.at, pos) - horizontal(at, pos);
        step <= 3. && advance > 0.15 && advance > step * 0.35
    }
}

impl Mind {
    pub fn observe_pursuit(&mut self, kind: Species, s: &Scene, pos: Point, at: Point) {
        let previous = self.pursuit.take();
        let Some(player) = self.target else { return };
        if matches!(kind, Deer | Sheep)
            || s.baby
            || s.peaceful
            || !s.visible
            || s.d >= SAFE_GAP
            || self.afraid(s.now)
            || self.health.is_some_and(|hp| hp < CAUTIOUS_HP)
            || s.allies > s.pack
        {
            return;
        }

        let mut sample = Pursuit {
            player,
            at,
            last: s.now,
            since: s.now,
            last_gain: s.now,
            gap: s.d,
            paused: false,
        };
        // A daytime wolf can stop or briefly turn back as its wound wears
        // off. Only a retreat can start a new pursuit.
        let retreating = matches!(self.action, Flee | Recover);
        let turning = self.action == Chase && matches!(kind, Wolf | Hyena);
        if (retreating || turning || matches!(self.action, Idle | Shadow | Watch))
            && let Some(prev) = previous
            && prev.player == player
            && s.now - prev.last == THINK_INTERVAL
        {
            if prev.followed(pos, at) {
                sample.since = prev.since;
                if s.d < prev.gap + 1. {
                    sample.gap = prev.gap;
                    sample.last_gain = prev.last_gain;
                }
            } else if !prev.paused && distance(prev.at, at) < 0.5 {
                // Allow a single hesitant step, but never attack on that sample.
                self.pursuit = Some(Pursuit {
                    at,
                    last: s.now,
                    paused: true,
                    ..prev
                });
                return;
            } else if !retreating {
                return;
            }
        } else if !retreating {
            return;
        }
        self.pursuit = Some(sample);
    }

    pub(super) fn turn_on_pursuer(&self, kind: Species, s: &Scene) -> Option<Action> {
        let p = self.pursuit?;
        if p.paused || s.now - p.since < PURSUIT_TICKS || s.now - p.last_gain < STALLED_TICKS {
            return None;
        }
        // Stop yielding ground even if the bite cooldown hasn't finished.
        if s.now < self.next_hit {
            return Some(Watch);
        }
        Some(match kind {
            Wolf | Hyena if s.d < 8. => Counter,
            Bear if s.d < 6. => Chase,
            Boar | Ox if s.d <= charge_range(kind) => Windup,
            Cat | Croc if s.d < pounce_range(kind, s.water) => Pounce,
            _ => Watch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retreat(d: f64) -> (Mind, Scene) {
        let m = Mind {
            action: Recover,
            target: Some(1),
            health: Some(0.95),
            ..Default::default()
        };
        let s = Scene {
            d,
            visible: true,
            ..Default::default()
        };
        (m, s)
    }

    fn step(m: &mut Mind, kind: Species, s: &mut Scene, z: f64) -> Action {
        m.observe_pursuit(kind, s, [0., 0., z + s.d], [0., 0., z]);
        let action = m.decide(kind, s);
        m.switch(action, s.now);
        s.now += THINK_INTERVAL;
        action
    }

    #[test]
    fn persistent_pursuit_triggers_one_short_rush_even_by_day() {
        for kind in [Wolf, Hyena] {
            let (mut m, mut s) = retreat(5.);
            for i in 0..3 {
                assert_eq!(step(&mut m, kind, &mut s, i as f64), Recover);
            }
            assert_eq!(s.now, 15);
            assert_eq!(step(&mut m, kind, &mut s, 3.), Counter);
            assert_eq!(step(&mut m, kind, &mut s, 3.), Counter);
            let mut hit = m;
            hit.landed_hit(kind, [0.; 3], s.now);
            assert_eq!(step(&mut hit, kind, &mut s, 4.), Recover);
            s.now = m.since + 30;
            assert_eq!(step(&mut m, kind, &mut s, 4.), Recover);
        }
    }

    #[test]
    fn brief_stops_and_a_failed_defence_do_not_erase_the_players_approach() {
        let (mut m, mut s) = retreat(5.);
        m.action = Flee;
        step(&mut m, Wolf, &mut s, 0.);
        s.d = 6.;
        assert_eq!(step(&mut m, Wolf, &mut s, 1.), Idle);
        s.d = 5.;
        assert_eq!(step(&mut m, Wolf, &mut s, 1.), Flee);
        assert_eq!(step(&mut m, Wolf, &mut s, 2.), Counter);

        let (mut m, mut s) = retreat(5.);
        m.hurt_until = 50;
        // The pursuit starts just before the wound wears off.
        s.now = 35;
        for i in 0..3 {
            step(&mut m, Wolf, &mut s, i as f64);
        }
        assert_eq!(m.action, Chase);
        assert_eq!(step(&mut m, Wolf, &mut s, 3.), Counter);
    }

    #[test]
    fn turning_at_a_distance_preserves_the_charge_warning_and_lunge_range() {
        for (kind, range, action) in [
            (Boar, 7., Windup),
            (Ox, 9., Windup),
            (Croc, 2.5, Pounce),
            (Cat, 5., Pounce),
            (Bear, 5., Chase),
        ] {
            let (mut m, mut s) = retreat(11.);
            for i in 0..=8 {
                step(&mut m, kind, &mut s, i as f64);
            }
            assert_eq!(m.action, Watch, "{kind:?}");
            assert_eq!(step(&mut m, kind, &mut s, 9.), Watch);
            s.d = range;
            assert_eq!(step(&mut m, kind, &mut s, 10.), action);
            if action == Windup {
                assert_eq!(step(&mut m, kind, &mut s, 11.), Windup);
            }
        }
    }

    #[test]
    fn standing_still_crossing_the_path_and_being_left_behind_are_safe() {
        let (mut m, mut s) = retreat(6.);
        for _ in 0..=12 {
            assert_eq!(step(&mut m, Boar, &mut s, 0.), Recover);
        }
        let p = m.pursuit.unwrap();
        assert!(!p.followed([0., 0., 6.], [1., 0., 0.]));
        assert!(!p.followed([0., 0., 6.], [0., 1., 0.]));
        assert!(!p.followed([0., 0., 6.], [0., 0., 5.]));

        let (mut m, mut s) = retreat(4.);
        for i in 0..=16 {
            s.d += 0.5;
            assert_eq!(step(&mut m, Boar, &mut s, i as f64), Recover);
        }
    }

    #[test]
    fn breaking_contact_changing_players_or_genuine_danger_cancels_the_turn() {
        let (mut m, mut s) = retreat(5.);
        m.next_hit = 20;
        for i in 0..=3 {
            step(&mut m, Wolf, &mut s, i as f64);
        }
        assert_eq!(m.action, Watch);
        for case in 0..9 {
            let mut m = m;
            let mut s = Scene { ..s };
            match case {
                0 => s.visible = false,
                1 => s.now += 5,
                2 => m.target = Some(2),
                3 => m.frighten(s.now + 80),
                4 => m.health = Some(0.35),
                5 => s.allies = 1,
                6 => s.baby = true,
                7 => s.peaceful = true,
                _ => s.d = 14.,
            }
            assert!(!step(&mut m, Wolf, &mut s, 4.).attacking());
        }
        assert!(!step(&mut m, Wolf, &mut s, 3.).attacking());
    }
}

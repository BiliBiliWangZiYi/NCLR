use super::*;

pub(super) fn raw(id: &str) -> bool {
    crate::forage::MEATS.contains(&id)
}

fn weapon(id: &str) -> bool {
    hunt::SPEARS.contains(&id)
        || id == hunt::HARPOON
        || crate::tools::KNIFE_IDS.contains(&id)
        || id.ends_with("_axe")
        || id.ends_with("_sword")
        || id.ends_with("_spear")
        || matches!(
            id,
            "minecraft:bow" | "minecraft:crossbow" | "minecraft:trident"
        )
}

fn priority(kind: Species, s: &Scene, mind: &Mind, current: bool, attacker: bool) -> f64 {
    // When frightened, get away from the closest player even if a more
    // vulnerable one was the original target.
    if mind.afraid(s.now) {
        return s.d;
    }
    if current && (mind.action.attacking() || mind.action == Action::Windup) {
        return -200.;
    }
    if attacker {
        return -100.;
    }
    let mut cost = s.d + if s.visible { 0. } else { 40. };
    if matches!(kind, Wolf | Hyena | Cat) {
        cost += 5. * s.allies.min(2) as f64;
        if s.weak {
            cost -= 6.;
        }
        if s.armed {
            cost += 3.;
        }
        if kind == Hyena {
            cost -= 2. * s.meat.min(5) as f64;
        }
    }
    if current {
        cost -= 3.;
    }
    cost
}

pub(super) struct Target {
    pub player: PlayerRef,
    pub at: Point,
    pub scene: Scene,
    pub flame: bool,
}

pub(super) fn select(
    h: &dyn Host,
    l: LevelRef,
    a: EntityRef,
    kind: Species,
    pos: Point,
    mind: &Mind,
    now: i64,
) -> Option<Target> {
    let players = players(h, l, pos)
        .filter(|(_, _, d)| *d <= 50.)
        .collect::<Vec<_>>();
    let attacker = (now < mind.hurt_until)
        .then(|| LivingRef::new(a).last_attacker(h))
        .flatten();
    let mut best = None;
    let mut lowest = f64::INFINITY;
    for &(p, at, d) in &players {
        if d > 40. {
            continue;
        }
        let entity = p.entity();
        let person = LivingRef::new(entity);
        let visible = LivingRef::new(a).has_line_of_sight(h, entity) == Some(true);
        let mut s = Scene {
            now,
            d,
            visible,
            allies: players
                .iter()
                .filter(|(other, point, _)| other.entity() != entity && distance(*point, at) < 10.)
                .count(),
            ..Default::default()
        };
        let mut flame = false;
        if !matches!(kind, Deer | Sheep) {
            for hand in [Hand::Main, Hand::Off] {
                if let Some(stack) = person.hand_item(h, hand) {
                    s.armed |= weapon(&stack.item().id(h));
                    flame |= d < 5.5 && crate::paleo::flame(h, l, &stack);
                }
            }
            s.watched = visible
                && entity
                    .view_vector(h)
                    .is_some_and(|v| (pos[0] - at[0]) * v[0] + (pos[2] - at[2]) * v[2] > 0.45 * d);
            if matches!(kind, Wolf | Hyena | Cat) {
                s.weak = person
                    .health(h)
                    .zip(person.max_health(h))
                    .is_some_and(|(hp, max)| hp < max * 0.60)
                    || p.food(h).is_some_and(|f| f.level <= 6);
                s.coat = person
                    .equipment(h, EquipmentSlot::Chest)
                    .is_some_and(|s| s.item().id(h) == "civilization:fur_coat");
            }
            if matches!(kind, Hyena | Bear) && d < 26. {
                s.meat = p
                    .inventory(h)
                    .unwrap_or_default()
                    .iter()
                    .filter(|s| raw(&s.item().id(h)))
                    .map(ItemStack::count)
                    .sum();
            }
        }
        let current = mind.target == Some(entity.id());
        let cost = priority(kind, &s, mind, current, attacker == Some(entity));
        if cost < lowest {
            best = Some(Target {
                player: p,
                at,
                scene: s,
                flame,
            });
            lowest = cost;
        }
    }
    best
}

#[derive(Default)]
pub(super) struct Nearby {
    pub food: Option<(EntityRef, Point)>,
    pub rank: usize,
    pub herd: Option<Point>,
}

pub(super) fn nearby(
    h: &mut dyn ServerHost,
    l: LevelRef,
    a: EntityRef,
    pos: Point,
    kind: Species,
    target: &mut Target,
) -> Nearby {
    let mut near = Nearby::default();
    let s = &mut target.scene;
    if !matches!(kind, Wolf | Hyena | Bear | Ox | Boar) || s.peaceful {
        return near;
    }
    let radius = if kind == Hyena { 18. } else { 12. };
    let Some(others) = l.entities_in(h, pos.map(|v| v - radius), pos.map(|v| v + radius)) else {
        return near;
    };
    for other in others {
        if other == a || other.is_alive(h) != Some(true) {
            continue;
        }
        let Some(at) = other.position(h) else {
            continue;
        };
        let d = distance(pos, at);
        if d > radius {
            continue;
        }
        let Some(id) = other.kind(h).map(|k| k.id(h)) else {
            continue;
        };
        if animal(&id) == Some(kind) && d <= 12. {
            let living = LivingRef::new(other);
            let baby = living.baby(h) == Some(true);
            if baby && matches!(kind, Bear | Ox | Boar) && distance(at, target.at) < 6. {
                s.guarding = true;
            }
            if living.last_attacker(h) == Some(target.player.entity())
                && (other.hurt_time(h).unwrap_or(0) > 0 || s.now < memory(h, other).hurt_until)
            {
                s.aid = true;
            }
            if !baby
                && living
                    .health(h)
                    .zip(living.max_health(h))
                    .is_some_and(|(hp, max)| hp > mind::CRITICAL_HP * max)
            {
                s.pack += 1;
                near.rank += usize::from(other.id() < a.id());
                if near.herd.is_none_or(|old| distance(old, pos) > d) {
                    near.herd = Some(at);
                }
            }
        } else if matches!(kind, Hyena | Bear) {
            let meat = if id.starts_with("civilization:carcass_") {
                hunt::carcass::has_meat(h, other)
            } else {
                id == "minecraft:item"
                    && h.item_entity(other)
                        .and_then(|i| i.stack(h))
                        .is_some_and(|s| raw(&s.item().id(h)))
            };
            if !meat {
                continue;
            }
            if kind == Bear && d < 6. && distance(at, target.at) < 6. {
                s.guarding = true;
            }
            if kind == Hyena
                && near.food.is_none_or(|(_, old)| distance(old, pos) > d)
                && LivingRef::new(a).has_line_of_sight(h, other) == Some(true)
            {
                near.food = Some((other, at));
                s.food = true;
            }
        }
    }
    near
}

pub(super) fn cover(h: &dyn Host, l: LevelRef, point: Point) -> bool {
    let cell = point.map(|x| x.floor() as i32);
    l.brightness(h, LightLayer::Sky, cell).unwrap_or(15) < 9
        || l.block_state(h, cell)
            .is_some_and(|s| crate::tools::FIBER_GRASS_BLOCKS.contains(&s.block().id(h).as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefer_an_isolated_weakened_player_but_keep_a_nearby_target() {
        let score = |kind, s: &Scene, current| priority(kind, s, &Mind::default(), current, false);
        let mut s = Scene {
            d: 10.,
            visible: true,
            ..Default::default()
        };
        let plain = score(Wolf, &s, false);
        assert!(score(Wolf, &s, true) < plain);
        s.d += 4.;
        s.weak = true;
        assert!(score(Wolf, &s, false) < plain);
        s.allies = 1;
        s.armed = true;
        assert!(score(Wolf, &s, false) > plain);
        assert_eq!(score(Bear, &s, false), 14.);
        let hungry = score(Hyena, &s, false);
        s.meat = 5;
        assert!(score(Hyena, &s, false) < hungry);
        assert!(weapon(hunt::SPEARS[0]) && weapon("civilization:flint_crude_axe"));
        assert!(!weapon("minecraft:stick"));
    }

    #[test]
    fn retreat_from_the_nearest_threat_instead_of_chasing_weaker_prey() {
        let near = Scene {
            d: 3.,
            armed: true,
            visible: true,
            ..Default::default()
        };
        let far = Scene {
            d: 9.,
            weak: true,
            visible: true,
            ..Default::default()
        };
        let mut m = Mind::default();
        m.switch(Action::Chase, 0);
        let closer =
            |m: &Mind| priority(Wolf, &near, m, false, false) < priority(Wolf, &far, m, true, true);
        assert!(!closer(&m));
        m.frighten(180);
        assert!(closer(&m));
    }
}

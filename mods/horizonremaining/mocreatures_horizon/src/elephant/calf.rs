use mod_api::{AttachmentType, EntityRef, Holder, Host, LevelRef, ServerHost};

static ADULT: AttachmentType<i64> = AttachmentType {
    codec: None,
    ..crate::wild_horse::timer("elephant_follow_adult")
};

pub(super) fn follow(host: &mut dyn ServerHost, calf: EntityRef, level: LevelRef, now: i64) {
    if (now + i64::from(calf.id())) % 10 != 0 {
        return;
    }
    let Some(mob) = host.mob(calf) else { return; };
    let key = Holder::Entity(calf.id());
    let previous = ADULT.get_existing(host, key).ok().flatten()
        .and_then(|id| u32::try_from(id).ok());
    let eligible = host.living(calf).and_then(|living| living.baby(host)) == Some(true);
    if !eligible {
        if previous.is_some() {
            let _ = ADULT.remove(host, key);
        }
        return;
    }
    let Some([x, y, z]) = calf.position(host) else { return; };
    let distance_to_adult = |host: &dyn Host, adult: EntityRef| {
        let at = adult_position(host, adult)?;
        let distance = calf.distance_to_sqr(host, at)?;
        Some((adult, at, distance))
    };

    let adult = previous.and_then(|id| host.entity(id))
        .filter(|adult| adult.level(host) == Some(level))
        .and_then(|adult| distance_to_adult(host, adult))
        .filter(|(_, _, distance)| (9.0..=256.0).contains(distance))
        .or_else(|| {
            level.entities_in(host, [x - 8.0, y - 4.0, z - 8.0], [x + 8.0, y + 4.0, z + 8.0])?
                .into_iter()
                .filter_map(|adult| distance_to_adult(host, adult))
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .filter(|(_, _, distance)| *distance >= 9.0)
        });
    if let Some((adult, at, _)) = adult {
        if mob.move_to(host, at, 1.0) && previous != Some(adult.id()) {
            let _ = ADULT.set(host, key, i64::from(adult.id()));
        }
    } else if previous.is_some() {
        let _ = mob.stop(host);
        let _ = ADULT.remove(host, key);
    }
}

fn adult_position(host: &dyn Host, adult: EntityRef) -> Option<[f64; 3]> {
    if !adult.kind(host).is_some_and(|kind| super::is_elephant(&kind.id(host))) {
        return None;
    }
    let living = host.living(adult)?;
    if living.baby(host) != Some(false) || living.health(host)? <= 0.0 {
        return None;
    }
    adult.position(host)
}

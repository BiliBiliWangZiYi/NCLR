use super::*;

// Each radius leaves time to react before the animal's usual charge or pursuit.
fn warning(species: Species, distance: f64) -> Option<(&'static str, f32, f32)> {
    let (sound, radius, pitch) = match species {
        Boar => ("civilization:entity.wild_boar.warn", 14., 0.90),
        Ox => ("civilization:entity.aurochs.warn", 16., 0.73),
        Bear => ("civilization:entity.brown_bear.warn", 18., 0.87),
        Wolf => ("civilization:entity.dire_wolf.warn", 24., 0.83),
        Hyena => ("civilization:entity.hyena.warn", 28., 0.84),
        Cat => ("civilization:entity.smilodon.warn", 18., 1.15),
        Croc => ("civilization:entity.crocodile.warn", 12., 0.58),
        Deer | Sheep => return None,
    };
    // The usual attenuation distance is 16 * volume. Leave headroom at first contact.
    let volume = (radius as f32 + 8.) / 16.;
    (distance <= radius).then_some((sound, volume, pitch))
}

// Share the cooldown between pack members and listeners, local to the sound's origin.
#[derive(Clone)]
struct Call {
    animal: u32,
    species: Species,
    pos: Point,
    tick: i64,
}
const RECENT: AttachmentType<Vec<Call>> = AttachmentType {
    namespace: "civilization",
    name: "wildlife_calls",
    default: Vec::new,
    copy_on_death: false,
    sync: false,
    codec: None,
};

fn reserve(recent: &mut Vec<Call>, next: Call) -> bool {
    recent.retain(|call| next.tick - call.tick < 7 * 20);
    if recent.iter().any(|call| {
        let d = distance(call.pos, next.pos);
        call.animal == next.animal
            || (d < 16. && call.species == next.species)
            || (d < 28. && next.tick - call.tick < 20)
    }) {
        return false;
    }
    recent.push(next);
    true
}

pub(super) fn warn(
    h: &mut dyn ServerHost,
    level: LevelRef,
    animal: EntityRef,
    species: Species,
    now: i64,
    pos: Point,
    d: f64,
) {
    let Some((sound, volume, pitch)) = warning(species, d) else {
        return;
    };
    if animal.is_silent(h) == Some(true) {
        return;
    }
    let next = Call {
        animal: animal.id(),
        species,
        pos,
        tick: now,
    };
    let store = h.attachments();
    let Ok(recent) = RECENT.get_existing(store, Holder::Level) else {
        return;
    };
    let mut recent = recent.unwrap_or_default();
    if !reserve(&mut recent, next) || RECENT.set(store, Holder::Level, recent).is_err() {
        return;
    }
    level.play_sound(h, sound, pos, SoundSource::Hostile, volume, pitch);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_call_precedes_even_night_or_scent_pursuit() {
        for (species, radius) in [
            (Boar, 14.),
            (Ox, 16.),
            (Bear, 18.),
            (Wolf, 24.),
            (Hyena, 28.),
            (Cat, 18.),
            (Croc, 12.),
        ] {
            assert!(warning(species, radius + 0.1).is_none());
            let (_, volume, _) = warning(species, radius).unwrap();
            assert!(16. * f64::from(volume) > radius);
            assert_eq!(
                Mind::default().decide(
                    species,
                    &Scene {
                        d: radius,
                        visible: true,
                        night: true,
                        cover: true,
                        meat: 5,
                        water: true,
                        ..Default::default()
                    }
                ),
                Action::Idle
            );
        }
        assert!(warning(Deer, 1.).is_none());
        assert!(warning(Sheep, 1.).is_none());
    }

    #[test]
    fn pack_shares_cooldown_without_silencing_distant_threats() {
        let mut recent = Vec::new();
        let call = |animal, species, x, tick| Call {
            animal,
            species,
            pos: [x, 0., 0.],
            tick,
        };
        assert!(reserve(&mut recent, call(1, Wolf, 0., 0)));
        assert!(reserve(&mut recent, call(2, Wolf, 50., 0)));
        assert!(!reserve(&mut recent, call(3, Bear, 6., 19)));
        assert!(reserve(&mut recent, call(3, Bear, 6., 20)));
        assert!(!reserve(&mut recent, call(1, Wolf, 20., 100)));
        assert!(!reserve(&mut recent, call(4, Wolf, 5., 139)));
        assert!(reserve(&mut recent, call(4, Wolf, 5., 140)));
        assert_eq!(recent.len(), 2);
    }
}

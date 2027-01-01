//! A cast lasts for one continuous use. Only the server chooses the bite,
//! pays for its bait and resolves the catch. Nothing is saved on the rod.
use super::*;
pub(crate) mod view;

pub(crate) const ROD: &str = "civilization:primitive_fishing_rod";
pub(crate) const BAIT: [&str; 2] = ["civilization:wood_grub", "civilization:river_clam"];
pub(crate) const CATCH: [&str; 2] = ["minecraft:cod", "minecraft:salmon"];
const REACH: f64 = 10.;
const DURATION: i32 = 72000;
const CAST: i32 = 5;
const WINDOW: i32 = 40;

#[derive(Clone, Copy)]
struct Line {
    level: LevelRef,
    hand: Hand,
    water: [i32; 3],
    point: [f64; 3],
    bite: i32,
}

const LINE: AttachmentType<Option<Line>> = AttachmentType {
    namespace: "civilization",
    name: "fishing_line",
    default: || None,
    copy_on_death: false,
    sync: false,
    codec: None,
};

struct Rod {
    splash: ParticleKey,
}
struct OldRod;

pub(super) fn register(r: &mut dyn Registrar) {
    view::register(r);
    let rod = r.item_key(ROD);
    let splash = r.particle_key("minecraft:splash");
    r.item_part(rod, Rod { splash });
    let old = r.item_key("minecraft:fishing_rod");
    r.item_part(old, OldRod);
}

// Old saves and loot chests can still supply an unbaited vanilla rod.
#[mod_api::horizon_part]
impl ItemPart for OldRod {
    fn use_item(&self, side: HostSide, e: &mut UseItemEvent) -> Option<InteractionResult> {
        if let HostSide::Server(h) = side
            && let Some(p) = h.player(e.player)
        {
            let _ = p.action_bar(h, tr("action.civilization.fish.vanilla"));
        }
        Some(InteractionResult::Consume)
    }
}

#[mod_api::horizon_part]
impl ItemPart for Rod {
    fn use_duration(&self, _: &dyn Host, e: &mut UseDurationEvent) {
        e.duration = DURATION;
    }
    fn on_use_tick(&self, side: HostSide, e: &mut OnUseTickEvent) {
        let age = DURATION - e.remaining;
        if e.entity.is_none()
            && age >= CAST
            && age % 5 == 0
            && let HostSide::Server(h) = side
            && let Some(p) = h.players().acting_player()
        {
            if age == CAST {
                let _ = cast(h, p, e.stack);
            } else {
                self.wait(h, p, age);
            }
        }
    }
    fn release_using(&self, side: HostSide, e: &mut ReleaseUsingEvent) {
        if e.entity.is_none()
            && let HostSide::Server(h) = side
        {
            e.used = reel(h, e).is_some();
        }
    }
}

fn surface(h: &dyn Host, l: LevelRef, from: [f64; 3], to: [f64; 3]) -> Option<ClipHit> {
    let hit = l.clip(h, from, to, ClipBlock::Collider, ClipFluid::Any)?;
    if hit.miss
        || hit.inside
        || hit.face != BlockFace::Up
        || l.block_state(h, hit.block)?.block().id(h) != "minecraft:water"
    {
        return None;
    }
    Some(hit)
}

fn bait_priority(slot: u32, id: &str) -> Option<u32> {
    // Prefer a deliberately held bait, then use hotbar and pack in order.
    if !BAIT.contains(&id) {
        return None;
    }
    match slot {
        40 => Some(0),
        0..=35 => Some(slot + 1),
        _ => None,
    }
}

fn cast(h: &mut dyn ServerHost, p: PlayerRef, rod: &ItemStack) -> Option<()> {
    let holder = Holder::Player(p.uuid());
    LINE.remove(h.attachments(), holder).ok()?;
    let l = p.level(h)?;
    let user = LivingRef::new(p.entity());
    let hand = user.used_item_hand(h)?;
    if p.is_spectator(h)? || !p.entity().is_alive(h)? || &user.hand_item(h, hand)? != rod {
        return None;
    }
    let eye = p.entity().eye_position(h)?;
    let aim = p.entity().view_vector(h)?;
    let end = std::array::from_fn(|i| eye[i] + REACH * aim[i]);
    let Some(hit) = surface(h, l, eye, end) else {
        let _ = p.action_bar(h, tr("action.civilization.fish.water"));
        return None;
    };
    let Some((_, slot, bait)) = p
        .inventory_slots(h)?
        .into_iter()
        .filter_map(|(slot, s)| Some((bait_priority(slot, &s.item().id(h))?, slot, s)))
        .min_by_key(|v| v.0)
    else {
        let _ = p.action_bar(h, tr("action.civilization.fish.bait"));
        return None;
    };
    let line = Line {
        level: l,
        hand,
        water: hit.block,
        point: hit.location,
        bite: l.with_random(h, |rng| 60 + rng.next_int().rem_euclid(9) * 5)?,
    };
    LINE.set(h.attachments(), holder, Some(line)).ok()?;
    if p.set_inventory_slot(h, slot, bait.shrink(1)).is_err() {
        let _ = LINE.remove(h.attachments(), holder);
        return None;
    }
    view::show(h, p, line.point, false);
    p.entity()
        .play_sound(h, "minecraft:entity.fishing_bobber.throw", 0.6, 1.);
    let _ = p.action_bar(h, tr("action.civilization.fish.wait"));
    Some(())
}

impl Line {
    // Look around freely, but keep the line in reach and unobstructed.
    fn valid(self, h: &dyn Host, p: PlayerRef) -> Option<()> {
        if p.level(h)? != self.level || p.is_spectator(h)? || !p.entity().is_alive(h)? {
            return None;
        }
        let eye = p.entity().eye_position(h)?;
        let d2 = (0..3)
            .map(|i| (eye[i] - self.point[i]).powi(2))
            .sum::<f64>();
        // Extend the same ray slightly through the surface. Moving its
        // endpoint straight down would hit a neighbouring block at seams.
        let end = std::array::from_fn(|i| self.point[i] + (self.point[i] - eye[i]) * 0.001);
        (d2 <= REACH * REACH && surface(h, self.level, eye, end)?.block == self.water).then_some(())
    }
}

fn biting(age: i32, bite: i32) -> bool {
    (bite..bite + WINDOW).contains(&age)
}

impl Rod {
    fn wait(&self, h: &mut dyn ServerHost, p: PlayerRef, age: i32) {
        let holder = Holder::Player(p.uuid());
        let Ok(Some(Some(line))) = LINE.get_existing(h.attachments(), holder) else {
            return;
        };
        if age >= line.bite + WINDOW || line.valid(h, p).is_none() {
            let _ = LINE.remove(h.attachments(), holder);
            view::hide(h, p);
            let _ = p.action_bar(h, tr("action.civilization.fish.lost"));
            return;
        }
        let bite = age == line.bite;
        line.level.send_particles(
            h,
            &ParticleOptions::simple(self.splash),
            None,
            line.point,
            [0.09, 0.02, 0.09],
            0.02,
            if bite { 16 } else { 2 },
        );
        if bite {
            view::show(h, p, line.point, true);
            let _ = line.level.play_sound(
                h,
                "minecraft:entity.fishing_bobber.splash",
                line.point,
                SoundSource::Players,
                1.,
                1.,
            );
            let _ = p.action_bar(h, tr("action.civilization.fish.bite"));
        }
    }
}

fn reel(h: &mut dyn ServerHost, e: &ReleaseUsingEvent) -> Option<()> {
    let p = h.players().acting_player()?;
    let line = LINE
        .remove(h.attachments(), Holder::Player(p.uuid()))
        .ok()?
        .flatten()?;
    view::hide(h, p);
    let user = LivingRef::new(p.entity());
    // The active-use hand may already have been cleared on release. Check
    // the actual stack in the hand recorded when the bait was spent.
    if &user.hand_item(h, line.hand)? != e.stack {
        return None;
    }
    if !biting(DURATION - e.time_left, line.bite) || line.valid(h, p).is_none() {
        let _ = p.action_bar(h, tr("action.civilization.fish.lost"));
        return None;
    }
    let id = line
        .level
        .with_random(h, |rng| CATCH[rng.next_int() as usize % CATCH.len()])?;
    let fish = paleo::stack(h, id, 1)?;
    if !p.is_creative(h)? {
        let slot = match line.hand {
            Hand::Main => EquipmentSlot::MainHand,
            Hand::Off => EquipmentSlot::OffHand,
        };
        user.hurt_and_break(h, slot, 1);
    }
    paleo::give(h, p, fish);
    journal::result(h, p, id, Some("angle"));
    p.entity()
        .play_sound(h, "minecraft:entity.fishing_bobber.retrieve", 0.8, 1.);
    let _ = p.action_bar(
        h,
        Text::translate(
            "action.civilization.fish.caught",
            vec![crate::lang::item_name(id)],
        ),
    );
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_raw_bait_in_accessible_slots_counts() {
        for id in BAIT {
            assert_eq!(bait_priority(40, id), Some(0));
            assert_eq!(bait_priority(0, id), Some(1));
            assert_eq!(bait_priority(35, id), Some(36));
            assert_eq!(bait_priority(36, id), None);
        }
        for id in [
            "civilization:roasted_clam",
            "civilization:roasted_grub",
            "civilization:clam_shell",
        ] {
            assert_eq!(bait_priority(40, id), None);
        }
    }

    #[test]
    fn a_single_two_second_window_follows_the_bite() {
        for bite in [60, 75, 100] {
            assert!(!biting(bite - 1, bite));
            assert!(biting(bite, bite));
            assert!(biting(bite + 39, bite));
            assert!(!biting(bite + 40, bite));
        }
    }
}

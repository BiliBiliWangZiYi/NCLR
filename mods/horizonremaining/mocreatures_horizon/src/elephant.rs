use mod_api::{
    AttachmentType, BlockEntityDrawContext, Compound, EntityInteractEvent, EntityRef, EntityRenderState,
    EntityRenderer, FinalizeSpawnEvent, GoalSpec, Holder, Host, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemStack, LivingChangeTargetEvent, RandomSource, ServerHost, SpawnReason, Tag,
};

pub const VARIANTS: [(&str, u32, bool); 4] = [
    ("elephant_african", 0x777878, false),
    ("elephant_asian", 0x88847d, false),
    ("mammoth_woolly", 0x634735, true),
    ("mammoth_steppe", 0x885f43, true),
];

pub fn is_elephant(id: &str) -> bool {
    id.strip_prefix("mocreatures_horizon:")
        .is_some_and(|name| VARIANTS.iter().any(|&(variant, _, _)| name == variant))
}

const HARNESS: &str = "mocreatures_horizon:elephant_harness";
const GARMENT: &str = "mocreatures_horizon:elephant_garment";
const HOWDAH: &str = "mocreatures_horizon:elephant_howdah";
const PLATFORM: &str = "mocreatures_horizon:mammoth_platform";
const ASIAN: &str = "mocreatures_horizon:elephant_asian";
const STEPPE: &str = "mocreatures_horizon:mammoth_steppe";

mod calf;
mod charge;
mod tusks;
mod visuals;
pub use visuals::{update_client, render_gear};
pub use charge::{riding_pace, start as start_charge};
const SUGAR: &str = "mocreatures_horizon:sugar_lump";
const NATURAL: &str = "mocreatures_horizon:natural_elephant";

pub(crate) const HARNESS_SOUND: &str = "mocreatures_horizon:entity.generic.roping";
const ARMOR_SOUND: &str = "mocreatures_horizon:entity.generic.armor_off";
const EAT_SOUND: &str = "mocreatures_horizon:entity.generic.eat";
const TUSK_BREAK_SOUND: &str = "mocreatures_horizon:entity.generic.clang";

pub(crate) fn play_gear_sound(host: &mut dyn ServerHost, body: EntityRef, sound: &str) {
    let pitch = body.level(host)
        .and_then(|level| level.with_random(host, |random| {
            1.0 + (random.next_float() - random.next_float()) * 0.2
        }))
        .unwrap_or(1.0);
    let _ = body.play_sound(host, sound, 1.0, pitch);
}


static TEMPER: AttachmentType<i64> = super::wild_horse::timer("elephant_temper");
static HARNESSED: AttachmentType<i64> = AttachmentType {
    sync: true, ..super::wild_horse::timer("elephant_harnessed")
};
static PACK_VISUALS: AttachmentType<i64> = AttachmentType {
    sync: true, ..super::wild_horse::timer("elephant_pack_visuals")
};
static SITTING: AttachmentType<i64> = AttachmentType {
    sync: true, ..super::wild_horse::timer("elephant_sitting")
};

pub fn finalize(event: &FinalizeSpawnEvent<'_>) {
    if is_elephant(event.kind) && matches!(event.reason, SpawnReason::Natural | SpawnReason::ChunkGeneration) {
        let _ = event.edits.add_tag(event.mob, NATURAL);
    }
}

fn maximum(kind: &str) -> f32 {
    match kind {
        ASIAN => 30.0,
        "mocreatures_horizon:mammoth_woolly" => 50.0,
        STEPPE => 60.0,
        _ => 40.0,
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, kind: &str, loaded: bool) {
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    if !loaded && entity.remove_tag(host, NATURAL)
        && entity.level(host).and_then(|level| level.with_random(host, |random| random.next_int_bound(4) == Ok(0))) == Some(true)
    {
        let _ = mob.set_baby(host, true);
    }
    super::sizes::restore_wolf_max_health(host, entity, f64::from(maximum(kind)));
    if loaded {
        tusks::synchronize(host, entity);
        let _ = SITTING.remove(host, Holder::Entity(id));
        let key = Holder::Entity(id);
        let gear = state(host, id, &HARNESSED);
        if gear > 0 { let _ = HARNESSED.set(host, key, gear); }
        let packs = super::bear_chest::pack_count(host, entity);
        if packs > 0 { let _ = set_pack_visuals(host, entity, packs); }
    }
    // Declare a live scale instance so stock clients receive the same hitbox as the server.
    if let Some(living) = host.living(entity)
        && let Some(scale) = living.attribute_base(host, "minecraft:scale")
    {
        let _ = living.set_attribute_base(host, "minecraft:scale", scale);
    }
    for name in ["panic", "melee_attack", "leap_at_target", "breed", "sit_when_ordered"] {
        mob.remove_goal(host, name);
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals {
            mob.remove_target_goal(host, goal.id);
        }
    }
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.1, follow_unseen: false });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    if event.new_target.is_none()
        || !entity.kind(host).is_some_and(|kind| is_elephant(&kind.id(host)))
    {
        return;
    }
    let adult = host.living(entity).and_then(|living| living.baby(host)) == Some(false);
    let peaceful = entity.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful");
    let owned = host.living(entity).and_then(|living| living.owner(host)).is_some();
    if !adult || peaceful || owned {
        *event.new_target = None;
    }
}

fn state(host: &mut dyn ServerHost, id: u32, attachment: &AttachmentType<i64>) -> i64 {
    attachment.get_existing(host, Holder::Entity(id)).ok().flatten().unwrap_or_default()
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(body) = host.entity(id) else { return; };
    let Some(level) = body.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    if (now + i64::from(id)) % 5 != 0 { return; }
    calf::follow(host, body, level, now);
    let key = Holder::Entity(id);
    let until = state(host, id, &SITTING);
    if body.is_vehicle(host) != Some(false) {
        if until != 0 { let _ = SITTING.remove(host, key); }
        return;
    }
    if state(host, id, &HARNESSED) == 0 { return; }
    let crouched_nearby = host.living(body).and_then(|living| living.owner(host))
        .and_then(|uuid| host.player(uuid)).is_some_and(|owner| {
            owner.level(host) == Some(level) && owner.entity().is_crouching(host) == Some(true)
                && owner.entity().position(host).and_then(|at| body.distance_to_sqr(host, at))
                    .is_some_and(|distance| distance <= 9.0)
        });
    if until <= now {
        if crouched_nearby {
            let _ = SITTING.set(host, key, now + 100);
        } else if until != 0 {
            let _ = SITTING.remove(host, key);
        }
    }
    if (until > now || crouched_nearby) && let Some(mob) = host.mob(body) {
        let _ = mob.stop(host);
    }
}

pub fn set_pack_visuals(host: &mut dyn ServerHost, body: EntityRef, packs: usize) -> Result<(), ()> {
    let key = Holder::Entity(body.id());
    if packs == 0 {
        PACK_VISUALS.remove(host, key).map_err(|_| ())?;
    } else {
        PACK_VISUALS.set(host, key, packs as i64).map_err(|_| ())?;
    }
    Ok(())
}

pub fn has_harness(host: &mut dyn ServerHost, body: EntityRef) -> bool {
    state(host, body.id(), &HARNESSED) != 0
}

pub fn interact(mut side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if let Some(result) = super::bear_chest::interact(&mut side, event) { return Some(result); }
    let id = |host: &dyn Host| event.stack.map(|stack| stack.item().id(host));
    let host = match side {
        HostSide::Server(host) => host,
        HostSide::Client(host) => return match id(host).as_deref() {
            Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:saddle") => Some(InteractionResult::Consume),
            Some("minecraft:cake" | HARNESS | GARMENT | HOWDAH | PLATFORM | SUGAR) => Some(InteractionResult::Success),
            Some(item) if tusks::handles(item) => Some(InteractionResult::Success),
            _ => None,
        },
    };
    let item = id(host);
    if matches!(item.as_deref(), Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:saddle")) {
        return Some(InteractionResult::Consume);
    }
    if let Some(item) = item.as_deref()
        && !matches!(item, "minecraft:cake" | HARNESS | GARMENT | HOWDAH | PLATFORM | SUGAR)
        && !tusks::handles(item)
    {
        return None;
    }
    let body = host.entity(event.entity as u32)?;
    let living = host.living(body)?;
    let player = host.players().acting_player()?;
    let owner = living.owner(host);
    let baby = living.baby(host) == Some(true);
    let key = Holder::Entity(body.id());
    if living.alive(host) != Some(true) || owner.is_some_and(|uuid| uuid != player.uuid()) {
        return Some(InteractionResult::Consume);
    }
    match item.as_deref() {
        Some(item) if tusks::handles(item) && !baby && owner.is_some() => {
            return tusks::interact(host, body, player, event);
        }
        Some("minecraft:cake" | SUGAR) if baby && owner.is_none() => {
            let points = if item.as_deref() == Some("minecraft:cake") { 2 } else { 1 };
            let temper = state(host, body.id(), &TEMPER) + points;
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, event.stack.ok_or(())?)?;
                let maximum = maximum(event.kind);
                if temper >= 10 {
                    let mut nbt = Compound::default();
                    super::animal_amulet::set_owner(&mut nbt, player.uuid());
                    if !body.merge_nbt(host, nbt) { return Err(()); }
                    super::sizes::restore_wolf_max_health(host, body, f64::from(maximum));
                    TEMPER.remove(host, key).map_err(|_| ())?;
                } else {
                    TEMPER.set(host, key, temper).map_err(|_| ())?;
                }
                living.set_health(host, maximum).then_some(()).ok_or(())
            }).ok()?;
            play_gear_sound(host, body, EAT_SOUND);
        }
        Some(HARNESS | GARMENT | HOWDAH | PLATFORM) if !baby && owner.is_some() => {
            let gear = state(host, body.id(), &HARNESSED);
            let upgrade = match (item.as_deref(), event.kind, gear) {
                (Some(HARNESS), _, 0) => 1,
                (Some(GARMENT), ASIAN, 1) => 2,
                (Some(HOWDAH), ASIAN, 2) | (Some(PLATFORM), STEPPE, 1) => 3,
                _ => return Some(InteractionResult::Consume),
            };
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, event.stack.ok_or(())?)?;
                HARNESSED.set(host, key, upgrade).map_err(|_| ())
            }).ok()?;
            let sound = if item.as_deref() == Some(PLATFORM) { ARMOR_SOUND } else { HARNESS_SOUND };
            play_gear_sound(host, body, sound);
        }
        None if !baby && owner.is_some() && state(host, body.id(), &HARNESSED) > 0 => {
            let now = body.level(host)?.game_time(host)?;
            if player.entity().is_crouching(host) == Some(true) {
                if state(host, body.id(), &SITTING) <= now {
                    SITTING.set(host, key, now + 100).ok()?;
                }
                if let Some(mob) = host.mob(body) { let _ = mob.stop(host); }
            } else if state(host, body.id(), &SITTING) > now && super::ride::mount(host, player.entity(), body) {
                let _ = SITTING.remove(host, key);
            } else {
                return Some(InteractionResult::Consume);
            }
        }
        _ => return Some(InteractionResult::Consume),
    }
    Some(InteractionResult::SuccessServer)
}

pub fn release_gear(host: &mut dyn ServerHost, body: EntityRef) -> Result<(), ()> {
    tusks::release(host, body)?;
    let key = Holder::Entity(body.id());
    let gear = state(host, body.id(), &HARNESSED);
    if gear == 0 { return Ok(()); }
    let level = body.level(host).ok_or(())?;
    let [x, y, z] = body.position(host).ok_or(())?;
    let kind = body.kind(host).ok_or(())?.id(host);
    let extras: &[&str] = match (kind.as_str(), gear) {
        (ASIAN, 2) => &[GARMENT],
        (ASIAN, 3) => &[GARMENT, HOWDAH],
        (STEPPE, 3) => &[PLATFORM],
        _ => &[],
    };
    for id in std::iter::once(HARNESS).chain(extras.iter().copied()) {
        let item = Identifier::parse(id).map_err(|_| ())?;
        let stack = host.item_key(&item).and_then(|key| ItemStack::new(key, 1)).ok_or(())?;
        level.spawn_item(host, x, y + 0.2, z, stack, 10).map_err(|_| ())?.ok_or(())?;
    }
    HARNESSED.remove(host, key).map_err(|_| ())?;
    Ok(())
}

pub struct Elephant {
    pub hide: u32,
    pub shaggy: bool,
}

impl EntityRenderer for Elephant {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()) };
        let hide = self.hide;
        let ear = if self.shaggy { 0x493226 } else { 0x5e5653 };
        let toes = if self.shaggy { 0x4b3528 } else { 0x545558 };
        let kneel = visuals::kneel(entity.id, entity.partial);
        let leg_phase = (living.walk_animation_pos * 0.65).cos() * living.walk_animation_speed * (1.0 - kneel);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(
            living.scale, living.age_scale, super::sizes::WOLF_HEIGHT, if self.shaggy { 2.19 } else { 2.10 },
        ); 3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0, [0.0, 1.1, 0.0]);
        }
        visuals::lower_body(draw, kneel);
        if !super::color_box(draw, [-0.68, 0.86, -1.17], [0.68, 2.04, 0.74], hide) {
            draw.pop();
            return Err("Missing elephant hide sprite".into());
        }
        if self.shaggy {
            super::color_box(draw, [-0.61, 1.8, -0.98], [0.61, 2.19, 0.58], 0x78533c);
        }
        for side in [-1.0, 1.0] {
            for end in [-1.0, 1.0] {
                let x = side * 0.45;
                let z = end * 0.62 - 0.20;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], leg_phase * end * side * 27.0 - kneel * 30.0, [x, 1.13, z]);
                super::color_box(draw, [x - 0.20, 0.59, z - 0.2], [x + 0.20, 1.17, z + 0.2], hide);
                draw.rotate_about([1.0, 0.0, 0.0], kneel * 90.0, [x, 0.59, z]);
                super::color_box(draw, [x - 0.20, 0.12, z - 0.2], [x + 0.20, 0.59, z + 0.2], hide);
                super::color_box(draw, [x - 0.21, 0.0, z - 0.21], [x + 0.21, 0.17, z + 0.25], toes);
                draw.pop();
            }
        }
        super::color_box(draw, [-0.055, 0.82, -1.27], [0.055, 1.60, -1.11], ear);
        draw.rotate_about([0.0, 1.0, 0.0], (-living.y_rot).clamp(-28.0, 28.0), [0.0, 1.6, 0.64]);
        super::color_box(draw, [-0.48, 1.15, 0.57], [0.48, 2.10, 1.31], hide);
        for side in [-1.0, 1.0] {
            let x = side * 0.58;
            let width = if self.shaggy { 0.21 } else { 0.32 };
            super::color_box(draw, [x - width, 1.12, 0.66], [x + width, 1.99, 0.84], hide);
            super::color_box(draw, [x - width * 0.77, 1.24, 0.84], [x + width * 0.77, 1.86, 0.90], ear);
            let x = side * 0.32;
            super::color_box(draw, [x - 0.055, 1.65, 1.309], [x + 0.055, 1.77, 1.329], 0x231d18);
            let tusk_end = if self.shaggy { 1.91 } else { 1.72 };
            super::color_box(draw, [x - 0.063, 1.16, 1.22], [x + 0.063, 1.31, tusk_end], 0xe4d8b6);
            super::color_box(draw, [x - 0.047, 1.23, tusk_end - 0.13], [x + 0.047, 1.43, tusk_end + 0.04], 0xf3e7c9);
        }
        let pivot = [0.0, 1.57, 1.22];
        draw.rotate_about([1.0, 0.0, 0.0], leg_phase * 11.0 + kneel * 25.0, pivot);
        super::color_box(draw, [-0.18, 0.61, 1.22], [0.18, 1.59, 1.52], hide);
        super::color_box(draw, [-0.135, 0.34, 1.35], [0.135, 0.75, 1.59], hide);
        super::color_box(draw, [-0.12, 0.30, 1.47], [0.12, 0.48, 1.69], ear);
        draw.pop();
        Ok(())
    }
}

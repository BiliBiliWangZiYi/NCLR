use super::*;
pub const ID: &str = "civilization:thrown_spear";
const DURATION: i32 = 72000;
const FLIGHT: AttachmentType<Compound> = AttachmentType {
    namespace: "civilization",
    name: "spear",
    default: Compound::default,
    copy_on_death: false,
    sync: false,
    codec: Some(AttachmentCodec {
        encode: |v| Ok(v.clone()),
        decode: |v| Ok(v.clone()),
    }),
};
struct Throw;
struct Flight;
pub fn register(r: &mut dyn Registrar) {
    r.declare_general_entity(
        "thrown_spear",
        GeneralEntityCategory::Misc,
        0.12,
        0.12,
        GeneralSavePolicy::Save,
        false,
        5,
        1,
        1,
        &[],
    )
    .unwrap();
    super::super::attach(r, ID, Flight);
    for id in SPEARS.into_iter().chain([HARPOON]) {
        let k = r.item_key(id);
        r.item_part(k, Throw);
    }
}
pub fn renderers(e: &mut RegisterEntityRenderersEvent) {
    e.renderers.register(ID.into(), std::sync::Arc::new(Flight));
}
impl EntityRenderer for Flight {
    fn submit(
        &self,
        e: &EntityRenderState,
        d: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        use super::super::model::piece;
        d.rotate_about([0., 1., 0.], -e.yaw, [0.; 3]);
        d.rotate_about([1., 0., 0.], e.pitch, [0.; 3]);
        piece(d, [0., 0., -13.], [0.8, 0.8, 24.], 0xb37949);
        piece(d, [0., 0., -3.], [1.2, 1.2, 2.], 0xe8c689);
        piece(d, [0., 0., -1.], [1.7, 0.7, 2.], 0x534955);
        piece(d, [0., 0., 0.6], [0.8, 0.5, 1.4], 0x9ca5ad);
        Ok(())
    }
}
fn ballistics(ticks: i32, lever: bool, obsidian: bool) -> Option<(f64, f32)> {
    if ticks < 5 {
        return None;
    }
    let charge = ticks.min(20) as f64 / 20.;
    let speed = (0.45 + charge * 0.88) * if lever { 1.65 } else { 1. };
    let base = if obsidian { 6. } else { 5. };
    let damage = tools::weapon_damage(base + charge * 4.) * if lever { 1.6 } else { 1. };
    Some((speed, damage as f32))
}
fn rotation([x, y, z]: [f64; 3]) -> [f32; 2] {
    [
        (-x).atan2(z).to_degrees() as f32,
        (-y).atan2(x.hypot(z)).to_degrees() as f32,
    ]
}
#[mod_api::horizon_part]
impl ItemPart for Throw {
    fn use_duration(&self, _: &dyn Host, e: &mut UseDurationEvent) {
        e.duration = DURATION;
    }
    fn use_animation(&self, _: &dyn ClientHost, e: &mut UseAnimationEvent) {
        *e.animation = UseAnimation::Trident;
    }
    fn release_using(&self, side: HostSide, e: &mut ReleaseUsingEvent) {
        if let HostSide::Server(h) = side
            && e.entity.is_none()
        {
            e.used = launch(h, e).is_some();
        }
    }
}
fn launch(h: &mut dyn ServerHost, e: &ReleaseUsingEvent) -> Option<()> {
    let p = h.players().acting_player()?;
    let l = p.level(h)?;
    let owner = p.entity();
    let user = LivingRef::new(owner);
    let hand = user.used_item_hand(h).unwrap_or(Hand::Main);
    let s = user.hand_item(h, hand)?;
    if s != *e.stack || p.is_spectator(h)? {
        return None;
    }
    let id = s.item().id(h);
    let lever = hand == Hand::Main
        && id != HARPOON
        && user
            .hand_item(h, Hand::Off)
            .is_some_and(|s| s.item().id(h) == "civilization:atlatl");
    let (speed, damage) = ballistics(DURATION - e.time_left, lever, id == SPEARS[1])?;
    let pos = owner.eye_position(h)?;
    let motion = owner.view_vector(h)?.map(|x| x * speed);
    let creative = p.is_creative(h)?;
    let mut spawn = EntitySpawn::new(SpawnBody::General);
    spawn.velocity = motion;
    spawn.rotation = Some(rotation(motion));
    let Tag::Compound(saved) = Tag::compound([
        ("stack", Tag::Compound(s.to_saved_nbt(h)?)),
        ("owner", Tag::String(p.uuid().to_string().as_str().into())),
        ("damage", Tag::Float(damage.to_bits())),
        ("creative", Tag::Byte(creative as i8)),
    ]) else {
        return None;
    };
    let dart = l.spawn_entity(h, ID, pos, &spawn)?;
    if FLIGHT
        .set(h.attachments(), Holder::Entity(dart.id()), saved)
        .is_err()
        || (!creative && user.set_hand_item(h, hand, None) != Ok(true))
    {
        dart.discard(h);
        return None;
    }
    if lever && !creative {
        user.hurt_and_break(h, EquipmentSlot::OffHand, 1);
    }
    owner.play_sound(
        h,
        "minecraft:item.trident.throw",
        0.9,
        if lever { 1.25 } else { 0.95 },
    );
    journal::practice(h, p, "throw");
    Some(())
}
#[mod_api::horizon_part]
impl EntityPart for Flight {
    fn general_entity_tick(&self, h: &mut dyn ServerHost, e: &mut GeneralEntityTickEvent) {
        if advance(h, e.entity).is_none() {
            e.entity.discard(h);
        }
    }
}
fn advance(h: &mut dyn ServerHost, dart: EntityRef) -> Option<()> {
    let l = dart.level(h)?;
    let saved = FLIGHT
        .get_existing(h.attachments(), Holder::Entity(dart.id()))
        .ok()??;
    let Tag::Compound(tag) = saved.get(&"stack".into())? else {
        return None;
    };
    let Tag::String(uuid) = saved.get(&"owner".into())? else {
        return None;
    };
    let Tag::Float(bits) = saved.get(&"damage".into())? else {
        return None;
    };
    let mut s = ItemStack::from_saved_nbt(h, tag)?;
    let player = h
        .player(uuid.to_string_lossy().parse().ok()?)
        .filter(|p| p.level(h) == Some(l));
    let owner = player.map(|p| p.entity());
    let pos = dart.position(h)?;
    let speed = dart.velocity(h)?;
    let to = std::array::from_fn(|i| pos[i] + speed[i]);
    let ray = l.clip(h, pos, to, ClipBlock::Collider, ClipFluid::None);
    let end = ray
        .as_ref()
        .map_or(pos, |r| if r.miss { to } else { r.location });
    let target = l
        .ray_trace_entities(h, pos, end, 0.18, owner)
        .unwrap_or_default()
        .into_iter()
        .filter(|v| {
            v.entity != dart && v.entity.is_alive(h) == Some(true) && h.mob(v.entity).is_some()
        })
        .min_by(|a, b| a.distance.total_cmp(&b.distance));
    let hit = target.is_some();
    let id = s.item().id(h);
    let mut at = pos;
    let mut hard = false;
    if let Some(t) = target {
        let victim = t.entity;
        let kind = victim.kind(h)?.id(h);
        let slipped =
            fishing::CATCH.contains(&kind.as_str()) && slips(h, victim, id == HARPOON, player);
        if !slipped {
            let damage = if id == HARPOON && fish(&kind) {
                tools::weapon_damage(18.) as f32
            } else {
                f32::from_bits(*bits)
            };
            // Loot can run after the projectile is removed. Only a lethal
            // fish strike needs attribution, independent of the current hand.
            if fish(&kind) {
                victim.add_tag(h, MARK);
            }
            let hit = victim.hurt(h, "minecraft:trident", damage, Some(dart), owner);
            if fish(&kind)
                && (hit != Some(true) || LivingRef::new(victim).health(h).is_some_and(|hp| hp > 0.))
            {
                victim.remove_tag(h, MARK);
            }
        }
        at = t.location;
    } else if let Some(ray) = ray {
        let age = dart.tick_count(h);
        if ray.miss
            && age.unwrap_or(0) < 120
            && { let _ = MoveCause::SelfMovement; dart.set_velocity(h, speed) }
        {
            let drag = if dart.is_in_water(h) == Some(true) && id != HARPOON {
                0.65
            } else {
                0.99
            };
            let mut next = speed.map(|v| v * drag);
            next[1] -= 0.075;
            dart.set_velocity(h, next);
            let [yaw, pitch] = rotation(next);
            dart.set_rotation(h, yaw, pitch);
            return Some(());
        }
        if !ray.miss {
            let block = l.block_state(h, ray.block)?;
            hard = h.block_in_tag(block.block(), "minecraft:mineable/pickaxe") == Some(true);
            at = std::array::from_fn(|i| ray.location[i] - speed[i] * 0.1);
        }
    }
    if saved.get(&"creative".into()) == Some(&Tag::Byte(0)) {
        let chipped = hard
            && l.with_random(h, |rng| {
                rng.next_int().rem_euclid(100) < if id == SPEARS[1] { 45 } else { 20 }
            })?;
        let limit = paleo::haft::limit(&s, h.max_damage(s.item()).unwrap_or(40));
        let wear =
            (if chipped { 8 } else { 1 }) + player.map_or(0, |p| paleo::haft::wet(h, p, &s) as u32);
        if s.damage() + wear < limit {
            s.set_damage(s.damage() + wear);
            let [x, y, z] = at;
            let _ = l.spawn_item(h, x, y, z, s, 8);
        } else {
            dart.play_sound(h, "minecraft:entity.item.break", 1., 0.8);
        }
    }
    dart.play_sound(
        h,
        if hit {
            "minecraft:item.trident.hit"
        } else {
            "minecraft:item.trident.hit_ground"
        },
        0.8,
        1.,
    );
    None
}
#[test]
fn charge_and_leverage() {
    assert_eq!(ballistics(4, true, true), None);
    for (obsidian, minimum, full) in [(false, 4.8, 7.2), (true, 5.6, 8.0)] {
        assert_eq!(ballistics(5, false, obsidian).unwrap().1, minimum);
        let (v, d) = ballistics(20, false, obsidian).unwrap();
        let (v2, d2) = ballistics(20, true, obsidian).unwrap();
        assert_eq!(d, full);
        assert!((d2 - full * 1.6).abs() < 0.00001);
        assert!((v2 - v * 1.65).abs() < 0.00001);
        assert_eq!(ballistics(100, false, obsidian), Some((v, d)));
    }
}

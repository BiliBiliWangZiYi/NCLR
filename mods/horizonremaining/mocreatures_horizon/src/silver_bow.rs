use mod_api::{
    AttachmentType, ClientHost, Compound, Hand, Holder, Host, HostSide, HostTransaction, InteractionResult,
    ItemPart, ItemStack, PlayerRef, RandomSource, Registrar, ReleaseUsingEvent, ServerHost,
    SoundSource, StatType, Tag, UseAnimation, UseAnimationEvent, UseDurationEvent, UseItemEvent,
};

const BOW: &str = "mocreatures_horizon:ancient_silver_bow";
const USE_DURATION: i32 = 72_000;
const OFFHAND: u32 = 40;
const FLAME_TICKS: i16 = 100 * 20;
static DRAW_HAND: AttachmentType<Hand> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "silver_bow_draw_hand",
    default: || Hand::Main,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    let key = registrar.item_key(BOW);
    registrar.item_part(key, SilverBow);
}

struct SilverBow;

#[mod_api::horizon_part]
impl ItemPart for SilverBow {
    fn use_duration(&self, _: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = USE_DURATION;
    }

    fn use_animation(&self, _: &dyn ClientHost, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }

    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };

        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        if player.is_creative(host) != Some(true) && ammunition(host, player).is_none() {
            return Some(InteractionResult::Fail);
        }
        DRAW_HAND.set(host, Holder::Player(player.uuid()), event.hand).ok()?;

        None
    }

    fn release_using(&self, side: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = side else { return; };

        let Some(player) = host.players().acting_player() else { return; };
        if event.entity.is_some_and(|id| id as u32 != player.entity().id()) { return; }
        let key = Holder::Player(player.uuid());
        let Ok(Some(hand)) = DRAW_HAND.get_existing(host, key) else { return; };

        let _ = DRAW_HAND.remove(host, key);
        let charge_ticks = (USE_DURATION - event.time_left).clamp(0, USE_DURATION);
        if shoot(host, player, hand, event.stack, charge_ticks).is_some() {
            event.used = true;
        }
    }
}

fn ammunition(host: &dyn ServerHost, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let selected = player.selected_slot(host)? as u32;
    player.inventory_slots(host)?.into_iter()
        .filter(|(slot, stack)| (*slot < 36 || *slot == OFFHAND)
            && matches!(stack.item().id(host).as_str(), "minecraft:arrow" | "minecraft:tipped_arrow" | "minecraft:spectral_arrow"))
        .min_by_key(|(slot, _)| match *slot {
            OFFHAND => 0,
            slot if slot == selected => 1,
            slot => slot + 2,
        })
}

fn enchantment(bow: &Compound, id: &str) -> u32 {
    let Some(Tag::Compound(components)) = bow.get(&"components".into()) else { return 0; };
    let Some(Tag::Compound(enchantments)) = components.get(&"minecraft:enchantments".into()) else { return 0; };
    match enchantments.get(&id.into()) {
        Some(Tag::Int(level)) => u32::try_from(*level).unwrap_or(0),
        Some(Tag::Byte(level)) => u32::try_from(*level).unwrap_or(0),
        _ => 0,
    }
}

fn shoot(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, bow: &ItemStack, ticks: i32) -> Option<()> {
    // The Java bow divides by 0.8 and truncates before applying the vanilla curve.
    let charge = (ticks * 5 / 4).min(20) as f32 / 20.0;
    let power = (charge * charge + charge * 2.0) / 3.0;
    if power < 0.1 { return None; }

    let weapon = bow.to_nbt(host)?;
    let infinite = enchantment(&weapon, "minecraft:infinity") > 0;
    let creative = player.is_creative(host) == Some(true);
    let selected_ammo = ammunition(host, player);
    let mut arrow = match &selected_ammo {
        Some((_, stack)) => stack.clone(),
        None if creative || infinite => ItemStack::new(host.item_key(&mod_api::Identifier::parse("minecraft:arrow").ok()?)?, 1)?,
        None => return None,
    };
    arrow.set_count(1).ok()?;
    let arrow_name = arrow.item().id(host);
    let entity_type = if arrow_name == "minecraft:spectral_arrow" { "minecraft:spectral_arrow" } else { "minecraft:arrow" };
    let free = creative || (infinite && arrow_name == "minecraft:arrow");

    let body = player.entity();
    let level = body.level(host)?;
    let dimension = level.dimension().id(host)?;
    let [x, y, z] = body.eye_position(host)?;
    let [yaw, pitch] = body.rotation(host)?.map(|degrees| f64::from(degrees).to_radians());
    let mut movement = body.velocity(host).unwrap_or([0.0; 3]);
    if body.on_ground(host) == Some(true) { movement[1] = 0.0; }
    let direction = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let (velocity, sound, wears) = level.with_random(host, |random| {
        let velocity = std::array::from_fn::<_, 3, _>(|i| {
            // The original uses Gaussian spread with 0.8 inaccuracy before adding shooter velocity.
            (direction[i] + random.next_gaussian() * 0.0075 * 0.8) * f64::from(power * 3.0 * 1.2) + movement[i]
        });
        let sound = 1.0 / (random.next_float() * 0.4 + 1.2) + power * 0.5;
        let unbreaking = enchantment(&weapon, "minecraft:unbreaking");
        let wears = !creative && (unbreaking == 0 || random.next_int_bound(unbreaking.saturating_add(1).min(i32::MAX as u32) as i32).ok() == Some(0));
        (velocity, sound, wears)
    })?;

    let [vx, vy, vz] = velocity;
    let rotation = [vx.atan2(vz).to_degrees() as f32, vy.atan2(vx.hypot(vz)).to_degrees() as f32];
    let owner = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
    let power_enchant = enchantment(&weapon, "minecraft:power");
    let fire = enchantment(&weapon, "minecraft:flame") > 0;
    let base_damage = 2.4_f64 + if power_enchant > 0 { f64::from(power_enchant) * 0.5 + 0.5 } else { 0.0 };
    let nbt = [
        ("Owner".into(), Tag::IntArray(owner.to_vec())),
        ("Motion".into(), Tag::List(velocity.map(|value| Tag::Double(value.to_bits())).to_vec())),
        ("Rotation".into(), Tag::List(rotation.map(|value| Tag::Float(value.to_bits())).to_vec())),
        ("damage".into(), Tag::Double(base_damage.to_bits())),
        ("crit".into(), Tag::Byte(i8::from(power == 1.0))),
        ("pickup".into(), Tag::Byte(if free { 2 } else { 1 })),
        ("Fire".into(), Tag::Short(if fire { FLAME_TICKS } else { -20 })),
        ("item".into(), Tag::Compound(arrow.to_nbt(host)?)),
        ("weapon".into(), Tag::Compound(weapon)),
    ].into();
    let bow_slot = if hand == Hand::Main { player.selected_slot(host)? as u32 } else { OFFHAND };
    let durability = host.max_damage(bow.item())?;

    host.transaction(|host, _| {
        if !free {
            let (slot, mut stack) = selected_ammo.ok_or(())?;
            let remaining = stack.count() - 1;
            let stack = if remaining == 0 { None } else {
                stack.set_count(remaining).map_err(|_| ())?;
                Some(stack)
            };
            player.set_inventory_slot(host, slot, stack).map_err(|_| ())?;
        }
        if wears {
            let mut worn = bow.clone();
            let damage = worn.damage().saturating_add(1);
            worn.set_damage(damage);
            player.set_inventory_slot(host, bow_slot, (damage < durability).then_some(worn)).map_err(|_| ())?;
        }
        host.summon(&dimension, entity_type, [x, y - 0.1, z], nbt).ok_or(())?;
        Ok::<(), ()>(())
    }).ok()?;
    player.award_stat(host, StatType::Used, BOW, 1);
    if wears && bow.damage().saturating_add(1) >= durability {
        player.award_stat(host, StatType::Broken, BOW, 1);
    }
    let feet = body.position(host).unwrap_or([x, y, z]);
    let _ = level.play_sound(host, "minecraft:entity.arrow.shoot", feet, SoundSource::Players, 1.0, sound);
    Some(())
}
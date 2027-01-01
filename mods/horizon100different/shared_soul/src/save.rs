//! The soul saved with the world, as an attachment on its levels.
//!
//! An attachment is written to whichever dimension the game is in at that moment, so every copy
//! carries the soul's revision and the highest one wins when the world loads.
use mod_api::{AttachmentCodec, AttachmentType, Compound, EffectKey, Holder, ServerHost, Tag};

use crate::core::effects::Effect;
use crate::core::inventory::Slots;
use crate::core::vitals::Vitals;
use crate::core::{ENDER_SLOTS, ITEM_SLOTS, Shared, Soul};
use crate::world::Item;

/// The layout of the saved compound.
const FORMAT: i32 = 1;

static SOUL: AttachmentType<Compound> = AttachmentType {
    namespace: "shared_soul",
    name: "soul",
    default: Compound::new,
    codec: Some(AttachmentCodec {
        encode: |saved| Ok(saved.clone()),
        decode: |saved| Ok(saved.clone()),
    }),
    copy_on_death: false,
    sync: false,
};

/// Writes the soul to the level the host is in. Whether it took.
pub fn write(host: &mut dyn ServerHost, soul: &Soul<Item, EffectKey>) -> bool {
    let saved = encode(host, &soul.shared, soul.revision(), soul.now());
    SOUL.set(host, Holder::Level, saved).is_ok()
}

/// The soul saved on the level the host is in, and its revision.
pub fn read(host: &mut dyn ServerHost, now: i64) -> Option<(Shared<Item, EffectKey>, u64)> {
    let saved = SOUL.get_existing(host, Holder::Level).ok()??;
    decode(host, &saved, now)
}

fn items(host: &dyn ServerHost, slots: &Slots<Item>) -> Tag {
    let entry = |(slot, item): (usize, &Option<Item>)| {
        let mut entry = item.as_ref()?.0.to_nbt(host)?;
        entry.insert("Slot".into(), Tag::Int(slot as i32));
        Some(Tag::Compound(entry))
    };
    Tag::List(slots.iter().enumerate().filter_map(entry).collect())
}

fn encode(
    host: &dyn ServerHost,
    shared: &Shared<Item, EffectKey>,
    revision: u64,
    now: i64,
) -> Compound {
    let vitals = &shared.vitals;
    let effect = |(key, effect): &(EffectKey, Effect)| {
        let left = match effect.ends {
            crate::core::effects::NEVER => -1,
            ends => (ends - now).max(1),
        };
        let effect: Compound = [
            ("id", Tag::String(key.id(host).as_str().into())),
            ("left", Tag::Long(left)),
            ("amplifier", Tag::Int(effect.amplifier)),
            ("ambient", Tag::Byte(effect.ambient.into())),
            ("visible", Tag::Byte(effect.visible.into())),
            ("show_icon", Tag::Byte(effect.show_icon.into())),
        ]
        .map(|(key, tag)| (key.into(), tag))
        .into();
        Tag::Compound(effect)
    };
    let members = shared
        .members
        .iter()
        .flat_map(|id| [(id >> 64) as i64, *id as i64])
        .collect();
    [
        ("format", Tag::Int(FORMAT)),
        ("revision", Tag::Long(revision as i64)),
        ("items", items(host, &shared.items)),
        ("ender", items(host, &shared.ender)),
        ("health", Tag::Float(vitals.health.to_bits())),
        ("max_health", Tag::Float(vitals.max_health.to_bits())),
        ("absorption", Tag::Float(vitals.absorption.to_bits())),
        ("food", Tag::Int(vitals.food)),
        ("saturation", Tag::Float(vitals.saturation.to_bits())),
        ("exhaustion", Tag::Float(vitals.exhaustion.to_bits())),
        ("xp", Tag::Long(vitals.xp)),
        (
            "effects",
            Tag::List(shared.effects.iter().map(effect).collect()),
        ),
        ("members", Tag::LongArray(members)),
    ]
    .into_iter()
    .map(|(key, tag)| (key.into(), tag))
    .collect()
}

fn field_of<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound.get(&key.into())
}

fn whole(tag: Option<&Tag>) -> Option<i64> {
    match tag? {
        Tag::Byte(n) => Some(i64::from(*n)),
        Tag::Short(n) => Some(i64::from(*n)),
        Tag::Int(n) => Some(i64::from(*n)),
        Tag::Long(n) => Some(*n),
        _ => None,
    }
}

fn decode(
    host: &dyn ServerHost,
    saved: &Compound,
    now: i64,
) -> Option<(Shared<Item, EffectKey>, u64)> {
    let field = |key: &str| field_of(saved, key);
    if whole(field("format"))? > i64::from(FORMAT) {
        return None;
    }
    let float = |key| match field(key) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)).filter(|n| n.is_finite()),
        _ => None,
    };
    let slots = |key, len: usize| {
        let mut slots = vec![None; len];
        if let Some(Tag::List(entries)) = field(key) {
            for entry in entries {
                let Tag::Compound(entry) = entry else {
                    continue;
                };
                let slot = whole(field_of(entry, "Slot")).unwrap_or(-1);
                let place = usize::try_from(slot)
                    .ok()
                    .and_then(|slot| slots.get_mut(slot));
                if let Some(place) = place {
                    *place = mod_api::ItemStack::from_nbt(host, entry).map(Item);
                }
            }
        }
        slots
    };
    let effect = |tag: &Tag| {
        let Tag::Compound(saved) = tag else {
            return None;
        };
        let field = |key: &str| field_of(saved, key);
        let Some(Tag::String(id)) = field("id") else {
            return None;
        };
        let on = |key| whole(field(key)) != Some(0);
        let effect = Effect {
            amplifier: whole(field("amplifier"))? as i32,
            ends: match whole(field("left"))? {
                -1 => crate::core::effects::NEVER,
                left => now + left,
            },
            ambient: on("ambient"),
            visible: on("visible"),
            show_icon: on("show_icon"),
        };
        Some((host.effect_key(&id.to_string_lossy())?, effect))
    };
    let shared = Shared {
        items: slots("items", ITEM_SLOTS),
        ender: slots("ender", ENDER_SLOTS),
        vitals: Vitals {
            health: float("health")?,
            max_health: float("max_health")?,
            absorption: float("absorption")?,
            food: whole(field("food"))? as i32,
            saturation: float("saturation")?,
            exhaustion: float("exhaustion")?,
            xp: whole(field("xp"))?,
        },
        effects: match field("effects") {
            Some(Tag::List(effects)) => effects.iter().filter_map(effect).collect(),
            _ => Vec::new(),
        },
        members: match field("members") {
            Some(Tag::LongArray(halves)) => halves
                .as_chunks::<2>()
                .0
                .iter()
                .map(|half| u128::from(half[0] as u64) << 64 | u128::from(half[1] as u64))
                .collect(),
            _ => return None,
        },
    };
    Some((shared, whole(field("revision"))? as u64))
}

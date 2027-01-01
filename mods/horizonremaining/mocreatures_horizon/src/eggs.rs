use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockEntityDrawContext, Compound, EntityInteractEvent, EntityRef, EntityRenderState,
    EntityRenderer, Hand, Holder, HostBlockStates, HostSide,
    HostTransaction, Identifier,
    InteractionResult, ItemPart, ItemStack, LevelRef, PlayerRef, ServerHost, Tag, UseOnEvent,
};

pub const EGG: &str = "mocreatures_horizon:ostrich_egg";
pub const INCUBATING_EGG: &str = "mocreatures_horizon:incubating_ostrich_egg";
const HEN: &str = "mocreatures_horizon:ostrich_female";
const MALES: [&str; 2] = ["mocreatures_horizon:ostrich_male", "mocreatures_horizon:ostrich_albino"];
const LAY_TICKS: i64 = 2_400;
const HATCH_TICKS: i64 = 600;

// A timer belongs to a loaded hen or a placed egg and is persisted with that entity.
#[derive(Clone, Default)]
struct Timer {
    due: i64,
    owner: Option<[i32; 4]>,
    child: Option<String>,
}

static TIMER: AttachmentType<Timer> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ostrich_rearing",
    default: Timer::default,
    codec: Some(AttachmentCodec {
        encode: |timer| {
            let mut data: Compound = [("due".into(), Tag::Long(timer.due))].into();
            if let Some(owner) = timer.owner {
                data.insert("owner".into(), Tag::IntArray(owner.to_vec()));
            }
            if let Some(child) = &timer.child {
                data.insert("child".into(), Tag::String(child.as_str().into()));
            }
            Ok(data)
        },
        decode: |data| {
            let Some(Tag::Long(due)) = data.get(&"due".into()) else {
                return Err(AttachmentError::Decode);
            };
            let owner = match data.get(&"owner".into()) {
                None => None,
                Some(Tag::IntArray(parts)) => Some(parts.as_slice().try_into().map_err(|_| AttachmentError::Decode)?),
                _ => return Err(AttachmentError::Decode),
            };
            let child = match data.get(&"child".into()) {
                None => None,
                Some(Tag::String(child)) => Some(child.to_string().map_err(|_| AttachmentError::Decode)?),
                _ => return Err(AttachmentError::Decode),
            };
            Ok(Timer { due: *due, owner, child })
        },
    }),
    copy_on_death: false,
    sync: false,
};

pub(crate) fn spend_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> Result<(), ()> {
    if player.is_creative(host) == Some(true) {
        return Ok(());
    }
    let slot = match hand {
        Hand::Main => player.selected_slot(host).ok_or(())? as u32,
        Hand::Off => 40,
    };
    let mut remaining = stack.clone();
    let replacement = if remaining.count() > 1 {
        remaining.set_count(remaining.count() - 1).map_err(|_| ())?;
        Some(remaining)
    } else {
        None
    };
    player.set_inventory_slot(host, slot, replacement).map_err(|_| ())
}

fn has_male(host: &dyn ServerHost, level: LevelRef, pos: [f64; 3]) -> bool {
    let min = pos.map(|v| v - 8.0);
    let max = pos.map(|v| v + 8.0);
    level.entities_in(host, min, max).unwrap_or_default().into_iter().any(|candidate| {
        candidate.kind(host).is_some_and(|kind| MALES.contains(&kind.id(host).as_str()))
            && candidate.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 64.0)
            && host.living(candidate).is_some_and(|living| {
                living.alive(host) == Some(true) && living.baby(host) == Some(false)
            })
    })
}

pub fn feed(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let HostSide::Server(host) = host else {
        return match host {
            HostSide::Client(host) if stack.item().id(host) == "minecraft:melon_seeds" => Some(InteractionResult::Success),
            _ => None,
        };
    };
    if stack.item().id(host) != "minecraft:melon_seeds" { return None; }
    let hen = host.entity(event.entity as u32)?;
    if host.living(hen)?.baby(host) != Some(false) { return None; }
    let player = host.players().acting_player()?;
    let time = hen.level(host)?.game_time(host)?;
    let holder = Holder::Entity(hen.id());
    if TIMER.has(host, holder).ok()? { return Some(InteractionResult::Consume); }
    host.transaction(|host, _| {
        TIMER.set(host, holder, Timer { due: time + LAY_TICKS, owner: None, child: None }).map_err(|_| ())?;
        spend_one(host, player, event.hand, stack)
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

pub struct Egg;

#[mod_api::horizon_part]
impl ItemPart for Egg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        place(side, event, None)
    }
}

pub(crate) fn place(side: HostSide<'_>, event: &mut UseOnEvent<'_>, child: Option<String>) -> Option<InteractionResult> {
        if event.face != [0, 1, 0] { return None; }
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
        let player = host.player(event.player)?;
        let level = player.entity().level(host)?;
        let [x, y, z] = event.pos;
        let support = level.block_state(host, event.pos)?;
        let air = host.block_state_id("minecraft:air")?;
        if host.block_states().is_solid_render(support) != Some(true)
            || level.block_state(host, [x, y + 1, z]) != Some(air)
        {
            return Some(InteractionResult::Fail);
        }
        let position = [x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5];
        host.transaction(|host, _| {
            incubate(host, level, position, player.uuid(), child)?;
            spend_one(host, player, event.hand, event.stack)
        }).ok()?;
        Some(InteractionResult::SuccessServer)
}

pub fn incubate(
    host: &mut dyn ServerHost, level: LevelRef, position: [f64;3], uuid: u128, child: Option<String>,
) -> Result<(), ()> {
    let dimension = level.dimension().id(host).ok_or(())?;
    let time = level.game_time(host).ok_or(())?;
    let owner = [96, 64, 32, 0].map(|shift| (uuid >> shift) as i32);
    let egg_type = match child.as_deref() {
        Some(super::komodo::ID) => super::komodo::INCUBATING,
        Some(kind) if super::snake::find(kind).is_some() => super::snake::INCUBATING,
        Some(kind) if super::wyvern::kind(kind).is_some() => super::wyvern::INCUBATING,
        Some(kind) if super::manticore::is_pet(kind) => super::manticore::INCUBATING,
        Some(_) => super::pet_scorpion::EGG,
        None => INCUBATING_EGG,
    };
    let id = host.summon(&dimension, egg_type, position, [
        ("NoAI".into(), Tag::Byte(1)), ("PersistenceRequired".into(), Tag::Byte(1)),
    ].into()).ok_or(())?;
    TIMER.set(host, Holder::Entity(id), Timer { due: time + HATCH_TICKS, owner: Some(owner), child }).map_err(|_| ())
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.game_time(host) else { return };
    if time % 20 != 0 { return; }
    let Ok(timers) = host.query(&TIMER) else { return };
    for row in timers.iter().filter_map(Result::ok) {
        if row.value.due > time { continue; }
        let AttachmentHolder::Entity(entity) = row.holder else { continue };
        if entity.level(host) != Some(level) { continue; }
        if !host.living(entity).is_some_and(|living| living.alive(host) == Some(true)) { continue; }
        let Some(position) = entity.position(host) else { continue };
        if let Some(owner) = row.value.owner {
            hatch(host, level, entity, position, owner, row.value.child.as_deref());
        } else if has_male(host, level, position) {
            lay(host, level, entity, position);
        }
    }
}

fn lay(host: &mut dyn ServerHost, level: LevelRef, hen: EntityRef, pos: [f64; 3]) {
    let Ok(id) = Identifier::parse(EGG) else { return };
    let Some(stack) = host.item_key(&id).and_then(|key| ItemStack::new(key, 1)) else { return };
    let _ = host.transaction(|host, _| {
        level.spawn_item(host, pos[0], pos[1] + 0.2, pos[2], stack, 20)
            .map_err(|_| ())?.ok_or(())?;
        TIMER.remove(host, Holder::Entity(hen.id())).map_err(|_| ())?;
        Ok::<(), ()>(())
    });
}

fn hatch(host: &mut dyn ServerHost, level: LevelRef, egg: EntityRef, pos: [f64; 3], owner: [i32; 4], child: Option<&str>) {
    let Some(dimension) = level.dimension().id(host) else { return };
    let nbt = [
        ("Age".into(), Tag::Int(-24_000)),
        ("Owner".into(), Tag::IntArray(owner.to_vec())),
        ("PersistenceRequired".into(), Tag::Byte(1)),
    ].into();
    let kind = child.unwrap_or_else(|| if egg.id() % 2 == 0 { HEN } else { MALES[0] });
    let _ = host.transaction(|host, _| {
        host.summon(&dimension, kind, pos, nbt).ok_or(())?;
        if !egg.discard(host) { return Err(()); }
        Ok(())
    });
}

pub struct IncubatingEggRenderer;

impl EntityRenderer for IncubatingEggRenderer {
    fn submit(&self, _: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let shell = 0xeee0c3;
        if !super::color_box(draw, [-0.13, 0.03, -0.13], [0.13, 0.19, 0.13], shell) {
            return Err("Missing ostrich egg shell sprite".into());
        }
        super::color_box(draw, [-0.105, 0.0, -0.105], [0.105, 0.03, 0.105], 0xd0b786);
        super::color_box(draw, [-0.10, 0.19, -0.10], [0.10, 0.26, 0.10], shell);
        super::color_box(draw, [-0.065, 0.26, -0.065], [0.065, 0.29, 0.065], 0xf6e6c9);
        Ok(())
    }
}

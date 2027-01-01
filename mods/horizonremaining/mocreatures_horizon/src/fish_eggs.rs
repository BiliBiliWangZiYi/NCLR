use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockEntityDrawContext, Compound, EntityInteractEvent, EntityRenderState, EntityRenderer,
    Hand, Holder, HostSide, HostTransaction, Identifier, InteractionResult, ItemPart, ItemStack,
    LevelRef, PlayerRef, Registrar, ServerHost, Tag, UseItemEvent, UseOnEvent,
};

pub const INCUBATING: &str = "mocreatures_horizon:incubating_fish_egg";
const HATCH_TICKS: i64 = 600;

#[derive(Clone, Default)]
struct Incubation {
    kind: String,
    owner: [i32; 4],
    submerged_ticks: i64,
    checked_at: i64,
}

static INCUBATION: AttachmentType<Incubation> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "fish_egg_incubation",
    default: Incubation::default,
    codec: Some(AttachmentCodec {
        encode: |egg| Ok([
            ("kind".into(), Tag::String(egg.kind.as_str().into())),
            ("owner".into(), Tag::IntArray(egg.owner.to_vec())),
            ("submerged_ticks".into(), Tag::Long(egg.submerged_ticks)),
            ("checked_at".into(), Tag::Long(egg.checked_at)),
        ].into()),
        decode: |data| {
            let Some(Tag::String(kind)) = data.get(&"kind".into()) else { return Err(AttachmentError::Decode); };
            let Some(Tag::IntArray(owner)) = data.get(&"owner".into()) else { return Err(AttachmentError::Decode); };
            let Some(Tag::Long(submerged_ticks)) = data.get(&"submerged_ticks".into()) else { return Err(AttachmentError::Decode); };
            let Some(Tag::Long(checked_at)) = data.get(&"checked_at".into()) else { return Err(AttachmentError::Decode); };
            Ok(Incubation {
                kind: kind.to_string().map_err(|_| AttachmentError::Decode)?,
                owner: owner.as_slice().try_into().map_err(|_| AttachmentError::Decode)?,
                submerged_ticks: *submerged_ticks,
                checked_at: *checked_at,
            })
        },
    }),
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    for &(name, _) in super::fish::TYPES {
        if !super::fish::has_egg(name) { continue; }
        let item = registrar.item_key(&format!("mocreatures_horizon:{name}_egg"));
        registrar.item_part(item, FishEgg { kind: format!("mocreatures_horizon:{name}") });
    }
}

struct FishEgg { kind: String }

#[mod_api::horizon_part]
impl ItemPart for FishEgg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        let level = player.entity().level(host)?;
        let [x, y, z] = event.pos;
        let [dx, dy, dz] = event.face;
        let position = [f64::from(x + dx) + 0.5, f64::from(y + dy) + 0.15, f64::from(z + dz) + 0.5];
        if !super::fish::submerged(host, level, position) { return None; }
        place(host, player, event.hand, event.stack, &self.kind, position)
    }

    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        let position = target_water(host, player)?;
        place(host, player, event.hand, event.stack, &self.kind, position)
    }
}

pub(crate) fn target_water(host: &dyn mod_api::Host, player: PlayerRef) -> Option<[f64; 3]> {
    let entity = player.entity();
    let level = entity.level(host)?;
    if let Some(mut feet) = entity.position(host) {
        feet[1] += 0.12;
        if super::fish::submerged(host, level, feet) { return Some(feet); }
    }
    let eye = entity.eye_position(host)?;
    let view = entity.view_vector(host)?;
    (1..=18).map(|step| {
        let distance = f64::from(step) * 0.25;
        [eye[0] + view[0] * distance, eye[1] + view[1] * distance, eye[2] + view[2] * distance]
    }).take_while(|&at| level.line_of_sight(host, eye, at) == Some(true))
      .find(|&at| super::fish::submerged(host, level, at))
}

fn uuid_parts(player: PlayerRef) -> [i32; 4] {
    [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32)
}

fn place(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack, kind: &str, pos: [f64; 3]) -> Option<InteractionResult> {
    let level = player.entity().level(host)?;
    let dimension = level.dimension().id(host)?;
    let time = level.game_time(host)?;
    let nbt: Compound = [
        ("NoAI".into(), Tag::Byte(1)),
        ("NoGravity".into(), Tag::Byte(1)),
        ("PersistenceRequired".into(), Tag::Byte(1)),
        ("Invulnerable".into(), Tag::Byte(1)),
        ("Silent".into(), Tag::Byte(1)),
    ].into();
    host.transaction(|host, _| {
        let id = host.summon(&dimension, INCUBATING, pos, nbt).ok_or(())?;
        let incubation = Incubation { kind: kind.to_owned(), owner: uuid_parts(player), submerged_ticks: 0, checked_at: time };
        INCUBATION.set(host, Holder::Entity(id), incubation).map_err(|_| ())?;
        super::eggs::spend_one(host, player, hand, stack)
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

pub fn retrieve(side: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let player = host.players().acting_player()?;
    let egg = host.entity(event.entity as u32)?;
    let Some(incubation) = INCUBATION.get_existing(host, Holder::Entity(egg.id())).ok()? else {
        return Some(InteractionResult::Consume);
    };
    if player.entity().is_crouching(host) != Some(true) || uuid_parts(player) != incubation.owner {
        return Some(InteractionResult::Consume);
    }
    let key = host.item_key(&Identifier::parse(&format!("{}_egg", incubation.kind)).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    let level = player.entity().level(host)?;
    let [x, y, z] = player.entity().position(host)?;
    host.transaction(|host, _| {
        level.spawn_item(host, x, y + 0.2, z, stack, 0).map_err(|_| ())?.ok_or(())?;
        egg.discard(host).then_some(()).ok_or(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.game_time(host) else { return; };
    if time % 20 != 0 { return; }
    let Some(dimension) = level.dimension().id(host) else { return; };
    let Ok(eggs) = host.query(&INCUBATION) else { return; };
    for row in eggs.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(egg) = row.holder else { continue; };
        if egg.level(host) != Some(level) { continue; }
        let Some(pos) = egg.position(host) else { continue; };
        let mut timer = row.value.clone();
        let wet = super::fish::submerged(host, level, pos);
        let elapsed = time.saturating_sub(timer.checked_at).clamp(0, 20);
        timer.checked_at = time;
        if wet { timer.submerged_ticks += elapsed; }
        if !wet || timer.submerged_ticks < HATCH_TICKS {
            let _ = INCUBATION.set(host, Holder::Entity(egg.id()), timer);
            continue;
        }
        if !super::fish::is_fish(&timer.kind) { continue; }
        let nbt = [
            ("Age".into(), Tag::Int(-24_000)),
            ("Owner".into(), Tag::IntArray(timer.owner.to_vec())),
            ("PersistenceRequired".into(), Tag::Byte(1)),
        ].into();
        let _ = host.transaction(|host, _| {
            host.summon(&dimension, &timer.kind, pos, nbt).ok_or(())?;
            egg.discard(host).then_some(()).ok_or(())
        });
    }
}

pub struct FishEggRenderer;

impl EntityRenderer for FishEggRenderer {
    fn submit(&self, _: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        for (x, z) in [(-0.033, -0.025), (0.034, -0.021), (0.004, 0.033)] {
            super::color_box(draw, [x - 0.022, 0.008, z - 0.022], [x + 0.022, 0.049, z + 0.022], 0xcda45f);
            super::color_box(draw, [x - 0.008, 0.049, z - 0.009], [x + 0.010, 0.055, z + 0.010], 0xeed6a1);
        }
        Ok(())
    }
}

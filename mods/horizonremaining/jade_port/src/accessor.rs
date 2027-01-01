//! `BlockAccessorImpl`, `EntityAccessorImpl` and `EmptyAccessorImpl`.
use crate::config::{Id, WailaConfig};
use crate::names::tag_str;
use crate::trace::{BlockTarget, Clip};
use mod_api::*;

/// What only the game itself can tell the client half (`src/game/tick.rs`).
pub trait Native {
    fn clip(&self) -> Clip<'_>;
    /// `LightmapRenderState.darknessEffectScale`.
    fn darkness(&self) -> f32;
    /// `BlockState.getDestroyProgress` of the block looked at.
    fn destroy_progress(&self) -> f32;
    /// The same of the block being mined.
    fn breaking_step(&self) -> f32;
    /// `BlockState.getCloneItemStack` of the block looked at.
    fn clone_item(&self) -> Option<ItemStack>;
}

#[derive(Clone)]
pub struct BlockAcc {
    pub at: BlockTarget,
    pub state: BlockState,
    /// The block's id.
    pub id: String,
    pub be: Option<BlockEntityRef>,
    /// The block entity type's id.
    pub be_kind: String,
}

#[derive(Clone)]
pub struct EntityAcc {
    /// The parent of a dragon part.
    pub entity: EntityRef,
    pub raw: EntityRef,
    pub point: [f64; 3],
    pub kind: String,
    /// On the server; a client has `Ctx.living`.
    pub living: Option<LivingRef>,
    pub is_living: bool,
}

#[derive(Clone)]
pub enum What {
    Empty,
    Block(BlockAcc),
    Entity(EntityAcc),
}

#[derive(Clone)]
pub struct Accessor {
    pub what: What,
    pub rep: Option<ItemStack>,
    pub data: Compound,
    pub connected: bool,
    pub details: bool,
    pub verify: bool,
}

pub fn int(t: &Tag) -> Option<i64> {
    Some(match *t {
        Tag::Byte(v) => v.into(),
        Tag::Short(v) => v.into(),
        Tag::Int(v) => v.into(),
        Tag::Long(v) => v,
        Tag::Float(v) => f32::from_bits(v) as i64,
        Tag::Double(v) => f64::from_bits(v) as i64,
        _ => return None,
    })
}

pub fn field<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
    c.get(&key.into())
}

pub fn put(c: &mut Compound, key: &str, v: Tag) {
    c.insert(key.into(), v);
}

pub fn flag(c: &Compound, key: &str) -> bool {
    field(c, key).and_then(int).is_some_and(|v| v != 0)
}

/// `BlockAcc` at `at`, with `state` in place of the level's own for camouflage.
pub fn block_acc(host: &dyn Host, level: LevelRef, at: BlockTarget, state: BlockState) -> BlockAcc {
    let be = host.block_entity(level, at.pos);
    let be_kind = be.and_then(|b| b.kind(host)).map(|k| k.id(host)).unwrap_or_default();
    BlockAcc { at, state, id: state.block().id(host), be, be_kind }
}

pub fn entity_acc(host: &dyn Host, raw: EntityRef, point: [f64; 3]) -> EntityAcc {
    let entity = parent(host, raw);
    let kind = entity.kind(host).map(|k| k.id(host)).unwrap_or_default();
    let living = host.living(entity);
    // Every living entity's type has a default maximum health, and no other type.
    let is_living = living.is_some() || host.entity_type_default_attribute(&kind, "minecraft:max_health").is_some();
    EntityAcc { entity, raw, point, kind, living, is_living }
}

/// `CommonProxy.wrapPartEntityParent`.
pub fn parent(host: &dyn Host, e: EntityRef) -> EntityRef {
    let part = e.is_multipart(host) == Some(false) && e.kind(host).is_some_and(|k| k.id(host) == "minecraft:ender_dragon");
    let whole = || {
        let (level, at) = (e.level(host)?, e.position(host)?);
        let near = level.entities_in(host, at.map(|v| v - 16.0), at.map(|v| v + 16.0))?;
        near.into_iter().find(|d| d.parts(host).is_some_and(|p| p.iter().any(|p| p.id() == e.id())))
    };
    if part { whole().unwrap_or(e) } else { e }
}

impl BlockAcc {
    pub fn prop(&self, host: &dyn Host, name: &str) -> Option<String> {
        self.state.property(&host.block_states(), name).ok().flatten().map(String::from)
    }
    pub fn prop_int(&self, host: &dyn Host, name: &str) -> Option<i32> {
        self.prop(host, name)?.parse().ok()
    }
    pub fn path(&self) -> &str {
        self.id.split_once(':').map_or(self.id.as_str(), |p| p.1)
    }
    pub fn side(&self) -> &'static str {
        match self.at.hit.face {
            [0, -1, 0] => "down",
            [0, 1, 0] => "up",
            [0, 0, -1] => "north",
            [0, 0, 1] => "south",
            [-1, 0, 0] => "west",
            _ => "east",
        }
    }
    pub fn nbt(&self, host: &dyn Host) -> Option<Compound> {
        self.be?.data(host)
    }
    pub fn is_be(&self, path: &str) -> bool {
        self.be.is_some() && self.be_kind.strip_prefix("minecraft:") == Some(path)
    }
    /// `AbstractFurnaceBlockEntity`.
    pub fn is_furnace(&self) -> bool {
        ["furnace", "smoker", "blast_furnace"].iter().any(|k| self.is_be(k))
    }
    pub fn is_chest(&self) -> bool {
        self.is_be("chest") || self.is_be("trapped_chest")
    }
    /// A vanilla block entity that is a `Container`.
    pub fn is_container(&self) -> bool {
        const KINDS: [&str; 16] = [
            "chest", "trapped_chest", "barrel", "shulker_box", "dispenser", "dropper", "hopper", "crafter",
            "brewing_stand", "furnace", "smoker", "blast_furnace", "chiseled_bookshelf", "shelf", "decorated_pot",
            "jukebox",
        ];
        KINDS.iter().any(|k| self.is_be(k))
    }
    /// `BaseContainerBlockEntity`, whose lock counts.
    pub fn has_lock(&self) -> bool {
        self.is_container() && !["chiseled_bookshelf", "shelf", "decorated_pot", "jukebox"].iter().any(|k| self.is_be(k))
    }
    /// `SelectableSlotContainer.getHitSlot`.
    pub fn hit_slot(&self, facing: &str) -> Option<i32> {
        let rows = if self.path() == "chiseled_bookshelf" { 2 } else { 1 };
        let side = self.side();
        if side != facing {
            return None;
        }
        let f = self.at.hit.face;
        let p: [f64; 3] = std::array::from_fn(|i| self.at.hit.point[i] - f64::from(self.at.pos[i] + f[i]));
        let x = match side {
            "north" => 1.0 - p[0],
            "south" => p[0],
            "west" => p[2],
            "east" => 1.0 - p[2],
            _ => return None,
        };
        let section = |v: f64, n: i32| ((v as f32 * 16.0 / (16.0 / n as f32)).floor() as i32).clamp(0, n - 1);
        Some(section(x, 3) + section(1.0 - p[1], rows) * 3)
    }
}

impl EntityAcc {
    pub fn path(&self) -> &str {
        self.kind.split_once(':').map_or(self.kind.as_str(), |p| p.1)
    }
    pub fn is(&self, path: &str) -> bool {
        self.kind.strip_prefix("minecraft:") == Some(path)
    }
    pub fn any(&self, paths: &[&str]) -> bool {
        paths.iter().any(|p| self.is(p))
    }
    /// `AbstractHorse`.
    pub fn is_horse(&self) -> bool {
        self.any(&[
            "horse", "donkey", "mule", "llama", "trader_llama", "camel", "camel_husk", "skeleton_horse", "zombie_horse",
        ])
    }
    /// `OwnableEntity`.
    pub fn is_ownable(&self) -> bool {
        self.is_horse() || self.any(&["wolf", "cat", "parrot", "nautilus", "zombie_nautilus"])
    }
    /// `ContainerEntity`.
    pub fn is_container(&self) -> bool {
        self.any(&["chest_minecart", "hopper_minecart"])
            || self.path().ends_with("_chest_boat")
            || self.path().ends_with("_chest_raft")
    }
}

impl Accessor {
    pub fn empty() -> Self {
        Self { what: What::Empty, rep: None, data: Compound::new(), connected: false, details: false, verify: false }
    }
    pub fn block(&self) -> Option<&BlockAcc> {
        match &self.what {
            What::Block(b) => Some(b),
            _ => None,
        }
    }
    pub fn entity(&self) -> Option<&EntityAcc> {
        match &self.what {
            What::Entity(e) => Some(e),
            _ => None,
        }
    }
    pub fn point(&self) -> Option<[f64; 3]> {
        match &self.what {
            What::Block(b) => Some(b.at.hit.point),
            What::Entity(e) => Some(e.point),
            What::Empty => None,
        }
    }
    /// `verifyData`.
    pub fn verify_data(&self, data: &Compound) -> bool {
        let get = |k: &str| field(data, k).and_then(int);
        if !self.verify {
            return true;
        }
        match &self.what {
            What::Block(b) => ["x", "y", "z"].iter().zip(b.at.pos).all(|(k, v)| get(k).unwrap_or(0) == i64::from(v)),
            What::Entity(e) => get("EntityId") == Some(i64::from(e.entity.id())),
            What::Empty => true,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Tag> {
        field(&self.data, key)
    }
    pub fn int(&self, key: &str) -> Option<i32> {
        self.get(key).and_then(int).map(|v| v as i32)
    }
}

/// `encodeAsNbt` of a stack; an empty compound for none. The count is apart, as a
/// collected stack can hold more than an item allows.
pub fn put_item(host: &dyn Host, s: Option<&ItemStack>, count: i64) -> Tag {
    let mut c = Compound::new();
    if let Some(nbt) = s.and_then(|s| s.to_nbt(host)) {
        put(&mut c, "item", Tag::Compound(nbt));
        put(&mut c, "n", Tag::Long(count));
    }
    Tag::Compound(c)
}

pub fn get_item(host: &dyn Host, t: &Tag) -> Option<(ItemStack, i64)> {
    let Tag::Compound(nbt) = t.get("item")? else { return None };
    Some((ItemStack::from_nbt(host, nbt)?, t.get("n").and_then(int).unwrap_or(1)))
}

pub const SLOTS: [(EquipmentSlot, &str); 8] = [
    (EquipmentSlot::MainHand, "mainhand"),
    (EquipmentSlot::OffHand, "offhand"),
    (EquipmentSlot::Feet, "feet"),
    (EquipmentSlot::Legs, "legs"),
    (EquipmentSlot::Chest, "chest"),
    (EquipmentSlot::Head, "head"),
    (EquipmentSlot::Body, "body"),
    (EquipmentSlot::Saddle, "saddle"),
];

/// What Java's client knows of a living entity from its synced data, attributes and equipment.
/// Horizon's client has them for the local player only, so the answer brings them along.
pub fn living_view(host: &dyn Host, e: &EntityAcc) -> Option<Tag> {
    let l = e.living?;
    let mut c = Compound::new();
    let mut number = |k: &str, v: Option<f64>| {
        if let Some(v) = v {
            put(&mut c, k, Tag::Double(v.to_bits()));
        }
    };
    number("health", l.health(host).map(f64::from));
    number("max", l.max_health(host).map(f64::from));
    number("armor", l.attribute_value(host, "minecraft:armor"));
    number("jump", l.attribute_base(host, "minecraft:jump_strength"));
    number("speed", l.attribute_base(host, "minecraft:movement_speed"));
    put(&mut c, "frozen", Tag::Int(e.entity.ticks_frozen(host).unwrap_or(0)));
    put(&mut c, "baby", Tag::Byte(i8::from(l.baby(host) == Some(true))));
    put(&mut c, "alive", Tag::Byte(i8::from(e.entity.is_alive(host) != Some(false))));
    for (slot, name) in SLOTS {
        if let Some(s) = l.equipment(host, slot) {
            put(&mut c, name, put_item(host, Some(&s), s.count().into()));
        }
    }
    Some(Tag::Compound(c))
}

/// The client's side of `living_view`.
pub struct Living<'a>(std::borrow::Cow<'a, Tag>);

impl Living<'_> {
    pub fn number(&self, key: &str) -> Option<f64> {
        match self.0.get(key)? {
            Tag::Double(v) => Some(f64::from_bits(*v)),
            t => int(t).map(|v| v as f64),
        }
    }
    pub fn is(&self, key: &str) -> bool {
        self.number(key) == Some(1.0)
    }
    pub fn equipment(&self, host: &dyn Host, slot: EquipmentSlot) -> Option<ItemStack> {
        let name = SLOTS.iter().find(|s| s.0 == slot)?.1;
        get_item(host, self.0.get(name)?).map(|s| s.0)
    }
}

/// Everything a component provider is given.
pub struct Ctx<'a> {
    pub h: &'a dyn ClientHost,
    pub n: &'a dyn Native,
    pub a: &'a Accessor,
    pub cfg: &'a WailaConfig,
}

pub fn id(s: &str) -> Id {
    Id::parse(s).unwrap_or_else(|| Id { ns: "jade".into(), path: "invalid".into() })
}

impl Ctx<'_> {
    pub fn on(&self, key: &str) -> bool {
        self.cfg.plugin.get(&id(key))
    }
    pub fn mode(&self, key: &str) -> String {
        self.cfg.plugin.name(&id(key)).to_string()
    }
    pub fn int(&self, key: &str) -> i32 {
        self.cfg.plugin.int(&id(key))
    }
    pub fn tick_rate(&self) -> f32 {
        self.h.tick_rate().map_or(20.0, |rate| rate.tick_rate)
    }
    pub fn item(&self, id: &str) -> Option<ItemStack> {
        self.h.item_key(&Identifier::parse(id).ok()?).map(ItemStack::of)
    }
    /// `accessor.getPickedResult`.
    pub fn picked(&self) -> Option<ItemStack> {
        if self.a.rep.is_some() {
            return self.a.rep.clone();
        }
        match &self.a.what {
            What::Block(b) => crate::client::clone_item(self, b),
            What::Entity(e) => {
                e.entity.pick_result(self.h).or_else(|| self.a.get("$pick").and_then(|t| get_item(self.h, t)).map(|i| i.0))
            }
            What::Empty => None,
        }
    }
    pub fn living(&self) -> Option<Living<'_>> {
        use std::borrow::Cow;
        self.a.entity().filter(|e| e.is_living).map(|e| {
            Living(match self.a.get("$living") {
                Some(t) => Cow::Borrowed(t),
                None => Cow::Owned(crate::seen::view(self.h, e)),
            })
        })
    }
    /// The saved data of the entity, as the server half sent it along.
    pub fn nbt(&self, key: &str) -> Option<&Tag> {
        self.a.get("$nbt")?.get(key)
    }
    pub fn nbt_str(&self, key: &str) -> Option<String> {
        self.nbt(key).and_then(tag_str)
    }
}

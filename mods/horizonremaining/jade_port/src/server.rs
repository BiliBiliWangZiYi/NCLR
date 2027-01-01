//! The server half: `handleRequest` of both accessors and every
//! `IServerDataProvider`. The values are plain NBT where Java writes a byte array.
use crate::accessor::*;
use crate::names::tag_str;
use crate::net;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

const MAX_SIZE: usize = 54;

/// `JadeMobEffectInstance`: when an effect was added and last changed, by entity and effect.
pub static EFFECT_TIMES: Mutex<Option<HashMap<(u32, String), (i64, i64)>>> = Mutex::new(None);

pub struct Req<'a> {
    pub host: &'a mut dyn ServerHost,
    pub player: PlayerRef,
    pub level: LevelRef,
    pub a: Accessor,
    pub wanted: Vec<String>,
}

fn text_tag(host: &dyn Host, t: &Text) -> Option<Tag> {
    host.text_to_nbt(t).ok()
}

fn list<'a>(c: &'a Compound, key: &str) -> &'a [Tag] {
    match field(c, key) {
        Some(Tag::List(l)) => l,
        _ => &[],
    }
}

/// The stacks of an `Items` list in slot order.
fn items(host: &dyn Host, nbt: &Compound, key: &str) -> Vec<(i64, ItemStack)> {
    let mut out: Vec<(i64, ItemStack)> = list(nbt, key)
        .iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            Some((t.get("Slot").and_then(int).unwrap_or(0) & 255, ItemStack::from_saved_nbt(host, c)?))
        })
        .collect();
    out.sort_by_key(|i| i.0);
    out
}

fn one_item(host: &dyn Host, nbt: &Compound, key: &str) -> Option<ItemStack> {
    match field(nbt, key) {
        Some(Tag::Compound(c)) => ItemStack::from_saved_nbt(host, c),
        _ => None,
    }
}

/// `ItemCollector.SHOWN`.
fn shown(s: &ItemStack) -> bool {
    use crate::names::{component, custom_data};
    if component(s, "minecraft:tooltip_display").and_then(|t| t.get("hide_tooltip")).and_then(int) == Some(1) {
        return false;
    }
    let modelled = ["minecraft:custom_model_data", "minecraft:item_model"].iter().any(|c| component(s, c).is_some());
    !(modelled && custom_data(s).and_then(|d| d.get("__JadeClear")).and_then(int) == Some(1))
}

/// `ItemCollector.update` for a container read whole: equal stacks merged in first-seen order.
fn collect(stacks: impl IntoIterator<Item = ItemStack>, sort: bool) -> Vec<(ItemStack, i64)> {
    let mut out: Vec<(ItemStack, i64)> = Vec::new();
    for s in stacks.into_iter().filter(shown) {
        let n = i64::from(s.count());
        match out.iter_mut().find(|o| o.0.same_item(&s) && o.0.same_components(&s)) {
            Some(o) => o.1 += n,
            None => out.push((s, n)),
        }
    }
    if sort {
        out.sort_by_key(|o| -o.1);
    }
    out.truncate(MAX_SIZE);
    out
}

/// `Map.Entry<Identifier, List<ViewGroup>>` with one group.
fn group(provider: &str, views: Vec<Tag>, extra: Option<Compound>) -> Tag {
    let mut g = Compound::new();
    put(&mut g, "views", Tag::List(views));
    if let Some(e) = extra {
        put(&mut g, "extra", Tag::Compound(e));
    }
    Tag::compound([("id", Tag::String(provider.into())), ("groups", Tag::List(vec![Tag::Compound(g)]))])
}

impl Req<'_> {
    fn wants(&self, uid: &str) -> bool {
        self.wanted.iter().any(|w| w == uid)
    }
    fn put(&mut self, uid: &str, v: Tag) {
        put(&mut self.a.data, uid, v);
    }
    fn exempt(&self) -> bool {
        self.player.is_creative(self.host) == Some(true) || self.player.is_spectator(self.host) == Some(true)
    }

    fn put_views(&mut self, provider: &str, stacks: Vec<(ItemStack, i64)>) {
        let views = stacks.iter().map(|(s, n)| put_item(self.host, Some(s), *n)).collect();
        self.put("minecraft:item_storage", group(provider, views, None));
    }

    /// The other half of a double chest and whether it comes first (`ChestBlock.getContainer`).
    fn chest_partner(&self, b: &BlockAcc) -> Option<(BlockEntityRef, bool)> {
        let half = b.prop(self.host, "type")?;
        let d = match b.prop(self.host, "facing")?.as_str() {
            "north" => [1, 0],
            "east" => [0, 1],
            "south" => [-1, 0],
            _ => [0, -1],
        };
        // The connected direction is clockwise for the left half, counter-clockwise for the right.
        let s = match half.as_str() {
            "left" => 1,
            "right" => -1,
            _ => return None,
        };
        let p = b.at.pos;
        let at = [p[0] + d[0] * s, p[1], p[2] + d[1] * s];
        let state = self.level.block_state(self.host, at)?;
        let other = state.property(&self.host.block_states(), "type").ok().flatten().map(String::from);
        let same = state.block() == b.state.block() && other.is_some_and(|o| o != "single" && o != half);
        same.then(|| self.host.block_entity(self.level, at)).flatten().map(|be| (be, half == "left"))
    }

    fn item_storage_block(&mut self, b: &BlockAcc) {
        const UID: &str = "minecraft:item_storage.default";
        let sort = flag(&self.a.data, "SortItems");
        let nbt = b.nbt(self.host).unwrap_or_default();
        if b.is_furnace() {
            return;
        }
        if b.is_be("campfire") {
            let times = |key: &str| match field(&nbt, key) {
                Some(Tag::IntArray(v)) => v.clone(),
                _ => vec![0; 4],
            };
            let (done, total) = (times("CookingTimes"), times("CookingTotalTimes"));
            let get = |v: &[i32], i: i64| v.get(i as usize).copied().unwrap_or(0);
            let views = items(self.host, &nbt, "Items")
                .into_iter()
                .map(|(slot, s)| {
                    let mut t = put_item(self.host, Some(&s), i64::from(s.count()));
                    if let Tag::Compound(c) = &mut t {
                        put(c, "cooking", Tag::Int(get(&total, slot) - get(&done, slot)));
                    }
                    t
                })
                .collect();
            return self.put("minecraft:item_storage", group("minecraft:campfire", views, None));
        }
        if b.id == "minecraft:composter" {
            let ready = b.prop_int(self.host, "level") == Some(8);
            let id = Identifier::parse("minecraft:bone_meal").ok();
            let meal = id.and_then(|i| self.host.item_key(&i)).filter(|_| ready).map(ItemStack::of);
            return self.put_views(UID, collect(meal, sort));
        }
        if b.is_be("ender_chest") {
            let stacks: Vec<ItemStack> = self.player.ender_chest(self.host).into_iter().flatten().map(|s| s.1).collect();
            return self.put_views(UID, collect(stacks, sort));
        }
        if !b.is_container() {
            return;
        }
        if field(&nbt, "LootTable").is_some() {
            return self.put("Loot", Tag::Byte(1));
        }
        if b.has_lock() && !self.exempt() && field(&nbt, "lock").is_some() {
            return self.put("Locked", Tag::Byte(1));
        }
        let mut stacks: Vec<ItemStack> = match b.be_kind.as_str() {
            "minecraft:decorated_pot" => one_item(self.host, &nbt, "item").into_iter().collect(),
            "minecraft:jukebox" => one_item(self.host, &nbt, "RecordItem").into_iter().collect(),
            _ => items(self.host, &nbt, "Items").into_iter().map(|i| i.1).collect(),
        };
        if let Some((be, first)) = self.chest_partner(b).filter(|_| b.is_chest()) {
            let other = be.data(self.host).unwrap_or_default();
            let mut o: Vec<ItemStack> = items(self.host, &other, "Items").into_iter().map(|i| i.1).collect();
            if first {
                o.append(&mut stacks);
                stacks = o;
            } else {
                stacks.append(&mut o);
            }
        }
        self.put_views(UID, collect(stacks, sort));
    }

    /// The vanilla blocks Fabric gives a fluid storage: the cauldrons.
    fn fluid_storage_block(&mut self, b: &BlockAcc) {
        const BUCKET: i64 = 81000;
        let (fluid, amount) = match b.id.as_str() {
            "minecraft:cauldron" => ("minecraft:empty", 0),
            "minecraft:lava_cauldron" => ("minecraft:lava", BUCKET),
            "minecraft:water_cauldron" => {
                ("minecraft:water", BUCKET / 3 * i64::from(b.prop_int(self.host, "level").unwrap_or(3)))
            }
            _ => return,
        };
        let view = Tag::compound([
            ("fluid", Tag::String(fluid.into())),
            ("amount", Tag::Long(amount)),
            ("capacity", Tag::Long(BUCKET)),
        ]);
        self.put("minecraft:fluid_storage", group("minecraft:fluid_storage.default", vec![view], None));
    }

    /// `ObjectNameProvider.BlockData.streamData`.
    fn object_name(&mut self, b: &BlockAcc) {
        let Some(nbt) = b.nbt(self.host) else { return };
        let mut name = field(&nbt, "CustomName").cloned();
        if b.is_chest() {
            if let Some((be, first)) = self.chest_partner(b) {
                let other = be.data(self.host).and_then(|n| field(&n, "CustomName").cloned());
                name = if first { other.or(name) } else { name.or(other) };
            }
        }
        if let Some(n) = name.or_else(|| field(&nbt, "components")?.get("minecraft:item_name").cloned()) {
            self.put("jade:object_name", n);
        }
    }

    fn block(&mut self, b: &BlockAcc) {
        let nbt = b.nbt(self.host).unwrap_or_default();
        let n = |key: &str| field(&nbt, key).and_then(int).unwrap_or(0);
        if self.wants("jade:object_name") {
            self.object_name(b);
        }
        if self.wants("minecraft:brewing_stand") && b.is_be("brewing_stand") {
            let v = Tag::compound([("fuel", Tag::Int(n("Fuel") as i32)), ("time", Tag::Int(n("BrewTime") as i32))]);
            self.put("minecraft:brewing_stand", v);
        }
        if self.wants("minecraft:beehive") && b.is_be("beehive") {
            let bees = list(&nbt, "bees").len() as i32;
            self.put("minecraft:beehive", Tag::Int(if bees == 3 { bees } else { -bees }));
        }
        let master = self.player.can_use_game_master_blocks(self.host) == Some(true);
        if self.wants("minecraft:command_block") && b.is_be("command_block") && master {
            let mut c = field(&nbt, "Command").and_then(tag_str).unwrap_or_default();
            if c.encode_utf16().count() > 40 {
                let cut: Vec<u16> = c.encode_utf16().take(37).collect();
                c = String::from_utf16_lossy(&cut) + "...";
            }
            self.put("minecraft:command_block", Tag::String(c.as_str().into()));
        }
        if self.wants("minecraft:hopper_lock") && b.is_be("hopper") {
            let locked = b.prop(self.host, "enabled").as_deref() == Some("false");
            self.put("minecraft:hopper_lock", Tag::Byte(i8::from(locked)));
        }
        for (uid, kind, key) in
            [("minecraft:jukebox", "jukebox", "RecordItem"), ("minecraft:lectern", "lectern", "Book")]
        {
            if self.wants(uid) && b.is_be(kind) {
                let s = one_item(self.host, &nbt, key);
                self.put(uid, put_item(self.host, s.as_ref(), 1));
            }
        }
        if self.wants("minecraft:redstone") {
            if b.is_be("comparator") {
                self.put("minecraft:redstone", Tag::Int(n("OutputSignal") as i32));
            } else if b.is_be("calibrated_sculk_sensor") {
                let back = match b.prop(self.host, "facing").as_deref() {
                    Some("north") => Direction::South,
                    Some("south") => Direction::North,
                    Some("west") => Direction::East,
                    _ => Direction::West,
                };
                let o = back.normal();
                let at = std::array::from_fn(|i| b.at.pos[i] + o[i]);
                if let Some(s) = self.level.signal(self.host, at, back) {
                    self.put("minecraft:redstone", Tag::Int(s));
                }
            }
        }
        if self.wants("minecraft:furnace") && b.is_furnace() {
            let all = items(self.host, &nbt, "Items");
            let slot = |i: i64| all.iter().find(|s| s.0 == i).map(|s| &s.1);
            let stacks = (0..3).map(|i| put_item(self.host, slot(i), slot(i).map_or(0, |s| s.count().into()))).collect();
            let v = Tag::compound([
                ("progress", Tag::Int(n("cooking_time_spent") as i32)),
                ("total", Tag::Int(n("cooking_total_time") as i32)),
                ("items", Tag::List(stacks)),
            ]);
            self.put("minecraft:furnace", v);
        }
        if self.wants("minecraft:shelf") && (b.is_be("chiseled_bookshelf") || b.is_be("shelf")) {
            if let Some(slot) = b.hit_slot(b.side()) {
                let s = items(self.host, &nbt, "Items").into_iter().find(|s| s.0 == i64::from(slot)).map(|s| s.1);
                self.put("minecraft:shelf", put_item(self.host, s.as_ref(), s.as_ref().map_or(0, |s| s.count().into())));
            }
        }
        if self.wants("minecraft:mob_spawner.cooldown") && b.is_be("trial_spawner") {
            let left = n("cooldown_ends_at") - self.level.game_time(self.host).unwrap_or(0);
            if b.prop(self.host, "trial_spawner_state").as_deref() == Some("cooldown") && left > 0 {
                self.put("minecraft:mob_spawner.cooldown", Tag::Int(left as i32));
            }
        }
        if self.wants("minecraft:item_storage") {
            self.item_storage_block(b);
        }
        if self.wants("minecraft:fluid_storage") {
            self.fluid_storage_block(b);
        }
        if self.wants("jade:loot_table") && self.player.permission_level(self.host) >= Some(2) {
            if let Some(table) = field(&nbt, "LootTable").and_then(tag_str) {
                let view = Tag::compound([("id", Tag::String(table.as_str().into())), ("seed", Tag::Long(n("LootTableSeed")))]);
                self.put("jade:loot_table", view);
            }
        }
        if self.wants("$fire") {
            if let Ok((ignite, burn)) = self.level.fire_odds(self.host, b.at.pos, b.state, Direction::Up) {
                self.put("$fire", Tag::IntArray(vec![ignite, burn]));
            }
        }
        if self.wants("$rep") {
            let min = b.at.pos.map(f64::from);
            let near = self.level.entities_in(self.host, min, min.map(|v| v + 1.0)).unwrap_or_default();
            let mut stacks = Vec::new();
            for e in near {
                let kind = e.kind(self.host).map(|k| k.id(self.host)).unwrap_or_default();
                let view = e.nbt(self.host).map(Tag::Compound);
                match kind.as_str() {
                    "minecraft:item_display" => stacks.extend(crate::client::shown_item(self.host, view.as_ref())),
                    "minecraft:block_display" => {
                        let id = crate::client::shown_block(view.as_ref());
                        let item = id.and_then(|id| Identifier::parse(&id).ok()).and_then(|id| self.host.item_key(&id));
                        stacks.extend(item.and_then(|i| ItemStack::new(i, 1)));
                    }
                    _ => {}
                }
            }
            if let Some(s) = crate::overlay::best_display(stacks) {
                self.put("$rep", put_item(self.host, Some(&s), 1));
            }
        }
    }

    fn entity(&mut self, e: &EntityAcc) {
        let nbt = e.entity.nbt(self.host).unwrap_or_default();
        let n = |key: &str| field(&nbt, key).and_then(int).unwrap_or(0);
        let positive = |v: i64| (v > 0).then_some(Tag::Int(v as i32));
        let animal = self.host.entity_type_is_animal(&e.kind);
        if let Some(p) = e.entity.pick_result(self.host) {
            self.put("$pick", put_item(self.host, Some(&p), 1));
        }
        let mut view = client_view(&nbt);
        let now = self.level.game_time(self.host).unwrap_or(0);
        if n("anger_end_time") > now || n("AngerTime") > 0 {
            put(&mut view, "$angry", Tag::Byte(1));
        }
        let memory = |k: &str| field(&nbt, "Brain").and_then(|b| b.get("memories")?.get(k)).is_some();
        if e.is("axolotl") && memory("minecraft:play_dead_ticks") {
            put(&mut view, "$dead", Tag::Byte(1));
        }
        self.put("$nbt", Tag::Compound(view));
        if self.wants("jade:loot_table") && e.living.is_some() && self.player.permission_level(self.host) >= Some(2) {
            let own = field(&nbt, "DeathLootTable").and_then(tag_str);
            let (ns, path) = e.kind.split_once(':').unwrap_or(("minecraft", &e.kind));
            let table = own.unwrap_or_else(|| format!("{ns}:entities/{path}"));
            self.put("jade:loot_table", Tag::compound([("id", Tag::String(table.as_str().into()))]));
        }
        if e.is("painting") {
            let v = field(&nbt, "variant").and_then(tag_str);
            if let Some(p) = v.and_then(|v| crate::harvest::painting(self.host, &v)) {
                self.put("$painting", p);
            }
        }
        if let Some(l) = living_view(self.host, e) {
            self.put("$living", l);
        }
        if self.wants("minecraft:animal_owner") && e.is_ownable() {
            if let Some(uuid) = e.living.and_then(|l| l.owner(self.host)) {
                let owner = self.host.entity_by_uuid(EntityUuid(uuid));
                let name = match owner {
                    Some(o) => crate::client::entity_name(self.host, &entity_acc(self.host, o, [0.0; 3]), None),
                    None => self.host.profile_by_uuid(uuid).map(|p| Text::literal(p.name)),
                };
                if let Some(t) = name.and_then(|n| text_tag(self.host, &n)) {
                    self.put("minecraft:animal_owner", t);
                }
            }
        }
        if let Some(l) = e.living {
            if self.wants("minecraft:potion_effects") {
                self.effects(e, l);
            }
            if self.wants("minecraft:entity_health") {
                let v = l.absorption(self.host).unwrap_or(0.0).max(0.0);
                self.put("minecraft:entity_health", Tag::Float(v.to_bits()));
            }
            if self.wants("minecraft:pet_armor") {
                if let Some(s) = l.equipment(self.host, EquipmentSlot::Body) {
                    self.put("minecraft:pet_armor", put_item(self.host, Some(&s), 1));
                }
            }
        }
        if self.wants("minecraft:mob_growth") {
            let left = if e.is("tadpole") { 24000 - n("Age") } else { -n("Age") };
            if let Some(t) = positive(left) {
                self.put("minecraft:mob_growth", t);
            }
        }
        if self.wants("minecraft:mob_breeding") {
            let t = if e.is("allay") {
                positive(n("DuplicationCooldown"))
            } else if animal && n("InLove") > 0 {
                Some(Tag::Int(-1))
            } else {
                positive(n("Age"))
            };
            if let Some(t) = t.filter(|_| animal || e.any(&["villager", "allay"])) {
                self.put("minecraft:mob_breeding", t);
            }
        }
        if self.wants("minecraft:villager_restock") && e.is("villager") {
            self.restock(&nbt);
        }
        if self.wants("minecraft:next_entity_drop") {
            let baby = n("Age") < 0;
            let (key, v) = match e.path() {
                "chicken" => ("NextEggIn", n("EggLayTime")),
                "armadillo" => ("NextScuteIn", n("scute_time")),
                "sniffer" => {
                    let brain = field(&nbt, "Brain").and_then(|b| b.get("memories")?.get("minecraft:sniff_cooldown")?.get("ttl"));
                    ("NextSniffIn", brain.and_then(int).unwrap_or(0))
                }
                _ => ("", 48000),
            };
            if v < 48000 && if key == "NextSniffIn" { v > 0 } else { !baby } {
                self.put(key, Tag::Int(v as i32));
            }
        }
        if self.wants("minecraft:zombie_villager") && e.is("zombie_villager") {
            if let Some(t) = positive(n("ConversionTime")) {
                self.put("minecraft:zombie_villager", t);
            }
        }
        if self.wants("minecraft:waxed") && e.is("copper_golem") && n("next_weather_age") == -2 {
            self.put("minecraft:waxed", Tag::Byte(1));
        }
        if self.wants("minecraft:item_storage") {
            let sort = flag(&self.a.data, "SortItems");
            if field(&nbt, "LootTable").is_some() && e.is_container() {
                self.put("Loot", Tag::Byte(1));
            } else if e.is_container() || e.is_horse() {
                let stacks = collect(items(self.host, &nbt, "Items").into_iter().map(|i| i.1), sort);
                self.put_views("minecraft:item_storage.default", stacks);
            }
        }
    }

    /// `StatusEffectsProvider.streamData`.
    fn effects(&mut self, e: &EntityAcc, l: LivingRef) {
        let times = EFFECT_TIMES.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        for x in l.effects(self.host).unwrap_or_default().iter().filter(|x| x.visible) {
            let id = x.id.id(self.host);
            if crate::access::hidden(|h| h.effects.contains(&id)) {
                continue;
            }
            let (add, update) = times.as_ref().and_then(|t| t.get(&(e.entity.id(), id.clone())).copied()).unwrap_or((0, 0));
            out.push(Tag::compound([
                ("id", Tag::String(id.as_str().into())),
                ("duration", Tag::Int(x.duration)),
                ("amplifier", Tag::Int(x.amplifier)),
                ("ambient", Tag::Byte(i8::from(x.ambient))),
                ("update", Tag::Long(update)),
                ("add", Tag::Long(add)),
            ]));
        }
        drop(times);
        if !out.is_empty() {
            self.put("minecraft:potion_effects", Tag::List(out));
        }
    }

    /// `VillagerRestockProvider.streamData`.
    fn restock(&mut self, nbt: &Compound) {
        let offers = field(nbt, "Offers").and_then(|o| o.get("Recipes"));
        let used = matches!(offers, Some(Tag::List(l)) if l.iter().any(|o| o.get("uses").and_then(int).unwrap_or(0) > 0));
        if !used {
            return;
        }
        let n = |key: &str| field(nbt, key).and_then(int).unwrap_or(0);
        let today = n("RestocksToday");
        let interval = if today < 2 { 2400 } else { 12000 };
        let now = self.level.game_time(self.host).unwrap_or(0);
        let left = if today == 0 { 0 } else { (n("LastRestock") + interval - now).max(0) };
        let v = Tag::compound([("today", Tag::Int(today as i32)), ("ticks", Tag::Int(left as i32))]);
        self.put("minecraft:villager_restock", v);
    }

    /// `handleRequest`; `false` when Java sends no answer.
    pub fn handle(&mut self, near: bool) -> bool {
        match self.a.what.clone() {
            What::Block(b) => {
                for (k, v) in ["x", "y", "z"].iter().zip(b.at.pos) {
                    self.put(k, Tag::Int(v));
                }
                if near {
                    self.put("BlockId", Tag::String(b.id.as_str().into()));
                    if !crate::access::hidden(|h| h.blocks.contains(&b.id)) {
                        self.block(&b);
                    }
                }
            }
            What::Entity(e) => {
                self.put("EntityId", Tag::Int(e.entity.id() as i32));
                if near && !crate::access::hidden(|h| h.entities.contains(&e.kind)) {
                    self.entity(&e);
                }
            }
            What::Empty => return false,
        }
        true
    }
}

/// The part of an entity's saved data that Java's client has in its synced fields.
fn client_view(nbt: &Compound) -> Compound {
    const KEYS: &[&str] = &[
        "VillagerData", "variant", "Item", "item", "block_state", "BlockState", "Strength", "AgeLocked", "Age",
        "weather_state", "SpawnData", "Color", "CollarColor", "Size", "Variant", "sound_variant", "description",
        "hide_description", "profile", "Sheared", "Type", "powered", "HasLeftHorn", "HasRightHorn", "HasNectar",
        "ConversionTime", "Pumpkin", "sheared", "Sitting", "Sleeping", "LastPoseTick", "state", "RabbitType",
    ];
    KEYS.iter().filter_map(|k| Some(((*k).into(), field(nbt, k)?.clone()))).collect()
}

/// `JadeServerPlayer`: whose handshake was accepted, and when a guest last asked.
static PLAYERS: Mutex<Option<HashMap<u128, i64>>> = Mutex::new(None);

/// `jade$isConnected`: the player's client said hello.
pub fn is_connected(uuid: u128) -> bool {
    PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains_key(&uuid))
}

pub fn left(uuid: u128) {
    if let Some(m) = PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&uuid);
    }
}

/// `ClientHandshakePacket.handle`.
fn hello(host: &mut dyn ServerHost, player: PlayerRef, version: &str) {
    if version != net::PROTOCOL {
        let line = crate::text::tr("jade.protocolMismatch", [Text::literal(env!("CARGO_PKG_VERSION"))]);
        let _ = player.tell(host, line);
        return;
    }
    PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(player.uuid(), 0);
    let config = crate::state::server_overrides();
    let blocks = crate::harvest::collect_shearable(host);
    let list = |v: Vec<String>| Tag::List(v.into_iter().map(|s| Tag::String(s.as_str().into())).collect());
    let mut c = Compound::new();
    put(&mut c, "config", Tag::String(config.as_str().into()));
    put(&mut c, "shearable", list(blocks));
    net::to_player(host, player, net::WELCOME, net::write(c));
}

/// `Jade.registerGameRules`.
pub static MAX_POSITION_DEVIATION: std::sync::OnceLock<IntGameRuleKey> = std::sync::OnceLock::new();

/// `Jade.tryAcquireRequest`: one request in 50 ms, but as many as they like from a world's owner.
fn may_ask(host: &dyn ServerHost, player: PlayerRef) -> bool {
    if player.is_singleplayer_owner(host) {
        return true;
    }
    let mut all = PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::now_ms();
    let last = all.get_or_insert_default().entry(player.uuid()).or_insert(0);
    let ok = now - *last >= 50;
    if ok {
        *last = now;
    }
    ok
}

/// One packet from a client; `None` when it cannot be read.
pub fn receive(host: &mut dyn ServerHost, player: PlayerRef, channel: &str, bytes: &[u8]) -> Option<()> {
    let c = net::read(bytes)?;
    if channel == net::HELLO {
        hello(host, player, &field(&c, "version").and_then(tag_str)?);
        return Some(());
    }
    if !may_ask(host, player) {
        return Some(());
    }
    let level = player.level(host)?;
    let ints = |k: &str| match field(&c, k) {
        Some(Tag::IntArray(v)) => <[i32; 3]>::try_from(v.as_slice()).ok(),
        _ => None,
    };
    let point: [f64; 3] = match field(&c, "point") {
        Some(Tag::List(l)) if l.len() == 3 => std::array::from_fn(|i| match l[i] {
            Tag::Double(v) => f64::from_bits(v),
            _ => 0.0,
        }),
        _ => return None,
    };
    let at = player.entity().position(host)?;
    let owner = player.is_singleplayer_owner(host);
    let deviation = MAX_POSITION_DEVIATION.get().and_then(|key| level.game_rule_int(host, *key)).unwrap_or(21);
    let [block_reach, entity_reach] = crate::access::reach(host, player.entity());
    let far = |pos: [f64; 3], reach: f64| {
        !owner && (0..3).map(|i| (pos[i].floor() - at[i].floor()).powi(2)).sum::<f64>() > (reach + f64::from(deviation)).powi(2)
    };
    let (what, near) = if channel == net::REQUEST_BLOCK {
        let pos = ints("pos")?;
        let near = !far(pos.map(f64::from), block_reach) && level.is_loaded(host, pos);
        let state = if near { level.block_state(host, pos)? } else { host.block_state_default(host.block_key("minecraft:air")?)? };
        let target = crate::BlockTarget { pos, hit: BlockHit::new(point, ints("face")?, false) };
        (What::Block(block_acc(host, level, target, state)), near)
    } else {
        let id = field(&c, "id").and_then(int)? as u32;
        let around = |d: f64| level.entities_in(host, point.map(|v| v - d), point.map(|v| v + d)).unwrap_or_default();
        let found = [16.0, 64.0].into_iter().find_map(|d| around(d).into_iter().find(|e| e.id() == id))?;
        let near = !far(found.position(host)?, entity_reach);
        (What::Entity(entity_acc(host, found, point)), near)
    };
    let mut data = Compound::new();
    if flag(&c, "SortItems") {
        put(&mut data, "SortItems", Tag::Byte(1));
    }
    let a = Accessor { what, data, details: flag(&c, "details"), ..Accessor::empty() };
    let wanted = list(&c, "providers").iter().filter_map(tag_str).collect();
    let mut r = Req { host, player, level, a, wanted };
    if r.handle(near) {
        let data = std::mem::take(&mut r.a.data);
        net::send_data(host, player, data);
    }
    Some(())
}

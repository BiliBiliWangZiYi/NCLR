//! Bounded server-side Fabric runtime: lifecycle, gameplay callbacks, commands,
//! custom payloads and block entity events. Every callback runs in the guest VM
//! with only the objects built here; no socket, filesystem or native pointer is
//! granted to guest code.
use super::*;
use game::at;
use hzr_java_runtime::Signature;
use serde::Deserialize;
use std::collections::BTreeMap;

const SERVER: &str = "net/minecraft/server/MinecraftServer";
const SERVER_LEVEL: &str = "net/minecraft/server/level/ServerLevel";
const SERVER_PLAYER: &str = "net/minecraft/server/level/ServerPlayer";
const CONNECTION: &str = "net/minecraft/server/network/ServerGamePacketListenerImpl";
const PACKET_SENDER: &str = "net/fabricmc/fabric/api/networking/v1/PacketSender";
const SERVER_CTX: &str = "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking$Context";
const PLAYER_LIST: &str = "net/minecraft/server/players/PlayerList";
const INTERACTION_RESULT: &str = "net/minecraft/world/InteractionResult";
const HAND: &str = "net/minecraft/world/InteractionHand";
const DIRECTION: &str = "net/minecraft/core/Direction";
const POS: &str = "net/minecraft/core/BlockPos";
const VEC3: &str = "net/minecraft/world/phys/Vec3";
const VEC2: &str = "net/minecraft/world/phys/Vec2";
const BLOCK_HIT: &str = "net/minecraft/world/phys/BlockHitResult";
const ENTITY_HIT: &str = "net/minecraft/world/phys/EntityHitResult";
const HIT_TYPE: &str = "net/minecraft/world/phys/HitResult$Type";
const STATE: &str = "net/minecraft/world/level/block/state/BlockState";
const BLOCK: &str = "net/minecraft/world/level/block/Block";
const BLOCK_ENTITY: &str = "net/minecraft/world/level/block/entity/BlockEntity";
const ENTITY: &str = "net/minecraft/world/entity/Entity";
const LEVEL: &str = "net/minecraft/world/level/Level";
const PLAYER: &str = "net/minecraft/world/entity/player/Player";
const ITEM: &str = "net/minecraft/world/item/Item";
const INVENTORY: &str = "net/minecraft/world/entity/player/Inventory";
const LIST: &str = "net/minecraft/core/NonNullList";
const DISPATCHER: &str = "com/mojang/brigadier/CommandDispatcher";
const BUILDER: &str = "com/mojang/brigadier/builder/ArgumentBuilder";
const LITERAL_BUILDER: &str = "com/mojang/brigadier/builder/LiteralArgumentBuilder";
const REQUIRED_BUILDER: &str = "com/mojang/brigadier/builder/RequiredArgumentBuilder";
const COMMANDS: &str = "net/minecraft/commands/Commands";
const SELECTION: &str = "net/minecraft/commands/Commands$CommandSelection";
const SOURCE_STACK: &str = "net/minecraft/commands/CommandSourceStack";
const CONTEXT: &str = "com/mojang/brigadier/context/CommandContext";
const STRING_ARG: &str = "com/mojang/brigadier/arguments/StringArgumentType";
const INTEGER_ARG: &str = "com/mojang/brigadier/arguments/IntegerArgumentType";
const LONG_ARG: &str = "com/mojang/brigadier/arguments/LongArgumentType";
const DOUBLE_ARG: &str = "com/mojang/brigadier/arguments/DoubleArgumentType";
const FLOAT_ARG: &str = "com/mojang/brigadier/arguments/FloatArgumentType";
const BOOL_ARG: &str = "com/mojang/brigadier/arguments/BoolArgumentType";
const ENTITY_ARG: &str = "net/minecraft/commands/arguments/EntityArgument";
const BLOCK_POS_ARG: &str = "net/minecraft/commands/arguments/BlockPosArgument";
const VEC3_ARG: &str = "net/minecraft/commands/arguments/coordinates/Vec3Argument";
const VEC2_ARG: &str = "net/minecraft/commands/arguments/coordinates/Vec2Argument";
const RESOURCE_ARG: &str = "net/minecraft/commands/arguments/ResourceLocationArgument";
const RESOURCE_OR_TAG_ARG: &str = "net/minecraft/commands/arguments/ResourceOrTagArgument";
const ITEM_ARG: &str = "net/minecraft/commands/arguments/item/ItemArgument";
const DIMENSION_ARG: &str = "net/minecraft/commands/arguments/DimensionArgument";
const GAME_PROFILE_ARG: &str = "net/minecraft/commands/arguments/GameProfileArgument";
const TIME_ARG: &str = "net/minecraft/commands/arguments/TimeArgument";
const COMPONENT_ARG: &str = "net/minecraft/commands/arguments/ComponentArgument";
const BRIGADIER_ARG: &str = "com/mojang/brigadier/arguments/ArgumentType";

const LIFECYCLE: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents";
const TICK: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents";
const PLAY: &str = "net/fabricmc/fabric/api/networking/v1/ServerPlayConnectionEvents";
const USE_BLOCK: &str = "net/fabricmc/fabric/api/event/player/UseBlockCallback";
const ATTACK_BLOCK: &str = "net/fabricmc/fabric/api/event/player/AttackBlockCallback";
const USE_ITEM: &str = "net/fabricmc/fabric/api/event/player/UseItemCallback";
const USE_ENTITY: &str = "net/fabricmc/fabric/api/event/player/UseEntityCallback";
const BLOCK_BREAK: &str = "net/fabricmc/fabric/api/event/player/PlayerBlockBreakEvents";
const BLOCK_ENTITY_EVENTS: &str =
    "net/fabricmc/fabric/api/event/lifecycle/v1/ServerBlockEntityEvents";
const COMMAND_REGISTRATION: &str = "net/fabricmc/fabric/api/command/v2/CommandRegistrationCallback";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerPlayerInfo {
    pub uuid: u128,
    pub name: String,
    pub entity_id: i32,
    pub dimension: String,
}
impl Default for ServerPlayerInfo {
    fn default() -> Self {
        Self {
            uuid: 0,
            name: String::new(),
            entity_id: 0,
            dimension: "minecraft:overworld".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntityInfo {
    pub id: i32,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerStack {
    pub item: String,
    pub count: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerValue {
    String(String),
    Integer(i32),
    Long(i64),
    Number(f64),
    Boolean(bool),
    Player(ServerPlayerInfo),
    Entity(ServerEntityInfo),
    Players(Vec<ServerPlayerInfo>),
    Entities(Vec<ServerEntityInfo>),
    Item(ServerStack),
    BlockPos([i32; 3]),
    Vec3([f64; 3]),
    Vec2([f64; 2]),
    Id(String),
    ResourceOrTag { tag: bool, id: String },
    Custom { kind: String, value: String },
    Dimension(String),
    Nbt(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServerCommandArg {
    pub name: String,
    pub value: ServerValue,
}

#[derive(Clone, Debug)]
pub struct ServerCommand {
    pub literals: Vec<String>,
    pub arguments: Vec<(String, String)>,
    pub usage: String,
    pub handler: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerFeedback {
    pub player: Option<u128>,
    pub text: String,
    pub success: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerOutgoing {
    pub player: u128,
    pub channel: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerCommandSource {
    pub player: Option<ServerPlayerInfo>,
    pub dimension: String,
    pub position: [f64; 3],
    pub rotation: [f32; 2],
    pub permission: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerInteractionResult {
    Pass,
    Success,
    SuccessServer,
    Consume,
    Fail,
    TryWithEmptyHand,
}
impl ServerInteractionResult {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Success => "SUCCESS",
            Self::SuccessServer => "SUCCESS_SERVER",
            Self::Consume => "CONSUME",
            Self::Fail => "FAIL",
            Self::TryWithEmptyHand => "TRY_WITH_EMPTY_HAND",
        }
    }
    pub fn from_name(name: &str) -> Self {
        match name.trim() {
            "SUCCESS" => Self::Success,
            "SUCCESS_SERVER" => Self::SuccessServer,
            "CONSUME" => Self::Consume,
            "FAIL" => Self::Fail,
            "TRY_WITH_EMPTY_HAND" => Self::TryWithEmptyHand,
            _ => Self::Pass,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct ServerMixinMeta {
    class: String,
    handler: String,
    descriptor: String,
    target: String,
    method: String,
    point: String,
    #[serde(default, rename = "static")]
    static_handler: bool,
}

#[derive(Clone, Debug)]
struct ServerMixinHook {
    class: String,
    handler: String,
    descriptor: String,
    params: Vec<MixinParam>,
    static_handler: bool,
}

#[derive(Clone, Copy, Debug)]
enum MixinParam {
    Target,
    Callback,
}

#[derive(Clone, Default)]
pub struct ServerState {
    pub active: bool,
    pub dedicated: bool,
    pub server: Value,
    pub overworld: Value,
    pub levels: BTreeMap<String, Value>,
    pub players: BTreeMap<u128, Value>,
    pub entities: BTreeMap<i32, Value>,
    pub sent: Vec<(u128, String, Value)>,
    pub feedback: Vec<ServerFeedback>,
    pub commands: Vec<ServerCommand>,
    pub tick: i64,
    mixin_hooks: BTreeMap<String, Vec<ServerMixinHook>>,
}

fn mixin_hook_key(target: &str, method: &str, point: &str) -> Option<&'static str> {
    let point = point.to_ascii_uppercase();
    let direction = match point.as_str() {
        "HEAD" => true,
        "TAIL" | "RETURN" => false,
        _ => return None,
    };
    Some(match (target, method) {
        ("net/minecraft/server/MinecraftServer", "tickServer") => {
            if direction { "server_tick_start" } else { "server_tick_end" }
        }
        ("net/minecraft/server/MinecraftServer", "stopServer") => {
            if direction { "server_stop_start" } else { "server_stop_end" }
        }
        ("net/minecraft/server/level/ServerLevel", "tick") => {
            if direction { "level_tick_start" } else { "level_tick_end" }
        }
        ("net/minecraft/server/level/ServerPlayer", "tick") => {
            if direction { "player_tick_start" } else { "player_tick_end" }
        }
        _ => return None,
    })
}

pub(super) fn load_mixin_hooks(
    h: &mut Host,
    classes: &Classes,
    warn: &mut impl FnMut(&str),
) {
    let expected = format!("assets/{}/nclr/fabric_runtime/server_mixins.json", h.namespace);
    let bytes = h.resources.get(&expected).or_else(|| {
        h.resources
            .iter()
            .find(|(path, _)| path.ends_with("/nclr/fabric_runtime/server_mixins.json"))
            .map(|(_, bytes)| bytes)
    });
    let Some(bytes) = bytes else {
        return;
    };
    if bytes.len() > 512 * 1024 {
        warn("server mixin metadata too large");
        return;
    }
    let metas: Vec<ServerMixinMeta> = match serde_json::from_slice(bytes) {
        Ok(metas) => metas,
        Err(error) => {
            warn(&format!("server mixin metadata: {error}"));
            return;
        }
    };
    if metas.len() > 128 {
        warn("server mixin metadata limit");
        return;
    }
    for meta in metas {
        if meta.class.len() > 512
            || meta.handler.len() > 128
            || meta.target.len() > 256
            || meta.method.len() > 128
            || meta.descriptor.len() > 1024
        {
            warn("server mixin entry size");
            continue;
        }
        let Some(key) = mixin_hook_key(&meta.target, &meta.method, &meta.point) else {
            continue;
        };
        let signature = match Signature::parse(&meta.descriptor) {
            Ok(signature) if signature.ret == "V" => signature,
            _ => {
                warn(&format!("server mixin {}: non-void or invalid handler", meta.handler));
                continue;
            }
        };
        if classes
            .method_index(&meta.class, &meta.handler, &meta.descriptor)
            .is_none()
        {
            warn(&format!("server mixin {}: missing handler {}", meta.class, meta.handler));
            continue;
        }
        if !meta.static_handler
            && classes.method_index(&meta.class, "<init>", "()V").is_none()
        {
            warn(&format!("server mixin {}: missing constructor", meta.class));
            continue;
        }
        let target_desc = format!("L{};", meta.target);
        let mut params = Vec::new();
        let mut supported = true;
        for arg in signature.args {
            if arg == target_desc {
                params.push(MixinParam::Target);
            } else if arg == "Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;" {
                params.push(MixinParam::Callback);
            } else {
                supported = false;
                break;
            }
        }
        if !supported {
            warn(&format!("server mixin {}: unsupported handler parameters", meta.handler));
            continue;
        }
        h.server
            .mixin_hooks
            .entry(key.to_owned())
            .or_default()
            .push(ServerMixinHook {
                class: meta.class,
                handler: meta.handler,
                descriptor: meta.descriptor,
                params,
                static_handler: meta.static_handler,
            });
    }
}

pub(super) fn roots(h: &Host) -> Vec<Value> {
    let s = &h.server;
    let mut roots = vec![s.server, s.overworld];
    roots.extend(s.levels.values().copied());
    roots.extend(s.players.values().copied());
    roots.extend(s.entities.values().copied());
    roots.extend(s.sent.iter().map(|(_, _, v)| *v));
    roots.extend(s.commands.iter().map(|c| c.handler));
    roots
}

pub(super) fn player_by_uuid(vm: &Vm, h: &Host, uuid: Value) -> Option<Value> {
    let text = vm.text(uuid).ok()?;
    h.server.players.values().copied().find(|p| {
        vm.obj(*p)
            .ok()
            .and_then(|o| o.get("#uuid"))
            .and_then(|u| vm.text(u).ok())
            == Some(text)
    })
}

pub(super) fn entity_by_id(h: &Host, id: i32) -> Option<Value> {
    h.server.entities.get(&id).copied()
}

pub(super) fn is_a(name: &str, parent: &str) -> bool {
    matches!(
        (name, parent),
        (SERVER_PLAYER, PLAYER | ENTITY | "net/minecraft/world/entity/LivingEntity")
            | (SERVER_LEVEL, LEVEL)
            | (SERVER, "java/lang/Object")
            | (
                CONNECTION,
                "net/minecraft/network/protocol/common/ServerCommonPacketListenerImpl"
                    | "net/minecraft/network/protocol/game/ServerGamePacketListener"
                    | "net/minecraft/network/PacketListener"
            )
            | (PACKET_SENDER, "java/lang/Object")
            | (SERVER_CTX, "java/lang/Object")
            | (PLAYER_LIST, "java/lang/Object")
            | (BLOCK_HIT | ENTITY_HIT, "net/minecraft/world/phys/HitResult")
            | (LITERAL_BUILDER | REQUIRED_BUILDER, BUILDER)
            | (STATE, "net/minecraft/world/level/block/state/StateHolder")
            | (BLOCK_ENTITY, "java/lang/Object")
            | (INTERACTION_RESULT, "java/lang/Object")
    )
}

fn direction_from(face: &str) -> &'static str {
    match face {
        "DOWN" | "down" | "-y" | "[0, -1, 0]" => "DOWN",
        "UP" | "up" | "y" | "[0, 1, 0]" => "UP",
        "NORTH" | "north" | "-z" | "[0, 0, -1]" => "NORTH",
        "SOUTH" | "south" | "z" | "[0, 0, 1]" => "SOUTH",
        "WEST" | "west" | "-x" | "[-1, 0, 0]" => "WEST",
        "EAST" | "east" | "x" | "[1, 0, 0]" => "EAST",
        _ => "UP",
    }
}
fn hand_name(hand: &str) -> &'static str {
    if hand.eq_ignore_ascii_case("off_hand") || hand.eq_ignore_ascii_case("offhand") || hand == "OFF_HAND" {
        "OFF_HAND"
    } else {
        "MAIN_HAND"
    }
}
fn dimension_or_default(dimension: &str) -> &str {
    if dimension.is_empty() {
        "minecraft:overworld"
    } else {
        dimension
    }
}
fn block_name(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else if id.is_empty() {
        "minecraft:air".into()
    } else {
        format!("minecraft:{id}")
    }
}

fn ensure_server(h: &mut Host, vm: &mut Vm, dedicated: bool) -> Result<Value> {
    if h.server.server == Null {
        let server = vm.alloc(SERVER)?;
        vm.set(server, "#dedicated", I(dedicated as i32))?;
        vm.set(server, "#tick", I(0))?;
        set_new(vm, server, "#players", LIST)?;
        h.server.server = server;
        h.server.dedicated = dedicated;
        h.server.active = true;
        let overworld = server_level(h, vm, server, "minecraft:overworld")?;
        h.server.overworld = overworld;
        vm.set(server, "overworld", overworld)?;
    } else if h.server.dedicated != dedicated {
        h.server.dedicated = dedicated;
        vm.set(h.server.server, "#dedicated", I(dedicated as i32))?;
    }
    Ok(h.server.server)
}

fn server_level(h: &mut Host, vm: &mut Vm, server: Value, dimension: &str) -> Result<Value> {
    let dimension = dimension_or_default(dimension);
    if let Some(&level) = h.server.levels.get(dimension) {
        return Ok(level);
    }
    let level = vm.alloc(SERVER_LEVEL)?;
    vm.set(level, "isClientSide", I(0))?;
    set_str(vm, level, "#dimension", dimension)?;
    vm.set(level, "#server", server)?;
    h.server.levels.insert(dimension.to_owned(), level);
    Ok(level)
}

fn empty_inventory(vm: &mut Vm) -> Result<Value> {
    let empty = game::empty(vm)?;
    let items = vec![empty; 41];
    let list = vm.sequence(LIST, &items)?;
    let main = vm.sequence(LIST, &items[..36])?;
    let inv = vm.alloc(INVENTORY)?;
    vm.set(inv, "#items", list)?;
    vm.set(inv, "items", main)?;
    vm.set(inv, "selected", I(0))?;
    Ok(inv)
}

fn player_object(
    vm: &mut Vm,
    h: &mut Host,
    info: &ServerPlayerInfo,
    server: Value,
    level: Value,
) -> Result<Value> {
    if let Some(&player) = h.server.players.get(&info.uuid) {
        vm.set(player, "#id", I(info.entity_id))?;
        set_str(vm, player, "#name", &info.name)?;
        vm.set(player, "level", level)?;
        h.server.entities.insert(info.entity_id, player);
        return Ok(player);
    }
    let player = vm.alloc(SERVER_PLAYER)?;
    let inv = empty_inventory(vm)?;
    vm.set(player, "inventory", inv)?;
    vm.set(player, "containerMenu", Null)?;
    vm.set(player, "level", level)?;
    vm.set(player, "#id", I(info.entity_id))?;
    set_intern(vm, player, "#uuid", "java/util/UUID", &format!("{:032x}", info.uuid))?;
    set_str(vm, player, "#name", &info.name)?;
    vm.set(player, "#sneak", I(0))?;
    vm.set(player, "#server", server)?;
    vm.set(inv, "player", player)?;
    h.server.players.insert(info.uuid, player);
    h.server.entities.insert(info.entity_id, player);
    Ok(player)
}

fn entity_object(vm: &mut Vm, h: &mut Host, info: &ServerEntityInfo, server: Value, level: Value) -> Result<Value> {
    if let Some(&entity) = h.server.entities.get(&info.id) {
        return Ok(entity);
    }
    let entity = vm.alloc(ENTITY)?;
    vm.set(entity, "#id", I(info.id))?;
    set_str(vm, entity, "#kind", &info.kind)?;
    vm.set(entity, "level", level)?;
    vm.set(entity, "#server", server)?;
    h.server.entities.insert(info.id, entity);
    Ok(entity)
}

fn stack_object(vm: &mut Vm, h: &Host, stack: &ServerStack) -> Result<Value> {
    if stack.count <= 0 || stack.item.is_empty() || stack.item == "minecraft:air" {
        return game::empty(vm);
    }
    let id = if stack.item.contains(':') {
        stack.item.clone()
    } else {
        format!("minecraft:{}", stack.item)
    };
    let item = if let Some(&v) = h.game.items.get(&id) {
        v
    } else {
        vm.intern(ITEM, &id)?
    };
    game::stack_from_item(vm, item, stack.count.clamp(1, 99))
}

fn pos_object(vm: &mut Vm, x: i32, y: i32, z: i32) -> Result<Value> {
    let pos = vm.alloc(POS)?;
    vm.set(pos, "x", I(x))?;
    vm.set(pos, "y", I(y))?;
    vm.set(pos, "z", I(z))?;
    Ok(pos)
}

fn vec3_object(vm: &mut Vm, x: f64, y: f64, z: f64) -> Result<Value> {
    let v = vm.alloc(VEC3)?;
    vm.set(v, "x", D(x))?;
    vm.set(v, "y", D(y))?;
    vm.set(v, "z", D(z))?;
    Ok(v)
}

fn state_object(vm: &mut Vm, h: &Host, state: Option<(&str, &str)>) -> Result<Value> {
    let Some((id, name)) = state else {
        let state = vm.alloc(STATE)?;
        let block = vm.intern(BLOCK, "minecraft:air")?;
        vm.set(state, "#block", block)?;
        set_str(vm, state, "#name", "minecraft:air")?;
        return Ok(state);
    };
    let id = block_name(id);
    let name = block_name(if name.is_empty() { id.as_str() } else { name });
    let block = if let Some(&b) = h.game.blocks.get(&id) {
        b
    } else {
        vm.intern(BLOCK, &id)?
    };
    let state = vm.alloc(STATE)?;
    vm.set(state, "#block", block)?;
    set_str(vm, state, "#name", &name)?;
    Ok(state)
}

fn block_entity_object(
    vm: &mut Vm,
    pos: Value,
    state: Value,
    level: Value,
    kind: &str,
) -> Result<Value> {
    let be = vm.alloc(BLOCK_ENTITY)?;
    vm.set(be, "worldPosition", pos)?;
    vm.set(be, "blockState", state)?;
    vm.set(be, "level", level)?;
    set_intern(vm, be, "#type", BLOCK_ENTITY, kind)?;
    Ok(be)
}

fn hit_result_object(
    vm: &mut Vm,
    pos: Value,
    face: &str,
    location: [f64; 3],
    inside: bool,
) -> Result<Value> {
    let hit = vm.alloc(BLOCK_HIT)?;
    let dir = vm.intern(DIRECTION, direction_from(face))?;
    vm.set(hit, "worldPosition", pos)?;
    vm.set(hit, "#pos", pos)?;
    vm.set(hit, "#direction", dir)?;
    let loc = vec3_object(vm, location[0], location[1], location[2])?; vm.set(hit, "#location", loc)?;
    vm.set(hit, "#inside", I(inside as i32))?;
    set_intern(vm, hit, "#type", HIT_TYPE, "BLOCK")?;
    Ok(hit)
}

fn event_handlers(h: &Host, key: &str) -> Vec<Value> {
    h.events.get(key).cloned().unwrap_or_default()
}

fn interaction_result(vm: &Vm, value: Value) -> ServerInteractionResult {
    if value == Null {
        return ServerInteractionResult::Pass;
    }
    if let Ok(text) = vm.text(value) {
        return ServerInteractionResult::from_name(text);
    }
    if let Ok(obj) = vm.obj(value)
        && let Some(name) = obj.get("#name").or_else(|| obj.get("#result"))
        && let Ok(text) = vm.text(name)
    {
        return ServerInteractionResult::from_name(text);
    }
    ServerInteractionResult::Pass
}

fn call_interaction(h: &mut Host, vm: &mut Vm, key: &str, args: &[Value]) -> Result<ServerInteractionResult> {
    for handler in event_handlers(h, key) {
        let value = vm.apply(h, handler, args)?;
        let result = interaction_result(vm, value);
        if result != ServerInteractionResult::Pass {
            return Ok(result);
        }
    }
    Ok(ServerInteractionResult::Pass)
}

fn text_of(h: &mut Host, vm: &mut Vm, value: Value) -> Result<String> {
    let value = if vm.obj(value).ok().is_some_and(|o| o.lambda.is_some()) {
        vm.apply(h, value, &[])?
    } else {
        value
    };
    if value == Null {
        return Ok(String::new());
    }
    if let Ok(text) = vm.text(value) {
        return Ok(text.to_owned());
    }
    vm.display(value)
}

fn set_str(vm: &mut Vm, o: Value, key: &str, text: &str) -> Result<()> {
    let v = vm.string(text)?;
    vm.set(o, key, v)
}
fn set_intern(vm: &mut Vm, o: Value, key: &str, class: &str, text: &str) -> Result<()> {
    let v = vm.intern(class, text)?;
    vm.set(o, key, v)
}
fn set_new(vm: &mut Vm, o: Value, key: &str, class: &str) -> Result<Value> {
    let v = vm.alloc(class)?;
    vm.set(o, key, v)?;
    Ok(v)
}

fn box_primitive(vm: &mut Vm, value: Value, requested: Option<&str>) -> Result<Value> {
    let class = match (value, requested) {
        (I(_), Some("java/lang/Boolean")) => "java/lang/Boolean",
        (I(_), Some("java/lang/Short")) => "java/lang/Short",
        (I(_), Some("java/lang/Byte")) => "java/lang/Byte",
        (I(_), _) => "java/lang/Integer",
        (J(_), _) => "java/lang/Long",
        (F(_), _) => "java/lang/Float",
        (D(_), _) => "java/lang/Double",
        _ => return Ok(value),
    };
    let boxed = vm.alloc(class)?;
    vm.set(boxed, "#value", value)?;
    Ok(boxed)
}

pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    let v = match (m.owner.as_str(), m.name.as_str()) {
        (INTERACTION_RESULT, _) if m.desc.starts_with("Lnet/minecraft/world/InteractionResult") => {
            vm.intern(INTERACTION_RESULT, &m.name)?
        }
        (DIRECTION, _) if m.desc == "Lnet/minecraft/core/Direction;" => {
            vm.intern(DIRECTION, &m.name)?
        }
        ("net/minecraft/core/Direction$Axis", _) => {
            vm.intern("net/minecraft/core/Direction$Axis", &m.name)?
        }
        ("net/minecraft/world/level/block/Blocks", _) if m.desc == "Lnet/minecraft/world/level/block/Block;" => {
            vm.intern(BLOCK, &format!("minecraft:{}", m.name.to_ascii_lowercase()))?
        }
        (HIT_TYPE, _) => vm.intern(HIT_TYPE, &m.name)?,
        (HAND, "MAIN_HAND" | "OFF_HAND") => vm.intern(HAND, &m.name)?,
        (SELECTION, _) => vm.intern(SELECTION, &m.name)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn argument_kind(vm: &Vm, ty: Value) -> Result<String> {
    let obj = vm.obj(ty)?;
    if let Some(kind) = obj.get("#kind")
        && let Ok(kind) = vm.text(kind)
    {
        return Ok(kind.to_owned());
    }
    let class = obj.class.as_str();
    Ok(match class {
        STRING_ARG => "word".into(),
        INTEGER_ARG => "integer".into(),
        LONG_ARG => "long".into(),
        DOUBLE_ARG | FLOAT_ARG => "number".into(),
        BOOL_ARG => "boolean".into(),
        ENTITY_ARG => "entity".into(),
        BLOCK_POS_ARG => "block_pos".into(),
        VEC3_ARG => "vec3".into(),
        VEC2_ARG => "vec2".into(),
        RESOURCE_ARG => "id".into(),
        RESOURCE_OR_TAG_ARG => "resource_or_tag:minecraft:item".into(),
        ITEM_ARG => "item".into(),
        DIMENSION_ARG => "dimension".into(),
        GAME_PROFILE_ARG => "player_name".into(),
        TIME_ARG => "word".into(),
        COMPONENT_ARG => "text".into(),
        _ => "word".into(),
    })
}

fn builder_child_list(vm: &mut Vm, o: Value) -> Result<Value> {
    if let Some(list) = vm.obj(o)?.get("#children") {
        return Ok(list);
    }
    let list = vm.alloc(LIST)?;
    vm.set(o, "#children", list)?;
    Ok(list)
}

fn collect_builder(
    vm: &Vm,
    builder: Value,
    literals: &mut Vec<String>,
    arguments: &mut Vec<(String, String)>,
    out: &mut Vec<ServerCommand>,
) -> Result<()> {
    let obj = vm.obj(builder)?;
    if let Some(lit) = obj.get("#literal") {
        literals.push(vm.text(lit)?.to_owned());
    } else if let Some(name) = obj.get("#name") {
        let name = vm.text(name)?.to_owned();
        let kind = obj
            .get("#kind")
            .and_then(|k| vm.text(k).ok())
            .unwrap_or("word")
            .to_owned();
        arguments.push((name, kind));
    }
    if let Some(command) = obj.get("#command")
        && command != Null
    {
        if out.len() >= 256 || literals.is_empty() || literals.len() > 16 || arguments.len() > 16 {
            return Err("command limit".into());
        }
        let mut usage = literals.join(" ");
        for (name, kind) in arguments.iter() {
            usage.push_str(&format!(" <{name}:{kind}>"));
        }
        out.push(ServerCommand {
            literals: literals.clone(),
            arguments: arguments.clone(),
            usage,
            handler: command,
        });
    }
    if let Some(children) = obj.get("#children") {
        let children = vm.obj(children)?.elements.clone();
        if children.len() > 256 {
            return Err("command child limit".into());
        }
        for child in children {
            let mut l = literals.clone();
            let mut a = arguments.clone();
            collect_builder(vm, child, &mut l, &mut a, out)?;
        }
    }
    Ok(())
}

fn arg_value(vm: &mut Vm, h: &mut Host, value: &ServerValue) -> Result<Value> {
    Ok(match value {
        ServerValue::String(s) => vm.string(s)?,
        ServerValue::Integer(i) => I(*i),
        ServerValue::Long(i) => J(*i),
        ServerValue::Number(n) => D(*n),
        ServerValue::Boolean(b) => I(*b as i32),
        ServerValue::Player(info) => {
            let server = ensure_server(h, vm, h.server.dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            player_object(vm, h, info, server, level)?
        }
        ServerValue::Entity(info) => {
            let server = ensure_server(h, vm, h.server.dedicated)?;
            let level = server_level(h, vm, server, "minecraft:overworld")?;
            entity_object(vm, h, info, server, level)?
        }
        ServerValue::Players(list) => {
            let server = ensure_server(h, vm, h.server.dedicated)?;
            let mut values = Vec::new();
            for info in list {
                let level = server_level(h, vm, server, &info.dimension)?;
                values.push(player_object(vm, h, info, server, level)?);
            }
            vm.sequence(LIST, &values)?
        }
        ServerValue::Entities(list) => {
            let server = ensure_server(h, vm, h.server.dedicated)?;
            let level = server_level(h, vm, server, "minecraft:overworld")?;
            let mut values = Vec::new();
            for info in list {
                values.push(entity_object(vm, h, info, server, level)?);
            }
            vm.sequence(LIST, &values)?
        }
        ServerValue::Item(stack) => stack_object(vm, h, stack)?,
        ServerValue::BlockPos([x, y, z]) => pos_object(vm, *x, *y, *z)?,
        ServerValue::Vec3([x, y, z]) => vec3_object(vm, *x, *y, *z)?,
        ServerValue::Vec2([x, y]) => {
            let v = vm.alloc(VEC2)?;
            vm.set(v, "x", D(*x as f64))?;
            vm.set(v, "y", D(*y as f64))?;
            v
        }
        ServerValue::Id(id) | ServerValue::Dimension(id) => {
            vm.intern("net/minecraft/resources/Identifier", id)?
        }
        ServerValue::ResourceOrTag { tag, id } => {
            let v = vm.alloc("net/minecraft/commands/arguments/ResourceOrTagArgument$Result")?;
            set_intern(vm, v, "#id", "net/minecraft/resources/Identifier", id)?;
            vm.set(v, "#tag", I(*tag as i32))?;
            v
        }
        ServerValue::Custom { kind, value } => {
            let v = vm.alloc("net/minecraft/commands/arguments/ResourceOrTagArgument$Result")?;
            set_str(vm, v, "#kind", kind)?;
            set_str(vm, v, "#value", value)?;
            v
        }
        ServerValue::Nbt(text) => vm.string(text)?,
    })
}

fn source_object(
    vm: &mut Vm,
    h: &mut Host,
    source: &ServerCommandSource,
) -> Result<(Value, Value)> {
    let server = ensure_server(h, vm, h.server.dedicated)?;
    let dimension = dimension_or_default(&source.dimension);
    let level = server_level(h, vm, server, dimension)?;
    let player = if let Some(info) = &source.player {
        let mut info = info.clone();
        if info.dimension.is_empty() {
            info.dimension = dimension.to_owned();
        }
        player_object(vm, h, &info, server, level)?
    } else {
        Null
    };
    let stack = vm.alloc(SOURCE_STACK)?;
    vm.set(stack, "#player", player)?;
    vm.set(stack, "#server", server)?;
    vm.set(stack, "#level", level)?;
    let pos = vec3_object(vm, source.position[0], source.position[1], source.position[2])?; vm.set(stack, "#position", pos)?;
    let rotation = vm.alloc(VEC2)?;
    vm.set(rotation, "x", D(source.rotation[0] as f64))?;
    vm.set(rotation, "y", D(source.rotation[1] as f64))?;
    vm.set(stack, "#rotation", rotation)?;
    vm.set(stack, "#permission", I(source.permission as i32))?;
    set_str(vm, stack, "#dimension", dimension)?;
    Ok((stack, level))
}

impl Runtime {
    pub fn set_server_registries(&mut self, tables: &[(String, Vec<String>)]) {
        let mut known: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (key, values) in tables {
            if let Some(name) = key.strip_prefix("minecraft:")
                && matches!(
                    name,
                    "item" | "block" | "fluid" | "entity_type" | "data_component_type"
                )
            {
                known.insert(name.to_ascii_uppercase(), values.iter().cloned().collect());
            }
        }
        self.host.game.registry = std::sync::Arc::new(known);
    }

    fn server_event(&mut self, key: &str, args: &[Value]) -> Result<()> {
        let handlers = event_handlers(&self.host, key);
        for handler in handlers {
            let (vm, h) = (&mut self.vm, &mut self.host);
            vm.apply(h, handler, args)?;
        }
        Ok(())
    }

    fn server_mixin_event(&mut self, key: &str, target: Value) -> Result<()> {
        let hooks = self.host.server.mixin_hooks.get(key).cloned().unwrap_or_default();
        if hooks.is_empty() {
            return Ok(());
        }
        for hook in hooks {
            let callback = self.vm.alloc("org/spongepowered/asm/mixin/injection/callback/CallbackInfo")?;
            self.vm.set(callback, "cancelled", I(0))?;
            self.vm.set(callback, "returnValue", Null)?;
            let args: Vec<Value> = hook
                .params
                .iter()
                .map(|param| match param {
                    MixinParam::Target => target,
                    MixinParam::Callback => callback,
                })
                .collect();
            let method = Method::new(&hook.class, &hook.handler, &hook.descriptor);
            if hook.static_handler {
                self.vm.call_static(&mut self.host, &method, &args)?;
            } else {
                let instance = self.vm.construct(&mut self.host, &hook.class, "()V", &[])?;
                let fields: Vec<String> = self
                    .vm
                    .classes
                    .file(&hook.class)
                    .map(|file| file.fields.iter().map(|field| field.name.clone()).collect())
                    .unwrap_or_default();
                let target_fields = self.vm.obj(target)?.fields.clone();
                for field in fields {
                    if let Some(value) = target_fields.get(&field) {
                        self.vm.set(instance, &field, *value)?;
                    }
                }
                self.vm.call(&mut self.host, instance, &method, &args)?;
            }
        }
        Ok(())
    }

    pub fn server_lifecycle(&mut self, phase: &str, dedicated: bool) -> Result<()> {
        let field = match phase {
            "starting" => "SERVER_STARTING",
            "started" => "SERVER_STARTED",
            "stopping" => "SERVER_STOPPING",
            "stopped" => "SERVER_STOPPED",
            _ => return Err("unknown server lifecycle phase".into()),
        };
        self.vm.begin_callback()?;
        let server = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            ensure_server(h, vm, dedicated)?
        };
        if phase == "stopping" {
            self.server_mixin_event("server_stop_start", server)?;
        }
        let key = format!("{LIFECYCLE}.{field}");
        self.server_event(&key, &[server])?;
        if phase == "stopped" {
            self.server_mixin_event("server_stop_end", server)?;
            self.host.server.active = false;
            self.host.server.players.clear();
            self.host.server.entities.clear();
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_tick(&mut self, start: bool) -> Result<()> {
        self.vm.begin_callback()?;
        let (server, tick) = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            if start {
                h.server.tick += 1;
                let tick = h.server.tick;
                vm.set(server, "#tick", I(tick as i32))?;
                (server, Some(tick))
            } else {
                (server, None)
            }
        };
        let _ = tick;
        if start {
            self.server_mixin_event("server_tick_start", server)?;
        }
        let field = if start { "START_SERVER_TICK" } else { "END_SERVER_TICK" };
        let key = format!("{TICK}.{field}");
        self.server_event(&key, &[server])?;
        if !start {
            self.server_mixin_event("server_tick_end", server)?;
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_level_tick(&mut self, start: bool, dimension: &str) -> Result<()> {
        self.vm.begin_callback()?;
        let level = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            server_level(h, vm, server, dimension)?
        };
        if start {
            self.server_mixin_event("level_tick_start", level)?;
        }
        let field = if start { "START_LEVEL_TICK" } else { "END_LEVEL_TICK" };
        let key = format!("{TICK}.{field}");
        self.server_event(&key, &[level])?;
        if !start {
            self.server_mixin_event("level_tick_end", level)?;
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_player_tick(&mut self, info: &ServerPlayerInfo, start: bool) -> Result<()> {
        self.vm.begin_callback()?;
        let player = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            player_object(vm, h, info, server, level)?
        };
        let key = if start { "player_tick_start" } else { "player_tick_end" };
        self.server_mixin_event(key, player)?;
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_player_join(&mut self, info: &ServerPlayerInfo) -> Result<()> {
        self.vm.begin_callback()?;
        let (listener, sender, server) = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            let player = player_object(vm, h, info, server, level)?;
            let listener = vm.alloc(CONNECTION)?;
            vm.set(listener, "#player", player)?;
            vm.set(listener, "player", player)?;
            vm.set(listener, "#server", server)?;
            let sender = vm.alloc(PACKET_SENDER)?;
            set_intern(vm, sender, "#uuid", "java/util/UUID", &format!("{:032x}", info.uuid))?;
            vm.set(sender, "#player", player)?;
            vm.set(sender, "#server", server)?;
            (listener, sender, server)
        };
        let key = format!("{PLAY}.JOIN");
        self.server_event(&key, &[listener, sender, server])?;
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_player_leave(&mut self, info: &ServerPlayerInfo) -> Result<()> {
        self.vm.begin_callback()?;
        let (listener, server) = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            let player = player_object(vm, h, info, server, level)?;
            let listener = vm.alloc(CONNECTION)?;
            vm.set(listener, "#player", player)?;
            vm.set(listener, "player", player)?;
            vm.set(listener, "#server", server)?;
            (listener, server)
        };
        let key = format!("{PLAY}.DISCONNECT");
        self.server_event(&key, &[listener, server])?;
        self.host.server.players.remove(&info.uuid);
        self.host.server.entities.remove(&info.entity_id);
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_use_block(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        pos: [i32; 3],
        face: &str,
        hit_location: [f64; 3],
        inside: bool,
        state: Option<(&str, &str)>,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let hand = vm.intern(HAND, hand_name(hand))?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let hit = hit_result_object(vm, pos_value, face, hit_location, inside)?;
            if let Some((id, name)) = state {
                let state = state_object(vm, h, Some((id, name)))?;
                cache_state(vm, level, pos, state)?;
                vm.set(pos_value, "#state", state)?;
            }
            let key = format!("{USE_BLOCK}.EVENT");
            call_interaction(h, vm, &key, &[p, level, hand, hit])?
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_attack_block(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        pos: [i32; 3],
        face: &str,
        state: Option<(&str, &str)>,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let hand = vm.intern(HAND, hand_name(hand))?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let dir = vm.intern(DIRECTION, direction_from(face))?;
            if let Some((id, name)) = state {
                let state = state_object(vm, h, Some((id, name)))?;
                cache_state(vm, level, pos, state)?;
                vm.set(pos_value, "#state", state)?;
            }
            let key = format!("{ATTACK_BLOCK}.EVENT");
            call_interaction(h, vm, &key, &[p, level, hand, pos_value, dir])?
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_use_item(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        stack: Option<&ServerStack>,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            if let Some(stack) = stack {
                let inv = at(vm, p, "inventory")?;
                let value = stack_object(vm, h, stack)?;
                let selected = at(vm, inv, "selected")?.int()? as usize;
                let slot = selected.min(40);
                let items = at(vm, inv, "#items")?;
                vm.obj_mut(items)?.elements[slot] = value;
                let main = at(vm, inv, "items")?;
                if slot < 36 {
                    vm.obj_mut(main)?.elements[slot] = value;
                }
            }
            let hand = vm.intern(HAND, hand_name(hand))?;
            let key = format!("{USE_ITEM}.EVENT");
            call_interaction(h, vm, &key, &[p, level, hand])?
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_use_entity(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        entity: &ServerEntityInfo,
        stack: Option<&ServerStack>,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            if let Some(stack) = stack {
                let inv = at(vm, p, "inventory")?;
                let value = stack_object(vm, h, stack)?;
                let items = at(vm, inv, "#items")?;
                vm.obj_mut(items)?.elements[0] = value;
                let main = at(vm, inv, "items")?;
                vm.obj_mut(main)?.elements[0] = value;
            }
            let hand = vm.intern(HAND, hand_name(hand))?;
            let target = entity_object(vm, h, entity, server, level)?;
            let hit = vm.alloc(ENTITY_HIT)?;
            vm.set(hit, "#entity", target)?;
            let loc = vec3_object(vm, 0.0, 0.0, 0.0)?; vm.set(hit, "#location", loc)?;
            set_intern(vm, hit, "#type", HIT_TYPE, "ENTITY")?;
            let key = format!("{USE_ENTITY}.EVENT");
            call_interaction(h, vm, &key, &[p, level, hand, target, hit])?
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_block_break_before(
        &mut self,
        player: &ServerPlayerInfo,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let allow = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let state = state_object(vm, h, state)?;
            cache_state(vm, level, pos, state)?;
            vm.set(pos_value, "#state", state)?;
            let be = block_entity_object(vm, pos_value, state, level, "minecraft:air")?;
            let key = format!("{BLOCK_BREAK}.BEFORE");
            let mut allow = true;
            for handler in event_handlers(h, &key) {
                let value = vm.apply(h, handler, &[level, p, pos_value, state, be])?;
                if !value.boolean().unwrap_or(true) {
                    allow = false;
                    break;
                }
            }
            allow
        };
        self.collect(&[])?;
        Ok(allow)
    }

    pub fn server_block_break_after(
        &mut self,
        player: &ServerPlayerInfo,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        canceled: bool,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let key = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let state = state_object(vm, h, state)?;
            cache_state(vm, level, pos, state)?;
            vm.set(pos_value, "#state", state)?;
            let be = block_entity_object(vm, pos_value, state, level, "minecraft:air")?;
            let key = if canceled {
                format!("{BLOCK_BREAK}.CANCELED")
            } else {
                format!("{BLOCK_BREAK}.AFTER")
            };
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[level, p, pos_value, state, be])?;
            }
            key
        };
        let _ = key;
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_block_entity_event(
        &mut self,
        load: bool,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let state = state_object(vm, h, state)?;
            cache_state(vm, level, pos, state)?;
            vm.set(pos_value, "#state", state)?;
            let be = block_entity_object(vm, pos_value, state, level, "minecraft:air")?;
            let field = if load { "BLOCK_ENTITY_LOAD" } else { "BLOCK_ENTITY_UNLOAD" };
            let key = format!("{BLOCK_ENTITY_EVENTS}.{field}");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[be, level])?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_register_commands(&mut self, dedicated: bool) -> Result<Vec<ServerCommand>> {
        self.vm.begin_callback()?;
        let commands = {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let server = ensure_server(h, vm, dedicated)?;
            h.server.commands.clear();
            let dispatcher = vm.alloc(DISPATCHER)?;
            set_str(vm, dispatcher, "#owner", &h.namespace)?;
            let build_ctx = vm.alloc("net/minecraft/commands/CommandBuildContext")?;
            let selection = vm.intern(SELECTION, if dedicated { "DEDICATED" } else { "INTEGRATED" })?;
            let key = format!("{COMMAND_REGISTRATION}.EVENT");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[dispatcher, build_ctx, selection])?;
            }
            let _ = server;
            h.server.commands.clone()
        };
        self.collect(&[])?;
        Ok(commands)
    }

    pub fn server_command(
        &mut self,
        literals: &[String],
        args: &[ServerCommandArg],
        source: &ServerCommandSource,
    ) -> Result<bool> {
        let command = self
            .host
            .server
            .commands
            .iter()
            .find(|c| {
                c.literals == literals
                    && c.arguments.len() == args.len()
                    && c.arguments
                        .iter()
                        .zip(args)
                        .all(|((name, _), arg)| name == &arg.name)
            })
            .cloned();
        let Some(command) = command else {
            return Ok(false);
        };
        self.vm.begin_callback()?;
        {
            let (vm, h) = (&mut self.vm, &mut self.host);
            let (source, _) = source_object(vm, h, source)?;
            let ctx = vm.alloc(CONTEXT)?;
            vm.set(ctx, "#source", source)?;
            vm.set(ctx, "source", source)?;
            for arg in args {
                let value = arg_value(vm, h, &arg.value)?;
                vm.set(ctx, &format!("#arg/{}", arg.name), value)?;
                let kind = vm.string(&arg_value_kind(&arg.value))?; vm.set(ctx, &format!("#kind/{}", arg.name), kind)?;
            }
            let handler = command.handler;
            if vm.obj(handler).ok().is_some_and(|o| o.lambda.is_some()) {
                let _ = vm.apply(h, handler, &[ctx])?;
            } else {
                let class = vm.kind(handler)?.to_owned();
                let method = Method::new(
                    &class,
                    "run",
                    "(Lcom/mojang/brigadier/context/CommandContext;)I",
                );
                let _ = vm.call(h, handler, &method, &[ctx])?;
            }
        }
        self.collect(&[])?;
        Ok(true)
    }

    pub fn server_receive(
        &mut self,
        id: &str,
        data: &[u8],
        player: &ServerPlayerInfo,
        wire: &dyn NativeWire,
    ) -> Result<()> {
        let handler = *self.host.receivers.get(id).ok_or("unregistered receiver")?;
        let codec = *self.host.incoming.get(id).ok_or("unregistered payload")?;
        self.vm.begin_callback()?;
        let (vm, h) = (&mut self.vm, &mut self.host);
        let dedicated = h.server.dedicated;
        let server = ensure_server(h, vm, dedicated)?;
        let level = server_level(h, vm, server, &player.dimension)?;
        let p = player_object(vm, h, player, server, level)?;
        let payload = wire::decode(vm, h, codec, data, wire)?;
        let ctx = vm.alloc(SERVER_CTX)?;
        vm.set(ctx, "player", p)?;
        vm.set(ctx, "#player", p)?;
        vm.set(ctx, "#server", server)?;
        vm.apply(h, handler, &[payload, ctx])?;
        self.collect(&[])?;
        Ok(())
    }

    pub fn take_server_outgoing(&mut self, wire: &dyn NativeWire) -> Result<Vec<ServerOutgoing>> {
        let queued = std::mem::take(&mut self.host.server.sent);
        let mut out = Vec::with_capacity(queued.len());
        for (player, id, value) in queued {
            let codec = *self.host.outgoing.get(&id).ok_or("unregistered sender")?;
            let data = wire::encode(&mut self.vm, &mut self.host, codec, value, wire)?;
            out.push(ServerOutgoing {
                player,
                channel: id,
                data,
            });
        }
        Ok(out)
    }

    pub fn take_server_feedback(&mut self) -> Vec<ServerFeedback> {
        std::mem::take(&mut self.host.server.feedback)
    }

    pub fn call_static_string(&mut self, class: &str, name: &str, desc: &str) -> Result<String> {
        self.vm.begin_callback()?;
        let method = Method::new(class, name, desc);
        let value = self.vm.call_static(&mut self.host, &method, &[])?;
        let text = self.vm.text(value)?.to_owned();
        self.collect(&[])?;
        Ok(text)
    }
}

fn cache_state(vm: &mut Vm, level: Value, pos: [i32; 3], state: Value) -> Result<()> {
    let key = format!("#block/{},{},{}", pos[0], pos[1], pos[2]);
    vm.set(level, &key, state)
}

fn pos_x(vm: &Vm, pos: Value) -> Result<i32> {
    vm.obj(pos)?.get("x").unwrap_or(I(0)).int()
}
fn pos_y(vm: &Vm, pos: Value) -> Result<i32> {
    vm.obj(pos)?.get("y").unwrap_or(I(0)).int()
}
fn pos_z(vm: &Vm, pos: Value) -> Result<i32> {
    vm.obj(pos)?.get("z").unwrap_or(I(0)).int()
}

fn arg_value_kind(value: &ServerValue) -> String {
    match value {
        ServerValue::String(_) => "String".into(),
        ServerValue::Integer(_) => "Integer".into(),
        ServerValue::Long(_) => "Long".into(),
        ServerValue::Number(_) => "Double".into(),
        ServerValue::Boolean(_) => "Boolean".into(),
        ServerValue::Player(_) => "ServerPlayer".into(),
        ServerValue::Entity(_) => "Entity".into(),
        ServerValue::Players(_) => "List".into(),
        ServerValue::Entities(_) => "List".into(),
        ServerValue::Item(_) => "ItemStack".into(),
        ServerValue::BlockPos(_) => "BlockPos".into(),
        ServerValue::Vec3(_) => "Vec3".into(),
        ServerValue::Vec2(_) => "Vec2".into(),
        ServerValue::Id(_) => "Identifier".into(),
        ServerValue::ResourceOrTag { .. } => "ResourceOrTag".into(),
        ServerValue::Custom { .. } => "Custom".into(),
        ServerValue::Dimension(_) => "Dimension".into(),
        ServerValue::Nbt(_) => "CompoundTag".into(),
    }
}

pub(super) fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let value = match (c, n, a) {
        (INTERACTION_RESULT, "consumesAction" | "isAccepted", []) => {
            let text = vm.text(o)?;
            I(matches!(text, "SUCCESS" | "SUCCESS_SERVER" | "CONSUME") as i32)
        }
        (INTERACTION_RESULT, "shouldSwing", []) => I((vm.text(o)? == "SUCCESS") as i32),
        (INTERACTION_RESULT, "toString", []) => { let text = vm.text(o)?.to_owned(); vm.string(&text)? },
        (DIRECTION, "getName", []) => {
            let text = vm.text(o)?;
            vm.string(&text.to_ascii_lowercase())?
        }
        (DIRECTION, "getOpposite", []) => {
            let opp = match vm.text(o)? {
                "DOWN" => "UP",
                "UP" => "DOWN",
                "NORTH" => "SOUTH",
                "SOUTH" => "NORTH",
                "WEST" => "EAST",
                _ => "WEST",
            };
            vm.intern(DIRECTION, opp)?
        }
        (DIRECTION, "ordinal" | "get2DDataValue" | "get3DDataValue", []) => {
            let ord = match vm.text(o)? {
                "DOWN" => 0,
                "UP" => 1,
                "NORTH" => 2,
                "SOUTH" => 3,
                "WEST" => 4,
                _ => 5,
            };
            I(ord)
        }
        (DIRECTION, "getStepX" | "getStepY" | "getStepZ", []) => {
            let step = match (vm.text(o)?, n) {
                ("DOWN", "getStepY") => -1,
                ("UP", "getStepY") => 1,
                ("NORTH", "getStepZ") => -1,
                ("SOUTH", "getStepZ") => 1,
                ("WEST", "getStepX") => -1,
                ("EAST", "getStepX") => 1,
                _ => 0,
            };
            I(step)
        }
        (DIRECTION, "getAxis", []) => {
            let axis = match vm.text(o)? {
                "DOWN" | "UP" => "Y",
                "WEST" | "EAST" => "X",
                _ => "Z",
            };
            vm.intern("net/minecraft/core/Direction$Axis", axis)?
        }
        (BLOCK, "builtInRegistryHolder", []) => {
            let holder = vm.alloc("net/minecraft/core/Holder$Reference")?;
            vm.set(holder, "#value", o)?;
            holder
        }
        (BLOCK, "getName" | "getDescriptionId", []) => {
            let text = vm.text(o)?.to_owned();
            vm.named("net/minecraft/network/chat/MutableComponent", &text)?
        }
        (STATE, "getBlock", []) => at(vm, o, "#block")?,
        (STATE, "is", [block]) => I((at(vm, o, "#block")? == *block) as i32),
        (STATE, "getBlockPos" | "getPos", []) => Null,
        (BLOCK_ENTITY, "getBlockPos" | "getPos", []) => at(vm, o, "worldPosition")?,
        (BLOCK_ENTITY, "getBlockState", []) => at(vm, o, "blockState")?,
        (BLOCK_ENTITY, "getLevel", []) => at(vm, o, "level")?,
        (BLOCK_ENTITY, "getType", []) => at(vm, o, "#type")?,
        (BLOCK_HIT | ENTITY_HIT, "getBlockPos", []) => at(vm, o, "#pos")?,
        (BLOCK_HIT, "getDirection", []) => at(vm, o, "#direction")?,
        (BLOCK_HIT | ENTITY_HIT, "getLocation", []) => at(vm, o, "#location")?,
        (BLOCK_HIT, "isInside", []) => at(vm, o, "#inside")?,
        (BLOCK_HIT | ENTITY_HIT, "getType", []) => at(vm, o, "#type")?,
        (ENTITY_HIT, "getEntity", []) => at(vm, o, "#entity")?,
        (SERVER, "isDedicatedServer", []) => at(vm, o, "#dedicated")?,
        (SERVER, "getTickCount" | "getTickTime", []) => at(vm, o, "#tick")?,
        (SERVER, "getPlayerList", []) => {
            let list = vm.alloc(PLAYER_LIST)?;
            vm.set(list, "#server", o)?;
            list
        }
        (SERVER, "getPlayerCount", []) => I(h.server.players.len() as i32),
        (SERVER, "getPlayerByUUID", [uuid]) => {
            let text = vm.text(*uuid).ok().map(str::to_owned);
            let found = text.and_then(|text| {
                h.server.players.values().copied().find(|p| {
                    vm.obj(*p)
                        .ok()
                        .and_then(|o| o.get("#uuid"))
                        .and_then(|u| vm.text(u).ok())
                        == Some(text.as_str())
                })
            });
            found.unwrap_or(Null)
        }
        (SERVER, "getPlayerByName", [name]) => {
            let text = vm.text(*name).ok().map(str::to_owned);
            let found = text.and_then(|text| {
                h.server.players.values().copied().find(|p| {
                    vm.obj(*p)
                        .ok()
                        .and_then(|o| o.get("#name"))
                        .and_then(|n| vm.text(n).ok())
                        == Some(text.as_str())
                })
            });
            found.unwrap_or(Null)
        }
        (SERVER, "getLevel" | "overworld", []) => {
            if h.server.overworld != Null {
                h.server.overworld
            } else {
                at(vm, o, "overworld")?
            }
        }
        (SERVER, "getAllLevels", []) => {
            let levels: Vec<Value> = h.server.levels.values().copied().collect();
            vm.sequence(LIST, &levels)?
        }
        (SERVER, "isSingleplayerOwner", []) => I(0),
        (SERVER, "getServer", []) => o,
        (PLAYER_LIST, "getPlayers", []) => {
            let players: Vec<Value> = h.server.players.values().copied().collect();
            vm.sequence(LIST, &players)?
        }
        (PLAYER_LIST, "getPlayerCount", []) => I(h.server.players.len() as i32),
        (PLAYER_LIST, "getPlayerByUUID", [uuid]) => {
            let text = vm.text(*uuid).ok().map(str::to_owned);
            let found = text.and_then(|text| {
                h.server.players.values().copied().find(|p| {
                    vm.obj(*p)
                        .ok()
                        .and_then(|o| o.get("#uuid"))
                        .and_then(|u| vm.text(u).ok())
                        == Some(text.as_str())
                })
            });
            found.unwrap_or(Null)
        }
        (SERVER_PLAYER, "getServer", []) => at(vm, o, "#server")?,
        (SERVER_PLAYER, "connection" | "getConnection", []) => {
            if let Some(listener) = vm.obj(o)?.get("#connection") {
                listener
            } else {
                let listener = vm.alloc(CONNECTION)?;
                vm.set(listener, "#player", o)?;
                vm.set(listener, "player", o)?;
                vm.set(listener, "#server", at(vm, o, "#server")?)?;
                vm.set(o, "#connection", listener)?;
                listener
            }
        }
        (SERVER_PLAYER | PLAYER | ENTITY, "getName" | "getScoreboardName", []) => {
            vm.obj(o)?.get("#name").unwrap_or(Null)
        }
        (SERVER_PLAYER | PLAYER | ENTITY, "getX" | "getY" | "getZ", []) => {
            let key = match n {
                "getX" => "#x",
                "getY" => "#y",
                _ => "#z",
            };
            vm.obj(o)?.get(key).unwrap_or(D(0.0))
        }
        (SERVER_PLAYER, "getBlockX" | "getBlockY" | "getBlockZ", []) => {
            let key = match n {
                "getBlockX" => "#x",
                "getBlockY" => "#y",
                _ => "#z",
            };
            I(vm.obj(o)?.get(key).and_then(|v| v.double().ok()).unwrap_or(0.0).floor() as i32)
        }
        (SERVER_LEVEL, "isClientSide", []) => I(0),
        (SERVER_LEVEL, "getServer", []) => at(vm, o, "#server")?,
        (SERVER_LEVEL, "dimension", []) => at(vm, o, "#dimension")?,
        (SERVER_LEVEL, "getBlockState", [pos]) => {
            let key = format!("#block/{},{},{}", pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?);
            if let Some(state) = vm.obj(o)?.get(&key) {
                state
            } else {
                state_object(vm, h, None)?
            }
        }
        (SERVER_LEVEL, "getPlayerByUUID", [uuid]) => {
            let text = vm.text(*uuid).ok().map(str::to_owned);
            let found = text.and_then(|text| {
                h.server.players.values().copied().find(|p| {
                    vm.obj(*p)
                        .ok()
                        .and_then(|o| o.get("#uuid"))
                        .and_then(|u| vm.text(u).ok())
                        == Some(text.as_str())
                })
            });
            found.unwrap_or(Null)
        }
        (SERVER_LEVEL, "getEntity", [I(id)]) => h.server.entities.get(id).copied().unwrap_or(Null),
        (CONNECTION, "player" | "getPlayer", []) => at(vm, o, "#player")?,
        (CONNECTION, "getServer", []) => at(vm, o, "#server")?,
        (PACKET_SENDER, "sendPayload", [payload]) | (PACKET_SENDER, "sendPacket", [payload]) => {
            let ty = vm.call(
                h,
                *payload,
                &Method::new(
                    "net/minecraft/network/protocol/common/custom/CustomPacketPayload",
                    "type",
                    "()Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload$Type;",
                ),
                &[],
            )?;
            let id = vm.text(at(vm, ty, "#id")?)?;
            if !h.outgoing.contains_key(id) {
                return Err("unregistered channel".into());
            }
            if h.server.sent.len() >= 64 {
                return Err("send budget".into());
            }
            let uuid = vm
                .obj(o)?
                .get("#uuid")
                .and_then(|u| vm.text(u).ok())
                .and_then(|text| u128::from_str_radix(text, 16).ok())
                .unwrap_or(0);
            h.server.sent.push((uuid, id.to_owned(), *payload));
            Void
        }
        (SERVER_CTX, "player" | "getPlayer", []) => at(vm, o, "#player")?,
        (SERVER_CTX, "server" | "getServer", []) => at(vm, o, "#server")?,
        (SERVER_CTX, "responseSender", []) => {
            let sender = vm.alloc(PACKET_SENDER)?;
            let player = at(vm, o, "#player")?;
            if let Some(uuid) = vm.obj(player).ok().and_then(|p| p.get("#uuid")) {
                vm.set(sender, "#uuid", uuid)?;
            } else {
                set_intern(vm, sender, "#uuid", "java/util/UUID", &format!("{:032x}", 0u128))?;
            }
            vm.set(sender, "#player", player)?;
            vm.set(sender, "#server", at(vm, o, "#server")?)?;
            sender
        }
        (
            "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking",
            "send",
            [player, payload],
        ) => {
            let ty = vm.call(
                h,
                *payload,
                &Method::new(
                    "net/minecraft/network/protocol/common/custom/CustomPacketPayload",
                    "type",
                    "()Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload$Type;",
                ),
                &[],
            )?;
            let id = vm.text(at(vm, ty, "#id")?)?;
            if !h.outgoing.contains_key(id) {
                return Err("unregistered channel".into());
            }
            if h.server.sent.len() >= 64 {
                return Err("send budget".into());
            }
            let uuid = vm
                .obj(*player)?
                .get("#uuid")
                .and_then(|u| vm.text(u).ok())
                .and_then(|text| u128::from_str_radix(text, 16).ok())
                .unwrap_or(0);
            h.server.sent.push((uuid, id.to_owned(), *payload));
            Void
        }
        (DISPATCHER, "<init>", _) => {
            set_new(vm, o, "#commands", LIST)?;
            Void
        }
        (DISPATCHER, "register", [builder]) => {
            let mut out = Vec::new();
            collect_builder(vm, *builder, &mut Vec::new(), &mut Vec::new(), &mut out)?;
            if h.server.commands.len() + out.len() > 256 {
                return Err("command limit".into());
            }
            h.server.commands.extend(out);
            *builder
        }
        (COMMANDS, "literal", [name]) => {
            let builder = vm.alloc(LITERAL_BUILDER)?;
            vm.set(builder, "#literal", *name)?;
            set_new(vm, builder, "#children", LIST)?;
            vm.set(builder, "#command", Null)?;
            builder
        }
        (COMMANDS, "argument", [name, ty]) => {
            let builder = vm.alloc(REQUIRED_BUILDER)?;
            vm.set(builder, "#name", *name)?;
            vm.set(builder, "#arg_type", *ty)?;
            let kind = argument_kind(vm, *ty)?; set_str(vm, builder, "#kind", &kind)?;
            set_new(vm, builder, "#children", LIST)?;
            vm.set(builder, "#command", Null)?;
            builder
        }
        (LITERAL_BUILDER, "<init>", [name]) => {
            vm.set(o, "#literal", *name)?;
            set_new(vm, o, "#children", LIST)?;
            vm.set(o, "#command", Null)?;
            Void
        }
        (REQUIRED_BUILDER, "<init>", [name, ty]) => {
            vm.set(o, "#name", *name)?;
            vm.set(o, "#arg_type", *ty)?;
            let kind = argument_kind(vm, *ty)?; set_str(vm, o, "#kind", &kind)?;
            set_new(vm, o, "#children", LIST)?;
            vm.set(o, "#command", Null)?;
            Void
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "then", [child]) => {
            let list = builder_child_list(vm, o)?;
            if vm.obj(list)?.elements.len() >= 256 {
                return Err("command child limit".into());
            }
            vm.obj_mut(list)?.elements.push(*child);
            o
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "executes", [handler]) => {
            vm.set(o, "#command", *handler)?;
            o
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "requires", [predicate]) => {
            vm.set(o, "#requires", *predicate)?;
            o
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "suggests", [_]) => o,
        (STRING_ARG, "word", []) => argument_type(vm, "word", None)?,
        (STRING_ARG, "string", []) => argument_type(vm, "string", None)?,
        (STRING_ARG, "greedyString", []) => argument_type(vm, "text", None)?,
        (INTEGER_ARG, "integer", _) => argument_type(vm, "integer", None)?,
        (LONG_ARG, "longArg", _) => argument_type(vm, "long", None)?,
        (DOUBLE_ARG, "doubleArg", _) => argument_type(vm, "number", None)?,
        (FLOAT_ARG, "floatArg", _) => argument_type(vm, "number", None)?,
        (BOOL_ARG, "bool", []) => argument_type(vm, "boolean", None)?,
        (ENTITY_ARG, "player" | "players" | "entity" | "entities", []) => {
            argument_type(vm, n, None)?
        }
        (BLOCK_POS_ARG, "blockPos", []) => argument_type(vm, "block_pos", None)?,
        (VEC3_ARG, "vec3", _) => argument_type(vm, "vec3", None)?,
        (VEC2_ARG, "vec2", _) => argument_type(vm, "vec2", None)?,
        (RESOURCE_ARG, "id", []) => argument_type(vm, "id", None)?,
        (RESOURCE_OR_TAG_ARG, "resourceOrTag", _) => {
            argument_type(vm, "resource_or_tag:minecraft:item", None)?
        }
        (ITEM_ARG, "item", _) => argument_type(vm, "item", None)?,
        (DIMENSION_ARG, "dimension", []) => argument_type(vm, "dimension", None)?,
        (GAME_PROFILE_ARG, "gameProfile" | "gameProfiles", []) => {
            argument_type(vm, "player_name", None)?
        }
        (CONTEXT, "getSource", []) => at(vm, o, "#source")?,
        (CONTEXT, "getArgument", [name, ty]) => {
            let key = format!("#arg/{}", vm.text(*name)?);
            let value = vm.obj(o)?.get(&key).unwrap_or(Null);
            let requested = vm.text(*ty).ok().map(str::to_owned);
            box_primitive(vm, value, requested.as_deref())?
        }
        (CONTEXT, "getString" | "getWord", [name]) => {
            let key = format!("#arg/{}", vm.text(*name)?);
            let value = vm.obj(o)?.get(&key).unwrap_or(Null);
            if value == Null {
                Null
            } else if vm.kind(value).ok() == Some("java/lang/String") {
                value
            } else {
                let text = vm.text(value)?.to_owned();
                vm.string(&text)?
            }
        }
        (CONTEXT, "getInteger", [name]) => {
            let value = at_arg(vm, o, vm.text(*name)?)?;
            I(value.int().unwrap_or(0))
        }
        (CONTEXT, "getLong", [name]) => {
            let value = at_arg(vm, o, vm.text(*name)?)?;
            J(match value {
                I(v) => v as i64,
                J(v) => v,
                _ => 0,
            })
        }
        (CONTEXT, "getDouble" | "getFloat", [name]) => {
            let value = at_arg(vm, o, vm.text(*name)?)?;
            D(match value {
                D(v) => v,
                F(v) => v as f64,
                I(v) => v as f64,
                J(v) => v as f64,
                _ => 0.0,
            })
        }
        (CONTEXT, "getBoolean", [name]) => {
            let value = at_arg(vm, o, vm.text(*name)?)?;
            I(value.boolean().unwrap_or(false) as i32)
        }
        (CONTEXT, "getPlayer" | "getEntity" | "getBlockPos" | "getVec3" | "getItem" | "getResourceLocation" | "getId", [name]) => {
            at_arg(vm, o, vm.text(*name)?)?
        }
        (CONTEXT, "getPlayers" | "getEntities", [name]) => at_arg(vm, o, vm.text(*name)?)?,
        (SOURCE_STACK, "getPlayer" | "getPlayerOrException", []) => at(vm, o, "#player")?,
        (SOURCE_STACK, "getServer", []) => at(vm, o, "#server")?,
        (SOURCE_STACK, "getLevel", []) => at(vm, o, "#level")?,
        (SOURCE_STACK, "getPosition", []) => at(vm, o, "#position")?,
        (SOURCE_STACK, "getRotation", []) => at(vm, o, "#rotation")?,
        (SOURCE_STACK, "getEntity", []) => {
            let player = at(vm, o, "#player")?;
            if player != Null { player } else { Null }
        }
        (SOURCE_STACK, "hasPermission", [I(level)]) => {
            let permission = at(vm, o, "#permission")?.int().unwrap_or(4);
            I((permission >= *level) as i32)
        }
        (SOURCE_STACK, "sendSuccess", [message, _]) => {
            let text = text_of(h, vm, *message)?;
            let player = at(vm, o, "#player")?;
            let uuid = if player == Null {
                None
            } else {
                vm.obj(player)?
                    .get("#uuid")
                    .and_then(|u| vm.text(u).ok())
                    .and_then(|s| u128::from_str_radix(s, 16).ok())
            };
            h.server.feedback.push(ServerFeedback {
                player: uuid,
                text,
                success: true,
            });
            Void
        }
        (SOURCE_STACK, "sendFailure", [message]) => {
            let text = text_of(h, vm, *message)?;
            let player = at(vm, o, "#player")?;
            let uuid = if player == Null {
                None
            } else {
                vm.obj(player)?
                    .get("#uuid")
                    .and_then(|u| vm.text(u).ok())
                    .and_then(|s| u128::from_str_radix(s, 16).ok())
            };
            h.server.feedback.push(ServerFeedback {
                player: uuid,
                text,
                success: false,
            });
            Void
        }
        (VEC2, "x", []) => at(vm, o, "x")?,
        (VEC2, "y", []) => at(vm, o, "y")?,
        _ => {
            // ServerPlayer / ServerLevel share most of their API with the
            // client-side Player / Level bindings.
            let class = vm.kind(o).ok().map(str::to_owned);
            let mapped = match class.as_deref() {
                Some(SERVER_PLAYER) => Some(PLAYER),
                Some(SERVER_LEVEL) => Some(LEVEL),
                _ => None,
            };
            if let Some(owner) = mapped {
                let mut method = m.clone();
                method.owner = owner.to_owned();
                if let Some(v) = game::binding(h, vm, &method, o, a)? {
                    return Ok(Some(v));
                }
                if let Some(v) = block::binding(h, vm, &method, o, a)? {
                    return Ok(Some(v));
                }
                if let Some(v) = misc::binding(h, vm, &method, o, a)? {
                    return Ok(Some(v));
                }
            }
            return Ok(None);
        }
    };
    Ok(Some(value))
}

fn argument_type(vm: &mut Vm, kind: &str, registry: Option<&str>) -> Result<Value> {
    let ty = vm.alloc(BRIGADIER_ARG)?;
    set_str(vm, ty, "#kind", kind)?;
    if let Some(registry) = registry {
        set_str(vm, ty, "#registry", registry)?;
    }
    Ok(ty)
}

fn at_arg(vm: &Vm, ctx: Value, name: &str) -> Result<Value> {
    let key = format!("#arg/{name}");
    Ok(vm.obj(ctx)?.get(&key).unwrap_or(Null))
}

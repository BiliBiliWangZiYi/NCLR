//! Bounded server-side Fabric runtime: lifecycle, gameplay callbacks, commands,
//! custom payloads and block entity events. Every callback runs in the guest VM
//! with only the objects built here; no socket, filesystem or native pointer is
//! granted to guest code.
use super::*;
use super::bindings::ServerCall;
use game::at;
use hzr_java_runtime::Signature;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const SERVER: &str = "net/minecraft/server/MinecraftServer";
const SERVER_LEVEL: &str = "net/minecraft/server/level/ServerLevel";
const SERVER_PLAYER: &str = "net/minecraft/server/level/ServerPlayer";
const SERVER_PLAYER_GAME_MODE: &str = "net/minecraft/server/level/ServerPlayerGameMode";
const CONNECTION: &str = "net/minecraft/server/network/ServerGamePacketListenerImpl";
const SERVER_COMMON_LISTENER: &str = "net/minecraft/server/network/ServerCommonPacketListenerImpl";
const PACKET_SENDER: &str = "net/fabricmc/fabric/api/networking/v1/PacketSender";
const SERVER_CTX: &str = "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking$Context";
const PLAYER_LIST: &str = "net/minecraft/server/players/PlayerList";
const RELOADABLE_RESOURCES: &str = "net/minecraft/server/ReloadableServerResources";
const BLOCK_STATE_BASE: &str = "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase";
const ENTITY_CALLBACKS: &str = "net/minecraft/server/level/ServerLevel$EntityCallbacks";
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
const BLOCK_BEHAVIOUR: &str = "net/minecraft/world/level/block/state/BlockBehaviour";
const USE_ON_CONTEXT: &str = "net/minecraft/world/item/context/UseOnContext";
const BLOCK_ENTITY: &str = "net/minecraft/world/level/block/entity/BlockEntity";
const ENTITY: &str = "net/minecraft/world/entity/Entity";
const LIVING_ENTITY: &str = "net/minecraft/world/entity/LivingEntity";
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
const ENTITY_EVENTS: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerEntityEvents";
const LIVING_EVENTS: &str = "net/fabricmc/fabric/api/entity/event/v1/ServerLivingEntityEvents";
const PLAYER_EVENTS: &str = "net/fabricmc/fabric/api/entity/event/v1/ServerPlayerEvents";
const CHUNK_EVENTS: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerChunkEvents";
const LEVEL_EVENTS: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLevelEvents";
const WORLD_EVENTS: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerWorldEvents";
const ATTACK_ENTITY: &str = "net/fabricmc/fabric/api/event/player/AttackEntityCallback";
const COMMON_LIFECYCLE: &str = "net/fabricmc/fabric/api/event/lifecycle/v1/CommonLifecycleEvents";
const RESOURCE_MANAGER_HELPER: &str = "net/fabricmc/fabric/api/resource/ResourceManagerHelper";
const LOOT_TABLE_EVENTS: &str = "net/fabricmc/fabric/api/loot/v3/LootTableEvents";
const LOOT_TABLE_SOURCE: &str = "net/fabricmc/fabric/api/loot/v3/LootTableSource";
const CLOSEABLE_RESOURCE_MANAGER: &str = "net/minecraft/server/packs/resources/CloseableResourceManager";
const DAMAGE_SOURCE: &str = "net/minecraft/world/damagesource/DamageSource";
const GAME_RULES: &str = "net/minecraft/world/level/gamerules/GameRules";
const GAME_RULE: &str = "net/minecraft/world/level/gamerules/GameRule";
const GAME_MODE: &str = "net/minecraft/world/level/GameType";
const MOB_EFFECT_INSTANCE: &str = "net/minecraft/world/effect/MobEffectInstance";
const MOB_EFFECT: &str = "net/minecraft/world/effect/MobEffect";
const COMPOUND_TAG: &str = "net/minecraft/nbt/CompoundTag";
const ENTITY_TYPE: &str = "net/minecraft/world/entity/EntityType";
const SOUND_EVENT: &str = "net/minecraft/sounds/SoundEvent";
const SOUND_SOURCE: &str = "net/minecraft/sounds/SoundSource";
const AABB: &str = "net/minecraft/world/phys/AABB";
const CONFIG_NETWORKING: &str = "net/fabricmc/fabric/api/networking/v1/ServerConfigurationNetworking";
const CONFIG_CTX: &str = "net/fabricmc/fabric/api/networking/v1/ServerConfigurationNetworking$Context";
const CONFIG_LISTENER: &str = "net/minecraft/server/network/ServerConfigurationPacketListenerImpl";
const CONFIG_EVENTS: &str = "net/fabricmc/fabric/api/networking/v1/ServerConfigurationConnectionEvents";
const LOGIN_NETWORKING: &str = "net/fabricmc/fabric/api/networking/v1/ServerLoginNetworking";
const LOGIN_EVENTS: &str = "net/fabricmc/fabric/api/networking/v1/ServerLoginConnectionEvents";
const LOGIN_LISTENER: &str = "net/minecraft/server/network/ServerLoginPacketListenerImpl";
const LOGIN_SENDER: &str = "net/fabricmc/fabric/api/networking/v1/LoginPacketSender";
const LOGIN_SYNC: &str = "net/fabricmc/fabric/api/networking/v1/ServerLoginNetworking$LoginSynchronizer";
const FRIENDLY_BUF: &str = "net/minecraft/network/FriendlyByteBuf";
const ENTITY_SPAWN_REASON: &str = "net/minecraft/world/entity/EntitySpawnReason";
const EQUIPMENT_SLOT: &str = "net/minecraft/world/entity/EquipmentSlot";
const LEVEL_CHUNK: &str = "net/minecraft/world/level/chunk/LevelChunk";
const CHUNK_POS: &str = "net/minecraft/world/level/ChunkPos";
const FULL_CHUNK_STATUS: &str = "net/minecraft/server/level/FullChunkStatus";
const ARGUMENT_TYPE_REGISTRY: &str = "net/fabricmc/fabric/api/command/v2/ArgumentTypeRegistry";
const LOOT_TABLE: &str = "net/minecraft/world/level/storage/loot/LootTable";
const LOOT_TABLE_BUILDER: &str = "net/minecraft/world/level/storage/loot/LootTable$Builder";
const REGISTRY: &str = "net/minecraft/core/Registry";
const REGISTRY_ACCESS: &str = "net/minecraft/core/RegistryAccess";
const HOLDER_LOOKUP_PROVIDER: &str = "net/minecraft/core/HolderLookup$Provider";
const SHARED_STATE: &str = "net/minecraft/server/packs/resources/PreparableReloadListener$SharedState";
const PREPARATION_BARRIER: &str =
    "net/minecraft/server/packs/resources/PreparableReloadListener$PreparationBarrier";
const EXECUTOR: &str = "java/util/concurrent/Executor";
const SUGGESTIONS_BUILDER: &str = "com/mojang/brigadier/suggestion/SuggestionsBuilder";
const COMPLETABLE_FUTURE: &str = "java/util/concurrent/CompletableFuture";

#[derive(Clone, Debug)]
pub struct ReloadListener {
    pub pack_type: String,
    pub id: String,
    pub listener: Value,
    pub function: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerDamage {
    pub source: String,
    pub attacker: Option<ServerEntityInfo>,
}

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
    pub requires: Option<Value>,
    pub suggestions: Vec<(String, Value)>,
    pub aliases: Vec<String>,
    pub level: u8,
}

pub trait ServerHost {
    fn block_state(&mut self, _dimension: &str, _pos: [i32; 3]) -> Option<(String, String)> {
        None
    }
    fn set_block_state(
        &mut self,
        _dimension: &str,
        _pos: [i32; 3],
        _state: &str,
        _flags: i32,
    ) -> bool {
        false
    }
    fn block_entity_nbt(&mut self, _dimension: &str, _pos: [i32; 3]) -> Option<String> {
        None
    }
    fn set_block_entity_nbt(&mut self, _dimension: &str, _pos: [i32; 3], _nbt: &str) -> bool {
        false
    }
    fn mark_block_entity_changed(&mut self, _dimension: &str, _pos: [i32; 3]) -> bool {
        false
    }
    fn player_position(&mut self, _player: &ServerPlayerInfo) -> Option<([f64; 3], [f32; 2], String)> {
        None
    }
    fn player_inventory(&mut self, _player: &ServerPlayerInfo) -> Option<Vec<Option<ServerStack>>> {
        None
    }
    fn set_player_slot(
        &mut self,
        _player: &ServerPlayerInfo,
        _slot: usize,
        _stack: Option<&ServerStack>,
    ) -> bool {
        false
    }
    fn player_selected_slot(&mut self, _player: &ServerPlayerInfo) -> Option<usize> {
        None
    }
    fn set_player_selected_slot(&mut self, _player: &ServerPlayerInfo, _slot: usize) -> bool {
        false
    }
    fn player_message(&mut self, _player: &ServerPlayerInfo, _text: &str, _overlay: bool) -> bool {
        false
    }
    fn broadcast_message(&mut self, _text: &str, _overlay: bool) -> bool {
        false
    }
    fn player_teleport(
        &mut self,
        _player: &ServerPlayerInfo,
        _dimension: &str,
        _position: [f64; 3],
        _rotation: [f32; 2],
    ) -> bool {
        false
    }
    fn player_set_game_mode(&mut self, _player: &ServerPlayerInfo, _mode: &str) -> bool {
        false
    }
    fn player_permission(&mut self, _player: &ServerPlayerInfo) -> Option<u8> {
        None
    }
    fn player_add_effect(
        &mut self,
        _player: &ServerPlayerInfo,
        _effect: &str,
        _duration: i32,
        _amplifier: i32,
        _ambient: bool,
        _show_particles: bool,
        _show_icon: bool,
    ) -> bool {
        false
    }
    fn player_remove_effect(&mut self, _player: &ServerPlayerInfo, _effect: &str) -> bool {
        false
    }
    fn player_has_effect(&mut self, _player: &ServerPlayerInfo, _effect: &str) -> bool {
        false
    }
    fn entities_in_range(
        &mut self,
        _dimension: &str,
        _position: [f64; 3],
        _radius: f64,
        _limit: usize,
    ) -> Vec<ServerEntityInfo> {
        Vec::new()
    }
    fn entity_position(&mut self, _entity: i32) -> Option<([f64; 3], [f32; 2], String)> {
        None
    }
    fn spawn_entity(
        &mut self,
        _dimension: &str,
        _kind: &str,
        _position: [f64; 3],
    ) -> Option<ServerEntityInfo> {
        None
    }
    fn add_entity(
        &mut self,
        dimension: &str,
        kind: &str,
        position: [f64; 3],
    ) -> Option<ServerEntityInfo> {
        self.spawn_entity(dimension, kind, position)
    }
    fn remove_entity(&mut self, _entity: i32) -> bool {
        false
    }
    fn play_sound(
        &mut self,
        _dimension: &str,
        _sound: &str,
        _position: [f64; 3],
        _source: &str,
        _volume: f32,
        _pitch: f32,
    ) -> bool {
        false
    }
    fn send_particles(
        &mut self,
        _dimension: &str,
        _particle: &str,
        _position: [f64; 3],
        _spread: [f64; 3],
        _speed: f64,
        _count: i32,
    ) -> bool {
        false
    }
    fn level_time(&mut self, _dimension: &str) -> Option<i64> {
        None
    }
    fn set_level_time(&mut self, _dimension: &str, _time: i64) -> bool {
        false
    }
    fn game_rule(&mut self, _rule: &str) -> Option<String> {
        None
    }
    fn set_game_rule(&mut self, _rule: &str, _value: &str) -> bool {
        false
    }
    fn level_players(&mut self, _dimension: &str) -> Vec<ServerPlayerInfo> {
        Vec::new()
    }
    fn config_can_send(&mut self, _connection: u128, _channel: &str) -> Option<bool> {
        None
    }
    fn login_can_send(&mut self, _connection: u128, _channel: &str) -> Option<bool> {
        None
    }
    fn registry_sync(&mut self, _connection: u128, _phase: &str) -> bool {
        false
    }
}

pub struct NullServerHost;
impl ServerHost for NullServerHost {}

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

fn connection_id(value: Option<Value>) -> u128 {
    value
        .and_then(|value| value.int().ok())
        .map(|id| (id as u32) as u128)
        .unwrap_or(0)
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
    #[serde(default)]
    injector: Option<String>,
    #[serde(default, rename = "atTarget")]
    at_target: Option<String>,
    #[serde(default)]
    member: Option<String>,
    #[serde(default)]
    cancellable: bool,
    #[serde(default)]
    priority: i32,
}

#[derive(Clone, Debug)]
struct ServerMixinHook {
    class: String,
    handler: String,
    descriptor: String,
    target: String,
    method: String,
    point: String,
    injector: String,
    at_target: Option<String>,
    member: Option<String>,
    cancellable: bool,
    priority: i32,
    params: Vec<MixinParam>,
    static_handler: bool,
}

#[derive(Clone, Debug)]
enum MixinParam {
    Target,
    Callback { returnable: bool },
    Arg(usize),
    Operation,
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
    pub argument_types: BTreeMap<String, String>,
    pub argument_type_classes: BTreeMap<String, String>,
    pub tick: i64,
    mixin_hooks: BTreeMap<String, Vec<ServerMixinHook>>,
    mixin_calls: BTreeMap<(String, String), Vec<ServerMixinHook>>,
    mixin_members: Vec<ServerMixinHook>,
    mixin_depth: u32,
    pub pre_launch: bool,
    pub(crate) config_incoming: BTreeMap<String, Value>,
    pub(crate) config_outgoing: BTreeMap<String, Value>,
    pub(crate) config_receivers: BTreeMap<String, Value>,
    pub(crate) config_sent: Vec<(u128, String, Value)>,
    pub(crate) login_receivers: BTreeMap<String, Value>,
    pub(crate) login_sent: Vec<(u128, String, Vec<u8>)>,
    pub(crate) data_keys: BTreeSet<String>,
}

fn mixin_hook_key(target: &str, method: &str, point: &str) -> Option<&'static str> {
    let point = point.to_ascii_uppercase();
    let direction = match point.as_str() {
        "HEAD" => true,
        "TAIL" | "RETURN" => false,
        _ => return None,
    };
    Some(match (target, method) {
        (SERVER, "tickServer") => {
            if direction { "server_tick_start" } else { "server_tick_end" }
        }
        (SERVER, "stopServer") => {
            if direction { "server_stop_start" } else { "server_stop_end" }
        }
        (SERVER, "runServer") => {
            if direction { "server_run_start" } else { "server_run_end" }
        }
        (SERVER, "reloadResources") => {
            if direction { "data_reload_start" } else { "data_reload_end" }
        }
        (RELOADABLE_RESOURCES, "updateComponentsAndStaticRegistryTags") => {
            if direction { "tags_loaded_start" } else { "tags_loaded_end" }
        }
        (SERVER_LEVEL, "tick") => {
            if direction { "level_tick_start" } else { "level_tick_end" }
        }
        (SERVER_LEVEL, "close") => {
            if direction { "level_unload_start" } else { "level_unload_end" }
        }
        (SERVER_PLAYER, "tick") => {
            if direction { "player_tick_start" } else { "player_tick_end" }
        }
        (SERVER_PLAYER, "restoreFrom") => {
            if direction { "player_clone_start" } else { "player_clone_end" }
        }
        (SERVER_PLAYER, "die") => {
            if direction { "player_death_start" } else { "player_death_end" }
        }
        (SERVER_PLAYER, "hurtServer") => {
            if direction { "player_damage_start" } else { "player_damage_end" }
        }
        (PLAYER_LIST, "placeNewPlayer") => {
            if direction { "player_join_start" } else { "player_join_end" }
        }
        (PLAYER_LIST, "remove") => {
            if direction { "player_leave_start" } else { "player_leave_end" }
        }
        (PLAYER_LIST, "respawn") => {
            if direction { "player_respawn_start" } else { "player_respawn_end" }
        }
        (SERVER_PLAYER_GAME_MODE, "useItemOn") => {
            if direction { "use_block_start" } else { "use_block_end" }
        }
        (SERVER_PLAYER_GAME_MODE, "useItem") => {
            if direction { "use_item_start" } else { "use_item_end" }
        }
        (SERVER_PLAYER_GAME_MODE, "handleBlockBreakAction") => {
            if direction { "attack_block_start" } else { "attack_block_end" }
        }
        (SERVER_PLAYER_GAME_MODE, "destroyBlock") => {
            if direction { "block_break_start" } else { "block_break_end" }
        }
        (CONNECTION, "handleInteract") => {
            if direction { "use_entity_start" } else { "use_entity_end" }
        }
        (PLAYER, "attack") => {
            if direction { "player_attack_start" } else { "player_attack_end" }
        }
        ("net/minecraft/world/item/ItemStack", "use") => {
            if direction { "item_stack_use_start" } else { "item_stack_use_end" }
        }
        ("net/minecraft/world/item/ItemStack", "useOn") => {
            if direction { "item_stack_use_on_start" } else { "item_stack_use_on_end" }
        }
        (BLOCK_STATE_BASE, "useItemOn" | "useWithoutItem") => {
            if direction { "block_state_use_start" } else { "block_state_use_end" }
        }
        (LIVING_ENTITY, "hurtServer") => {
            if direction { "living_damage_start" } else { "living_damage_end" }
        }
        (LIVING_ENTITY, "die") => {
            if direction { "living_death_start" } else { "living_death_end" }
        }
        (ENTITY, "hurtServer") => {
            if direction { "entity_hurt_start" } else { "entity_hurt_end" }
        }
        (ENTITY, "tick") => {
            if direction { "entity_tick_start" } else { "entity_tick_end" }
        }
        (ENTITY_CALLBACKS, "onTrackingStart") => {
            if direction { "entity_load_start" } else { "entity_load_end" }
        }
        (ENTITY_CALLBACKS, "onTrackingEnd") => {
            if direction { "entity_unload_start" } else { "entity_unload_end" }
        }
        (SERVER_COMMON_LISTENER | CONNECTION | CONFIG_LISTENER, "handleCustomPayload") => {
            if direction { "custom_payload_start" } else { "custom_payload_end" }
        }
        (LOGIN_LISTENER, "handleCustomQueryPacket") => {
            if direction { "login_query_packet_start" } else { "login_query_packet_end" }
        }
        (SERVER_LEVEL, "addPlayer") => {
            if direction { "level_player_add_start" } else { "level_player_add_end" }
        }
        (SERVER_LEVEL, "removePlayer") => {
            if direction { "level_player_remove_start" } else { "level_player_remove_end" }
        }
        (SERVER_PLAYER_GAME_MODE, "tick") => {
            if direction { "player_game_mode_tick_start" } else { "player_game_mode_tick_end" }
        }
        (SERVER_LEVEL, "tickNonPassenger") => {
            if direction { "level_entity_tick_start" } else { "level_entity_tick_end" }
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
    if metas.len() > 512 {
        warn("server mixin metadata limit");
        return;
    }
    let mut total = 0usize;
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
        if total >= 512 {
            warn("server mixin hook limit");
            break;
        }
        let signature = match Signature::parse(&meta.descriptor) {
            Ok(signature) => signature,
            Err(_) => {
                warn(&format!("server mixin {}: invalid handler descriptor", meta.handler));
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
        let injector = meta.injector.clone().unwrap_or_else(|| "inject".into());
        if injector == "inject" {
            let point = meta.point.to_ascii_uppercase();
            if !matches!(point.as_str(), "HEAD" | "TAIL" | "RETURN" | "INVOKE" | "INVOKE_ASSIGN" | "INVOKE_STRING" | "FIELD" | "NEW" | "CONSTANT" | "JUMP") {
                continue;
            }
        }
        let target_desc = format!("L{};", meta.target);
        let mut params = Vec::new();
        let mut arg_index = 0usize;
        let mut receiver_param = injector == "modify_receiver";
        for arg in &signature.args {
            if *arg == "Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;" {
                params.push(MixinParam::Callback { returnable: false });
            } else if *arg == "Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;" {
                params.push(MixinParam::Callback { returnable: true });
            } else if arg.ends_with("/Operation;") || arg.ends_with("Operation;") && arg.contains("mixin") {
                params.push(MixinParam::Operation);
            } else if receiver_param {
                params.push(MixinParam::Target);
                receiver_param = false;
            } else if *arg == target_desc {
                params.push(MixinParam::Target);
            } else if arg.starts_with('[') || arg.starts_with('L') || matches!(*arg, "Z" | "B" | "C" | "S" | "I" | "J" | "F" | "D") {
                params.push(MixinParam::Arg(arg_index));
                arg_index += 1;
            } else {
                params.push(MixinParam::Arg(arg_index));
                arg_index += 1;
            }
        }
        let hook = ServerMixinHook {
            class: meta.class,
            handler: meta.handler,
            descriptor: meta.descriptor,
            target: meta.target.clone(),
            method: meta.method.clone(),
            point: meta.point.to_ascii_uppercase(),
            injector: injector.clone(),
            at_target: meta.at_target,
            member: meta.member,
            cancellable: meta.cancellable,
            priority: meta.priority,
            params,
            static_handler: meta.static_handler,
        };
        total += 1;
        if matches!(injector.as_str(), "shadow" | "accessor" | "invoker") {
            h.server.mixin_members.push(hook);
            continue;
        }
        let event_key = if injector == "inject" {
            mixin_hook_key(&meta.target, &meta.method, &meta.point)
        } else {
            None
        };
        if let Some(key) = event_key {
            h.server
                .mixin_hooks
                .entry(key.to_owned())
                .or_default()
                .push(hook);
        } else {
            h.server
                .mixin_calls
                .entry((meta.target.clone(), meta.method.clone()))
                .or_default()
                .push(hook);
        }
    }
    for hooks in h.server.mixin_calls.values_mut() {
        hooks.sort_by_key(|hook| hook.priority);
    }
    for hooks in h.server.mixin_hooks.values_mut() {
        hooks.sort_by_key(|hook| hook.priority);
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
    roots.extend(s.commands.iter().filter_map(|c| c.requires));
    roots.extend(s.commands.iter().flat_map(|c| c.suggestions.iter().map(|(_, provider)| *provider)));
    roots.extend(s.config_incoming.values().copied());
    roots.extend(s.config_outgoing.values().copied());
    roots.extend(s.config_receivers.values().copied());
    roots.extend(s.config_sent.iter().map(|(_, _, value)| *value));
    roots.extend(s.login_receivers.values().copied());
    roots.extend(h.recipes.iter().copied());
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
    let kind = if info.kind.contains(':') {
        info.kind.clone()
    } else if info.kind.is_empty() {
        "minecraft:pig".into()
    } else {
        format!("minecraft:{}", info.kind)
    };
    let type_value = entity_type_value(h, vm, &kind)?;
    let mut created = None;
    if let Some(&registered) = h.game.registered.get(&format!("ENTITY_TYPE/{kind}")) {
        if let Some(factory) = vm.obj(registered).ok().and_then(|obj| obj.get("#factory")) {
            if let Ok(value) = vm.apply(h, factory, &[registered, level]) {
                if value != Null && value != Void {
                    created = Some(value);
                }
            }
        }
    }
    let entity = match created {
        Some(value) => value,
        None => vm.alloc(ENTITY)?,
    };
    vm.set(entity, "#id", I(info.id))?;
    set_str(vm, entity, "#kind", &kind)?;
    vm.set(entity, "level", level)?;
    vm.set(entity, "#server", server)?;
    vm.set(entity, "#type", type_value)?;
    if vm.obj(entity)?.get("#x").is_none() {
        vm.set(entity, "#x", D(0.0))?;
        vm.set(entity, "#y", D(0.0))?;
        vm.set(entity, "#z", D(0.0))?;
    }
    if vm.obj(entity)?.get("#yaw").is_none() {
        vm.set(entity, "#yaw", F(0.0))?;
        vm.set(entity, "#pitch", F(0.0))?;
    }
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

fn stack_from_object(vm: &Vm, stack: Value) -> Option<ServerStack> {
    if stack == Null {
        return None;
    }
    let obj = vm.obj(stack).ok()?;
    let item = obj.get("#item")?;
    let id = vm.text(item).ok()?.to_owned();
    let count = obj.get("#count").and_then(|v| v.int().ok()).unwrap_or(0);
    if count <= 0 || id.is_empty() || id == "minecraft:air" {
        None
    } else {
        Some(ServerStack { item: id, count })
    }
}

fn state_name_of(vm: &Vm, state: Value) -> Result<String> {
    if state == Null {
        return Ok("minecraft:air".into());
    }
    let obj = vm.obj(state)?;
    if let Some(name) = obj.get("#name") {
        if let Ok(text) = vm.text(name) {
            if !text.is_empty() {
                return Ok(text.to_owned());
            }
        }
    }
    if let Some(block) = obj.get("#block") {
        if let Ok(text) = vm.text(block) {
            if !text.is_empty() {
                return Ok(text.to_owned());
            }
        }
    }
    Ok(vm.display(state).unwrap_or_else(|_| "minecraft:air".into()))
}

fn state_from_name(vm: &mut Vm, h: &Host, name: &str) -> Result<Value> {
    let id = name.split('[').next().unwrap_or(name);
    state_object(vm, h, Some((id, name)))
}

fn block_entity_kind(_vm: &Vm, state: Option<(&str, &str)>) -> String {
    match state {
        Some((id, _)) if !id.is_empty() => block_name(id),
        _ => "minecraft:chest".into(),
    }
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

fn aabb_bounds(vm: &Vm, value: Value) -> Option<([f64; 3], [f64; 3])> {
    let obj = vm.obj(value).ok()?;
    let get = |key: &str| obj.get(key).and_then(|v| v.double().ok()).unwrap_or(0.0);
    Some((
        [get("minX"), get("minY"), get("minZ")],
        [get("maxX"), get("maxY"), get("maxZ")],
    ))
}

fn sync_entity_position(
    vm: &mut Vm,
    backend: &mut dyn ServerHost,
    entity: Value,
) -> Result<()> {
    let Some(id) = vm.obj(entity).ok().and_then(|o| o.get("#id")).and_then(|v| v.int().ok()) else {
        return Ok(());
    };
    if let Some((position, rotation, _dimension)) = backend.entity_position(id) {
        vm.set(entity, "#x", D(position[0]))?;
        vm.set(entity, "#y", D(position[1]))?;
        vm.set(entity, "#z", D(position[2]))?;
        vm.set(entity, "#yaw", F(rotation[0]))?;
        vm.set(entity, "#pitch", F(rotation[1]))?;
    }
    Ok(())
}

fn entity_from_info(
    vm: &mut Vm,
    h: &mut Host,
    backend: &mut dyn ServerHost,
    info: &ServerEntityInfo,
    server: Value,
    level: Value,
) -> Result<Value> {
    let entity = entity_object(vm, h, info, server, level)?;
    sync_entity_position(vm, backend, entity)?;
    Ok(entity)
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

fn call_interaction(h: &mut ServerCall, vm: &mut Vm, key: &str, args: &[Value]) -> Result<ServerInteractionResult> {
    for handler in event_handlers(h, key) {
        let value = vm.apply(h, handler, args)?;
        let result = interaction_result(vm, value);
        if result != ServerInteractionResult::Pass {
            return Ok(result);
        }
    }
    Ok(ServerInteractionResult::Pass)
}

fn text_of(h: &mut dyn Bindings, vm: &mut Vm, value: Value) -> Result<String> {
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

pub(crate) fn add_reload_listener(
    h: &mut Host,
    vm: &mut Vm,
    pack_type: &str,
    id: Option<String>,
    listener: Value,
    function: Value,
) -> Result<Value> {
    let id = match id {
        Some(id) if !id.is_empty() => id,
        _ => {
            let mut derived = format!("listener-{}", h.reload_listeners.len());
            if listener != Null
                && let Ok(kind) = vm.kind(listener)
            {
                let kind = kind.to_owned();
                if class_has_method(vm, &kind, "getFabricId") {
                    let method = Method::new(
                        &kind,
                        "getFabricId",
                        "()Lnet/minecraft/resources/Identifier;",
                    );
                    if let Ok(value) = vm.call(h, listener, &method, &[])
                        && let Ok(text) = vm.text(value)
                    {
                        derived = text.to_owned();
                    }
                }
            }
            derived
        }
    };
    if h.reload_listeners.len() >= 64 {
        return Err("reload listener limit".into());
    }
    h.reload_listeners.push(ReloadListener {
        pack_type: pack_type.to_owned(),
        id,
        listener,
        function,
    });
    Ok(Void)
}

fn player_snapshot_object(
    vm: &mut Vm,
    info: &ServerPlayerInfo,
    server: Value,
    level: Value,
) -> Result<Value> {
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
    Ok(player)
}

fn damage_source_object(
    vm: &mut Vm,
    h: &mut Host,
    damage: &ServerDamage,
    server: Value,
    level: Value,
) -> Result<Value> {
    let source = vm.alloc(DAMAGE_SOURCE)?;
    let name = if damage.source.is_empty() {
        "generic".to_owned()
    } else {
        damage.source.clone()
    };
    set_str(vm, source, "#source", &name)?;
    set_str(vm, source, "#msgId", &format!("death.attack.{name}"))?;
    let attacker = match &damage.attacker {
        Some(info) => entity_object(vm, h, info, server, level)?,
        None => Null,
    };
    vm.set(source, "entity", attacker)?;
    vm.set(source, "directEntity", attacker)?;
    Ok(source)
}

fn chunk_object(
    vm: &mut Vm,
    level: Value,
    chunk: [i32; 2],
    full_status: Option<&str>,
) -> Result<Value> {
    let value = vm.alloc(LEVEL_CHUNK)?;
    vm.set(value, "level", level)?;
    vm.set(value, "#x", I(chunk[0]))?;
    vm.set(value, "#z", I(chunk[1]))?;
    let pos = vm.alloc(CHUNK_POS)?;
    vm.set(pos, "x", I(chunk[0]))?;
    vm.set(pos, "z", I(chunk[1]))?;
    vm.set(value, "#chunkPos", pos)?;
    let status = vm.intern(
        FULL_CHUNK_STATUS,
        &full_status.unwrap_or("INACCESSIBLE").to_ascii_uppercase(),
    )?;
    vm.set(value, "#fullStatus", status)?;
    Ok(value)
}

fn resource_manager_object(vm: &mut Vm, pack_type: &str) -> Result<Value> {
    let manager = vm.alloc(CLOSEABLE_RESOURCE_MANAGER)?;
    let pack = vm.string(pack_type)?;
    vm.set(manager, "#packType", pack)?;
    Ok(manager)
}

fn registry_access_object(vm: &mut Vm) -> Result<Value> {
    vm.named(REGISTRY_ACCESS, "registry_access")
}

fn registry_path(name: &str) -> String {
    match name {
        "ITEM" => "minecraft:item".into(),
        "BLOCK" => "minecraft:block".into(),
        "FLUID" => "minecraft:fluid".into(),
        "ENTITY_TYPE" => "minecraft:entity_type".into(),
        "LOOT_TABLE" => "minecraft:loot_table".into(),
        "BIOME" => "minecraft:worldgen/biome".into(),
        "FEATURE" | "CONFIGURED_FEATURE" => "minecraft:worldgen/feature".into(),
        "PLACED_FEATURE" => "minecraft:worldgen/placed_feature".into(),
        "STRUCTURE" => "minecraft:worldgen/structure".into(),
        "STRUCTURE_SET" => "minecraft:worldgen/structure_set".into(),
        "TEMPLATE_POOL" => "minecraft:worldgen/template_pool".into(),
        "PROCESSOR_LIST" => "minecraft:worldgen/processor_list".into(),
        "NOISE_SETTINGS" => "minecraft:worldgen/noise_settings".into(),
        "DENSITY_FUNCTION" => "minecraft:worldgen/density_function".into(),
        "CARVER" => "minecraft:worldgen/carver".into(),
        "NOISE" => "minecraft:worldgen/noise".into(),
        "WORLD_PRESET" => "minecraft:worldgen/world_preset".into(),
        "FLAT_LEVEL_GENERATOR_PRESET" => "minecraft:worldgen/flat_level_generator_preset".into(),
        "MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST" => {
            "minecraft:worldgen/multi_noise_biome_source_parameter_list".into()
        }
        "BLOCK_STATE_PROVIDER" => "minecraft:worldgen/block_state_provider".into(),
        "MATERIAL_CONDITION_TYPE" | "MATERIAL_CONDITION" => {
            "minecraft:worldgen/material_condition".into()
        }
        "MATERIAL_RULE_TYPE" | "MATERIAL_RULE" => "minecraft:worldgen/material_rule".into(),
        other if other.contains(':') => other.to_owned(),
        other => format!("minecraft:{}", other.to_ascii_lowercase()),
    }
}

fn registry_access_name(vm: &Vm, key: Value) -> String {
    let mut text = vm.text(key).unwrap_or("").to_owned();
    if text.is_empty()
        && let Ok(object) = vm.obj(key)
        && let Some(id) = object.get("#id")
    {
        text = vm.text(id).unwrap_or("").to_owned();
    }
    if let Some((_, path)) = text.split_once(':') {
        return match path {
            "item" | "items" => "ITEM".into(),
            "block" | "blocks" => "BLOCK".into(),
            "fluid" | "fluids" => "FLUID".into(),
            "entity_type" | "entity_types" => "ENTITY_TYPE".into(),
            "loot_table" | "loot_tables" => "LOOT_TABLE".into(),
            "worldgen/biome" | "worldgen/biomes" => "BIOME".into(),
            "worldgen/feature" | "worldgen/configured_feature" => "FEATURE".into(),
            "worldgen/placed_feature" => "PLACED_FEATURE".into(),
            "worldgen/structure" => "STRUCTURE".into(),
            "worldgen/structure_set" => "STRUCTURE_SET".into(),
            "worldgen/template_pool" => "TEMPLATE_POOL".into(),
            "worldgen/processor_list" => "PROCESSOR_LIST".into(),
            "worldgen/noise_settings" => "NOISE_SETTINGS".into(),
            "worldgen/density_function" => "DENSITY_FUNCTION".into(),
            "worldgen/carver" => "CARVER".into(),
            "worldgen/noise" => "NOISE".into(),
            "worldgen/world_preset" => "WORLD_PRESET".into(),
            "worldgen/flat_level_generator_preset" => "FLAT_LEVEL_GENERATOR_PRESET".into(),
            "worldgen/multi_noise_biome_source_parameter_list" => {
                "MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST".into()
            }
            "worldgen/block_state_provider" => "BLOCK_STATE_PROVIDER".into(),
            "worldgen/material_condition" => "MATERIAL_CONDITION_TYPE".into(),
            "worldgen/material_rule" => "MATERIAL_RULE_TYPE".into(),
            other => other.rsplit('/').next().unwrap_or(other).to_ascii_uppercase(),
        };
    }
    text.to_ascii_uppercase()
}

fn resource_key_object(vm: &mut Vm, id: &str) -> Result<Value> {
    let key = vm.named("net/minecraft/resources/ResourceKey", id)?;
    let ident = vm.intern("net/minecraft/resources/Identifier", id)?;
    vm.set(key, "#id", ident)?;
    vm.set(key, "#registry", Null)?;
    let registry = vm.intern("net/minecraft/resources/Identifier", "minecraft:loot_table")?;
    vm.set(key, "#registryName", registry)?;
    Ok(key)
}

fn json_id(value: &str) -> String {
    if value.contains(':') {
        value.to_owned()
    } else {
        format!("minecraft:{value}")
    }
}

fn loot_entry_object(vm: &mut Vm, json: &serde_json::Value) -> Result<Value> {
    let entry = vm.alloc("net/minecraft/world/level/storage/loot/entries/LootPoolEntryContainer")?;
    let kind = json
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("minecraft:item");
    set_str(vm, entry, "#type", &json_id(kind))?;
    let weight = json.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0);
    vm.set(entry, "#weight", D(weight))?;
    if let Some(name) = json.get("name").and_then(|v| v.as_str()) {
        let id = json_id(name);
        set_str(vm, entry, "#name", &id)?;
        let ident = vm.intern("net/minecraft/resources/Identifier", &id)?;
        vm.set(entry, "#item", ident)?;
    }
    if let Some(tag) = json.get("tag").and_then(|v| v.as_str()) {
        let ident = vm.intern("net/minecraft/resources/Identifier", &json_id(tag))?;
        vm.set(entry, "#tag", ident)?;
    }
    let mut count = 1i32;
    if let Some(functions) = json.get("functions").and_then(|v| v.as_array()) {
        for function in functions {
            let name = function.get("function").and_then(|v| v.as_str()).unwrap_or("");
            if name.ends_with("set_count") {
                let value = function.get("count");
                if let Some(number) = value.and_then(|v| v.as_f64()) {
                    count = number.round().clamp(1.0, 99.0) as i32;
                } else if let Some(min) = value.and_then(|v| v.get("min")).and_then(|v| v.as_f64()) {
                    count = min.round().clamp(1.0, 99.0) as i32;
                }
            }
        }
    }
    vm.set(entry, "#count", I(count))?;
    for key in ["children", "entries"] {
        if let Some(children) = json.get(key).and_then(|v| v.as_array()) {
            let mut values = Vec::new();
            for child in children {
                values.push(loot_entry_object(vm, child)?);
            }
            let list = vm.sequence("java/util/List", &values)?;
            vm.set(entry, "#children", list)?;
            break;
        }
    }
    if kind.ends_with(":empty") || kind == "empty" {
        vm.set(entry, "#empty", I(1))?;
    }
    Ok(entry)
}

fn loot_pool_object(vm: &mut Vm, json: &serde_json::Value) -> Result<Value> {
    let pool = vm.alloc("net/minecraft/world/level/storage/loot/LootPool")?;
    let rolls = json
        .get("rolls")
        .and_then(|v| v.as_f64().or_else(|| v.get("min").and_then(|v| v.as_f64())))
        .unwrap_or(1.0);
    vm.set(pool, "#rolls", D(rolls))?;
    let bonus = json
        .get("bonus_rolls")
        .and_then(|v| v.as_f64().or_else(|| v.get("min").and_then(|v| v.as_f64())))
        .unwrap_or(0.0);
    vm.set(pool, "#bonusRolls", D(bonus))?;
    let mut entries = Vec::new();
    if let Some(list) = json.get("entries").and_then(|v| v.as_array()) {
        for entry in list {
            entries.push(loot_entry_object(vm, entry)?);
        }
    }
    let list = vm.sequence("java/util/List", &entries)?;
    vm.set(pool, "#entries", list)?;
    Ok(pool)
}

fn loot_table_object(vm: &mut Vm, id: &str, bytes: &[u8]) -> Result<Value> {
    let table = vm.alloc(LOOT_TABLE)?;
    set_str(vm, table, "#id", id)?;
    let json = vm.string(&String::from_utf8_lossy(bytes))?;
    vm.set(table, "#json", json)?;
    let mut pools = Vec::new();
    if let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(bytes)
        && let Some(list) = parsed.get("pools").and_then(|v| v.as_array())
    {
        for pool in list.iter().take(64) {
            pools.push(loot_pool_object(vm, pool)?);
        }
    }
    let pools = vm.sequence("java/util/List", &pools)?;
    vm.set(table, "#pools", pools)?;
    Ok(table)
}

fn loot_entry_pick(vm: &mut Vm, h: &Host, entry: Value, seed: u64) -> Result<Option<Value>> {
    if vm.obj(entry)?.get("#empty").is_some() {
        return Ok(None);
    }
    if let Some(children) = vm.obj(entry)?.get("#children") {
        let list = vm.obj(children)?.elements.clone();
        if !list.is_empty() {
            let index = (seed as usize) % list.len();
            return loot_entry_pick(vm, h, list[index], seed);
        }
    }
    let count = at(vm, entry, "#count").ok().and_then(|v| v.int().ok()).unwrap_or(1).clamp(1, 99);
    let item = if let Some(item) = vm.obj(entry)?.get("#item") {
        let id = vm.text(item)?.to_owned();
        if let Some(&value) = h.game.items.get(&id) {
            Some(value)
        } else {
            Some(vm.intern(ITEM, &id)?)
        }
    } else if let Some(tag) = vm.obj(entry)?.get("#tag") {
        let id = vm.text(tag)?.to_owned();
        h.item_tags
            .get(&id)
            .and_then(|items| items.iter().next().cloned())
            .map(|id| h.game.items.get(&id).copied().unwrap_or(Null))
            .filter(|value| *value != Null)
    } else {
        None
    };
    match item {
        Some(item) => Ok(Some(game::stack_from_item(vm, item, count)?)),
        None => Ok(None),
    }
}

fn loot_table_roll(vm: &mut Vm, h: &Host, table: Value) -> Result<Vec<Value>> {
    let pools = match at(vm, table, "#pools") {
        Ok(pools) => vm.obj(pools)?.elements.clone(),
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for pool in pools {
        let rolls = match at(vm, pool, "#rolls") {
            Ok(D(d)) => d,
            Ok(I(i)) => i as f64,
            _ => 1.0,
        }
        .round()
        .clamp(0.0, 64.0) as usize;
        let entries = vm
            .obj(pool)?
            .get("#entries")
            .map(|list| vm.obj(list).map(|o| o.elements.clone()))
            .transpose()?
            .unwrap_or_default();
        if entries.is_empty() {
            continue;
        }
        for _ in 0..rolls {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mut flat = Vec::new();
            for entry in &entries {
                let mut stack = vec![*entry];
                while let Some(current) = stack.pop() {
                    if let Some(children) = vm.obj(current)?.get("#children") {
                        stack.extend(vm.obj(children)?.elements.iter().copied());
                    } else {
                        flat.push(current);
                    }
                }
            }
            if flat.is_empty() {
                continue;
            }
            let weight = |vm: &Vm, entry: Value| -> f64 {
                vm.obj(entry)
                    .ok()
                    .and_then(|o| o.get("#weight"))
                    .and_then(|w| match w {
                        D(d) => Some(d),
                        I(i) => Some(i as f64),
                        _ => None,
                    })
                    .unwrap_or(1.0)
                    .max(0.0)
            };
            let total: f64 = flat.iter().map(|entry| weight(vm, *entry)).sum();
            if total <= 0.0 {
                continue;
            }
            let mut pick = ((seed >> 11) as f64 / (1u64 << 53) as f64) * total;
            let mut chosen = flat[0];
            for entry in &flat {
                let w = weight(vm, *entry);
                if pick < w {
                    chosen = *entry;
                    break;
                }
                pick -= w;
            }
            if let Some(stack) = loot_entry_pick(vm, h, chosen, seed)? {
                out.push(stack);
            }
        }
    }
    Ok(out)
}

fn ingredient_from_json(
    vm: &mut Vm,
    h: &Host,
    value: &serde_json::Value,
) -> Result<Option<Value>> {
    let mut stacks = Vec::new();
    let mut tag: Option<String> = None;
    fn collect(
        vm: &mut Vm,
        h: &Host,
        value: &serde_json::Value,
        stacks: &mut Vec<Value>,
        tag: &mut Option<String>,
    ) -> Result<()> {
        match value {
            serde_json::Value::String(text) => {
                if let Some(tag_id) = text.strip_prefix('#') {
                    *tag = Some(json_id(tag_id));
                } else {
                    let id = json_id(text);
                    let item = h
                        .game
                        .items
                        .get(&id)
                        .copied()
                        .unwrap_or(vm.intern(ITEM, &id)?);
                    stacks.push(game::stack_from_item(vm, item, 1)?);
                }
            }
            serde_json::Value::Array(list) => {
                for entry in list {
                    collect(vm, h, entry, stacks, tag)?;
                }
            }
            serde_json::Value::Object(object) => {
                if let Some(tag_id) = object.get("tag").and_then(|v| v.as_str()) {
                    *tag = Some(json_id(tag_id));
                } else if let Some(item_id) = object
                    .get("item")
                    .or_else(|| object.get("id"))
                    .and_then(|v| v.as_str())
                {
                    let id = json_id(item_id);
                    let item = h
                        .game
                        .items
                        .get(&id)
                        .copied()
                        .unwrap_or(vm.intern(ITEM, &id)?);
                    stacks.push(game::stack_from_item(vm, item, 1)?);
                }
                for key in ["children", "items"] {
                    if let Some(list) = object.get(key).and_then(|v| v.as_array()) {
                        for entry in list {
                            collect(vm, h, entry, stacks, tag)?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    collect(vm, h, value, &mut stacks, &mut tag)?;
    if stacks.is_empty() && tag.is_none() {
        return Ok(None);
    }
    let ingredient = vm.alloc("net/minecraft/world/item/crafting/Ingredient")?;
    let list = vm.sequence("[Lnet/minecraft/world/item/ItemStack;", &stacks)?;
    vm.set(ingredient, "#stacks", list)?;
    if let Some(tag_id) = tag {
        let tag = vm.intern("net/minecraft/tags/TagKey", &tag_id)?;
        let ident = vm.intern("net/minecraft/resources/Identifier", &tag_id)?;
        vm.set(tag, "#id", ident)?;
        vm.set(ingredient, "#tag", tag)?;
    }
    Ok(Some(ingredient))
}

fn recipe_result_from_json(
    vm: &mut Vm,
    h: &Host,
    value: &serde_json::Value,
) -> Result<Option<Value>> {
    let (id, count) = match value {
        serde_json::Value::String(id) => (json_id(id), 1),
        serde_json::Value::Object(object) => {
            let Some(id) = object
                .get("id")
                .or_else(|| object.get("item"))
                .and_then(|v| v.as_str())
            else {
                return Ok(None);
            };
            let count = object
                .get("count")
                .and_then(|v| v.as_i64())
                .unwrap_or(1)
                .clamp(1, 99) as i32;
            (json_id(id), count)
        }
        _ => return Ok(None),
    };
    let item = h
        .game
        .items
        .get(&id)
        .copied()
        .unwrap_or(vm.intern(ITEM, &id)?);
    Ok(Some(game::stack_from_item(vm, item, count)?))
}

fn recipe_from_json(
    vm: &mut Vm,
    h: &Host,
    id: &str,
    json: &serde_json::Value,
) -> Result<Option<Value>> {
    let raw_type = json
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("minecraft:crafting_shapeless");
    let serializer = json_id(raw_type);
    let short = serializer.strip_prefix("minecraft:").unwrap_or(&serializer);
    let recipe_type = match short {
        "crafting_shaped" | "crafting_shapeless" => "minecraft:crafting",
        "smithing_transform" | "smithing_trim" => "minecraft:smithing",
        other => other,
    };
    let Some(result) = json.get("result").map(|value| recipe_result_from_json(vm, h, value)).transpose()?.flatten() else {
        return Ok(None);
    };
    let mut ingredients = Vec::new();
    if let Some(list) = json.get("ingredients").and_then(|v| v.as_array()) {
        for value in list {
            if let Some(ingredient) = ingredient_from_json(vm, h, value)? {
                ingredients.push(ingredient);
            }
        }
    } else if let Some(value) = json.get("ingredient") {
        if let Some(ingredient) = ingredient_from_json(vm, h, value)? {
            ingredients.push(ingredient);
        }
    } else if let Some(pattern) = json.get("pattern").and_then(|v| v.as_array()) {
        if let Some(keys) = json.get("key").and_then(|v| v.as_object()) {
            for row in pattern {
                for ch in row.as_str().unwrap_or("").chars() {
                    if ch == ' ' {
                        continue;
                    }
                    if let Some(value) = keys.get(&ch.to_string())
                        && let Some(ingredient) = ingredient_from_json(vm, h, value)?
                    {
                        ingredients.push(ingredient);
                    }
                }
            }
        }
    }
    if ingredients.is_empty() {
        return Ok(None);
    }
    let recipe = vm.alloc("net/minecraft/world/item/crafting/Recipe")?;
    let ident = vm.intern("net/minecraft/resources/Identifier", id)?;
    vm.set(recipe, "#id", ident)?;
    let type_value = vm.intern(
        "net/minecraft/world/item/crafting/RecipeType",
        recipe_type,
    )?;
    let type_ident = vm.intern("net/minecraft/resources/Identifier", recipe_type)?;
    vm.set(type_value, "#id", type_ident)?;
    vm.set(recipe, "#type", type_value)?;
    let serializer_value = vm.intern(
        "net/minecraft/world/item/crafting/RecipeSerializer",
        &serializer,
    )?;
    let serializer_ident = vm.intern("net/minecraft/resources/Identifier", &serializer)?;
    vm.set(serializer_value, "#id", serializer_ident)?;
    vm.set(recipe, "#serializer", serializer_value)?;
    vm.set(recipe, "#result", result)?;
    let list = vm.sequence("java/util/List", &ingredients)?;
    vm.set(recipe, "#ingredients", list)?;
    if let Some(category) = json.get("category").and_then(|v| v.as_str()) {
        set_str(vm, recipe, "#category", category)?;
    }
    Ok(Some(recipe))
}

fn load_data_recipes(h: &mut Host, vm: &mut Vm) -> Result<()> {
    let files: Vec<(String, Vec<u8>)> = h
        .resources
        .iter()
        .filter_map(|(path, bytes)| {
            let rest = path.strip_prefix("data/")?;
            let (ns, tail) = rest.split_once('/')?;
            let tail = tail
                .strip_prefix("recipe/")
                .or_else(|| tail.strip_prefix("recipes/"))?;
            let file = tail.strip_suffix(".json")?;
            Some((format!("{ns}:{file}"), bytes.clone()))
        })
        .take(4096)
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    let mut recipes = Vec::new();
    for (id, bytes) in files {
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(recipe) = recipe_from_json(vm, h, &id, &json)? else {
            continue;
        };
        let holder = vm.alloc("net/minecraft/world/item/crafting/RecipeHolder")?;
        let ident = vm.intern("net/minecraft/resources/Identifier", &id)?;
        vm.set(holder, "#id", ident)?;
        vm.set(holder, "#value", recipe)?;
        recipes.push(holder);
    }
    if !recipes.is_empty() {
        h.recipes = recipes;
    }
    Ok(())
}

fn worldgen_registries(kind: &str) -> &'static [&'static str] {
    match kind {
        "biome" => &["BIOME"],
        "feature" | "configured_feature" => &["FEATURE", "CONFIGURED_FEATURE"],
        "placed_feature" => &["PLACED_FEATURE"],
        "structure" => &["STRUCTURE"],
        "structure_set" => &["STRUCTURE_SET"],
        "template_pool" => &["TEMPLATE_POOL"],
        "processor_list" => &["PROCESSOR_LIST"],
        "noise_settings" => &["NOISE_SETTINGS"],
        "density_function" => &["DENSITY_FUNCTION"],
        "carver" => &["CARVER"],
        "noise" => &["NOISE"],
        "world_preset" => &["WORLD_PRESET"],
        "flat_level_generator_preset" => &["FLAT_LEVEL_GENERATOR_PRESET"],
        "multi_noise_biome_source_parameter_list" => &["MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST"],
        "block_state_provider" => &["BLOCK_STATE_PROVIDER"],
        "material_condition" => &["MATERIAL_CONDITION_TYPE", "MATERIAL_CONDITION"],
        "material_rule" => &["MATERIAL_RULE_TYPE", "MATERIAL_RULE"],
        _ => &[],
    }
}

fn worldgen_class(registry: &str) -> &'static str {
    match registry {
        "BIOME" => "net/minecraft/world/level/biome/Biome",
        "FEATURE" | "CONFIGURED_FEATURE" => "net/minecraft/world/level/levelgen/feature/ConfiguredFeature",
        "PLACED_FEATURE" => "net/minecraft/world/level/levelgen/placement/PlacedFeature",
        "STRUCTURE" => "net/minecraft/world/level/levelgen/structure/Structure",
        "STRUCTURE_SET" => "net/minecraft/world/level/levelgen/structure/StructureSet",
        "TEMPLATE_POOL" => "net/minecraft/world/level/levelgen/structure/pools/StructureTemplatePool",
        "PROCESSOR_LIST" => "net/minecraft/world/level/levelgen/structure/templatesystem/StructureProcessorList",
        "NOISE_SETTINGS" => "net/minecraft/world/level/levelgen/NoiseGeneratorSettings",
        "DENSITY_FUNCTION" => "net/minecraft/world/level/levelgen/DensityFunction",
        "WORLD_PRESET" => "net/minecraft/world/level/levelgen/presets/WorldPreset",
        "FLAT_LEVEL_GENERATOR_PRESET" => "net/minecraft/world/level/levelgen/flat/FlatLevelGeneratorPreset",
        _ => "java/lang/Object",
    }
}

fn load_data_worldgen(h: &mut Host, vm: &mut Vm) -> Result<()> {
    let old: Vec<String> = h.server.data_keys.iter().cloned().collect();
    for key in old {
        h.game.registered.remove(&key);
    }
    h.server.data_keys.clear();
    let files: Vec<(String, String, String, Vec<u8>)> = h
        .resources
        .iter()
        .filter_map(|(path, bytes)| {
            let rest = path.strip_prefix("data/")?;
            let (ns, tail) = rest.split_once('/')?;
            let tail = tail.strip_prefix("worldgen/")?;
            let (kind, file) = tail.split_once('/')?;
            let file = file.strip_suffix(".json")?;
            Some((
                ns.to_owned(),
                kind.to_owned(),
                format!("{ns}:{file}"),
                bytes.clone(),
            ))
        })
        .take(4096)
        .collect();
    for (_, kind, id, bytes) in files {
        let registries = worldgen_registries(&kind);
        if registries.is_empty() {
            continue;
        }
        let json = String::from_utf8_lossy(&bytes).into_owned();
        let parsed_type = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|json| json.get("type").and_then(|v| v.as_str()).map(json_id));
        for registry in registries {
            if h.game.registered.len() >= 4096 {
                break;
            }
            let value = vm.named(worldgen_class(registry), &id)?;
            let ident = vm.intern("net/minecraft/resources/Identifier", &id)?;
            vm.set(value, "#id", ident)?;
            let text = vm.string(&json)?;
            vm.set(value, "#json", text)?;
            if let Some(kind_type) = &parsed_type {
                let type_ident = vm.intern("net/minecraft/resources/Identifier", kind_type)?;
                vm.set(value, "#type", type_ident)?;
            }
            let key = format!("{registry}/{id}");
            h.game.registered.insert(key.clone(), value);
            h.server.data_keys.insert(key);
        }
    }
    Ok(())
}

fn loot_builder_object(vm: &mut Vm, table: Value) -> Result<Value> {
    let builder = vm.alloc(LOOT_TABLE_BUILDER)?;
    vm.set(builder, "#table", table)?;
    let pools = at(vm, table, "#pools")?;
    vm.set(builder, "#pools", pools)?;
    let id = at(vm, table, "#id")?;
    vm.set(builder, "#id", id)?;
    Ok(builder)
}

fn class_has_method(vm: &Vm, kind: &str, name: &str) -> bool {
    vm.classes
        .file(kind)
        .is_some_and(|file| file.methods.iter().any(|method| method.name == name))
}

fn find_override(vm: &Vm, class: &str, name: &str, descs: &[&str]) -> Option<Method> {
    let mut current = class.to_owned();
    for _ in 0..16 {
        if current.is_empty()
            || current.starts_with("net/minecraft/")
            || current.starts_with("java/")
        {
            break;
        }
        let file = vm.classes.file(&current)?;
        for desc in descs {
            if file
                .methods
                .iter()
                .any(|method| method.name == name && method.descriptor == *desc)
            {
                return Some(Method::new(&current, name, desc));
            }
        }
        if file.super_name.is_empty() || file.super_name == "java/lang/Object" {
            break;
        }
        current = file.super_name.clone();
    }
    None
}

fn state_block(vm: &Vm, state: Value) -> Option<Value> {
    if state == Null {
        return None;
    }
    let block = vm.obj(state).ok()?.get("#block")?;
    (block != Null).then_some(block)
}

fn held_stack(vm: &mut Vm, p: Value) -> Result<Value> {
    let inv = at(vm, p, "inventory")?;
    let selected = at(vm, inv, "selected")
        .ok()
        .and_then(|v| v.int().ok())
        .unwrap_or(0)
        .clamp(0, 40) as usize;
    let items = at(vm, inv, "#items")?;
    let stack = vm
        .obj(items)?
        .elements
        .get(selected)
        .copied()
        .unwrap_or(Null);
    if stack == Null || stack == Void {
        game::empty(vm)
    } else {
        Ok(stack)
    }
}

fn entity_type_value(h: &Host, vm: &mut Vm, kind: &str) -> Result<Value> {
    let kind = if kind.contains(':') {
        kind.to_owned()
    } else if kind.is_empty() {
        "minecraft:pig".into()
    } else {
        format!("minecraft:{kind}")
    };
    if let Some(&value) = h.game.registered.get(&format!("ENTITY_TYPE/{kind}")) {
        return Ok(value);
    }
    vm.intern(ENTITY_TYPE, &kind)
}

fn entity_type_id(vm: &Vm, value: Value) -> String {
    if let Ok(text) = vm.text(value) {
        if !text.is_empty() {
            return text.to_owned();
        }
    }
    vm.obj(value)
        .ok()
        .and_then(|obj| obj.get("#id").or_else(|| obj.get("#key")))
        .and_then(|id| vm.text(id).ok())
        .unwrap_or("minecraft:pig")
        .to_owned()
}

const BLOCK_USE_ITEM_ON: &[&str] = &[
    "(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;",
];
const BLOCK_USE_WITHOUT_ITEM: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;",
];
const BLOCK_USE_OLD: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;",
];
const BLOCK_ATTACK: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;)V",
];
const BLOCK_PLAYER_WILL_DESTROY: &[&str] = &[
    "(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/entity/player/Player;)Lnet/minecraft/world/level/block/state/BlockState;",
];
const BLOCK_ON_PLACE: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Z)V",
];
const BLOCK_AFFECT_REMOVAL: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/server/level/ServerLevel;Lnet/minecraft/core/BlockPos;Z)V",
];
const BLOCK_TICK: &[&str] = &[
    "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/server/level/ServerLevel;Lnet/minecraft/core/BlockPos;Lnet/minecraft/util/RandomSource;)V",
];
const BLOCK_SET_PLACED_BY: &[&str] = &[
    "(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;)V",
];
const ITEM_USE: &[&str] = &[
    "(Lnet/minecraft/world/level/Level;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;",
];
const ITEM_USE_ON: &[&str] = &[
    "(Lnet/minecraft/world/item/context/UseOnContext;)Lnet/minecraft/world/InteractionResult;",
];
const ITEM_INTERACT_LIVING: &[&str] = &[
    "(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;",
];
const ENTITY_INTERACT: &[&str] = &[
    "(Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/Vec3;)Lnet/minecraft/world/InteractionResult;",
    "(Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;",
];
const ENTITY_HURT: &[&str] = &[
    "(Lnet/minecraft/server/level/ServerLevel;Lnet/minecraft/world/damagesource/DamageSource;F)Z",
    "(Lnet/minecraft/world/damagesource/DamageSource;F)Z",
];

fn join_future(h: &mut dyn Bindings, vm: &mut Vm, value: Value) -> Result<Value> {
    if value == Null || vm.kind(value).ok() != Some("java/util/concurrent/CompletableFuture") {
        return Ok(value);
    }
    let method = Method::new(
        "java/util/concurrent/CompletableFuture",
        "join",
        "()Ljava/lang/Object;",
    );
    vm.call(h, value, &method, &[])
}

fn run_reload_listener(h: &mut dyn Bindings, vm: &mut Vm, listener: &ReloadListener) -> Result<()> {
    let mut target = listener.listener;
    if listener.function != Null {
        let provider = vm.alloc(HOLDER_LOOKUP_PROVIDER)?;
        target = vm.apply(h, listener.function, &[provider])?;
    }
    if target == Null {
        return Ok(());
    }
    let kind = vm.kind(target)?.to_owned();
    let manager = resource_manager_object(vm, &listener.pack_type)?;
    if class_has_method(vm, &kind, "onResourceManagerReload") {
        let method = Method::new(
            &kind,
            "onResourceManagerReload",
            "(Lnet/minecraft/server/packs/resources/ResourceManager;)V",
        );
        vm.call(h, target, &method, &[manager])?;
        return Ok(());
    }
    if class_has_method(vm, &kind, "load") && class_has_method(vm, &kind, "apply") {
        let executor = vm.alloc(EXECUTOR)?;
        let load = Method::new(
            &kind,
            "load",
            "(Lnet/minecraft/server/packs/resources/ResourceManager;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;",
        );
        let loaded = vm.call(h, target, &load, &[manager, executor])?;
        let loaded = join_future(h, vm, loaded)?;
        let apply = Method::new(
            &kind,
            "apply",
            "(Ljava/lang/Object;Lnet/minecraft/server/packs/resources/ResourceManager;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;",
        );
        let applied = vm.call(h, target, &apply, &[loaded, manager, executor])?;
        let _ = join_future(h, vm, applied)?;
        return Ok(());
    }
    if class_has_method(vm, &kind, "reload") {
        let shared = vm.alloc(SHARED_STATE)?;
        let executor = vm.alloc(EXECUTOR)?;
        let barrier = vm.alloc(PREPARATION_BARRIER)?;
        let reload = Method::new(
            &kind,
            "reload",
            "(Lnet/minecraft/server/packs/resources/PreparableReloadListener$SharedState;Ljava/util/concurrent/Executor;Lnet/minecraft/server/packs/resources/PreparableReloadListener$PreparationBarrier;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;",
        );
        let future = vm.call(h, target, &reload, &[shared, executor, barrier, executor])?;
        let _ = join_future(h, vm, future)?;
        return Ok(());
    }
    if class_has_method(vm, &kind, "prepare") && class_has_method(vm, &kind, "apply") {
        let profiler = vm.alloc("net/minecraft/util/profiling/ProfilerFiller")?;
        let prepare = Method::new(
            &kind,
            "prepare",
            "(Lnet/minecraft/server/packs/resources/ResourceManager;Lnet/minecraft/util/profiling/ProfilerFiller;)Ljava/lang/Object;",
        );
        let prepared = vm.call(h, target, &prepare, &[manager, profiler])?;
        let apply = Method::new(
            &kind,
            "apply",
            "(Ljava/lang/Object;Lnet/minecraft/server/packs/resources/ResourceManager;Lnet/minecraft/util/profiling/ProfilerFiller;)V",
        );
        vm.call(h, target, &apply, &[prepared, manager, profiler])?;
        return Ok(());
    }
    Err(Error::new(format!("reload listener {kind} has no supported reload method")))
}

fn warn_listener(id: &str, error: &Error) {
    eprintln!("Fabric server reload listener {id}: {error}");
}

fn overlay_path_to_data(path: &str) -> Option<String> {
    let (kind, rest) = path.split_once('/')?;
    let (ns, tail) = rest.split_once(':')?;
    if ns.is_empty() || tail.is_empty() || kind.is_empty() {
        return None;
    }
    Some(format!("data/{ns}/{kind}/{tail}.json"))
}

fn box_primitive(vm: &mut Vm, value: Value, requested: Option<&str>) -> Result<Value> {
    if let Some(requested) = requested {
        if requested == "java/lang/String" && vm.kind(value).ok() != Some("java/lang/String") {
            if let Some(text) = vm.obj(value).ok().and_then(|o| o.get("#value")) {
                let text = vm.text(text)?.to_owned();
                return vm.string(&text);
            }
        }
        if vm.kind(value).ok() == Some(requested) {
            return Ok(value);
        }
    }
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
        (FULL_CHUNK_STATUS, _) => vm.intern(FULL_CHUNK_STATUS, &m.name)?,
        (LOOT_TABLE_SOURCE, _) => vm.intern(LOOT_TABLE_SOURCE, &m.name)?,
        (EQUIPMENT_SLOT, _) => vm.intern(EQUIPMENT_SLOT, &m.name)?,
        (ENTITY_SPAWN_REASON, _) => vm.intern(ENTITY_SPAWN_REASON, &m.name)?,
        (GAME_RULES, _) => vm.intern(GAME_RULE, &m.name)?,
        (ENTITY_TYPE | "net/minecraft/world/entity/EntityTypes", _) => {
            entity_type_object(vm, &m.name.to_ascii_lowercase())?
        }
        (GAME_MODE, _) => vm.intern(GAME_MODE, &m.name)?,
        ("net/minecraft/sounds/SoundEvents", _) => {
            let id = format!("minecraft:{}", m.name.to_ascii_lowercase());
            vm.intern(SOUND_EVENT, &id)?
        }
        (SOUND_SOURCE, _) => vm.intern(SOUND_SOURCE, &m.name)?,
        ("net/minecraft/world/effect/MobEffects", _) => {
            let id = format!("minecraft:{}", m.name.to_ascii_lowercase());
            vm.intern(MOB_EFFECT, &id)?
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn argument_kind(h: &Host, vm: &Vm, ty: Value) -> Result<String> {
    let obj = vm.obj(ty)?;
    if let Some(kind) = obj.get("#kind")
        && let Ok(kind) = vm.text(kind)
    {
        return Ok(kind.to_owned());
    }
    let class = obj.class.as_str();
    if let Some(id) = h.server.argument_types.get(class) {
        return Ok(format!("custom:{id}"));
    }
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

fn value_number(value: Value) -> f64 {
    match value {
        I(v) => v as f64,
        J(v) => v as f64,
        F(v) => v as f64,
        D(v) => v,
        _ => 0.0,
    }
}

fn class_name(vm: &Vm, value: Value) -> Result<String> {
    if let Ok(text) = vm.text(value) {
        return Ok(text.trim_start_matches('L').trim_end_matches(';').replace('.', "/"));
    }
    Ok(vm.kind(value)?.to_owned())
}

fn collect_builder(
    h: &Host,
    vm: &Vm,
    builder: Value,
    literals: &mut Vec<String>,
    arguments: &mut Vec<(String, String)>,
    requires: &mut Option<Value>,
    suggestions: &mut Vec<(String, Value)>,
    aliases: &mut Vec<String>,
    out: &mut Vec<ServerCommand>,
    depth: usize,
) -> Result<()> {
    collect_builder_inner(
        h, vm, builder, literals, arguments, requires, suggestions, aliases, out, depth, true,
    )
}

fn collect_builder_inner(
    h: &Host,
    vm: &Vm,
    builder: Value,
    literals: &mut Vec<String>,
    arguments: &mut Vec<(String, String)>,
    requires: &mut Option<Value>,
    suggestions: &mut Vec<(String, Value)>,
    aliases: &mut Vec<String>,
    out: &mut Vec<ServerCommand>,
    depth: usize,
    consume: bool,
) -> Result<()> {
    if depth > 8 {
        return Err("command redirect limit".into());
    }
    let obj = vm.obj(builder)?;
    let previous_requires = requires.clone();
    let previous_suggestions = suggestions.clone();
    let previous_aliases = aliases.clone();
    let mut own_suggestions = Vec::new();
    let mut own_aliases = Vec::new();
    if consume {
        if let Some(lit) = obj.get("#literal") {
            literals.push(vm.text(lit)?.to_owned());
        } else if let Some(name) = obj.get("#name") {
            let name = vm.text(name)?.to_owned();
            let kind = obj
                .get("#kind")
                .and_then(|k| vm.text(k).ok())
                .unwrap_or("word")
                .to_owned();
            if let Some(provider) = obj.get("#suggests").filter(|v| *v != Null) {
                own_suggestions.push((name.clone(), provider));
            }
            arguments.push((name, kind));
        }
        if let Some(provider) = obj.get("#suggests").filter(|v| *v != Null)
            && obj.get("#literal").is_some()
        {
            own_suggestions.push((String::new(), provider));
        }
    }
    if let Some(predicate) = obj.get("#requires").filter(|v| *v != Null) {
        *requires = Some(predicate);
    }
    if let Some(list) = obj.get("#aliases") {
        for item in vm.obj(list)?.elements.clone() {
            if let Ok(text) = vm.text(item)
                && text.len() <= 64
                && !text.is_empty()
            {
                own_aliases.push(text.to_owned());
            }
        }
    }
    suggestions.extend(own_suggestions);
    aliases.extend(own_aliases);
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
        let mut command_aliases = aliases.clone();
        command_aliases.sort();
        command_aliases.dedup();
        out.push(ServerCommand {
            literals: literals.clone(),
            arguments: arguments.clone(),
            usage,
            handler: command,
            requires: requires.clone(),
            suggestions: suggestions.clone(),
            aliases: command_aliases,
            level: 0,
        });
    }
    if let Some(target) = obj.get("#redirect").filter(|v| *v != Null) {
        let target_obj = vm.obj(target)?;
        if target_obj.class == DISPATCHER {
            if let Some(roots) = target_obj.get("#roots") {
                for root in vm.obj(roots)?.elements.clone() {
                    let mut l = literals.clone();
                    let mut a = arguments.clone();
                    let mut r = requires.clone();
                    let mut s = suggestions.clone();
                    let mut al = aliases.clone();
                    collect_builder_inner(
                        h, vm, root, &mut l, &mut a, &mut r, &mut s, &mut al, out, depth + 1,
                        true,
                    )?;
                }
            }
        } else {
            let mut l = literals.clone();
            let mut a = arguments.clone();
            let mut r = requires.clone();
            let mut s = suggestions.clone();
            let mut al = aliases.clone();
            collect_builder_inner(
                h, vm, target, &mut l, &mut a, &mut r, &mut s, &mut al, out, depth + 1, false,
            )?;
        }
    }
    if let Some(children) = obj.get("#children") {
        let children = vm.obj(children)?.elements.clone();
        if children.len() > 256 {
            return Err("command child limit".into());
        }
        for child in children {
            let mut l = literals.clone();
            let mut a = arguments.clone();
            let mut r = requires.clone();
            let mut s = suggestions.clone();
            let mut al = aliases.clone();
            collect_builder(
                h, vm, child, &mut l, &mut a, &mut r, &mut s, &mut al, out, depth + 1,
            )?;
        }
    }
    *requires = previous_requires;
    *suggestions = previous_suggestions;
    *aliases = previous_aliases;
    Ok(())
}
fn entity_type_object(vm: &mut Vm, kind: &str) -> Result<Value> {
    let kind = if kind.contains(':') {
        kind.to_owned()
    } else if kind.is_empty() {
        "minecraft:pig".into()
    } else {
        format!("minecraft:{kind}")
    };
    vm.intern(ENTITY_TYPE, &kind)
}

fn compound_tag_object(vm: &mut Vm, nbt: &str) -> Result<Value> {
    tag::from_snbt(vm, nbt).or_else(|_| vm.named(COMPOUND_TAG, nbt))
}

fn level_dimension(vm: &Vm, level: Value) -> String {
    vm.obj(level)
        .ok()
        .and_then(|obj| obj.get("#dimension"))
        .and_then(|v| vm.text(v).ok())
        .unwrap_or("minecraft:overworld")
        .to_owned()
}

fn buf_object(vm: &mut Vm, bytes: &[u8]) -> Result<Value> {
    let buf = vm.alloc(FRIENDLY_BUF)?;
    let list = vm.alloc(LIST)?;
    vm.obj_mut(list)?.elements = bytes.iter().map(|b| I(*b as i32)).collect();
    vm.set(buf, "#bytes", list)?;
    vm.set(buf, "#read", I(0))?;
    Ok(buf)
}

fn buf_bytes(vm: &Vm, buf: Value) -> Result<Vec<u8>> {
    let list = vm.obj(buf)?.get("#bytes").ok_or("missing byte buffer")?;
    let mut out = Vec::new();
    for value in &vm.obj(list)?.elements {
        let byte = value.int().unwrap_or(0);
        out.push((byte & 0xff) as u8);
    }
    Ok(out)
}

fn buf_store(vm: &mut Vm, buf: Value, bytes: &[u8]) -> Result<()> {
    let list = if let Some(list) = vm.obj(buf)?.get("#bytes") {
        list
    } else {
        let list = vm.alloc(LIST)?;
        vm.set(buf, "#bytes", list)?;
        list
    };
    vm.obj_mut(list)?.elements = bytes.iter().map(|b| I(*b as i32)).collect();
    Ok(())
}

fn read_varint_bytes(bytes: &[u8], cursor: &mut usize) -> Option<i32> {
    let mut value = 0u32;
    let mut shift = 0;
    loop {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        value |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            return Some(value as i32);
        }
        shift += 7;
        if shift >= 35 {
            return None;
        }
    }
}

fn write_varint_bytes(out: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        if value & !0x7f == 0 {
            out.push(value as u8);
            return;
        }
        out.push(((value & 0x7f) | 0x80) as u8);
        value >>= 7;
    }
}

fn resource_name(text: &str, fallback: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return fallback.to_owned();
    }
    if text.contains(':') {
        return text.to_owned();
    }
    if text.contains('/') || text.contains('.') && !text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        return text.to_owned();
    }
    format!("minecraft:{}", text.to_ascii_lowercase())
}

fn sound_name(vm: &Vm, value: Value) -> String {
    if value == Null {
        return "minecraft:ui.button.click".into();
    }
    if let Ok(text) = vm.text(value) {
        if !text.is_empty() {
            return resource_name(text, "minecraft:ui.button.click");
        }
    }
    if let Ok(obj) = vm.obj(value) {
        for key in ["#id", "#value", "#name"] {
            if let Some(inner) = obj.get(key) {
                if let Ok(text) = vm.text(inner) {
                    if !text.is_empty() {
                        return resource_name(text, "minecraft:ui.button.click");
                    }
                }
            }
        }
    }
    resource_name(&vm.display(value).unwrap_or_default(), "minecraft:ui.button.click")
}

fn sound_source_name(vm: &Vm, value: Value) -> String {
    let text = match vm.text(value) {
        Ok(text) => text.to_owned(),
        Err(_) => vm.display(value).unwrap_or_else(|_| "MASTER".into()),
    };
    text.to_ascii_lowercase()
}

fn particle_name(vm: &Vm, value: Value) -> String {
    if let Ok(text) = vm.text(value) {
        if !text.is_empty() {
            return resource_name(text, "minecraft:smoke");
        }
    }
    if let Ok(obj) = vm.obj(value) {
        for key in ["#id", "#value", "#name"] {
            if let Some(inner) = obj.get(key) {
                if let Ok(text) = vm.text(inner) {
                    if !text.is_empty() {
                        return resource_name(text, "minecraft:smoke");
                    }
                }
            }
        }
    }
    resource_name(&vm.display(value).unwrap_or_default(), "minecraft:smoke")
}

fn game_mode_name(vm: &Vm, mode: Value) -> String {
    if let Ok(text) = vm.text(mode) {
        if !text.is_empty() {
            return text.to_ascii_uppercase();
        }
    }
    if let Ok(obj) = vm.obj(mode) {
        if let Some(name) = obj.get("#name").and_then(|v| vm.text(v).ok()) {
            return name.to_ascii_uppercase();
        }
    }
    "SURVIVAL".into()
}

fn effect_name(vm: &Vm, effect: Value) -> Result<String> {
    if effect == Null {
        return Ok("minecraft:speed".into());
    }
    let normalize = |text: &str| -> String {
        if let Some((_, tail)) = text.rsplit_once('.') {
            if text.contains("MobEffects") || text.contains("Effects.") {
                return format!("minecraft:{}", tail.to_ascii_lowercase());
            }
        }
        if text.contains(':') {
            text.to_owned()
        } else if !text.is_empty() && !text.contains('/') {
            format!("minecraft:{}", text.to_ascii_lowercase())
        } else {
            String::new()
        }
    };
    if let Ok(obj) = vm.obj(effect) {
        for key in ["#id", "#value", "#effect", "#name"] {
            if let Some(value) = obj.get(key) {
                if let Ok(text) = vm.text(value) {
                    let normalized = normalize(text);
                    if !normalized.is_empty() {
                        return Ok(normalized);
                    }
                }
                if let Ok(inner) = vm.obj(value) {
                    for inner_key in ["#id", "#name"] {
                        if let Some(inner_value) = inner.get(inner_key) {
                            if let Ok(text) = vm.text(inner_value) {
                                let normalized = normalize(text);
                                if !normalized.is_empty() {
                                    return Ok(normalized);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let text = vm.text(effect).unwrap_or("minecraft:speed");
    let normalized = normalize(text);
    Ok(if normalized.is_empty() { "minecraft:speed".into() } else { normalized })
}

fn parse_effect_instance(vm: &Vm, effect: Value) -> Result<Option<(String, i32, i32, bool, bool, bool)>> {
    if effect == Null {
        return Ok(None);
    }
    let obj = vm.obj(effect)?;
    let name = effect_name(vm, effect)?;
    let duration = obj.get("#duration").and_then(|v| v.int().ok()).unwrap_or(200);
    let amplifier = obj.get("#amplifier").and_then(|v| v.int().ok()).unwrap_or(0);
    let ambient = obj.get("#ambient").is_some_and(|v| v.boolean().unwrap_or(false));
    let particles = obj.get("#visible").is_none_or(|v| v.boolean().unwrap_or(true));
    let icon = obj.get("#showIcon").is_none_or(|v| v.boolean().unwrap_or(true));
    Ok(Some((name, duration, amplifier, ambient, particles, icon)))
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
            let id = kind.strip_prefix("custom:").unwrap_or(kind);
            let class = h
                .server
                .argument_type_classes
                .get(id)
                .cloned()
                .unwrap_or_else(|| "net/minecraft/commands/arguments/ResourceOrTagArgument$Result".into());
            let v = vm.alloc(&class)?;
            set_str(vm, v, "#kind", kind)?;
            set_str(vm, v, "#value", value)?;
            let text = vm.string(value)?;
            vm.set(v, "#text", text)?;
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

fn clone_source_stack(vm: &mut Vm, o: Value) -> Result<Value> {
    let class = vm.kind(o)?.to_owned();
    let fields = vm.obj(o)?.fields.clone();
    let copy = vm.alloc(&class)?;
    for (key, value) in fields {
        vm.set(copy, &key, value)?;
    }
    Ok(copy)
}

fn source_player_uuid(vm: &Vm, player: Value) -> Option<u128> {
    if player == Null {
        return None;
    }
    vm.obj(player)
        .ok()?
        .get("#uuid")
        .and_then(|u| vm.text(u).ok())
        .and_then(|text| u128::from_str_radix(text, 16).ok())
}

fn push_source_feedback(
    h: &mut Host,
    vm: &Vm,
    stack: Value,
    text: String,
    success: bool,
) -> Result<()> {
    let suppressed = vm
        .obj(stack)
        .ok()
        .and_then(|obj| obj.get("#suppressed"))
        .is_some_and(|v| v.boolean().unwrap_or(false));
    if suppressed {
        return Ok(());
    }
    if h.server.feedback.len() >= 256 {
        return Err("feedback budget".into());
    }
    let player = at(vm, stack, "#player")?;
    let uuid = source_player_uuid(vm, player);
    h.server.feedback.push(ServerFeedback {
        player: uuid,
        text,
        success,
    });
    Ok(())
}

fn broadcast_server_message(
    h: &mut Host,
    backend: &mut Option<&mut dyn ServerHost>,
    text: &str,
    overlay: bool,
) -> Result<()> {
    if backend
        .as_deref_mut()
        .is_some_and(|backend| backend.broadcast_message(text, overlay))
    {
        return Ok(());
    }
    let players: Vec<u128> = h.server.players.keys().copied().collect();
    if players.is_empty() {
        if h.server.feedback.len() >= 256 {
            return Err("feedback budget".into());
        }
        h.server.feedback.push(ServerFeedback {
            player: None,
            text: text.to_owned(),
            success: true,
        });
    } else {
        for uuid in players {
            if h.server.feedback.len() >= 256 {
                return Err("feedback budget".into());
            }
            h.server.feedback.push(ServerFeedback {
                player: Some(uuid),
                text: text.to_owned(),
                success: true,
            });
        }
    }
    Ok(())
}

fn broadcast_feedback(
    h: &mut Host,
    vm: &Vm,
    stack: Value,
    text: String,
    success: bool,
) -> Result<()> {
    let suppressed = vm
        .obj(stack)
        .ok()
        .and_then(|obj| obj.get("#suppressed"))
        .is_some_and(|v| v.boolean().unwrap_or(false));
    if suppressed {
        return Ok(());
    }
    let players: Vec<u128> = h.server.players.keys().copied().collect();
    if players.is_empty() {
        if h.server.feedback.len() >= 256 {
            return Err("feedback budget".into());
        }
        h.server.feedback.push(ServerFeedback {
            player: None,
            text,
            success,
        });
    } else {
        for uuid in players {
            if h.server.feedback.len() >= 256 {
                return Err("feedback budget".into());
            }
            h.server.feedback.push(ServerFeedback {
                player: Some(uuid),
                text: text.clone(),
                success,
            });
        }
    }
    Ok(())
}

fn invoke_command_handler(
    h: &mut ServerCall,
    vm: &mut Vm,
    command: &ServerCommand,
    args: &[ServerCommandArg],
    source_value: Value,
) -> Result<i32> {
    let ctx = vm.alloc(CONTEXT)?;
    vm.set(ctx, "#source", source_value)?;
    vm.set(ctx, "source", source_value)?;
    for arg in args {
        let value = arg_value(vm, h.host, &arg.value)?;
        vm.set(ctx, &format!("#arg/{}", arg.name), value)?;
        let kind = vm.string(&arg_value_kind(&arg.value))?;
        vm.set(ctx, &format!("#kind/{}", arg.name), kind)?;
    }
    let handler = command.handler;
    let value = if vm.obj(handler).ok().is_some_and(|o| o.lambda.is_some()) {
        vm.apply(h, handler, &[ctx])?
    } else {
        let class = vm.kind(handler)?.to_owned();
        let method = Method::new(
            &class,
            "run",
            "(Lcom/mojang/brigadier/context/CommandContext;)I",
        );
        vm.call(h, handler, &method, &[ctx])?
    };
    Ok(value.int().unwrap_or(1))
}

fn player_object_info(vm: &Vm, player: Value) -> Option<ServerPlayerInfo> {
    if player == Null {
        return None;
    }
    let obj = vm.obj(player).ok()?;
    let uuid = obj
        .get("#uuid")
        .and_then(|u| vm.text(u).ok())
        .and_then(|text| u128::from_str_radix(text, 16).ok())?;
    let name = obj
        .get("#name")
        .and_then(|n| vm.text(n).ok())
        .unwrap_or("Player")
        .to_owned();
    let entity_id = obj.get("#id").and_then(|v| v.int().ok()).unwrap_or(0);
    let dimension = obj
        .get("level")
        .and_then(|level| vm.obj(level).ok())
        .and_then(|level| level.get("#dimension"))
        .and_then(|d| vm.text(d).ok())
        .or_else(|| obj.get("#dimension").and_then(|d| vm.text(d).ok()))
        .unwrap_or("minecraft:overworld")
        .to_owned();
    Some(ServerPlayerInfo {
        uuid,
        name,
        entity_id,
        dimension,
    })
}

fn entity_object_info(vm: &Vm, entity: Value) -> Option<ServerEntityInfo> {
    if entity == Null {
        return None;
    }
    let obj = vm.obj(entity).ok()?;
    Some(ServerEntityInfo {
        id: obj.get("#id").and_then(|v| v.int().ok()).unwrap_or(0),
        kind: obj
            .get("#kind")
            .and_then(|v| vm.text(v).ok())
            .unwrap_or("minecraft:pig")
            .to_owned(),
    })
}

fn sync_player_object(
    vm: &mut Vm,
    h: &mut Host,
    backend: &mut dyn ServerHost,
    player: Value,
) -> Result<()> {
    let Some(info) = player_object_info(vm, player) else {
        return Ok(());
    };
    if let Some((position, rotation, dimension)) = backend.player_position(&info) {
        vm.set(player, "#x", D(position[0]))?;
        vm.set(player, "#y", D(position[1]))?;
        vm.set(player, "#z", D(position[2]))?;
        vm.set(player, "#yaw", F(rotation[0]))?;
        vm.set(player, "#pitch", F(rotation[1]))?;
        set_str(vm, player, "#dimension", &dimension)?;
    }
    if let Some(slots) = backend.player_inventory(&info) {
        let inv = at(vm, player, "inventory")?;
        let mut items = Vec::with_capacity(41);
        for index in 0..41 {
            let item = match slots.get(index).and_then(|slot| slot.as_ref()) {
                Some(stack) => stack_object(vm, h, stack)?,
                None => game::empty(vm)?,
            };
            items.push(item);
        }
        let list = at(vm, inv, "#items")?;
        vm.obj_mut(list)?.elements = items.clone();
        let main = at(vm, inv, "items")?;
        vm.obj_mut(main)?.elements = items[..36].to_vec();
        if let Some(selected) = backend.player_selected_slot(&info) {
            vm.set(inv, "selected", I(selected as i32))?;
        }
    }
    if let Some(permission) = backend.player_permission(&info) {
        vm.set(player, "#permission", I(permission as i32))?;
    }
    Ok(())
}

fn sync_server_state(vm: &mut Vm, h: &mut ServerCall) -> Result<()> {
    let players: Vec<Value> = h.server.players.values().copied().collect();
    for player in players {
        let Some(info) = player_object_info(vm, player) else {
            continue;
        };
        let backend = &mut *h.backend;
        if let Some((position, rotation, dimension)) = backend.player_position(&info) {
            vm.set(player, "#x", D(position[0]))?;
            vm.set(player, "#y", D(position[1]))?;
            vm.set(player, "#z", D(position[2]))?;
            vm.set(player, "#yaw", F(rotation[0]))?;
            vm.set(player, "#pitch", F(rotation[1]))?;
            set_str(vm, player, "#dimension", &dimension)?;
        }
        let backend = &mut *h.backend;
        if let Some(slots) = backend.player_inventory(&info) {
            let inv = at(vm, player, "inventory")?;
            let mut items = Vec::with_capacity(41);
            for index in 0..41 {
                let item = match slots.get(index).and_then(|slot| slot.as_ref()) {
                    Some(stack) => stack_object(vm, h, stack)?,
                    None => game::empty(vm)?,
                };
                items.push(item);
            }
            let list = at(vm, inv, "#items")?;
            vm.obj_mut(list)?.elements = items.clone();
            let main = at(vm, inv, "items")?;
            vm.obj_mut(main)?.elements = items[..36].to_vec();
            let backend = &mut *h.backend;
            if let Some(selected) = backend.player_selected_slot(&info) {
                vm.set(inv, "selected", I(selected as i32))?;
            }
        }
        let backend = &mut *h.backend;
        if let Some(permission) = backend.player_permission(&info) {
            vm.set(player, "#permission", I(permission as i32))?;
        }
    }
    Ok(())
}

fn suggestion_list(
    h: &mut ServerCall,
    vm: &mut Vm,
    provider: Value,
    source_value: Value,
    input: &str,
    start: usize,
    args: &[(String, ServerValue)],
) -> Result<Vec<String>> {
    let ctx = vm.alloc(CONTEXT)?;
    vm.set(ctx, "#source", source_value)?;
    vm.set(ctx, "source", source_value)?;
    for (name, source_value) in args {
        let value = arg_value(vm, h.host, source_value)?;
        vm.set(ctx, &format!("#arg/{name}"), value)?;
        let kind = vm.string(&arg_value_kind(source_value))?;
        vm.set(ctx, &format!("#kind/{name}"), kind)?;
    }
    let builder = vm.alloc(SUGGESTIONS_BUILDER)?;
    let input_value = vm.string(input)?;
    vm.set(builder, "#input", input_value)?;
    vm.set(builder, "#start", I(start.min(input.len()) as i32))?;
    let list = vm.alloc(LIST)?;
    vm.set(builder, "#suggestions", list)?;
    let result = vm.apply(h, provider, &[ctx, builder])?;
    let mut out = Vec::new();
    let mut collect = |value: Value| {
        if let Ok(obj) = vm.obj(value) {
            if let Some(list) = obj.get("#suggestions") {
                if let Ok(list) = vm.obj(list) {
                    for item in &list.elements {
                        let text = match vm.obj(*item).ok().and_then(|o| o.get("#text")) {
                            Some(text) => vm.text(text).ok().map(str::to_owned),
                            None => vm.text(*item).ok().map(str::to_owned),
                        };
                        if let Some(text) = text {
                            if !text.is_empty() && text.len() <= 128 && out.len() < 64 {
                                out.push(text);
                            }
                        }
                    }
                }
            }
        }
    };
    if result != Null {
        if vm.kind(result).ok() == Some(COMPLETABLE_FUTURE) {
            if let Some(value) = vm.obj(result).ok().and_then(|o| o.get("#suggestions")) {
                collect(value);
            }
        } else {
            collect(result);
        }
    }
    collect(builder);
    out.sort();
    out.dedup();
    Ok(out)
}

fn command_matches_literals(command: &ServerCommand, literals: &[String]) -> bool {
    if command.literals == literals {
        return true;
    }
    if let Some(first) = literals.first()
        && command.aliases.iter().any(|alias| alias == first)
        && command.literals.len() == literals.len()
        && command.literals.iter().skip(1).zip(literals.iter().skip(1)).all(|(a, b)| a == b)
    {
        return true;
    }
    false
}

fn server_event(vm: &mut Vm, h: &mut ServerCall, key: &str, args: &[Value]) -> Result<()> {
    sync_server_state(vm, h)?;
    let handlers = event_handlers(h, key);
    for handler in handlers {
        vm.apply(h, handler, args)?;
    }
    Ok(())
}

fn mixin_hooks_for(h: &Host, owner: &str, method: &str) -> Vec<ServerMixinHook> {
    let mut out = Vec::new();
    for ((target, name), hooks) in &h.server.mixin_calls {
        let owner_matches = owner == target
            || is_a(owner, target)
            || is_a(target, owner);
        let method_matches = name == method || name == "*";
        if owner_matches && method_matches {
            out.extend(hooks.iter().cloned());
        }
    }
    out.sort_by_key(|hook| hook.priority);
    out
}

fn mixin_member_hooks_for(h: &Host, class: &str, handler: &str) -> Vec<ServerMixinHook> {
    h.server
        .mixin_members
        .iter()
        .filter(|hook| hook.class == class && hook.handler == handler)
        .cloned()
        .collect()
}

fn mixin_instance_fields(vm: &Vm, hook: &ServerMixinHook) -> Vec<String> {
    vm.classes
        .file(&hook.class)
        .map(|file| file.fields.iter().map(|field| field.name.clone()).collect())
        .unwrap_or_default()
}

fn mixin_invoke(
    vm: &mut Vm,
    call: &mut ServerCall,
    hook: &ServerMixinHook,
    target: Value,
    args: &[Value],
    return_value: Value,
) -> Result<(Value, Option<Value>, bool)> {
    let mut callback: Option<Value> = None;
    let mut callback_returnable = false;
    for param in &hook.params {
        if let MixinParam::Callback { returnable } = param {
            callback_returnable = *returnable;
            let class = if *returnable {
                "org/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable"
            } else {
                "org/spongepowered/asm/mixin/injection/callback/CallbackInfo"
            };
            let cb = vm.alloc(class)?;
            vm.set(cb, "cancelled", I(0))?;
            vm.set(cb, "returnValue", return_value)?;
            callback = Some(cb);
            break;
        }
    }
    let operation = vm.alloc("com/llamalad7/mixinextras/sugar/Operation")?;
    vm.set(operation, "#result", return_value)?;
    let mut values = Vec::new();
    for param in &hook.params {
        let value = match param {
            MixinParam::Target => target,
            MixinParam::Callback { .. } => callback.unwrap_or(Null),
            MixinParam::Arg(index) => args.get(*index).copied().unwrap_or(Null),
            MixinParam::Operation => operation,
        };
        values.push(value);
    }
    let method = Method::new(&hook.class, &hook.handler, &hook.descriptor);
    let result = if hook.static_handler {
        vm.call_static(call, &method, &values)?
    } else {
        let instance = vm.construct(call, &hook.class, "()V", &[])?;
        vm.set(instance, "#target", target)?;
        let target_fields = vm.obj(target).ok().map(|o| o.fields.clone()).unwrap_or_default();
        for field in mixin_instance_fields(vm, hook) {
            if let Some(value) = target_fields.get(&field) {
                vm.set(instance, &field, *value)?;
            }
        }
        vm.call(call, instance, &method, &values)?
    };
    let (cancelled, return_value) = match callback {
        Some(cb) => {
            let obj = vm.obj(cb)?;
            let cancelled = obj.get("cancelled").is_some_and(|v| v.int().unwrap_or(0) != 0);
            let mut return_value = if callback_returnable {
                obj.get("returnValue").unwrap_or(Null)
            } else {
                Null
            };
            if return_value != Null {
                if let Ok(value_obj) = vm.obj(return_value) {
                    if matches!(
                        value_obj.class.as_str(),
                        "java/lang/Boolean"
                            | "java/lang/Integer"
                            | "java/lang/Long"
                            | "java/lang/Float"
                            | "java/lang/Double"
                            | "java/lang/Short"
                            | "java/lang/Byte"
                            | "java/lang/Character"
                    ) {
                        if let Some(inner) = value_obj.get("#value") {
                            return_value = inner;
                        }
                    }
                }
            }
            (cancelled, return_value)
        }
        None => (false, Null),
    };
    Ok((result, if return_value == Null { None } else { Some(return_value) }, cancelled))
}

struct MixinBefore {
    skip: Option<Value>,
    args: Option<Vec<Value>>,
    receiver: Option<Value>,
}

fn mixin_before(
    vm: &mut Vm,
    h: &mut Host,
    backend: &mut Option<&mut dyn ServerHost>,
    hooks: &[ServerMixinHook],
    target: Value,
    args: &[Value],
    return_desc: &str,
) -> Result<MixinBefore> {
    let mut out = MixinBefore { skip: None, args: None, receiver: None };
    let mut current = args.to_vec();
    let mut receiver = target;
    h.server.mixin_depth += 1;
    let result: Result<()> = (|| {
        for hook in hooks {
            let before = match hook.injector.as_str() {
                "inject" => matches!(hook.point.as_str(), "HEAD" | "INVOKE" | "INVOKE_ASSIGN" | "INVOKE_STRING" | "FIELD" | "NEW" | "CONSTANT" | "JUMP"),
                "overwrite" | "redirect" | "wrap_method" | "modify_arg" | "modify_args" | "modify_variable" | "modify_constant" | "modify_receiver" | "wrap_with_condition" => true,
                _ => false,
            };
            if !before {
                continue;
            }
            let mut null = NullServerHost;
            let mut call = ServerCall {
                host: h,
                backend: backend.as_deref_mut().map(|b| &mut *b).unwrap_or(&mut null),
            };
            let (value, callback_value, cancelled) =
                mixin_invoke(vm, &mut call, hook, receiver, &current, Null)?;
            match hook.injector.as_str() {
                "inject" => {
                    if cancelled {
                        if hook.params.iter().any(|p| matches!(p, MixinParam::Callback { returnable: true })) {
                            out.skip = Some(callback_value.unwrap_or(Null));
                        } else {
                            out.skip = Some(Void);
                        }
                        break;
                    }
                }
                "overwrite" | "wrap_method" => {
                    out.skip = Some(value);
                    break;
                }
                "wrap_with_condition" => {
                    if !value.boolean().unwrap_or(true) {
                        out.skip = Some(Value::default_for(return_desc).unwrap_or(Null));
                        break;
                    }
                }
                "redirect" => {
                    if value != Null || !hook.descriptor.ends_with(")V") {
                        out.skip = Some(value);
                        break;
                    }
                }
                "modify_receiver" => {
                    if value != Null {
                        receiver = value;
                    }
                }
                "modify_arg" | "modify_variable" | "modify_constant" => {
                    if value != Null {
                        let index = hook
                            .params
                            .iter()
                            .find_map(|param| match param {
                                MixinParam::Arg(index) => Some(*index),
                                _ => None,
                            })
                            .unwrap_or(0);
                        if index < current.len() {
                            current[index] = value;
                        } else {
                            current.push(value);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })();
    h.server.mixin_depth = h.server.mixin_depth.saturating_sub(1);
    result?;
    if out.skip.is_none() && current != args {
        out.args = Some(current);
    }
    if receiver != target {
        out.receiver = Some(receiver);
    }
    Ok(out)
}

fn mixin_after(
    vm: &mut Vm,
    h: &mut Host,
    backend: &mut Option<&mut dyn ServerHost>,
    hooks: &[ServerMixinHook],
    target: Value,
    args: &[Value],
    result: Value,
) -> Result<Value> {
    let mut current = result;
    h.server.mixin_depth += 1;
    let outcome: Result<()> = (|| {
        for hook in hooks {
            let after = match hook.injector.as_str() {
                "inject" => matches!(hook.point.as_str(), "RETURN" | "TAIL"),
                "modify_return" | "modify_expression" | "wrap_operation" => true,
                _ => false,
            };
            if !after {
                continue;
            }
            let mut null = NullServerHost;
            let mut call = ServerCall {
                host: h,
                backend: backend.as_deref_mut().map(|b| &mut *b).unwrap_or(&mut null),
            };
            let (value, callback_value, cancelled) = if hook.injector == "inject" {
                mixin_invoke(vm, &mut call, hook, target, args, current)?
            } else if hook.injector == "wrap_operation" {
                let operation = vm.alloc("com/llamalad7/mixinextras/sugar/Operation")?;
                vm.set(operation, "#result", current)?;
                let mut values = Vec::new();
                for param in &hook.params {
                    let value = match param {
                        MixinParam::Target => target,
                        MixinParam::Operation => operation,
                        MixinParam::Arg(index) => args.get(*index).copied().unwrap_or(Null),
                        MixinParam::Callback { .. } => Null,
                    };
                    values.push(value);
                }
                let method = Method::new(&hook.class, &hook.handler, &hook.descriptor);
                let value = if hook.static_handler {
                    vm.call_static(&mut call, &method, &values)?
                } else {
                    let instance = vm.construct(&mut call, &hook.class, "()V", &[])?;
                    vm.set(instance, "#target", target)?;
                    vm.call(&mut call, instance, &method, &values)?
                };
                (value, None, false)
            } else {
                let mut values = vec![current];
                values.extend_from_slice(args);
                mixin_invoke(vm, &mut call, hook, target, &values, current)?
            };
            if let Some(value) = callback_value {
                if cancelled || value != Null {
                    current = value;
                }
            } else if value != Null || !hook.descriptor.ends_with(")V") {
                current = value;
            }
        }
        Ok(())
    })();
    h.server.mixin_depth = h.server.mixin_depth.saturating_sub(1);
    outcome?;
    Ok(current)
}

fn mixin_member_dispatch(
    vm: &mut Vm,
    h: &mut Host,
    backend: &mut dyn ServerHost,
    hooks: &[ServerMixinHook],
    method: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let Some(hook) = hooks.first() else {
        return Ok(None);
    };
    let target = if vm.kind(o).ok() == Some(hook.class.as_str()) {
        vm.obj(o)?.get("#target").unwrap_or(o)
    } else {
        o
    };
    let member = hook.member.clone().unwrap_or_else(|| method.name.clone());
    match hook.injector.as_str() {
        "accessor" => {
            if a.is_empty() {
                let value = vm.obj(target)?.get(&member).or_else(|| vm.obj(target).ok().and_then(|obj| obj.get(&format!("#{member}")))).unwrap_or(Null);
                Ok(Some(value))
            } else {
                vm.set(target, &member, a[0])?;
                Ok(Some(Void))
            }
        }
        "invoker" | "shadow" => {
            let mut call_method = method.clone();
            call_method.owner = hook.target.clone();
            call_method.name = member;
            let value = super::bindings::call_with_backend(
                h,
                Some(backend),
                vm,
                &call_method,
                Some(target),
                a,
            )?;
            Ok(value)
        }
        _ => Ok(None),
    }
}

#[derive(Default)]
struct MixinEventOutcome {
    cancelled: bool,
    value: Option<Value>,
}

fn server_mixin_event_outcome(
    vm: &mut Vm,
    h: &mut ServerCall,
    key: &str,
    target: Value,
    args: &[Value],
    current: Value,
) -> Result<MixinEventOutcome> {
    let hooks = h.server.mixin_hooks.get(key).cloned().unwrap_or_default();
    if hooks.is_empty() {
        return Ok(MixinEventOutcome::default());
    }
    let mut out = MixinEventOutcome::default();
    for hook in hooks {
        let (_, return_value, cancelled) = mixin_invoke(vm, h, &hook, target, args, current)?;
        if cancelled {
            out.cancelled = true;
        }
        if let Some(value) = return_value {
            out.value = Some(value);
        }
        if out.cancelled && !hook.cancellable {
            // A cancelled tick/stop callback stops the remaining handlers of the same point.
            break;
        }
    }
    Ok(out)
}

fn server_mixin_event(
    vm: &mut Vm,
    h: &mut ServerCall,
    key: &str,
    target: Value,
    args: &[Value],
) -> Result<()> {
    server_mixin_event_outcome(vm, h, key, target, args, Null).map(|_| ())
}

fn interaction_value(vm: &mut Vm, result: ServerInteractionResult) -> Result<Value> {
    vm.intern(INTERACTION_RESULT, result.as_str())
}

fn player_list_object(vm: &mut Vm, server: Value) -> Result<Value> {
    let list = vm.alloc(PLAYER_LIST)?;
    vm.set(list, "#server", server)?;
    Ok(list)
}

fn player_game_mode_object(vm: &mut Vm, player: Value, level: Value) -> Result<Value> {
    let game_mode = vm.alloc(SERVER_PLAYER_GAME_MODE)?;
    vm.set(game_mode, "player", player)?;
    vm.set(game_mode, "level", level)?;
    vm.set(game_mode, "#player", player)?;
    vm.set(game_mode, "#level", level)?;
    Ok(game_mode)
}

fn connection_object(vm: &mut Vm, server: Value, player: Value) -> Result<Value> {
    let connection = vm.alloc(CONNECTION)?;
    vm.set(connection, "player", player)?;
    vm.set(connection, "#player", player)?;
    vm.set(connection, "#server", server)?;
    Ok(connection)
}

fn custom_payload_packet_object(vm: &mut Vm, id: &str, data: &[u8]) -> Result<Value> {
    let packet = vm.alloc("net/minecraft/network/protocol/common/ServerboundCustomPayloadPacket")?;
    let ident = vm.intern("net/minecraft/resources/Identifier", id)?;
    vm.set(packet, "#channel", ident)?;
    let buf = buf_object(vm, data)?;
    vm.set(packet, "#data", buf)?;
    Ok(packet)
}

fn login_query_packet_object(vm: &mut Vm, data: &[u8], understood: bool) -> Result<Value> {
    let packet = vm.alloc("net/minecraft/network/protocol/login/ServerboundCustomQueryAnswerPacket")?;
    vm.set(packet, "#transactionId", I(0))?;
    let buf = buf_object(vm, data)?;
    vm.set(packet, "#data", buf)?;
    vm.set(packet, "#understood", I(understood as i32))?;
    Ok(packet)
}

fn entity_callbacks_object(vm: &mut Vm, level: Value) -> Result<Value> {
    let callbacks = vm.alloc(ENTITY_CALLBACKS)?;
    vm.set(callbacks, "this$0", level)?;
    vm.set(callbacks, "#level", level)?;
    Ok(callbacks)
}

fn config_listener_object(vm: &mut Vm, server: Value, connection: u128) -> Result<Value> {
    let listener = vm.alloc(CONFIG_LISTENER)?;
    vm.set(listener, "#server", server)?;
    vm.set(listener, "#connection", I(connection as i32))?;
    let id = vm.intern("java/util/UUID", &format!("{:032x}", connection))?;
    vm.set(listener, "#id", id)?;
    Ok(listener)
}

fn login_listener_object(vm: &mut Vm, server: Value, connection: u128) -> Result<Value> {
    let listener = vm.alloc(LOGIN_LISTENER)?;
    vm.set(listener, "#server", server)?;
    vm.set(listener, "#connection", I(connection as i32))?;
    let name = vm.string("player")?;
    vm.set(listener, "#name", name)?;
    Ok(listener)
}

fn login_sender_object(vm: &mut Vm, server: Value, connection: u128) -> Result<Value> {
    let sender = vm.alloc(LOGIN_SENDER)?;
    vm.set(sender, "#server", server)?;
    vm.set(sender, "#connection", I(connection as i32))?;
    Ok(sender)
}

fn login_sync_object(vm: &mut Vm) -> Result<Value> {
    let sync = vm.alloc(LOGIN_SYNC)?;
    vm.set(sync, "#waited", I(0))?;
    Ok(sync)
}

fn config_context_object(vm: &mut Vm, server: Value, listener: Value, sender: Value) -> Result<Value> {
    let ctx = vm.alloc(CONFIG_CTX)?;
    vm.set(ctx, "#server", server)?;
    vm.set(ctx, "#listener", listener)?;
    vm.set(ctx, "#sender", sender)?;
    vm.set(ctx, "server", server)?;
    vm.set(ctx, "packetListener", listener)?;
    vm.set(ctx, "responseSender", sender)?;
    Ok(ctx)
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

    pub fn server_lifecycle(&mut self, phase: &str, dedicated: bool) -> Result<()> {
        self.server_lifecycle_with_host(phase, dedicated, &mut NullServerHost)
    }

    pub fn server_lifecycle_with_host(
        &mut self,
        phase: &str,
        dedicated: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        let field = match phase {
            "starting" => "SERVER_STARTING",
            "started" => "SERVER_STARTED",
            "stopping" => "SERVER_STOPPING",
            "stopped" => "SERVER_STOPPED",
            _ => return Err("unknown server lifecycle phase".into()),
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
            let server = ensure_server(h, vm, dedicated)?;
            if phase == "starting" {
                server_mixin_event(vm, h, "server_run_start", server, &[])?;
            }
            if phase == "stopping" {
                server_mixin_event(vm, h, "server_stop_start", server, &[])?;
            }
            let key = format!("{LIFECYCLE}.{field}");
            server_event(vm, h, &key, &[server])?;
            if phase == "stopped" {
                server_mixin_event(vm, h, "server_stop_end", server, &[])?;
                server_mixin_event(vm, h, "server_run_end", server, &[])?;
                h.server.active = false;
                h.server.players.clear();
                h.server.entities.clear();
            }
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_tick(&mut self, start: bool) -> Result<()> {
        self.server_tick_with_host(start, &mut NullServerHost)
    }

    pub fn server_tick_with_host(&mut self, start: bool, backend: &mut dyn ServerHost) -> Result<()> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            if start {
                h.server.tick += 1;
                let tick = h.server.tick;
                vm.set(server, "#tick", I(tick as i32))?;
                server_mixin_event(vm, h, "server_tick_start", server, &[])?;
            }
            let field = if start { "START_SERVER_TICK" } else { "END_SERVER_TICK" };
            let key = format!("{TICK}.{field}");
            server_event(vm, h, &key, &[server])?;
            if !start {
                server_mixin_event(vm, h, "server_tick_end", server, &[])?;
            }
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_level_tick(&mut self, start: bool, dimension: &str) -> Result<()> {
        self.server_level_tick_with_host(start, dimension, &mut NullServerHost)
    }

    pub fn server_level_tick_with_host(
        &mut self,
        start: bool,
        dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            if start {
                server_mixin_event(vm, h, "level_tick_start", level, &[])?;
            }
            let field = if start { "START_LEVEL_TICK" } else { "END_LEVEL_TICK" };
            let key = format!("{TICK}.{field}");
            server_event(vm, h, &key, &[level])?;
            if !start {
                server_mixin_event(vm, h, "level_tick_end", level, &[])?;
            }
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_player_tick(&mut self, info: &ServerPlayerInfo, start: bool) -> Result<()> {
        self.server_player_tick_with_host(info, start, &mut NullServerHost)
    }

    pub fn server_player_tick_with_host(
        &mut self,
        info: &ServerPlayerInfo,
        start: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            let player = player_object(vm, h, info, server, level)?;
            let game_mode = player_game_mode_object(vm, player, level)?;
            if start {
                server_mixin_event(vm, h, "player_game_mode_tick_start", game_mode, &[])?;
            }
            let key = if start { "player_tick_start" } else { "player_tick_end" };
            server_mixin_event(vm, h, key, player, &[])?;
            if !start {
                server_mixin_event(vm, h, "player_game_mode_tick_end", game_mode, &[])?;
            }
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_player_join(&mut self, info: &ServerPlayerInfo) -> Result<()> {
        self.server_player_join_with_host(info, &mut NullServerHost)
    }

    pub fn server_player_join_with_host(
        &mut self,
        info: &ServerPlayerInfo,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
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
            let list = player_list_object(vm, server)?;
            server_mixin_event(vm, h, "level_player_add_start", level, &[player])?;
            server_mixin_event(vm, h, "player_join_start", list, &[Null, player, Null])?;
            let key = format!("{PLAY}.JOIN");
            server_event(vm, h, &key, &[listener, sender, server])?;
            let key = format!("{PLAYER_EVENTS}.JOIN");
            server_event(vm, h, &key, &[player])?;
            server_mixin_event(vm, h, "player_join_end", list, &[Null, player, Null])?;
            server_mixin_event(vm, h, "level_player_add_end", level, &[player])?;
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_player_leave(&mut self, info: &ServerPlayerInfo) -> Result<()> {
        self.server_player_leave_with_host(info, &mut NullServerHost)
    }

    pub fn server_player_leave_with_host(
        &mut self,
        info: &ServerPlayerInfo,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let vm = &mut self.vm;
            let h = &mut call;
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &info.dimension)?;
            let player = player_object(vm, h, info, server, level)?;
            let listener = vm.alloc(CONNECTION)?;
            vm.set(listener, "#player", player)?;
            vm.set(listener, "player", player)?;
            vm.set(listener, "#server", server)?;
            let list = player_list_object(vm, server)?;
            server_mixin_event(vm, h, "level_player_remove_start", level, &[player])?;
            server_mixin_event(vm, h, "player_leave_start", list, &[player])?;
            let key = format!("{PLAY}.DISCONNECT");
            server_event(vm, h, &key, &[listener, server])?;
            let key = format!("{PLAYER_EVENTS}.LEAVE");
            server_event(vm, h, &key, &[player])?;
            h.server.players.remove(&info.uuid);
            h.server.entities.remove(&info.entity_id);
            server_mixin_event(vm, h, "player_leave_end", list, &[player])?;
            server_mixin_event(vm, h, "level_player_remove_end", level, &[player])?;
            Ok(())
        };
        self.collect(&[])?;
        result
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
        self.server_use_block_with_host(player, hand, pos, face, hit_location, inside, state, &mut NullServerHost)
    }

    pub fn server_use_block_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        pos: [i32; 3],
        face: &str,
        hit_location: [f64; 3],
        inside: bool,
        state: Option<(&str, &str)>,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let hand = vm.intern(HAND, hand_name(hand))?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let hit = hit_result_object(vm, pos_value, face, hit_location, inside)?;
            let block_state = state_object(vm, h, state)?;
            if state.is_some() {
                cache_state(vm, level, pos, block_state)?;
            }
            vm.set(pos_value, "#state", block_state)?;
            let held = held_stack(vm, p)?;
            let game_mode = player_game_mode_object(vm, p, level)?;
            let mut result = ServerInteractionResult::Pass;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "use_block_start",
                game_mode,
                &[p, level, held, hand, hit],
                Null,
            )?;
            let block_start = server_mixin_event_outcome(
                vm,
                h,
                "block_state_use_start",
                block_state,
                &[held, level, p, hand, hit],
                Null,
            )?;
            let mut overridden = false;
            for outcome in [&start, &block_start] {
                if let Some(value) = outcome.value {
                    result = interaction_result(vm, value);
                    overridden = true;
                    break;
                }
                if outcome.cancelled {
                    result = ServerInteractionResult::Pass;
                    overridden = true;
                    break;
                }
            }
            if !overridden {
                let key = format!("{USE_BLOCK}.EVENT");
                result = call_interaction(h, vm, &key, &[p, level, hand, hit])?;
                if result == ServerInteractionResult::Pass {
                    if let Some(block) = state_block(vm, block_state) {
                        let kind = vm.kind(block)?.to_owned();
                        if let Some(method) = find_override(vm, &kind, "useItemOn", BLOCK_USE_ITEM_ON) {
                            let value = vm.call(
                                h,
                                block,
                                &method,
                                &[held, block_state, level, pos_value, p, hand, hit],
                            )?;
                            result = interaction_result(vm, value);
                        } else if let Some(method) =
                            find_override(vm, &kind, "useWithoutItem", BLOCK_USE_WITHOUT_ITEM)
                        {
                            let value = vm.call(
                                h,
                                block,
                                &method,
                                &[block_state, level, pos_value, p, hit],
                            )?;
                            result = interaction_result(vm, value);
                        } else if let Some(method) =
                            find_override(vm, &kind, "use", BLOCK_USE_OLD)
                        {
                            let value = vm.call(
                                h,
                                block,
                                &method,
                                &[block_state, level, pos_value, p, hand, hit],
                            )?;
                            result = interaction_result(vm, value);
                        }
                    }
                }
            }
            let current = interaction_value(vm, result)?;
            let end = server_mixin_event_outcome(
                vm,
                h,
                "use_block_end",
                game_mode,
                &[p, level, held, hand, hit],
                current,
            )?;
            if let Some(value) = end.value {
                result = interaction_result(vm, value);
            }
            let current = interaction_value(vm, result)?;
            let block_end = server_mixin_event_outcome(
                vm,
                h,
                "block_state_use_end",
                block_state,
                &[held, level, p, hand, hit],
                current,
            )?;
            if let Some(value) = block_end.value {
                result = interaction_result(vm, value);
            }
            result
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
        self.server_attack_block_with_host(player, hand, pos, face, state, &mut NullServerHost)
    }

    pub fn server_attack_block_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        pos: [i32; 3],
        face: &str,
        state: Option<(&str, &str)>,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let hand = vm.intern(HAND, hand_name(hand))?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let dir = vm.intern(DIRECTION, direction_from(face))?;
            let block_state = state_object(vm, h, state)?;
            if state.is_some() {
                cache_state(vm, level, pos, block_state)?;
            }
            vm.set(pos_value, "#state", block_state)?;
            let game_mode = player_game_mode_object(vm, p, level)?;
            let mixin_args = [pos_value, Null, dir, I(0), I(0)];
            let start = server_mixin_event_outcome(
                vm,
                h,
                "attack_block_start",
                game_mode,
                &mixin_args,
                Null,
            )?;
            let overridden = start.value.is_some() || start.cancelled;
            let mut result = match start.value {
                Some(value) => interaction_result(vm, value),
                None if start.cancelled => ServerInteractionResult::Fail,
                None => ServerInteractionResult::Pass,
            };
            if !overridden {
                let key = format!("{ATTACK_BLOCK}.EVENT");
                result = call_interaction(h, vm, &key, &[p, level, hand, pos_value, dir])?;
                if result == ServerInteractionResult::Pass {
                    if let Some(block) = state_block(vm, block_state) {
                        let kind = vm.kind(block)?.to_owned();
                        if let Some(method) = find_override(vm, &kind, "attack", BLOCK_ATTACK) {
                            let _ = vm.call(h, block, &method, &[block_state, level, pos_value, p])?;
                        }
                    }
                }
            }
            let current = interaction_value(vm, result)?;
            let end = server_mixin_event_outcome(
                vm,
                h,
                "attack_block_end",
                game_mode,
                &mixin_args,
                current,
            )?;
            if let Some(value) = end.value {
                result = interaction_result(vm, value);
            }
            result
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
        self.server_use_item_with_host(player, hand, stack, &mut NullServerHost)
    }

    pub fn server_use_item_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        stack: Option<&ServerStack>,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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
            let held = held_stack(vm, p)?;
            let game_mode = player_game_mode_object(vm, p, level)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "use_item_start",
                game_mode,
                &[p, level, held],
                Null,
            )?;
            let item_start = server_mixin_event_outcome(
                vm,
                h,
                "item_stack_use_start",
                held,
                &[level, p, hand],
                Null,
            )?;
            let mut result = ServerInteractionResult::Pass;
            let mut overridden = false;
            for outcome in [&start, &item_start] {
                if let Some(value) = outcome.value {
                    result = interaction_result(vm, value);
                    overridden = true;
                    break;
                }
                if outcome.cancelled {
                    result = ServerInteractionResult::Pass;
                    overridden = true;
                    break;
                }
            }
            if !overridden {
                let key = format!("{USE_ITEM}.EVENT");
                result = call_interaction(h, vm, &key, &[p, level, hand])?;
                if result == ServerInteractionResult::Pass {
                    if let Some(item) = vm.obj(held).ok().and_then(|obj| obj.get("#item")) {
                        if item != Null && item != Void {
                            let kind = vm.kind(item)?.to_owned();
                            if let Some(method) = find_override(vm, &kind, "use", ITEM_USE) {
                                let value = vm.call(h, item, &method, &[level, p, hand])?;
                                result = interaction_result(vm, value);
                            }
                        }
                    }
                }
            }
            let current = interaction_value(vm, result)?;
            let end = server_mixin_event_outcome(
                vm,
                h,
                "use_item_end",
                game_mode,
                &[p, level, held],
                current,
            )?;
            if let Some(value) = end.value {
                result = interaction_result(vm, value);
            }
            let current = interaction_value(vm, result)?;
            let item_end = server_mixin_event_outcome(
                vm,
                h,
                "item_stack_use_end",
                held,
                &[level, p, hand],
                current,
            )?;
            if let Some(value) = item_end.value {
                result = interaction_result(vm, value);
            }
            result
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
        self.server_use_entity_with_host(player, hand, entity, stack, &mut NullServerHost)
    }

    pub fn server_use_entity_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        entity: &ServerEntityInfo,
        stack: Option<&ServerStack>,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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
            let connection = connection_object(vm, server, p)?;
            let packet = vm.alloc("net/minecraft/network/protocol/game/ServerboundInteractPacket")?;
            vm.set(packet, "#entity", target)?;
            vm.set(packet, "#player", p)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "use_entity_start",
                connection,
                &[packet],
                Null,
            )?;
            let mut result = ServerInteractionResult::Pass;
            let mut overridden = false;
            if let Some(value) = start.value {
                result = interaction_result(vm, value);
                overridden = true;
            } else if start.cancelled {
                overridden = true;
            }
            if !overridden {
                let key = format!("{USE_ENTITY}.EVENT");
                result = call_interaction(h, vm, &key, &[p, level, hand, target, hit])?;
                if result == ServerInteractionResult::Pass {
                    let kind = vm.kind(target)?.to_owned();
                    if let Some(method) = find_override(vm, &kind, "interact", ENTITY_INTERACT) {
                        let value = if method.desc.contains("Lnet/minecraft/world/phys/Vec3;") {
                            let location = vec3_object(vm, 0.0, 0.0, 0.0)?;
                            vm.call(h, target, &method, &[p, hand, location])?
                        } else {
                            vm.call(h, target, &method, &[p, hand])?
                        };
                        result = interaction_result(vm, value);
                    }
                }
                if result == ServerInteractionResult::Pass {
                    let stack = held_stack(vm, p)?;
                    if let Some(item) = vm.obj(stack).ok().and_then(|obj| obj.get("#item")) {
                        if item != Null && item != Void {
                            let kind = vm.kind(item)?.to_owned();
                            if let Some(method) =
                                find_override(vm, &kind, "interactLivingEntity", ITEM_INTERACT_LIVING)
                            {
                                let value = vm.call(h, item, &method, &[stack, p, target, hand])?;
                                result = interaction_result(vm, value);
                            }
                        }
                    }
                }
            }
            let current = interaction_value(vm, result)?;
            let end = server_mixin_event_outcome(
                vm,
                h,
                "use_entity_end",
                connection,
                &[packet],
                current,
            )?;
            if let Some(value) = end.value {
                result = interaction_result(vm, value);
            }
            result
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
        self.server_block_break_before_with_host(player, pos, state, &mut NullServerHost)
    }

    pub fn server_block_break_before_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let allow = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let state = state_object(vm, h, state)?;
            cache_state(vm, level, pos, state)?;
            vm.set(pos_value, "#state", state)?;
            let be = block_entity_object(vm, pos_value, state, level, "minecraft:air")?;
            let game_mode = player_game_mode_object(vm, p, level)?;
            let mixin_start = server_mixin_event_outcome(
                vm,
                h,
                "block_break_start",
                game_mode,
                &[pos_value],
                Null,
            )?;
            let mut allow = match mixin_start.value {
                Some(value) => value.boolean().unwrap_or(true),
                None if mixin_start.cancelled => false,
                None => true,
            };
            if allow {
                let key = format!("{BLOCK_BREAK}.BEFORE");
                for handler in event_handlers(h, &key) {
                    let value = vm.apply(h, handler, &[level, p, pos_value, state, be])?;
                    if !value.boolean().unwrap_or(true) {
                        allow = false;
                        break;
                    }
                }
            }
            if allow {
                if let Some(block) = state_block(vm, state) {
                    let kind = vm.kind(block)?.to_owned();
                    if let Some(method) =
                        find_override(vm, &kind, "playerWillDestroy", BLOCK_PLAYER_WILL_DESTROY)
                    {
                        let _ = vm.call(h, block, &method, &[level, pos_value, state, p])?;
                    }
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
        self.server_block_break_after_with_host(player, pos, state, canceled, &mut NullServerHost)
    }

    pub fn server_block_break_after_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        canceled: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        let key = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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
            if !canceled {
                if let Some(block) = state_block(vm, state) {
                    let kind = vm.kind(block)?.to_owned();
                    if let Some(method) =
                        find_override(vm, &kind, "affectNeighborsAfterRemoval", BLOCK_AFFECT_REMOVAL)
                    {
                        let _ = vm.call(h, block, &method, &[state, level, pos_value, I(0)])?;
                    } else if let Some(method) = find_override(vm, &kind, "onRemove", BLOCK_ON_PLACE) {
                        let air = state_object(vm, h, None)?;
                        let _ = vm.call(
                            h,
                            block,
                            &method,
                            &[state, level, pos_value, air, I(0)],
                        )?;
                    }
                }
            }
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[level, p, pos_value, state, be])?;
            }
            let game_mode = player_game_mode_object(vm, p, level)?;
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "block_break_end",
                game_mode,
                &[pos_value],
                I(!canceled as i32),
            )?;
            key
        };
        let _ = key;
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_use_item_on_block(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        stack: Option<&ServerStack>,
        pos: [i32; 3],
        face: &str,
        hit_location: [f64; 3],
        inside: bool,
        state: Option<(&str, &str)>,
    ) -> Result<ServerInteractionResult> {
        self.server_use_item_on_block_with_host(
            player,
            hand,
            stack,
            pos,
            face,
            hit_location,
            inside,
            state,
            &mut NullServerHost,
        )
    }

    pub fn server_use_item_on_block_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        stack: Option<&ServerStack>,
        pos: [i32; 3],
        face: &str,
        hit_location: [f64; 3],
        inside: bool,
        state: Option<(&str, &str)>,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let hit = hit_result_object(vm, pos_value, face, hit_location, inside)?;
            let block_state = state_object(vm, h, state)?;
            if state.is_some() {
                cache_state(vm, level, pos, block_state)?;
            }
            vm.set(pos_value, "#state", block_state)?;
            let held = held_stack(vm, p)?;
            let ctx = vm.alloc(USE_ON_CONTEXT)?;
            vm.set(ctx, "#level", level)?;
            vm.set(ctx, "#player", p)?;
            vm.set(ctx, "#hand", hand)?;
            vm.set(ctx, "#stack", held)?;
            vm.set(ctx, "#hit", hit)?;
            vm.set(ctx, "#pos", pos_value)?;
            let direction = vm.intern(DIRECTION, direction_from(face))?;
            vm.set(ctx, "#direction", direction)?;
            let location = vec3_object(vm, hit_location[0], hit_location[1], hit_location[2])?;
            vm.set(ctx, "#location", location)?;
            vm.set(ctx, "#inside", I(inside as i32))?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "item_stack_use_on_start",
                held,
                &[ctx],
                Null,
            )?;
            let mut result = ServerInteractionResult::Pass;
            let mut overridden = false;
            if let Some(value) = start.value {
                result = interaction_result(vm, value);
                overridden = true;
            } else if start.cancelled {
                overridden = true;
            }
            if !overridden {
                if let Some(item) = vm.obj(held).ok().and_then(|obj| obj.get("#item")) {
                    if item != Null && item != Void {
                        let kind = vm.kind(item)?.to_owned();
                        if let Some(method) = find_override(vm, &kind, "useOn", ITEM_USE_ON) {
                            let value = vm.call(h, item, &method, &[ctx])?;
                            result = interaction_result(vm, value);
                        }
                    }
                }
            }
            let current = interaction_value(vm, result)?;
            let end = server_mixin_event_outcome(
                vm,
                h,
                "item_stack_use_on_end",
                held,
                &[ctx],
                current,
            )?;
            if let Some(value) = end.value {
                result = interaction_result(vm, value);
            }
            result
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_block_placed(
        &mut self,
        player: Option<&ServerPlayerInfo>,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        old_state: Option<(&str, &str)>,
        stack: Option<&ServerStack>,
    ) -> Result<()> {
        self.server_block_placed_with_host(
            player,
            dimension,
            pos,
            state,
            old_state,
            stack,
            &mut NullServerHost,
        )
    }

    pub fn server_block_placed_with_host(
        &mut self,
        player: Option<&ServerPlayerInfo>,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        old_state: Option<(&str, &str)>,
        stack: Option<&ServerStack>,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let p = match player {
                Some(player) => player_object(vm, h, player, server, level)?,
                None => Null,
            };
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let block_state = state_object(vm, h, state)?;
            let old = state_object(vm, h, old_state)?;
            if state.is_some() {
                cache_state(vm, level, pos, block_state)?;
            }
            vm.set(pos_value, "#state", block_state)?;
            let stack_value = match stack {
                Some(stack) => stack_object(vm, h, stack)?,
                None => game::empty(vm)?,
            };
            if let Some(block) = state_block(vm, block_state) {
                let kind = vm.kind(block)?.to_owned();
                if let Some(method) = find_override(vm, &kind, "onPlace", BLOCK_ON_PLACE) {
                    let _ = vm.call(
                        h,
                        block,
                        &method,
                        &[block_state, level, pos_value, old, I(0)],
                    )?;
                }
                if let Some(method) = find_override(vm, &kind, "setPlacedBy", BLOCK_SET_PLACED_BY) {
                    let _ = vm.call(
                        h,
                        block,
                        &method,
                        &[level, pos_value, block_state, p, stack_value],
                    )?;
                }
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_entity_registered(&self, kind: &str) -> bool {
        let kind = if kind.contains(':') {
            kind.to_owned()
        } else {
            format!("minecraft:{kind}")
        };
        self.host
            .game
            .registered
            .get(&format!("ENTITY_TYPE/{kind}"))
            .is_some_and(|value| {
                self.vm
                    .obj(*value)
                    .ok()
                    .and_then(|obj| obj.get("#factory"))
                    .is_some()
            })
    }

    pub fn server_entity_tick(&mut self, entity: &ServerEntityInfo, dimension: &str) -> Result<bool> {
        self.server_entity_tick_with_host(entity, dimension, &mut NullServerHost)
    }

    pub fn server_entity_tick_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let called = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let target = entity_object(vm, h, entity, server, level)?;
            sync_entity_position(vm, h.backend, target)?;
            let level_start = server_mixin_event_outcome(
                vm,
                h,
                "level_entity_tick_start",
                level,
                &[target],
                Null,
            )?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "entity_tick_start",
                target,
                &[],
                Null,
            )?;
            let kind = vm.kind(target)?.to_owned();
            let mut called = false;
            if !start.cancelled && !level_start.cancelled {
                if let Some(method) = find_override(vm, &kind, "tick", &["()V"]) {
                    let _ = vm.call(h, target, &method, &[])?;
                    called = true;
                } else if let Some(method) = find_override(vm, &kind, "baseTick", &["()V"]) {
                    let _ = vm.call(h, target, &method, &[])?;
                    called = true;
                }
            }
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "entity_tick_end",
                target,
                &[],
                Null,
            )?;
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "level_entity_tick_end",
                level,
                &[target],
                Null,
            )?;
            called
        };
        self.collect(&[])?;
        Ok(called)
    }

    pub fn server_entity_hurt(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
    ) -> Result<Option<bool>> {
        self.server_entity_hurt_with_host(entity, dimension, damage, amount, &mut NullServerHost)
    }

    pub fn server_entity_hurt_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
        backend: &mut dyn ServerHost,
    ) -> Result<Option<bool>> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let victim = entity_object(vm, h, entity, server, level)?;
            let source = damage_source_object(vm, h, damage, server, level)?;
            let args = [level, source, F(amount)];
            let start = server_mixin_event_outcome(
                vm,
                h,
                "entity_hurt_start",
                victim,
                &args,
                Null,
            )?;
            let mut result = if let Some(value) = start.value {
                Some(value.boolean().unwrap_or(true))
            } else if start.cancelled {
                Some(false)
            } else {
                None
            };
            if result.is_none() {
                let kind = vm.kind(victim)?.to_owned();
                if let Some(method) = find_override(vm, &kind, "hurtServer", ENTITY_HURT) {
                    let value = vm.call(h, victim, &method, &[level, source, F(amount)])?;
                    result = Some(value.boolean().unwrap_or(true));
                } else if let Some(method) = find_override(vm, &kind, "hurt", ENTITY_HURT) {
                    let value = if method.desc.contains("ServerLevel") {
                        vm.call(h, victim, &method, &[level, source, F(amount)])?
                    } else {
                        vm.call(h, victim, &method, &[source, F(amount)])?
                    };
                    result = Some(value.boolean().unwrap_or(true));
                }
            }
            let current = match result {
                Some(value) => I(value as i32),
                None => Null,
            };
            let end = server_mixin_event_outcome(
                vm,
                h,
                "entity_hurt_end",
                victim,
                &args,
                current,
            )?;
            if let Some(value) = end.value {
                result = Some(value.boolean().unwrap_or(true));
            }
            result
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_block_tick(
        &mut self,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        random: bool,
    ) -> Result<bool> {
        self.server_block_tick_with_host(dimension, pos, state, random, &mut NullServerHost)
    }

    pub fn server_block_tick_with_host(
        &mut self,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        random: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let called = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let pos_value = pos_object(vm, pos[0], pos[1], pos[2])?;
            let block_state = state_object(vm, h, state)?;
            if state.is_some() {
                cache_state(vm, level, pos, block_state)?;
            }
            vm.set(pos_value, "#state", block_state)?;
            let mut called = false;
            if let Some(block) = state_block(vm, block_state) {
                let kind = vm.kind(block)?.to_owned();
                let name = if random { "randomTick" } else { "tick" };
                if let Some(method) = find_override(vm, &kind, name, BLOCK_TICK) {
                    let random_source = vm.alloc("net/minecraft/util/RandomSource")?;
                    vm.set(random_source, "#seed", J(0x1234_5678))?;
                    let _ = vm.call(
                        h,
                        block,
                        &method,
                        &[block_state, level, pos_value, random_source],
                    )?;
                    called = true;
                }
            }
            called
        };
        self.collect(&[])?;
        Ok(called)
    }

    pub fn server_block_entity_event(
        &mut self,
        load: bool,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
    ) -> Result<()> {
        self.server_block_entity_event_with_host(load, dimension, pos, state, &mut NullServerHost)
    }

    pub fn server_block_entity_event_with_host(
        &mut self,
        load: bool,
        dimension: &str,
        pos: [i32; 3],
        state: Option<(&str, &str)>,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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

    pub fn server_entity_allow_load(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        loaded_from_disk: bool,
    ) -> Result<bool> {
        self.server_entity_allow_load_with_host(entity, dimension, loaded_from_disk, &mut NullServerHost)
    }

    pub fn server_entity_allow_load_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        loaded_from_disk: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let allow = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let existed = h.server.entities.contains_key(&entity.id);
            let value = entity_object(vm, h, entity, server, level)?;
            let reason = vm.intern(
                ENTITY_SPAWN_REASON,
                if loaded_from_disk { "LOAD" } else { "MOB_SUMMONED" },
            )?;
            let key = format!("{ENTITY_EVENTS}.ALLOW_LOAD");
            let mut allow = true;
            for handler in event_handlers(h, &key) {
                let answer = vm.apply(h, handler, &[value, level, reason, I(loaded_from_disk as i32)])?;
                if !answer.boolean().unwrap_or(true) {
                    allow = false;
                    break;
                }
            }
            if !allow && !existed {
                h.server.entities.remove(&entity.id);
            }
            allow
        };
        self.collect(&[])?;
        Ok(allow)
    }

    pub fn server_entity_load(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
    ) -> Result<()> {
        self.server_entity_load_with_host(entity, dimension, &mut NullServerHost)
    }

    pub fn server_entity_load_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let value = entity_object(vm, h, entity, server, level)?;
            let callbacks = entity_callbacks_object(vm, level)?;
            let _ = server_mixin_event(vm, h, "entity_load_start", callbacks, &[value])?;
            let key = format!("{ENTITY_EVENTS}.ENTITY_LOAD");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[value, level])?;
            }
            let _ = server_mixin_event(vm, h, "entity_load_end", callbacks, &[value])?;
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_entity_unload(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
    ) -> Result<()> {
        self.server_entity_unload_with_host(entity, dimension, &mut NullServerHost)
    }

    pub fn server_entity_unload_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let value = entity_object(vm, h, entity, server, level)?;
            let callbacks = entity_callbacks_object(vm, level)?;
            let _ = server_mixin_event(vm, h, "entity_unload_start", callbacks, &[value])?;
            let key = format!("{ENTITY_EVENTS}.ENTITY_UNLOAD");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[value, level])?;
            }
            let _ = server_mixin_event(vm, h, "entity_unload_end", callbacks, &[value])?;
            h.server.entities.remove(&entity.id);
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_entity_equipment_change(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        slot: &str,
        from: Option<&ServerStack>,
        to: Option<&ServerStack>,
    ) -> Result<()> {
        self.server_entity_equipment_change_with_host(entity, dimension, slot, from, to, &mut NullServerHost)
    }

    pub fn server_entity_equipment_change_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        slot: &str,
        from: Option<&ServerStack>,
        to: Option<&ServerStack>,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let value = entity_object(vm, h, entity, server, level)?;
            let slot = vm.intern(EQUIPMENT_SLOT, &slot.to_ascii_uppercase())?;
            let from = match from {
                Some(stack) => stack_object(vm, h, stack)?,
                None => game::empty(vm)?,
            };
            let to = match to {
                Some(stack) => stack_object(vm, h, stack)?,
                None => game::empty(vm)?,
            };
            let key = format!("{ENTITY_EVENTS}.EQUIPMENT_CHANGE");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[value, slot, from, to])?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_living_allow_damage(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
    ) -> Result<bool> {
        self.server_living_allow_damage_with_host(entity, dimension, damage, amount, &mut NullServerHost)
    }

    pub fn server_living_allow_damage_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let allow = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let victim = entity_object(vm, h, entity, server, level)?;
            let source = damage_source_object(vm, h, damage, server, level)?;
            let player_target = entity.kind == "minecraft:player"
                || h.server.players.values().any(|p| {
                    vm.obj(*p).ok().and_then(|o| o.get("#id")) == Some(I(entity.id))
                });
            let args = [level, source, F(amount)];
            let mut start = server_mixin_event_outcome(
                vm,
                h,
                "living_damage_start",
                victim,
                &args,
                Null,
            )?;
            if player_target {
                let player_start = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_damage_start",
                    victim,
                    &args,
                    Null,
                )?;
                start.cancelled |= player_start.cancelled;
                if player_start.value.is_some() {
                    start.value = player_start.value;
                }
            }
            let mut allow = true;
            let mut overridden = false;
            if let Some(value) = start.value {
                allow = value.boolean().unwrap_or(true);
                overridden = true;
            } else if start.cancelled {
                allow = false;
                overridden = true;
            }
            let key = format!("{LIVING_EVENTS}.ALLOW_DAMAGE");
            if !overridden {
                let kind = vm.kind(victim)?.to_owned();
                if let Some(method) = find_override(vm, &kind, "hurtServer", ENTITY_HURT) {
                    let answer = vm.call(h, victim, &method, &[level, source, F(amount)])?;
                    if !answer.boolean().unwrap_or(true) {
                        allow = false;
                    }
                } else if let Some(method) = find_override(vm, &kind, "hurt", ENTITY_HURT) {
                    let answer = if method.desc.contains("ServerLevel") {
                        vm.call(h, victim, &method, &[level, source, F(amount)])?
                    } else {
                        vm.call(h, victim, &method, &[source, F(amount)])?
                    };
                    if !answer.boolean().unwrap_or(true) {
                        allow = false;
                    }
                }
            }
            if allow {
                for handler in event_handlers(h, &key) {
                    let answer = vm.apply(h, handler, &[victim, source, F(amount)])?;
                    if !answer.boolean().unwrap_or(true) {
                        allow = false;
                        break;
                    }
                }
            }
            allow
        };
        self.collect(&[])?;
        Ok(allow)
    }

    pub fn server_living_after_damage(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        original: f32,
        amount: f32,
        blocked: bool,
    ) -> Result<()> {
        self.server_living_after_damage_with_host(entity, dimension, damage, original, amount, blocked, &mut NullServerHost)
    }

    pub fn server_living_after_damage_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        original: f32,
        amount: f32,
        blocked: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let victim = entity_object(vm, h, entity, server, level)?;
            let source = damage_source_object(vm, h, damage, server, level)?;
            let key = format!("{LIVING_EVENTS}.AFTER_DAMAGE");
            for handler in event_handlers(h, &key) {
                vm.apply(
                    h,
                    handler,
                    &[victim, source, F(original), F(amount), I(blocked as i32)],
                )?;
            }
            let player_target = entity.kind == "minecraft:player"
                || h.server.players.values().any(|p| {
                    vm.obj(*p).ok().and_then(|o| o.get("#id")) == Some(I(entity.id))
                });
            let args = [level, source, F(amount)];
            let current = I(!blocked as i32);
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "living_damage_end",
                victim,
                &args,
                current,
            )?;
            if player_target {
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_damage_end",
                    victim,
                    &args,
                    current,
                )?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_living_allow_death(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
    ) -> Result<bool> {
        self.server_living_allow_death_with_host(entity, dimension, damage, amount, &mut NullServerHost)
    }

    pub fn server_living_allow_death_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        amount: f32,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        self.vm.begin_callback()?;
        let allow = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let victim = entity_object(vm, h, entity, server, level)?;
            let source = damage_source_object(vm, h, damage, server, level)?;
            let player_target = entity.kind == "minecraft:player"
                || h.server.players.values().any(|p| {
                    vm.obj(*p).ok().and_then(|o| o.get("#id")) == Some(I(entity.id))
                });
            let args = [source];
            let mut start = server_mixin_event_outcome(
                vm,
                h,
                "living_death_start",
                victim,
                &args,
                Null,
            )?;
            if player_target {
                let player_start = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_death_start",
                    victim,
                    &args,
                    Null,
                )?;
                start.cancelled |= player_start.cancelled;
                if player_start.value.is_some() {
                    start.value = player_start.value;
                }
            }
            let mut allow = true;
            let mut overridden = false;
            if let Some(value) = start.value {
                allow = value.boolean().unwrap_or(true);
                overridden = true;
            } else if start.cancelled {
                allow = false;
                overridden = true;
            }
            if !overridden {
                let mut keys = vec![format!("{LIVING_EVENTS}.ALLOW_DEATH")];
                if player_target {
                    keys.push(format!("{PLAYER_EVENTS}.ALLOW_DEATH"));
                }
                for key in keys {
                    for handler in event_handlers(h, &key) {
                        let answer = vm.apply(h, handler, &[victim, source, F(amount)])?;
                        if !answer.boolean().unwrap_or(true) {
                            allow = false;
                            break;
                        }
                    }
                    if !allow {
                        break;
                    }
                }
            }
            allow
        };
        self.collect(&[])?;
        Ok(allow)
    }

    pub fn server_living_after_death(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
    ) -> Result<()> {
        self.server_living_after_death_with_host(entity, dimension, damage, &mut NullServerHost)
    }

    pub fn server_living_after_death_with_host(
        &mut self,
        entity: &ServerEntityInfo,
        dimension: &str,
        damage: &ServerDamage,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let victim = entity_object(vm, h, entity, server, level)?;
            let source = damage_source_object(vm, h, damage, server, level)?;
            let key = format!("{LIVING_EVENTS}.AFTER_DEATH");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[victim, source])?;
            }
            let player_target = entity.kind == "minecraft:player"
                || h.server.players.values().any(|p| {
                    vm.obj(*p).ok().and_then(|o| o.get("#id")) == Some(I(entity.id))
                });
            let args = [source];
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "living_death_end",
                victim,
                &args,
                Null,
            )?;
            if player_target {
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_death_end",
                    victim,
                    &args,
                    Null,
                )?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_player_clone(
        &mut self,
        new: &ServerPlayerInfo,
        old: &ServerPlayerInfo,
        alive: bool,
    ) -> Result<()> {
        self.server_player_clone_with_host(new, old, alive, &mut NullServerHost)
    }

    pub fn server_player_clone_with_host(
        &mut self,
        new: &ServerPlayerInfo,
        old: &ServerPlayerInfo,
        alive: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &new.dimension)?;
            let new_player = player_object(vm, h, new, server, level)?;
            let old_level = server_level(h, vm, server, &old.dimension)?;
            let old_player = player_snapshot_object(vm, old, server, old_level)?;
            let args = [old_player, I(alive as i32)];
            let start = server_mixin_event_outcome(
                vm,
                h,
                "player_clone_start",
                new_player,
                &args,
                Null,
            )?;
            if !start.cancelled {
                let key = format!("{PLAYER_EVENTS}.COPY_FROM");
                for handler in event_handlers(h, &key) {
                    vm.apply(h, handler, &[new_player, old_player, I(alive as i32)])?;
                }
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_clone_end",
                    new_player,
                    &args,
                    Null,
                )?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_player_respawned(
        &mut self,
        new: &ServerPlayerInfo,
        old: Option<&ServerPlayerInfo>,
        alive: bool,
    ) -> Result<()> {
        self.server_player_respawned_with_host(new, old, alive, &mut NullServerHost)
    }

    pub fn server_player_respawned_with_host(
        &mut self,
        new: &ServerPlayerInfo,
        old: Option<&ServerPlayerInfo>,
        alive: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &new.dimension)?;
            let new_player = player_object(vm, h, new, server, level)?;
            let old_info = old.unwrap_or(new);
            let old_level = server_level(h, vm, server, &old_info.dimension)?;
            let old_player = player_snapshot_object(vm, old_info, server, old_level)?;
            let list = player_list_object(vm, server)?;
            let args = [old_player, I(alive as i32)];
            let start = server_mixin_event_outcome(
                vm,
                h,
                "player_respawn_start",
                list,
                &args,
                new_player,
            )?;
            if !start.cancelled {
                let key = format!("{PLAYER_EVENTS}.AFTER_RESPAWN");
                for handler in event_handlers(h, &key) {
                    vm.apply(h, handler, &[new_player, old_player, I(alive as i32)])?;
                }
                let current = start.value.unwrap_or(new_player);
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_respawn_end",
                    list,
                    &args,
                    current,
                )?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_chunk_load(&mut self, dimension: &str, chunk: [i32; 2], new: bool) -> Result<()> {
        self.server_chunk_load_with_host(dimension, chunk, new, &mut NullServerHost)
    }

    pub fn server_chunk_load_with_host(&mut self, dimension: &str, chunk: [i32; 2], new: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let chunk = chunk_object(vm, level, chunk, None)?;
            let key = format!("{CHUNK_EVENTS}.CHUNK_LOAD");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[level, chunk, I(new as i32)])?;
            }
            if new {
                let key = format!("{CHUNK_EVENTS}.CHUNK_GENERATE");
                for handler in event_handlers(h, &key) {
                    vm.apply(h, handler, &[level, chunk])?;
                }
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_chunk_unload(&mut self, dimension: &str, chunk: [i32; 2]) -> Result<()> {
        self.server_chunk_unload_with_host(dimension, chunk, &mut NullServerHost)
    }

    pub fn server_chunk_unload_with_host(&mut self, dimension: &str, chunk: [i32; 2],
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let chunk = chunk_object(vm, level, chunk, None)?;
            let key = format!("{CHUNK_EVENTS}.CHUNK_UNLOAD");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[level, chunk])?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_chunk_status_change(
        &mut self,
        dimension: &str,
        chunk: [i32; 2],
        old: &str,
        new: &str,
    ) -> Result<()> {
        self.server_chunk_status_change_with_host(dimension, chunk, old, new, &mut NullServerHost)
    }

    pub fn server_chunk_status_change_with_host(
        &mut self,
        dimension: &str,
        chunk: [i32; 2],
        old: &str,
        new: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let chunk_value = chunk_object(vm, level, chunk, Some(new))?;
            let old = vm.intern(FULL_CHUNK_STATUS, &old.to_ascii_uppercase())?;
            let new = vm.intern(FULL_CHUNK_STATUS, &new.to_ascii_uppercase())?;
            let key = format!("{CHUNK_EVENTS}.FULL_CHUNK_STATUS_CHANGE");
            for handler in event_handlers(h, &key) {
                vm.apply(h, handler, &[level, chunk_value, old, new])?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_level_load(&mut self, dimension: &str) -> Result<()> {
        self.server_level_load_with_host(dimension, &mut NullServerHost)
    }

    pub fn server_level_load_with_host(&mut self, dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            for key in [
                format!("{LEVEL_EVENTS}.LOAD"),
                format!("{WORLD_EVENTS}.LOAD"),
            ] {
                for handler in event_handlers(h, &key) {
                    vm.apply(h, handler, &[server, level])?;
                }
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_level_unload(&mut self, dimension: &str) -> Result<()> {
        self.server_level_unload_with_host(dimension, &mut NullServerHost)
    }

    pub fn server_level_unload_with_host(&mut self, dimension: &str,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, dimension)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "level_unload_start",
                level,
                &[],
                Null,
            )?;
            if !start.cancelled {
                for key in [
                    format!("{LEVEL_EVENTS}.UNLOAD"),
                    format!("{WORLD_EVENTS}.UNLOAD"),
                ] {
                    for handler in event_handlers(h, &key) {
                        vm.apply(h, handler, &[server, level])?;
                    }
                }
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "level_unload_end",
                    level,
                    &[],
                    Null,
                )?;
                let dimension = dimension_or_default(dimension);
                if h.server.overworld == level {
                    h.server.overworld = Null;
                }
                h.server.levels.remove(dimension);
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_attack_entity(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        entity: &ServerEntityInfo,
    ) -> Result<ServerInteractionResult> {
        self.server_attack_entity_with_host(player, hand, entity, &mut NullServerHost)
    }

    pub fn server_attack_entity_with_host(
        &mut self,
        player: &ServerPlayerInfo,
        hand: &str,
        entity: &ServerEntityInfo,
        backend: &mut dyn ServerHost,
    ) -> Result<ServerInteractionResult> {
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let hand = vm.intern(HAND, hand_name(hand))?;
            let target = entity_object(vm, h, entity, server, level)?;
            let args = [target];
            let start = server_mixin_event_outcome(
                vm,
                h,
                "player_attack_start",
                p,
                &args,
                Null,
            )?;
            if start.cancelled {
                ServerInteractionResult::Pass
            } else {
                let key = format!("{ATTACK_ENTITY}.EVENT");
                let mut result = call_interaction(h, vm, &key, &[p, level, hand, target, Null])?;
                let current = interaction_value(vm, result)?;
                let end = server_mixin_event_outcome(
                    vm,
                    h,
                    "player_attack_end",
                    p,
                    &args,
                    current,
                )?;
                if let Some(value) = end.value {
                    result = interaction_result(vm, value);
                }
                result
            }
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_tags_loaded(&mut self, client: bool) -> Result<()> {
        self.server_tags_loaded_with_host(client, &mut NullServerHost)
    }

    pub fn server_tags_loaded_with_host(&mut self, client: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let access = registry_access_object(vm)?;
            let resources = vm.alloc(RELOADABLE_RESOURCES)?;
            vm.set(resources, "#access", access)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "tags_loaded_start",
                resources,
                &[],
                Null,
            )?;
            if !start.cancelled {
                let key = format!("{COMMON_LIFECYCLE}.TAGS_LOADED");
                for handler in event_handlers(h, &key) {
                    vm.apply(h, handler, &[access, I(client as i32)])?;
                }
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "tags_loaded_end",
                    resources,
                    &[],
                    Null,
                )?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_data_reload(
        &mut self,
        pack_resources: &BTreeMap<String, Vec<u8>>,
        success: bool,
    ) -> Result<()> {
        self.server_data_reload_with_host(pack_resources, success, &mut NullServerHost)
    }

    pub fn server_data_reload_with_host(
        &mut self,
        pack_resources: &BTreeMap<String, Vec<u8>>,
        success: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        self.vm.begin_callback()?;
        {
            let mut merged = self.host.resources.clone();
            for (path, bytes) in pack_resources {
                let path = if path.starts_with("data/") || path.starts_with("assets/") {
                    path.clone()
                } else if let Some(converted) = overlay_path_to_data(path) {
                    converted
                } else {
                    continue;
                };
                merged.insert(path, bytes.clone());
            }
            self.host.resources = merged;
            self.host.block_tags = super::collect_block_tags(&self.host.resources);
            self.host.item_tags = super::collect_item_tags(&self.host.resources);
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let packs = vm.sequence("java/util/ArrayList", &[])?;
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "data_reload_start",
                server,
                &[packs],
                Null,
            )?;
            load_data_recipes(h, vm)?;
            load_data_worldgen(h, vm)?;
            let manager = resource_manager_object(vm, "SERVER_DATA")?;
            for handler in event_handlers(h, &format!("{LIFECYCLE}.START_DATA_PACK_RELOAD")) {
                vm.apply(h, handler, &[server, manager])?;
            }
            let listeners = h.reload_listeners.clone();
            for listener in listeners {
                if !listener.pack_type.contains("SERVER") && !listener.pack_type.contains("DATA") {
                    continue;
                }
                if let Err(error) = run_reload_listener(h, vm, &listener) {
                    warn_listener(&listener.id, &error);
                }
            }
            let provider = vm.alloc(HOLDER_LOOKUP_PROVIDER)?;
            let mut tables: Vec<(String, Value)> = Vec::new();
            let loot_files: Vec<(String, Vec<u8>)> = h
                .resources
                .iter()
                .filter_map(|(path, bytes)| {
                    let rest = path.strip_prefix("data/")?;
                    let (ns, tail) = rest.split_once('/')?;
                    let tail = tail.strip_prefix("loot_table/")?;
                    let file = tail.strip_suffix(".json")?;
                    Some((format!("{ns}:{file}"), bytes.clone()))
                })
                .collect();
            for (id, bytes) in loot_files {
                let key = resource_key_object(vm, &id)?;
                let source = vm.intern(LOOT_TABLE_SOURCE, "DATA_PACK")?;
                let mut table = loot_table_object(vm, &id, &bytes)?;
                for handler in event_handlers(h, &format!("{LOOT_TABLE_EVENTS}.REPLACE")) {
                    let value = vm.apply(h, handler, &[key, table, source, provider])?;
                    if value != Null {
                        table = value;
                    }
                }
                let builder = loot_builder_object(vm, table)?;
                for handler in event_handlers(h, &format!("{LOOT_TABLE_EVENTS}.MODIFY")) {
                    vm.apply(h, handler, &[key, builder, source, provider])?;
                }
                if let Some(updated) = vm.obj(builder).ok().and_then(|o| o.get("#table")) {
                    if updated != Null {
                        table = updated;
                    }
                }
                tables.push((id, table));
            }
            h.game.registered.retain(|key, _| !key.starts_with("LOOT_TABLE/"));
            for (id, table) in &tables {
                if h.game.registered.len() >= 4096 {
                    break;
                }
                h.game.registered.insert(format!("LOOT_TABLE/{id}"), *table);
            }
            let registry = vm.named(REGISTRY, "LOOT_TABLE")?;
            for handler in event_handlers(h, &format!("{LOOT_TABLE_EVENTS}.ALL_LOADED")) {
                vm.apply(h, handler, &[manager, registry])?;
            }
            let access = registry_access_object(vm)?;
            for handler in event_handlers(h, &format!("{COMMON_LIFECYCLE}.TAGS_LOADED")) {
                vm.apply(h, handler, &[access, I(0)])?;
            }
            let players: Vec<Value> = h.server.players.values().copied().collect();
            for player in players {
                for handler in event_handlers(h, &format!("{LIFECYCLE}.SYNC_DATA_PACK_CONTENTS")) {
                    vm.apply(h, handler, &[player, I(0)])?;
                }
            }
            for handler in event_handlers(h, &format!("{LIFECYCLE}.END_DATA_PACK_RELOAD")) {
                vm.apply(h, handler, &[server, manager, I(success as i32)])?;
            }
            let _ = server_mixin_event_outcome(
                vm,
                h,
                "data_reload_end",
                server,
                &[packs],
                I(success as i32),
            )?;
        }
        self.collect(&[])?;
        Ok(())
    }

    pub fn server_register_commands(&mut self, dedicated: bool) -> Result<Vec<ServerCommand>> {
        self.server_register_commands_with_host(dedicated, &mut NullServerHost)
    }

    pub fn server_register_commands_with_host(&mut self, dedicated: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<Vec<ServerCommand>> {
        self.vm.begin_callback()?;
        let commands = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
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
            let command_count = h.server.commands.len();
            for index in 0..command_count {
                let Some(predicate) = h.server.commands[index].requires else {
                    continue;
                };
                let mut required = 4u8;
                'levels: for level in 0..=4u8 {
                    for player in [None, Some(ServerPlayerInfo::default())] {
                        let source = ServerCommandSource {
                            player,
                            dimension: "minecraft:overworld".into(),
                            position: [0.0, 0.0, 0.0],
                            rotation: [0.0, 0.0],
                            permission: level,
                        };
                        let (stack, _) = source_object(vm, h, &source)?;
                        let allowed = vm
                            .apply(h, predicate, &[stack])
                            .map(|value| value.boolean().unwrap_or(false))
                            .unwrap_or(false);
                        h.server.players.remove(&0);
                        h.server.entities.remove(&0);
                        if allowed {
                            required = level;
                            break 'levels;
                        }
                    }
                }
                h.server.commands[index].level = required;
            }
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
        Ok(self.server_command_result(literals, args, source)?.is_some())
    }

    pub fn server_command_result(
        &mut self,
        literals: &[String],
        args: &[ServerCommandArg],
        source: &ServerCommandSource,
    ) -> Result<Option<i32>> {
        self.server_command_result_with_host(literals, args, source, &mut NullServerHost)
    }

    pub fn server_command_result_with_host(
        &mut self,
        literals: &[String],
        args: &[ServerCommandArg],
        source: &ServerCommandSource,
        backend: &mut dyn ServerHost,
    ) -> Result<Option<i32>> {
        let command = self
            .host
            .server
            .commands
            .iter()
            .find(|c| {
                command_matches_literals(c, literals)
                    && c.arguments.len() == args.len()
                    && c.arguments
                        .iter()
                        .zip(args)
                        .all(|((name, _), arg)| name == &arg.name)
            })
            .cloned();
        let Some(command) = command else {
            return Ok(None);
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let (source_value, _) = source_object(vm, h, source)?;
            if let Some(predicate) = command.requires {
                let allowed = vm
                    .apply(h, predicate, &[source_value])
                    .map(|value| value.boolean().unwrap_or(false))
                    .unwrap_or(false);
                if allowed {
                    Some(invoke_command_handler(h, vm, &command, args, source_value)?)
                } else {
                    None
                }
            } else {
                Some(invoke_command_handler(h, vm, &command, args, source_value)?)
            }
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_suggest(
        &mut self,
        input: &str,
        source: &ServerCommandSource,
    ) -> Result<Vec<String>> {
        self.server_suggest_with_host(input, source, &mut NullServerHost)
    }

    pub fn server_suggest_with_host(
        &mut self,
        input: &str,
        source: &ServerCommandSource,
        backend: &mut dyn ServerHost,
    ) -> Result<Vec<String>> {
        let trimmed = input.trim_start();
        let ends_space = trimmed.ends_with(char::is_whitespace);
        let tokens: Vec<String> = trimmed.split_whitespace().map(str::to_owned).collect();
        let commands = self.host.server.commands.clone();
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let (source_value, _) = source_object(vm, h.host, source)?;
            let mut out = Vec::new();
            for command in &commands {
                if source.permission < command.level {
                    continue;
                }
                let roots: Vec<String> = std::iter::once(command.literals[0].clone())
                    .chain(command.aliases.iter().cloned())
                    .collect();
                for root in roots {
                    let mut path = command.literals.clone();
                    path[0] = root;
                    if tokens.len() <= path.len() {
                        let complete = tokens.len() == path.len() && !ends_space;
                        if tokens.len() == path.len() && ends_space {
                            if let Some((name, provider)) = command
                                .suggestions
                                .iter()
                                .find(|(name, _)| name == &command.arguments[0].0)
                                .or_else(|| command.suggestions.iter().find(|(name, _)| name.is_empty()))
                            {
                                let _ = name;
                                out.extend(suggestion_list(
                                    h,
                                    vm,
                                    *provider,
                                    source_value,
                                    trimmed,
                                    trimmed.len(),
                                    &[],
                                )?);
                            }
                            continue;
                        }
                        if tokens
                            .iter()
                            .zip(path.iter())
                            .all(|(token, literal)| token == literal)
                        {
                            if !complete && tokens.len() == path.len() {
                                continue;
                            }
                            let prefix = if complete {
                                tokens.last().map(String::as_str).unwrap_or("")
                            } else {
                                ""
                            };
                            if path[tokens.len().saturating_sub(1).min(path.len() - 1)]
                                .starts_with(prefix)
                            {
                                out.push(path[tokens.len().saturating_sub(1).min(path.len() - 1)].clone());
                            }
                            continue;
                        }
                        if tokens.len() < path.len()
                            && tokens.iter().zip(path.iter()).all(|(token, literal)| token == literal)
                            && ends_space
                        {
                            let next = &path[tokens.len()];
                            out.push(next.clone());
                            continue;
                        }
                        if complete
                            && tokens.len() == path.len()
                            && tokens.iter().zip(path.iter()).all(|(token, literal)| token == literal)
                        {
                            continue;
                        }
                        continue;
                    }
                    if tokens.len() > path.len()
                        && tokens.iter().take(path.len()).zip(path.iter()).all(|(token, literal)| token == literal)
                    {
                        let arg_index = tokens.len() - path.len() - 1;
                        let (arg_name, arg_kind) = match command.arguments.get(arg_index) {
                            Some(arg) => arg,
                            None => continue,
                        };
                        let partial = if ends_space && arg_index + 1 == tokens.len() - path.len() {
                            ""
                        } else {
                            tokens.last().map(String::as_str).unwrap_or("")
                        };
                        let start = trimmed.len().saturating_sub(partial.len());
                        let provider = command
                            .suggestions
                            .iter()
                            .rev()
                            .find(|(name, _)| name == arg_name)
                            .map(|(_, provider)| *provider)
                            .or_else(|| {
                                command
                                    .suggestions
                                    .iter()
                                    .rev()
                                    .find(|(name, _)| name.is_empty())
                                    .map(|(_, provider)| *provider)
                            });
                        if let Some(provider) = provider {
                            let mut args = Vec::new();
                            for (name, kind) in command.arguments.iter().take(arg_index) {
                                let value = match kind.as_str() {
                                    "integer" => ServerValue::Integer(0),
                                    "boolean" => ServerValue::Boolean(false),
                                    "number" => ServerValue::Number(0.0),
                                    _ => ServerValue::String(tokens[path.len() + args.len()].clone()),
                                };
                                args.push((name.clone(), value));
                            }
                            let _ = arg_kind;
                            out.extend(suggestion_list(
                                h,
                                vm,
                                provider,
                                source_value,
                                trimmed,
                                start,
                                &args,
                            )?);
                        } else if matches!(arg_kind.as_str(), "boolean") {
                            for word in ["true", "false"] {
                                if word.starts_with(partial) {
                                    out.push(word.to_owned());
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            out.sort();
            out.dedup();
            out.truncate(64);
            out
        };
        self.collect(&[])?;
        Ok(result)
    }

    pub fn server_config_event(
        &mut self,
        phase: &str,
        connection: u128,
        dedicated: bool,
    ) -> Result<()> {
        self.server_config_event_with_host(phase, connection, dedicated, &mut NullServerHost)
    }

    pub fn server_config_event_with_host(
        &mut self,
        phase: &str,
        connection: u128,
        dedicated: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        let field = match phase {
            "before_configure" => "BEFORE_CONFIGURE",
            "configure" => "CONFIGURE",
            "disconnect" => "DISCONNECT",
            _ => return Err("unknown configuration phase".into()),
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let server = ensure_server(h, vm, dedicated)?;
            let listener = config_listener_object(vm, server, connection)?;
            let key = format!("{CONFIG_EVENTS}.{field}");
            server_event(vm, h, &key, &[listener, server])?;
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_config_receive(
        &mut self,
        channel: &str,
        data: &[u8],
        connection: u128,
        dedicated: bool,
        wire: &dyn NativeWire,
    ) -> Result<bool> {
        self.server_config_receive_with_host(
            channel,
            data,
            connection,
            dedicated,
            wire,
            &mut NullServerHost,
        )
    }

    pub fn server_config_receive_with_host(
        &mut self,
        channel: &str,
        data: &[u8],
        connection: u128,
        dedicated: bool,
        wire: &dyn NativeWire,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        let Some(codec) = self.host.server.config_incoming.get(channel).copied() else {
            return Ok(false);
        };
        let Some(handler) = self.host.server.config_receivers.get(channel).copied() else {
            return Ok(false);
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let server = ensure_server(h, vm, dedicated)?;
            let listener = config_listener_object(vm, server, connection)?;
            let packet = custom_payload_packet_object(vm, channel, data)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "custom_payload_start",
                listener,
                &[packet],
                Null,
            )?;
            if !start.cancelled {
                let sender = vm.alloc(PACKET_SENDER)?;
                let phase = vm.intern(PACKET_SENDER, "configuration")?;
                vm.set(sender, "#phase", phase)?;
                vm.set(sender, "#connection", I(connection as i32))?;
                vm.set(sender, "#server", server)?;
                let ctx = config_context_object(vm, server, listener, sender)?;
                let payload = wire::decode(vm, h, codec, data, wire)?;
                vm.apply(h, handler, &[payload, ctx])?;
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "custom_payload_end",
                    listener,
                    &[packet],
                    Null,
                )?;
            }
            Ok(true)
        };
        self.collect(&[])?;
        result
    }

    pub fn take_server_config_outgoing(&mut self, wire: &dyn NativeWire) -> Result<Vec<ServerOutgoing>> {
        let queued = std::mem::take(&mut self.host.server.config_sent);
        let mut out = Vec::with_capacity(queued.len());
        for (connection, id, value) in queued {
            let codec = *self
                .host
                .server
                .config_outgoing
                .get(&id)
                .ok_or("unregistered sender")?;
            let data = wire::encode(&mut self.vm, &mut self.host, codec, value, wire)?;
            out.push(ServerOutgoing {
                player: connection,
                channel: id,
                data,
            });
        }
        Ok(out)
    }

    pub fn server_login_event(
        &mut self,
        phase: &str,
        connection: u128,
        dedicated: bool,
    ) -> Result<()> {
        self.server_login_event_with_host(phase, connection, dedicated, &mut NullServerHost)
    }

    pub fn server_login_event_with_host(
        &mut self,
        phase: &str,
        connection: u128,
        dedicated: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        let field = match phase {
            "init" => "INIT",
            "query_start" => "QUERY_START",
            "disconnect" => "DISCONNECT",
            _ => return Err("unknown login phase".into()),
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let server = ensure_server(h, vm, dedicated)?;
            let listener = login_listener_object(vm, server, connection)?;
            let sender = login_sender_object(vm, server, connection)?;
            let sync = login_sync_object(vm)?;
            let key = format!("{LOGIN_EVENTS}.{field}");
            let args = if field == "QUERY_START" {
                vec![listener, server, sender, sync]
            } else {
                vec![listener, server]
            };
            server_event(vm, h, &key, &args)?;
            Ok(())
        };
        self.collect(&[])?;
        result
    }

    pub fn server_login_receive(
        &mut self,
        channel: &str,
        data: &[u8],
        understood: bool,
        connection: u128,
        dedicated: bool,
    ) -> Result<bool> {
        self.server_login_receive_with_host(
            channel,
            data,
            understood,
            connection,
            dedicated,
            &mut NullServerHost,
        )
    }

    pub fn server_login_receive_with_host(
        &mut self,
        channel: &str,
        data: &[u8],
        understood: bool,
        connection: u128,
        dedicated: bool,
        backend: &mut dyn ServerHost,
    ) -> Result<bool> {
        let Some(handler) = self.host.server.login_receivers.get(channel).copied() else {
            return Ok(false);
        };
        self.vm.begin_callback()?;
        let result = {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let server = ensure_server(h, vm, dedicated)?;
            let listener = login_listener_object(vm, server, connection)?;
            let packet = login_query_packet_object(vm, data, understood)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "login_query_packet_start",
                listener,
                &[packet],
                Null,
            )?;
            if !start.cancelled {
                let sender = login_sender_object(vm, server, connection)?;
                let sync = login_sync_object(vm)?;
                let buf = buf_object(vm, data)?;
                vm.apply(
                    h,
                    handler,
                    &[server, listener, I(understood as i32), buf, sync, sender],
                )?;
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "login_query_packet_end",
                    listener,
                    &[packet],
                    Null,
                )?;
            }
            Ok(true)
        };
        self.collect(&[])?;
        result
    }

    pub fn take_server_login_outgoing(&mut self) -> Vec<ServerOutgoing> {
        std::mem::take(&mut self.host.server.login_sent)
            .into_iter()
            .map(|(connection, channel, data)| ServerOutgoing {
                player: connection,
                channel,
                data,
            })
            .collect()
    }

    pub fn server_registry_sync(&mut self, connection: u128, phase: &str) -> bool {
        self.server_registry_sync_with_host(connection, phase, &mut NullServerHost)
    }

    pub fn server_registry_sync_with_host(
        &mut self,
        connection: u128,
        phase: &str,
        backend: &mut dyn ServerHost,
    ) -> bool {
        backend.registry_sync(connection, phase)
    }

    /// Whether this runtime registered any server configuration callback or
    /// payload channel. The LAN handshake uses this to skip its game-thread
    /// round trip when no Fabric mod listens.
    pub fn server_config_listens(&self) -> bool {
        !self.host.server.config_receivers.is_empty()
            || !self.host.server.config_outgoing.is_empty()
            || self
                .host
                .events
                .keys()
                .any(|key| key.starts_with(CONFIG_EVENTS))
    }

    /// Whether this runtime registered any server login callback or payload
    /// channel.
    pub fn server_login_listens(&self) -> bool {
        !self.host.server.login_receivers.is_empty()
            || self
                .host
                .events
                .keys()
                .any(|key| key.starts_with(LOGIN_EVENTS))
    }

    pub fn server_receive(
        &mut self,
        id: &str,
        data: &[u8],
        player: &ServerPlayerInfo,
        wire: &dyn NativeWire,
    ) -> Result<()> {
        self.server_receive_with_host(id, data, player, wire, &mut NullServerHost)
    }

    pub fn server_receive_with_host(
        &mut self,
        id: &str,
        data: &[u8],
        player: &ServerPlayerInfo,
        wire: &dyn NativeWire,
        backend: &mut dyn ServerHost,
    ) -> Result<()> {
        let handler = *self.host.receivers.get(id).ok_or("unregistered receiver")?;
        let codec = *self.host.incoming.get(id).ok_or("unregistered payload")?;
        self.vm.begin_callback()?;
        {
            let mut call = ServerCall { host: &mut self.host, backend };
            let (vm, h) = (&mut self.vm, &mut call);
            let dedicated = h.server.dedicated;
            let server = ensure_server(h, vm, dedicated)?;
            let level = server_level(h, vm, server, &player.dimension)?;
            let p = player_object(vm, h, player, server, level)?;
            let connection = connection_object(vm, server, p)?;
            let packet = custom_payload_packet_object(vm, id, data)?;
            let start = server_mixin_event_outcome(
                vm,
                h,
                "custom_payload_start",
                connection,
                &[packet],
                Null,
            )?;
            if !start.cancelled {
                let payload = wire::decode(vm, h, codec, data, wire)?;
                let ctx = vm.alloc(SERVER_CTX)?;
                vm.set(ctx, "player", p)?;
                vm.set(ctx, "#player", p)?;
                vm.set(ctx, "#server", server)?;
                vm.apply(h, handler, &[payload, ctx])?;
                let _ = server_mixin_event_outcome(
                    vm,
                    h,
                    "custom_payload_end",
                    connection,
                    &[packet],
                    Null,
                )?;
            }
        }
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
    mut backend: Option<&mut dyn ServerHost>,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let mut o = o;
    let member_hooks = mixin_member_hooks_for(h, c, n);
    if !member_hooks.is_empty() && h.server.mixin_depth < 8 {
        let mut null = NullServerHost;
        let backend_ref = backend.as_deref_mut().unwrap_or(&mut null);
        if let Some(value) = mixin_member_dispatch(vm, h, backend_ref, &member_hooks, m, o, a)? {
            return Ok(Some(value));
        }
    }
    let mixin_hooks = if h.server.mixin_depth < 8 {
        mixin_hooks_for(h, c, n)
    } else {
        Vec::new()
    };
    let mut modified_args: Option<Vec<Value>> = None;
    if !mixin_hooks.is_empty() {
        let return_desc = m.desc.rsplit(')').next().unwrap_or("V");
        let before = mixin_before(vm, h, &mut backend, &mixin_hooks, o, a, return_desc)?;
        if let Some(value) = before.skip {
            return Ok(Some(value));
        }
        if let Some(receiver) = before.receiver {
            o = receiver;
        }
        modified_args = before.args;
    }
    let c_match = match vm.kind(o).ok() {
        Some(SERVER_PLAYER) if matches!(c, PLAYER | ENTITY | LIVING_ENTITY) => SERVER_PLAYER,
        Some(SERVER_LEVEL) if c == LEVEL => SERVER_LEVEL,
        _ => c,
    };
    let a: &[Value] = modified_args.as_deref().unwrap_or(a);
    let value = match (c_match, n, a) {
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
        (BLOCK | BLOCK_BEHAVIOUR, "builtInRegistryHolder", []) => {
            let holder = vm.alloc("net/minecraft/core/Holder$Reference")?;
            vm.set(holder, "#value", o)?;
            holder
        }
        (BLOCK | BLOCK_BEHAVIOUR, "getName" | "getDescriptionId", []) => {
            let text = vm.text(o)?.to_owned();
            vm.named("net/minecraft/network/chat/MutableComponent", &text)?
        }
        (BLOCK | BLOCK_BEHAVIOUR, "useItemOn" | "useWithoutItem" | "use", _) => {
            vm.intern(INTERACTION_RESULT, "PASS")?
        }
        (
            BLOCK | BLOCK_BEHAVIOUR,
            "attack" | "onPlace" | "onRemove" | "neighborChanged" | "tick" | "randomTick"
            | "entityInside" | "spawnAfterBreak" | "playerDestroy",
            _,
        ) => Void,
        (BLOCK | BLOCK_BEHAVIOUR, "playerWillDestroy", [_, _, state, _]) => *state,
        (BLOCK | BLOCK_BEHAVIOUR, "getStateForPlacement", _) => {
            let state = state_object(vm, h, None)?;
            state
        }
        (BLOCK | BLOCK_BEHAVIOUR, "asItem" | "getCloneItemStack", _) => {
            let id = vm.obj(o).ok().and_then(|obj| obj.get("#id")).and_then(|v| vm.text(v).ok()).unwrap_or("").to_owned();
            let item_id = if id.contains(':') { id } else { format!("minecraft:{id}") };
            h.game.items.get(&item_id).copied().unwrap_or(vm.intern(ITEM, &item_id)?)
        }
        (BLOCK | BLOCK_BEHAVIOUR, "getShape" | "getCollisionShape" | "getOcclusionShape" | "getInteractionShape", _) => {
            let shape = vm.alloc("net/minecraft/world/phys/shapes/VoxelShape")?;
            let bounds = vm.sequence(LIST, &[])?;
            vm.set(shape, "#bounds", bounds)?;
            shape
        }
        (USE_ON_CONTEXT, "<init>", args) => {
            if args.len() >= 5 {
                vm.set(o, "#level", args[0])?;
                vm.set(o, "#player", args[1])?;
                vm.set(o, "#hand", args[2])?;
                vm.set(o, "#stack", args[3])?;
                vm.set(o, "#hit", args[4])?;
            } else if args.len() >= 3 {
                let p = args[0];
                vm.set(o, "#player", p)?;
                vm.set(o, "#level", at(vm, p, "level")?)?;
                vm.set(o, "#hand", args[1])?;
                vm.set(o, "#hit", args[2])?;
                let stack = held_stack(vm, p)?;
                vm.set(o, "#stack", stack)?;
            }
            let hit = at(vm, o, "#hit")?;
            if hit != Null {
                vm.set(o, "#pos", at(vm, hit, "#pos")?)?;
                vm.set(o, "#direction", at(vm, hit, "#direction")?)?;
                vm.set(o, "#location", at(vm, hit, "#location")?)?;
                vm.set(o, "#inside", at(vm, hit, "#inside")?)?;
            }
            Void
        }
        (USE_ON_CONTEXT, "getLevel", []) => at(vm, o, "#level")?,
        (USE_ON_CONTEXT, "getPlayer", []) => at(vm, o, "#player")?,
        (USE_ON_CONTEXT, "getHand", []) => at(vm, o, "#hand")?,
        (USE_ON_CONTEXT, "getItemInHand", []) => at(vm, o, "#stack")?,
        (USE_ON_CONTEXT, "getClickedPos", []) => at(vm, o, "#pos")?,
        (USE_ON_CONTEXT, "getClickedFace", []) => at(vm, o, "#direction")?,
        (USE_ON_CONTEXT, "getClickLocation", []) => at(vm, o, "#location")?,
        (USE_ON_CONTEXT, "isInside", []) => at(vm, o, "#inside")?,
        (USE_ON_CONTEXT, "isSecondaryUseActive", []) => I(0),
        (USE_ON_CONTEXT, "getRotation", []) => F(0.0),
        (USE_ON_CONTEXT, "getHorizontalDirection", []) => vm.intern(DIRECTION, "NORTH")?,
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
        (SERVER, "sendSystemMessage", [message]) => {
            let text = text_of(h, vm, *message)?;
            broadcast_server_message(h, &mut backend, &text, false)?;
            Void
        }
        (PLAYER_LIST, "broadcastSystemMessage", [message, _, overlay]) => {
            let text = text_of(h, vm, *message)?;
            let overlay = overlay.boolean().unwrap_or(false);
            broadcast_server_message(h, &mut backend, &text, overlay)?;
            Void
        }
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
        (SERVER_PLAYER | PLAYER, "getInventory", []) => {
            if let Some(backend) = backend.as_deref_mut() {
                sync_player_object(vm, h, backend, o)?;
            }
            at(vm, o, "inventory")?
        }
        (SERVER_PLAYER | PLAYER, "getItemInHand" | "getMainHandItem" | "getOffhandItem", [hand]) => {
            let inv = at(vm, o, "inventory")?;
            let items = at(vm, inv, "#items")?;
            let slot = if n == "getOffhandItem" || vm.text(*hand).is_ok_and(|h| h.eq_ignore_ascii_case("off_hand") || h.eq_ignore_ascii_case("offhand") || h == "OFF_HAND") {
                40usize
            } else {
                at(vm, inv, "selected")?.int().unwrap_or(0).clamp(0, 8) as usize
            };
            vm.obj(items)?.elements.get(slot).copied().unwrap_or(Null)
        }
        (SERVER_PLAYER, "sendSystemMessage", [message]) => {
            let text = text_of(h, vm, *message)?;
            let info = player_object_info(vm, o);
            let sent = info.as_ref().is_some_and(|info| {
                backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_message(info, &text, false))
            });
            if !sent {
                if let Some(uuid) = source_player_uuid(vm, o) {
                    h.server.feedback.push(ServerFeedback {
                        player: Some(uuid),
                        text,
                        success: true,
                    });
                }
            }
            Void
        }
        (SERVER_PLAYER, "sendSystemMessage", [message, overlay]) => {
            let text = text_of(h, vm, *message)?;
            let overlay = overlay.boolean().unwrap_or(false);
            let info = player_object_info(vm, o);
            let sent = info.as_ref().is_some_and(|info| {
                backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_message(info, &text, overlay))
            });
            if !sent {
                if let Some(uuid) = source_player_uuid(vm, o) {
                    h.server.feedback.push(ServerFeedback {
                        player: Some(uuid),
                        text,
                        success: true,
                    });
                }
            }
            Void
        }
        (SERVER_PLAYER, "displayClientMessage", [message, overlay]) => {
            let text = text_of(h, vm, *message)?;
            let overlay = overlay.boolean().unwrap_or(true);
            let info = player_object_info(vm, o);
            if let Some(info) = info.as_ref() {
                if let Some(backend) = backend.as_deref_mut() {
                    let _ = backend.player_message(info, &text, overlay);
                }
            }
            Void
        }
        (SERVER_PLAYER, "teleportTo" | "teleportRelative" | "teleport", args) if args.len() >= 3 => {
            let info = player_object_info(vm, o);
            if let Some(info) = info {
                let current_dimension = info.dimension.clone();
                let current_position = [
                    vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0),
                    vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0),
                    vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0),
                ];
                let mut dimension = current_dimension.clone();
                let mut position = current_position;
                let mut rotation = [
                    vm.obj(o)?.get("#yaw").and_then(|v| v.float().ok()).unwrap_or(0.0),
                    vm.obj(o)?.get("#pitch").and_then(|v| v.float().ok()).unwrap_or(0.0),
                ];
                let mut relative = false;
                if n == "teleportRelative" {
                    relative = true;
                }
                let mut numbers = Vec::new();
                for arg in args.iter() {
                    if vm.kind(*arg).ok() == Some(SERVER_LEVEL) {
                        dimension = vm.text(at(vm, *arg, "#dimension")?)?.to_owned();
                        continue;
                    }
                    if vm.kind(*arg).ok() == Some("java/util/Set") {
                        let text = vm.display(*arg).unwrap_or_default();
                        if text.contains("ROTATION") || text.contains("X") || text.contains("Y") || text.contains("Z") {
                            relative = true;
                        }
                        continue;
                    }
                    if let Ok(value) = arg.double() {
                        numbers.push(value);
                    } else if let Ok(value) = arg.float() {
                        numbers.push(value as f64);
                    } else if let Ok(value) = arg.int() {
                        numbers.push(value as f64);
                    }
                }
                if numbers.len() >= 3 {
                    if relative && n != "teleportTo" {
                        position = [
                            position[0] + numbers[0],
                            position[1] + numbers[1],
                            position[2] + numbers[2],
                        ];
                    } else {
                        position = [numbers[0], numbers[1], numbers[2]];
                    }
                }
                if numbers.len() >= 5 {
                    rotation = [numbers[3] as f32, numbers[4] as f32];
                }
                if let Some(backend) = backend.as_deref_mut() {
                    let _ = backend.player_teleport(&info, &dimension, position, rotation);
                }
                vm.set(o, "#x", D(position[0]))?;
                vm.set(o, "#y", D(position[1]))?;
                vm.set(o, "#z", D(position[2]))?;
                vm.set(o, "#yaw", F(rotation[0]))?;
                vm.set(o, "#pitch", F(rotation[1]))?;
                set_str(vm, o, "#dimension", &dimension)?;
            }
            I(1)
        }
        (SERVER_PLAYER, "getGameMode", []) => {
            let mode = vm.obj(o)?.get("#gameMode").unwrap_or(Null);
            if mode == Null {
                vm.intern(GAME_MODE, "SURVIVAL")?
            } else {
                mode
            }
        }
        (SERVER_PLAYER, "setGameMode", [mode]) => {
            let name = game_mode_name(vm, *mode);
            let info = player_object_info(vm, o);
            let changed = info.as_ref().is_some_and(|info| {
                backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_set_game_mode(info, &name))
            });
            let mode = vm.intern(GAME_MODE, &name)?;
            vm.set(o, "#gameMode", mode)?;
            I(changed as i32)
        }
        (SERVER_PLAYER, "hasPermissions", [I(level)]) => {
            let permission = player_object_info(vm, o).and_then(|info| {
                backend
                    .as_deref_mut()
                    .and_then(|backend| backend.player_permission(&info))
            }).or_else(|| vm.obj(o).ok().and_then(|p| p.get("#permission")).and_then(|v| v.int().ok()).map(|v| v as u8)).unwrap_or(0);
            I((permission >= *level as u8) as i32)
        }
        (SERVER_PLAYER, "getPermissionLevel" | "getUnsignedPermission", []) => {
            let permission = player_object_info(vm, o).and_then(|info| {
                backend
                    .as_deref_mut()
                    .and_then(|backend| backend.player_permission(&info))
            }).or_else(|| vm.obj(o).ok().and_then(|p| p.get("#permission")).and_then(|v| v.int().ok()).map(|v| v as u8)).unwrap_or(0);
            I(permission as i32)
        }
        (SERVER_PLAYER, "addEffect", [effect]) => {
            let info = player_object_info(vm, o);
            let parsed = parse_effect_instance(vm, *effect)?;
            let applied = match (info.as_ref(), parsed) {
                (Some(info), Some((effect, duration, amplifier, ambient, particles, icon))) => backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_add_effect(info, &effect, duration, amplifier, ambient, particles, icon)),
                _ => false,
            };
            I(applied as i32)
        }
        (SERVER_PLAYER, "removeEffect", [effect]) => {
            let name = effect_name(vm, *effect)?;
            let info = player_object_info(vm, o);
            let removed = info.as_ref().is_some_and(|info| {
                backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_remove_effect(info, &name))
            });
            I(removed as i32)
        }
        (SERVER_PLAYER, "hasEffect", [effect]) => {
            let name = effect_name(vm, *effect)?;
            let info = player_object_info(vm, o);
            let has = info.as_ref().is_some_and(|info| {
                backend
                    .as_deref_mut()
                    .is_some_and(|backend| backend.player_has_effect(info, &name))
            });
            I(has as i32)
        }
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
            if let Some(backend) = backend.as_deref_mut() {
                if player_object_info(vm, o).is_some() {
                    sync_player_object(vm, h, backend, o)?;
                } else {
                    sync_entity_position(vm, backend, o)?;
                }
            }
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
        (AABB, "<init>", [x1, y1, z1, x2, y2, z2]) => {
            let vals = [x1, y1, z1, x2, y2, z2].map(|v| value_number(*v));
            let (minx, maxx) = (vals[0].min(vals[3]), vals[0].max(vals[3]));
            let (miny, maxy) = (vals[1].min(vals[4]), vals[1].max(vals[4]));
            let (minz, maxz) = (vals[2].min(vals[5]), vals[2].max(vals[5]));
            vm.set(o, "minX", D(minx))?;
            vm.set(o, "minY", D(miny))?;
            vm.set(o, "minZ", D(minz))?;
            vm.set(o, "maxX", D(maxx))?;
            vm.set(o, "maxY", D(maxy))?;
            vm.set(o, "maxZ", D(maxz))?;
            Void
        }
        (AABB, "minX" | "minY" | "minZ" | "maxX" | "maxY" | "maxZ", []) => at(vm, o, n)?,
        (AABB, "getCenter" | "center", []) => {
            let obj = vm.obj(o)?;
            let get = |key: &str| obj.get(key).and_then(|v| v.double().ok()).unwrap_or(0.0);
            vec3_object(
                vm,
                (get("minX") + get("maxX")) / 2.0,
                (get("minY") + get("maxY")) / 2.0,
                (get("minZ") + get("maxZ")) / 2.0,
            )?
        }
        (AABB, "inflate", [amount]) => {
            let amount = value_number(*amount);
            let (min, max) = aabb_bounds(vm, o).unwrap_or(([0.0; 3], [0.0; 3]));
            let copy = vm.alloc(AABB)?;
            vm.set(copy, "minX", D(min[0] - amount))?;
            vm.set(copy, "minY", D(min[1] - amount))?;
            vm.set(copy, "minZ", D(min[2] - amount))?;
            vm.set(copy, "maxX", D(max[0] + amount))?;
            vm.set(copy, "maxY", D(max[1] + amount))?;
            vm.set(copy, "maxZ", D(max[2] + amount))?;
            copy
        }
        (AABB, "contains", [x, y, z]) => {
            let obj = vm.obj(o)?;
            let get = |key: &str| obj.get(key).and_then(|v| v.double().ok()).unwrap_or(0.0);
            let (x, y, z) = (value_number(*x), value_number(*y), value_number(*z));
            I((x >= get("minX") && x <= get("maxX") && y >= get("minY") && y <= get("maxY") && z >= get("minZ") && z <= get("maxZ")) as i32)
        }
        (AABB, "getSize", []) => {
            let (min, max) = aabb_bounds(vm, o).unwrap_or(([0.0; 3], [0.0; 3]));
            vec3_object(vm, max[0] - min[0], max[1] - min[1], max[2] - min[2])?
        }
        (SERVER_LEVEL, "getEntities" | "getEntitiesOfClass", args) if args.len() >= 2 => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let server = at(vm, o, "#server")?;
            let mut bounds = None;
            let mut kind_filter: Option<String> = None;
            for arg in args {
                if vm.kind(*arg).ok() == Some(AABB) {
                    bounds = aabb_bounds(vm, *arg);
                } else if let Ok(kind) = vm.kind(*arg) {
                    if kind.contains("EntityTypeTest") || kind == ENTITY_TYPE || kind == "net/minecraft/world/entity/EntityType" {
                        if let Ok(text) = vm.text(*arg) {
                            kind_filter = Some(text.to_owned());
                        } else if let Some(value) = vm.obj(*arg).ok().and_then(|o| o.get("#value")) {
                            kind_filter = vm.text(value).ok().map(str::to_owned);
                        }
                    }
                }
            }
            let (min, max) = bounds.unwrap_or(([0.0; 3], [0.0; 3]));
            let center = [
                (min[0] + max[0]) / 2.0,
                (min[1] + max[1]) / 2.0,
                (min[2] + max[2]) / 2.0,
            ];
            let radius = ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2))
                .sqrt()
                / 2.0
                + 1.0;
            let entities = backend
                .as_deref_mut()
                .map(|backend| backend.entities_in_range(&dimension, center, radius, 256))
                .unwrap_or_default();
            let mut values = Vec::new();
            let mut seen = BTreeMap::new();
            for info in entities {
                if let Some(filter) = &kind_filter {
                    if !info.kind.is_empty() && info.kind != *filter && !info.kind.ends_with(filter.rsplit(':').next().unwrap_or(filter)) {
                        continue;
                    }
                }
                if seen.contains_key(&info.id) {
                    continue;
                }
                let level = server_level(h, vm, server, &dimension)?;
                let entity = if let Some(backend) = backend.as_deref_mut() {
                    entity_from_info(vm, h, backend, &info, server, level)?
                } else {
                    entity_object(vm, h, &info, server, level)?
                };
                let obj = vm.obj(entity)?;
                let x = obj.get("#x").and_then(|v| v.double().ok()).unwrap_or(center[0]);
                let y = obj.get("#y").and_then(|v| v.double().ok()).unwrap_or(center[1]);
                let z = obj.get("#z").and_then(|v| v.double().ok()).unwrap_or(center[2]);
                if x < min[0] || x > max[0] || y < min[1] || y > max[1] || z < min[2] || z > max[2] {
                    continue;
                }
                seen.insert(info.id, entity);
                values.push(entity);
            }
            vm.sequence(LIST, &values)?
        }
        (SERVER_LEVEL, "getNearestPlayer", args) if !args.is_empty() => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let server = at(vm, o, "#server")?;
            let level = server_level(h, vm, server, &dimension)?;
            let mut origin = None;
            let mut exclude = None;
            let mut numbers = Vec::new();
            for arg in args {
                if let Ok(kind) = vm.kind(*arg) {
                    if kind == SERVER_PLAYER || kind == PLAYER || kind == ENTITY || kind == SERVER {
                        if kind != SERVER {
                            exclude = Some(*arg);
                        }
                    }
                }
                if let Ok(value) = arg.double() {
                    numbers.push(value);
                } else if let Ok(value) = arg.float() {
                    numbers.push(value as f64);
                } else if let Ok(value) = arg.int() {
                    numbers.push(value as f64);
                }
            }
            if numbers.len() >= 3 {
                origin = Some([numbers[0], numbers[1], numbers[2]]);
            } else if let Some(exclude) = exclude {
                origin = Some([
                    vm.obj(exclude)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0),
                    vm.obj(exclude)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0),
                    vm.obj(exclude)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0),
                ]);
            }
            let origin = origin.unwrap_or([0.0, 0.0, 0.0]);
            let exclude_id = exclude.and_then(|e| vm.obj(e).ok().and_then(|o| o.get("#id")).and_then(|v| v.int().ok()));
            let mut best: Option<(f64, Value)> = None;
            let players: Vec<Value> = h.server.players.values().copied().collect();
            for player in players {
                let id = vm.obj(player).ok().and_then(|o| o.get("#id")).and_then(|v| v.int().ok());
                if exclude_id.is_some() && exclude_id == id {
                    continue;
                }
                let x = vm.obj(player)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0);
                let y = vm.obj(player)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0);
                let z = vm.obj(player)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0);
                let d = (x - origin[0]).powi(2) + (y - origin[1]).powi(2) + (z - origin[2]).powi(2);
                if best.as_ref().is_none_or(|(best_d, _)| d < *best_d) {
                    best = Some((d, player));
                }
            }
            let _ = level;
            best.map(|(_, player)| player).unwrap_or(Null)
        }
        (SERVER_LEVEL, "getPlayers", _) => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let server = at(vm, o, "#server")?;
            let infos = backend
                .as_deref_mut()
                .map(|backend| backend.level_players(&dimension))
                .unwrap_or_default();
            let mut values = Vec::new();
            for info in infos {
                let level = server_level(h, vm, server, &info.dimension)?;
                values.push(player_object(vm, h, &info, server, level)?);
            }
            vm.sequence(LIST, &values)?
        }
        (SERVER_LEVEL, "addFreshEntity", [entity]) => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let server = at(vm, o, "#server")?;
            let level = server_level(h, vm, server, &dimension)?;
            let kind = vm.obj(*entity)?.get("#kind").and_then(|v| vm.text(v).ok()).unwrap_or("minecraft:pig").to_owned();
            let position = [
                vm.obj(*entity)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0),
                vm.obj(*entity)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0),
                vm.obj(*entity)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0),
            ];
            let added = backend
                .as_deref_mut()
                .and_then(|backend| backend.add_entity(&dimension, &kind, position));
            if let Some(info) = added {
                vm.set(*entity, "#id", I(info.id))?;
                h.server.entities.insert(info.id, *entity);
                let _ = level;
                I(1)
            } else {
                I(0)
            }
        }
        (ENTITY_TYPE, "create", [level, _]) => {
            let kind = entity_type_id(vm, o);
            let info = ServerEntityInfo { id: 0, kind };
            let server = at(vm, *level, "#server").unwrap_or(Null);
            let entity = entity_object(vm, h, &info, server, *level)?;
            vm.set(entity, "#x", D(0.0))?;
            vm.set(entity, "#y", D(0.0))?;
            vm.set(entity, "#z", D(0.0))?;
            entity
        }
        (ENTITY_TYPE, "spawn", args) if args.len() >= 2 => {
            let kind = entity_type_id(vm, o);
            let mut dimension = String::new();
            let mut position = [0.0, 0.0, 0.0];
            for arg in args {
                if vm.kind(*arg).ok() == Some(SERVER_LEVEL) {
                    dimension = vm.text(at(vm, *arg, "#dimension")?)?.to_owned();
                } else if vm.kind(*arg).ok() == Some(POS) {
                    position = [
                        pos_x(vm, *arg)? as f64,
                        pos_y(vm, *arg)? as f64,
                        pos_z(vm, *arg)? as f64,
                    ];
                }
            }
            let dimension = dimension_or_default(&dimension).to_owned();
            let server = ensure_server(h, vm, h.server.dedicated)?;
            let level = server_level(h, vm, server, &dimension)?;
            let info = backend
                .as_deref_mut()
                .and_then(|backend| backend.spawn_entity(&dimension, &kind, position));
            if let Some(info) = info {
                if let Some(backend) = backend.as_deref_mut() {
                    entity_from_info(vm, h, backend, &info, server, level)?
                } else {
                    entity_object(vm, h, &info, server, level)?
                }
            } else {
                let info = ServerEntityInfo { id: 0, kind: kind.clone() };
                let entity = entity_object(vm, h, &info, server, level)?;
                vm.set(entity, "#x", D(position[0]))?;
                vm.set(entity, "#y", D(position[1]))?;
                vm.set(entity, "#z", D(position[2]))?;
                entity
            }
        }
        (SERVER_LEVEL, "getBlockState", [pos]) => {
            let p = [pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?];
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let key = format!("#block/{},{},{}", p[0], p[1], p[2]);
            let from_host = backend
                .as_deref_mut()
                .and_then(|backend| backend.block_state(&dimension, p));
            if let Some((_id, name)) = from_host {
                state_from_name(vm, h, &name)?
            } else if let Some(state) = vm.obj(o)?.get(&key) {
                state
            } else {
                state_object(vm, h, None)?
            }
        }
        (SERVER_LEVEL, "setBlock", [pos, state, flags]) => {
            let p = [pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?];
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let name = state_name_of(vm, *state)?;
            let flags = flags.int().unwrap_or(3);
            let changed = backend
                .as_deref_mut()
                .is_some_and(|backend| backend.set_block_state(&dimension, p, &name, flags));
            let state = state_from_name(vm, h, &name)?;
            cache_state(vm, o, p, state)?;
            I(changed as i32)
        }
        (SERVER_LEVEL, "setBlockAndUpdate", [pos, state]) => {
            let p = [pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?];
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let name = state_name_of(vm, *state)?;
            let changed = backend
                .as_deref_mut()
                .is_some_and(|backend| backend.set_block_state(&dimension, p, &name, 3));
            let state = state_from_name(vm, h, &name)?;
            cache_state(vm, o, p, state)?;
            I(changed as i32)
        }
        (SERVER_LEVEL, "removeBlock", [pos, moved]) => {
            let p = [pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?];
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let moved = moved.boolean().unwrap_or(false);
            let changed = backend.as_deref_mut().is_some_and(|backend| {
                backend.set_block_state(&dimension, p, "minecraft:air", if moved { 0 } else { 3 })
            });
            let air = state_object(vm, h, None)?;
            cache_state(vm, o, p, air)?;
            I(changed as i32)
        }
        (SERVER_LEVEL, "getBlockEntity", [pos]) => {
            let p = [pos_x(vm, *pos)?, pos_y(vm, *pos)?, pos_z(vm, *pos)?];
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let state = backend
                .as_deref_mut()
                .and_then(|backend| backend.block_state(&dimension, p));
            let nbt = backend
                .as_deref_mut()
                .and_then(|backend| backend.block_entity_nbt(&dimension, p));
            let kind = block_entity_kind(vm, state.as_ref().map(|(id, name)| (id.as_str(), name.as_str())));
            let pos_value = pos_object(vm, p[0], p[1], p[2])?;
            let state_value = match state.as_ref() {
                Some((_id, name)) => state_from_name(vm, h, name)?,
                None => state_object(vm, h, None)?,
            };
            let be = block_entity_object(vm, pos_value, state_value, o, &kind)?;
            if let Some(nbt) = nbt {
                set_str(vm, be, "#nbt", &nbt)?;
            }
            vm.set(be, "#dimension", at(vm, o, "#dimension")?)?;
            be
        }
        (SERVER_LEVEL, "getGameTime", []) => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            match backend.as_deref_mut().and_then(|backend| backend.level_time(&dimension)) {
                Some(time) => J(time),
                None => J(h.server.tick),
            }
        }
        (SERVER_LEVEL, "getDayTime", []) => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            match backend.as_deref_mut().and_then(|backend| backend.level_time(&dimension)) {
                Some(time) => J(time),
                None => J(h.server.tick),
            }
        }
        (SERVER_LEVEL, "setDayTime", [time]) => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let time = match *time {
                J(v) => v,
                I(v) => v as i64,
                _ => 0,
            };
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.set_level_time(&dimension, time);
            }
            Void
        }
        (SERVER_LEVEL, "getGameRules", []) => {
            let rules = vm.alloc(GAME_RULES)?;
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            set_str(vm, rules, "#dimension", &dimension)?;
            rules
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
            let phase = vm.obj(o)?.get("#phase").and_then(|v| vm.text(v).ok()).unwrap_or("").to_owned();
            if phase == "configuration" {
                if !h.server.config_outgoing.contains_key(id) {
                    return Err("unregistered channel".into());
                }
                if h.server.config_sent.len() >= 64 {
                    return Err("send budget".into());
                }
                let connection = connection_id(vm.obj(o)?.get("#connection"));
                h.server.config_sent.push((connection, id.to_owned(), *payload));
                return Ok(Some(Void));
            }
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
        (ARGUMENT_TYPE_REGISTRY, "registerArgumentType", [id, class, _]) => {
            let id = vm.text(*id)?.to_owned();
            let class = class_name(vm, *class)?;
            if id.len() > 128 || class.len() > 512 {
                return Err("argument type limit".into());
            }
            h.server.argument_types.insert(class.clone(), id.clone());
            h.server.argument_type_classes.insert(id, class);
            Void
        }
        (DISPATCHER, "<init>", _) => {
            set_new(vm, o, "#commands", LIST)?;
            set_new(vm, o, "#roots", LIST)?;
            Void
        }
        (DISPATCHER, "register", [builder]) => {
            let mut out = Vec::new();
            let mut requires = None;
            let mut suggestions = Vec::new();
            let mut aliases = Vec::new();
            collect_builder(
                h,
                vm,
                *builder,
                &mut Vec::new(),
                &mut Vec::new(),
                &mut requires,
                &mut suggestions,
                &mut aliases,
                &mut out,
                0,
            )?;
            if h.server.commands.len() + out.len() > 256 {
                return Err("command limit".into());
            }
            if vm.obj(o)?.get("#roots").is_none() {
                set_new(vm, o, "#roots", LIST)?;
            }
            if let Some(roots) = vm.obj(o)?.get("#roots") {
                if vm.obj(roots)?.elements.len() >= 256 {
                    return Err("command root limit".into());
                }
                vm.obj_mut(roots)?.elements.push(*builder);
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
            let kind = argument_kind(h, vm, *ty)?; set_str(vm, builder, "#kind", &kind)?;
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
            let kind = argument_kind(h, vm, *ty)?; set_str(vm, o, "#kind", &kind)?;
            set_new(vm, o, "#children", LIST)?;
            vm.set(o, "#command", Null)?;
            Void
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "then" | "fork", [child]) => {
            let list = builder_child_list(vm, o)?;
            if vm.obj(list)?.elements.len() >= 256 {
                return Err("command child limit".into());
            }
            vm.obj_mut(list)?.elements.push(*child);
            o
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "redirect", [target]) => {
            vm.set(o, "#redirect", *target)?;
            o
        }
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "redirect" | "fork", [target, _modifier]) => {
            vm.set(o, "#redirect", *target)?;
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
        (BUILDER | LITERAL_BUILDER | REQUIRED_BUILDER, "suggests", [provider]) => {
            vm.set(o, "#suggests", *provider)?;
            o
        }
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
        (CONFIG_NETWORKING, "send", [listener, payload]) => {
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
            if !h.server.config_outgoing.contains_key(id) {
                return Err("unregistered channel".into());
            }
            if h.server.config_sent.len() >= 64 {
                return Err("send budget".into());
            }
            let connection = connection_id(vm.obj(*listener)?.get("#connection"));
            h.server.config_sent.push((connection, id.to_owned(), *payload));
            Void
        }
        (CONFIG_NETWORKING, "canSend", [listener, target]) => {
            let channel = if let Ok(kind) = vm.kind(*target) {
                if kind == "net/minecraft/network/protocol/common/custom/CustomPacketPayload$Type" {
                    vm.obj(*target)?.get("#id").and_then(|id| vm.text(id).ok()).map(str::to_owned)
                } else {
                    vm.text(*target).ok().map(str::to_owned)
                }
            } else {
                vm.text(*target).ok().map(str::to_owned)
            };
            let channel = channel.unwrap_or_default();
            let connection = connection_id(vm.obj(*listener)?.get("#connection"));
            let host_ok = backend
                .as_deref_mut()
                .and_then(|backend| backend.config_can_send(connection, &channel));
            let registered = h.server.config_outgoing.contains_key(&channel);
            I(host_ok.unwrap_or(registered) as i32)
        }
        (CONFIG_NETWORKING, "getServer", [_]) => {
            let server = ensure_server(h, vm, h.server.dedicated)?;
            server
        }
        (CONFIG_NETWORKING, "isReconfiguring", [_]) => I(0),
        (CONFIG_NETWORKING, "getSender", [listener]) => {
            let sender = vm.alloc(PACKET_SENDER)?;
            let phase = vm.intern(PACKET_SENDER, "configuration")?;
            vm.set(sender, "#phase", phase)?;
            vm.set(sender, "#connection", at(vm, *listener, "#connection")?)?;
            vm.set(sender, "#server", at(vm, *listener, "#server")?)?;
            sender
        }
        (CONFIG_NETWORKING, "createClientboundPacket", [payload]) => *payload,
        (CONFIG_NETWORKING, "getGlobalReceivers", []) => {
            let values: Vec<Value> = h.server.config_receivers.keys().filter_map(|id| vm.intern("net/minecraft/resources/Identifier", id).ok()).collect();
            vm.sequence("java/util/Set", &values)?
        }
        (CONFIG_CTX, "server" | "getServer", []) => at(vm, o, "#server")?,
        (CONFIG_CTX, "packetListener" | "getPacketListener", []) => at(vm, o, "#listener")?,
        (CONFIG_CTX, "responseSender" | "getResponseSender", []) => at(vm, o, "#sender")?,
        (CONFIG_LISTENER, "getServer", []) => at(vm, o, "#server")?,
        (CONFIG_LISTENER, "isAcceptingMessages", []) => I(1),
        (CONFIG_LISTENER, "send", [packet]) => {
            if let Some(id) = vm.obj(*packet).ok().and_then(|obj| obj.get("#channel")).and_then(|v| vm.text(v).ok()).map(str::to_owned) {
                let connection = connection_id(vm.obj(o)?.get("#connection"));
                let data = vm.obj(*packet).ok().and_then(|obj| obj.get("#data")).and_then(|v| vm.text(v).ok()).unwrap_or("").as_bytes().to_vec();
                h.server.login_sent.push((connection, id, data));
            }
            Void
        }
        (LOGIN_NETWORKING, "getServer", [_]) => ensure_server(h, vm, h.server.dedicated)?,
        (LOGIN_NETWORKING, "getGlobalReceivers", []) => {
            let values: Vec<Value> = h.server.login_receivers.keys().filter_map(|id| vm.intern("net/minecraft/resources/Identifier", id).ok()).collect();
            vm.sequence("java/util/Set", &values)?
        }
        (LOGIN_SENDER, "sendPacket", [id, buf] | [id, buf, _]) => {
            let channel = vm.text(*id)?.to_owned();
            if !h.server.login_receivers.is_empty() && !h.server.login_receivers.contains_key(&channel) && !h.owns_id(&channel) {
                return Err("foreign login channel".into());
            }
            let bytes = buf_bytes(vm, *buf).unwrap_or_default();
            let connection = connection_id(vm.obj(o)?.get("#connection"));
            if h.server.login_sent.len() >= 64 {
                return Err("send budget".into());
            }
            h.server.login_sent.push((connection, channel, bytes));
            Void
        }
        (LOGIN_SENDER, "sendPacket", [id, buf]) => {
            let _ = (id, buf);
            Void
        }
        (LOGIN_SYNC, "waitFor", [_]) => Void,
        (FRIENDLY_BUF, "<init>", _) => {
            if vm.obj(o)?.get("#bytes").is_none() {
                let list = vm.alloc(LIST)?;
                vm.set(o, "#bytes", list)?;
            }
            vm.set(o, "#read", I(0))?;
            Void
        }
        (FRIENDLY_BUF, "writeUtf", [text] | [text, _]) => {
            let mut bytes = buf_bytes(vm, o)?;
            let text = vm.text(*text)?.to_owned();
            write_varint_bytes(&mut bytes, text.len() as i32);
            bytes.extend_from_slice(text.as_bytes());
            buf_store(vm, o, &bytes)?;
            o
        }
        (FRIENDLY_BUF, "readUtf", [] | [_]) => {
            let bytes = buf_bytes(vm, o)?;
            let mut cursor = vm.obj(o)?.get("#read").and_then(|v| v.int().ok()).unwrap_or(0).max(0) as usize;
            let len = read_varint_bytes(&bytes, &mut cursor).unwrap_or(0).max(0) as usize;
            let end = (cursor + len).min(bytes.len());
            let text = String::from_utf8_lossy(&bytes[cursor..end]).into_owned();
            vm.set(o, "#read", I(end as i32))?;
            vm.string(&text)?
        }
        (FRIENDLY_BUF, "writeByteArray", [bytes]) => {
            let values: Vec<u8> = vm.obj(*bytes)?.elements.iter().map(|v| (v.int().unwrap_or(0) & 0xff) as u8).collect();
            let mut current = buf_bytes(vm, o)?;
            write_varint_bytes(&mut current, values.len() as i32);
            current.extend_from_slice(&values);
            buf_store(vm, o, &current)?;
            o
        }
        (FRIENDLY_BUF, "readByteArray", [] | [_]) => {
            let bytes = buf_bytes(vm, o)?;
            let mut cursor = vm.obj(o)?.get("#read").and_then(|v| v.int().ok()).unwrap_or(0).max(0) as usize;
            let len = read_varint_bytes(&bytes, &mut cursor).unwrap_or(0).max(0) as usize;
            let end = (cursor + len).min(bytes.len());
            let values: Vec<Value> = bytes[cursor..end].iter().map(|b| I(*b as i32)).collect();
            vm.set(o, "#read", I(end as i32))?;
            vm.sequence("java/util/List", &values)?
        }
        (FRIENDLY_BUF, "writeVarInt", [value]) => {
            let mut bytes = buf_bytes(vm, o)?;
            write_varint_bytes(&mut bytes, value.int().unwrap_or(0));
            buf_store(vm, o, &bytes)?;
            o
        }
        (FRIENDLY_BUF, "readVarInt", []) => {
            let bytes = buf_bytes(vm, o)?;
            let mut cursor = vm.obj(o)?.get("#read").and_then(|v| v.int().ok()).unwrap_or(0).max(0) as usize;
            let value = read_varint_bytes(&bytes, &mut cursor).unwrap_or(0);
            vm.set(o, "#read", I(cursor as i32))?;
            I(value)
        }
        (FRIENDLY_BUF, "readableBytes", []) => {
            let bytes = buf_bytes(vm, o)?;
            let read = vm.obj(o)?.get("#read").and_then(|v| v.int().ok()).unwrap_or(0).max(0) as usize;
            I(bytes.len().saturating_sub(read) as i32)
        }
        (FRIENDLY_BUF, "isReadable", [] | [_]) => {
            let bytes = buf_bytes(vm, o)?;
            let read = vm.obj(o)?.get("#read").and_then(|v| v.int().ok()).unwrap_or(0).max(0) as usize;
            I((bytes.len() > read) as i32)
        }
        (FRIENDLY_BUF, "release" | "retain", _) => I(1),
        (FRIENDLY_BUF, "array" | "toByteArray", []) => {
            let bytes = buf_bytes(vm, o)?;
            let values: Vec<Value> = bytes.iter().map(|b| I(*b as i32)).collect();
            vm.sequence("java/util/List", &values)?
        }
        (class, "buffer", []) if class.ends_with("/Unpooled") => buf_object(vm, &[])?,
        (SUGGESTIONS_BUILDER, "<init>", [input, start]) => {
            vm.set(o, "#input", *input)?;
            vm.set(o, "#start", *start)?;
            let list = vm.alloc(LIST)?;
            vm.set(o, "#suggestions", list)?;
            Void
        }
        (SUGGESTIONS_BUILDER, "suggest", [text] | [text, _]) => {
            let list = if let Some(list) = vm.obj(o)?.get("#suggestions") {
                list
            } else {
                let list = vm.alloc(LIST)?;
                vm.set(o, "#suggestions", list)?;
                list
            };
            let text = vm.text(*text)?.to_owned();
            if vm.obj(list)?.elements.len() < 64 && !text.is_empty() {
                let suggestion = vm.alloc("com/mojang/brigadier/suggestion/Suggestion")?;
                let value = vm.string(&text)?;
                vm.set(suggestion, "#text", value)?;
                vm.obj_mut(list)?.elements.push(suggestion);
            }
            o
        }
        (SUGGESTIONS_BUILDER, "getInput", []) => at(vm, o, "#input")?,
        (SUGGESTIONS_BUILDER, "getStart", []) => at(vm, o, "#start")?,
        (SUGGESTIONS_BUILDER, "getRemaining", []) => {
            let input = at(vm, o, "#input")?;
            let text = vm.text(input)?.to_owned();
            let start = vm.obj(o)?.get("#start").and_then(|v| v.int().ok()).unwrap_or(0) as usize;
            let remaining = text.get(start.min(text.len())..).unwrap_or("").to_owned();
            vm.string(&remaining)?
        }
        (SUGGESTIONS_BUILDER, "build" | "buildFuture", []) => {
            let list = at(vm, o, "#suggestions")?;
            if n == "build" {
                let result = vm.alloc("com/mojang/brigadier/suggestion/Suggestions")?;
                vm.set(result, "#suggestions", list)?;
                vm.set(result, "#input", at(vm, o, "#input")?)?;
                result
            } else {
                let future = vm.alloc(COMPLETABLE_FUTURE)?;
                vm.set(future, "#suggestions", list)?;
                future
            }
        }
        (SUGGESTIONS_BUILDER, "createOffset", [offset]) => {
            let copy = vm.alloc(SUGGESTIONS_BUILDER)?;
            vm.set(copy, "#input", at(vm, o, "#input")?)?;
            let start = vm.obj(o)?.get("#start").and_then(|v| v.int().ok()).unwrap_or(0);
            vm.set(copy, "#start", I(start + offset.int().unwrap_or(0)))?;
            let list = vm.alloc(LIST)?;
            vm.set(copy, "#suggestions", list)?;
            copy
        }
        (SUGGESTIONS_BUILDER, "restart", [input]) => {
            vm.set(o, "#input", *input)?;
            vm.set(o, "#start", I(0))?;
            o
        }
        (COMPLETABLE_FUTURE, "get" | "join", []) => {
            let result = vm.alloc("com/mojang/brigadier/suggestion/Suggestions")?;
            if let Some(list) = vm.obj(o)?.get("#suggestions") {
                vm.set(result, "#suggestions", list)?;
            }
            result
        }
        ("com/mojang/brigadier/suggestion/Suggestions", "getList", []) => {
            at(vm, o, "#suggestions")?
        }
        ("com/mojang/brigadier/suggestion/Suggestion", "getText", []) => at(vm, o, "#text")?,
        ("com/mojang/brigadier/suggestion/Suggestion", "toString", []) => at(vm, o, "#text")?,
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
        (SOURCE_STACK, "getUnsignedPermission" | "getPermissionLevel", []) => {
            at(vm, o, "#permission")?
        }
        (SOURCE_STACK, "isPlayer", []) => I((at(vm, o, "#player")? != Null) as i32),
        (SOURCE_STACK, "getTextName", []) => {
            let player = at(vm, o, "#player")?;
            if player == Null {
                vm.string("Server")?
            } else {
                let name = at(vm, player, "#name")?;
                if name == Null {
                    vm.string("Player")?
                } else {
                    let text = vm.text(name)?.to_owned();
                    vm.string(&text)?
                }
            }
        }
        (SOURCE_STACK, "getDisplayName", []) => {
            let player = at(vm, o, "#player")?;
            let name = if player == Null {
                "Server".to_owned()
            } else {
                let name = at(vm, player, "#name")?;
                if name == Null { "Player".to_owned() } else { vm.text(name)?.to_owned() }
            };
            vm.named("net/minecraft/network/chat/MutableComponent", &name)?
        }
        (SOURCE_STACK, "sendSuccess", [message, _]) => {
            let text = text_of(h, vm, *message)?;
            push_source_feedback(h, vm, o, text, true)?;
            Void
        }
        (SOURCE_STACK, "sendFailure", [message]) => {
            let text = text_of(h, vm, *message)?;
            push_source_feedback(h, vm, o, text, false)?;
            Void
        }
        (SOURCE_STACK, "sendSystemMessage", [message]) => {
            let text = text_of(h, vm, *message)?;
            push_source_feedback(h, vm, o, text, true)?;
            Void
        }
        (SOURCE_STACK, "broadcast", [message, _]) => {
            let text = text_of(h, vm, *message)?;
            broadcast_feedback(h, vm, o, text, true)?;
            Void
        }
        (SOURCE_STACK, "withPosition", [pos]) => {
            let copy = clone_source_stack(vm, o)?;
            let value = if vm.kind(*pos).ok() == Some(VEC3) {
                *pos
            } else if vm.kind(*pos).ok() == Some(POS) {
                vec3_object(vm, pos_x(vm, *pos)? as f64, pos_y(vm, *pos)? as f64, pos_z(vm, *pos)? as f64)?
            } else {
                *pos
            };
            vm.set(copy, "#position", value)?;
            copy
        }
        (SOURCE_STACK, "withPosition", [D(x), D(y), D(z)]) => {
            let copy = clone_source_stack(vm, o)?;
            let value = vec3_object(vm, *x, *y, *z)?;
            vm.set(copy, "#position", value)?;
            copy
        }
        (SOURCE_STACK, "withRotation", [rot]) => {
            let copy = clone_source_stack(vm, o)?;
            let value = if vm.kind(*rot).ok() == Some(VEC2) {
                *rot
            } else {
                let x = vm.obj(*rot)?.get("x").or_else(|| vm.obj(*rot).ok().and_then(|v| v.get("yaw"))).unwrap_or(F(0.0));
                let y = vm.obj(*rot)?.get("y").or_else(|| vm.obj(*rot).ok().and_then(|v| v.get("pitch"))).unwrap_or(F(0.0));
                let v = vm.alloc(VEC2)?;
                vm.set(v, "x", D(value_number(x)))?;
                vm.set(v, "y", D(value_number(y)))?;
                v
            };
            vm.set(copy, "#rotation", value)?;
            copy
        }
        (SOURCE_STACK, "withRotation", [F(yaw), F(pitch)]) => {
            let copy = clone_source_stack(vm, o)?;
            let value = vm.alloc(VEC2)?;
            vm.set(value, "x", D(*yaw as f64))?;
            vm.set(value, "y", D(*pitch as f64))?;
            vm.set(copy, "#rotation", value)?;
            copy
        }
        (SOURCE_STACK, "withRotation", [D(yaw), D(pitch)]) => {
            let copy = clone_source_stack(vm, o)?;
            let value = vm.alloc(VEC2)?;
            vm.set(value, "x", D(*yaw))?;
            vm.set(value, "y", D(*pitch))?;
            vm.set(copy, "#rotation", value)?;
            copy
        }
        (SOURCE_STACK, "withPermission", [I(level)]) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#permission", I((*level).clamp(0, 4)))?;
            copy
        }
        (SOURCE_STACK, "withMaximumPermission", []) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#permission", I(4))?;
            copy
        }
        (SOURCE_STACK, "withSuppressedOutput", []) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#suppressed", I(1))?;
            copy
        }
        (SOURCE_STACK, "withLevel", [level]) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#level", *level)?;
            if let Ok(dimension) = at(vm, *level, "#dimension") {
                vm.set(copy, "#dimension", dimension)?;
            }
            if let Ok(server) = at(vm, *level, "#server") {
                vm.set(copy, "#server", server)?;
            }
            copy
        }
        (SOURCE_STACK, "withCallback", [callback]) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#callback", *callback)?;
            copy
        }
        (SOURCE_STACK, "withEntity", [entity]) => {
            let copy = clone_source_stack(vm, o)?;
            vm.set(copy, "#player", *entity)?;
            copy
        }
        (_STACK, "setCount", [I(count)]) => {
            if o == game::empty(vm)? {
                return Err("empty stack is immutable".into());
            }
            vm.set(o, "#count", I(*count))?;
            Void
        }
        (_STACK, "shrink", [I(count)]) => {
            if o == game::empty(vm)? {
                return Err("empty stack is immutable".into());
            }
            let current = vm.obj(o)?.get("#count").and_then(|v| v.int().ok()).unwrap_or(0);
            vm.set(o, "#count", I((current - *count).max(0)))?;
            Void
        }
        (_STACK, "split", [I(count)]) => {
            let current = vm.obj(o)?.get("#count").and_then(|v| v.int().ok()).unwrap_or(0);
            let take = (*count).clamp(0, current.max(0));
            let item = vm.obj(o)?.get("#item").unwrap_or(Null);
            if take <= 0 || item == Null {
                game::empty(vm)?
            } else {
                vm.set(o, "#count", I(current - take))?;
                game::stack_from_item(vm, item, take)?
            }
        }
        (INVENTORY, "setItem", [I(slot), stack]) => {
            let slot = (*slot).clamp(0, 40) as usize;
            let items = at(vm, o, "#items")?;
            let item = if *stack == Null { game::empty(vm)? } else { *stack };
            vm.obj_mut(items)?.elements[slot] = item;
            if slot < 36 {
                let main = at(vm, o, "items")?;
                vm.obj_mut(main)?.elements[slot] = item;
            }
            if let Some(player) = vm.obj(o)?.get("player").filter(|p| *p != Null) {
                if let Some(info) = player_object_info(vm, player) {
                    if let Some(backend) = backend.as_deref_mut() {
                        let stack = stack_from_object(vm, item);
                        let _ = backend.set_player_slot(&info, slot, stack.as_ref());
                    }
                }
            }
            Void
        }
        (INVENTORY, "setSelectedSlot" | "setSelected", [I(slot)]) => {
            let slot = (*slot).clamp(0, 8) as usize;
            vm.set(o, "selected", I(slot as i32))?;
            if let Some(player) = vm.obj(o)?.get("player").filter(|p| *p != Null) {
                if let Some(info) = player_object_info(vm, player) {
                    if let Some(backend) = backend.as_deref_mut() {
                        let _ = backend.set_player_selected_slot(&info, slot);
                    }
                }
            }
            Void
        }
        (INVENTORY, "removeItem", [I(slot), I(count)]) => {
            let slot = (*slot).clamp(0, 40) as usize;
            let items = at(vm, o, "#items")?;
            let item = vm.obj(items)?.elements.get(slot).copied().unwrap_or(Null);
            let current = if item == Null {
                0
            } else {
                vm.obj(item)?.get("#count").and_then(|v| v.int().ok()).unwrap_or(0)
            };
            let left = (current - *count).max(0);
            let value = if left <= 0 {
                game::empty(vm)?
            } else {
                vm.set(item, "#count", I(left))?;
                item
            };
            vm.obj_mut(items)?.elements[slot] = value;
            if slot < 36 {
                let main = at(vm, o, "items")?;
                vm.obj_mut(main)?.elements[slot] = value;
            }
            if let Some(player) = vm.obj(o)?.get("player").filter(|p| *p != Null) {
                if let Some(info) = player_object_info(vm, player) {
                    if let Some(backend) = backend.as_deref_mut() {
                        let stack = stack_from_object(vm, value);
                        let _ = backend.set_player_slot(&info, slot, stack.as_ref());
                    }
                }
            }
            Void
        }
        (INVENTORY, "add", [stack]) => {
            let empty = game::empty(vm)?;
            let item = if *stack == Null { empty } else { *stack };
            let count = stack_from_object(vm, item).map(|s| s.count).unwrap_or(0);
            if count <= 0 {
                I(0)
            } else {
                let items = at(vm, o, "#items")?;
                let slots = vm.obj(items)?.elements.clone();
                let slot = slots.iter().position(|value| *value == empty).unwrap_or(40);
                let mut remaining = 0;
                if slot < 36 {
                    vm.obj_mut(items)?.elements[slot] = item;
                    let main = at(vm, o, "items")?;
                    vm.obj_mut(main)?.elements[slot] = item;
                    if let Some(player) = vm.obj(o)?.get("player").filter(|p| *p != Null) {
                        if let Some(info) = player_object_info(vm, player) {
                            if let Some(backend) = backend.as_deref_mut() {
                                let stack = stack_from_object(vm, item);
                                let _ = backend.set_player_slot(&info, slot, stack.as_ref());
                            }
                        }
                    }
                } else {
                    remaining = count;
                }
                I(remaining)
            }
        }
        (INVENTORY, "clearContent", []) => {
            let empty = game::empty(vm)?;
            let items = at(vm, o, "#items")?;
            let slots = vm.obj(items)?.elements.len();
            for slot in 0..slots {
                vm.obj_mut(items)?.elements[slot] = empty;
            }
            if let Some(main) = vm.obj(o)?.get("items") {
                for value in &mut vm.obj_mut(main)?.elements {
                    *value = empty;
                }
            }
            if let Some(player) = vm.obj(o)?.get("player").filter(|p| *p != Null) {
                if let Some(info) = player_object_info(vm, player) {
                    if let Some(backend) = backend.as_deref_mut() {
                        for slot in 0..41 {
                            let _ = backend.set_player_slot(&info, slot, None);
                        }
                    }
                }
            }
            Void
        }
        (SERVER_PLAYER | PLAYER | ENTITY, "getYRot" | "getXRot" | "getYHeadRot" | "getViewYRot", []) => {
            if let Some(backend) = backend.as_deref_mut() {
                if player_object_info(vm, o).is_some() {
                    sync_player_object(vm, h, backend, o)?;
                } else {
                    sync_entity_position(vm, backend, o)?;
                }
            }
            let key = if n == "getXRot" { "#pitch" } else { "#yaw" };
            vm.obj(o)?.get(key).unwrap_or(F(0.0))
        }
        (SERVER_PLAYER | PLAYER | ENTITY, "getYRot" | "getXRot", [D(_partial)]) => {
            let key = if n == "getXRot" { "#pitch" } else { "#yaw" };
            vm.obj(o)?.get(key).unwrap_or(F(0.0))
        }
        (SERVER_PLAYER | PLAYER | ENTITY, "getPosition" | "position", []) => {
            if let Some(backend) = backend.as_deref_mut() {
                if player_object_info(vm, o).is_some() {
                    sync_player_object(vm, h, backend, o)?;
                } else {
                    sync_entity_position(vm, backend, o)?;
                }
            }
            let x = vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let y = vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let z = vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0);
            vec3_object(vm, x, y, z)?
        }
        (ENTITY | SERVER_PLAYER, "getType", []) => {
            let kind = vm.obj(o)?.get("#kind").and_then(|v| vm.text(v).ok()).unwrap_or("minecraft:pig").to_owned();
            entity_type_value(h, vm, &kind)?
        }
        (owner, "<init>", args)
            if (owner == ENTITY || owner == LIVING_ENTITY || owner == "net/minecraft/world/entity/Mob" || owner == "net/minecraft/world/entity/PathfinderMob" || owner == "net/minecraft/world/entity/AgeableMob") && args.len() >= 2 =>
        {
            let type_value = args[0];
            let level = args[1];
            let kind = entity_type_id(vm, type_value);
            vm.set(o, "#type", type_value)?;
            let kind_value = vm.string(&kind)?;
            vm.set(o, "#kind", kind_value)?;
            vm.set(o, "level", level)?;
            let server = at(vm, level, "#server").unwrap_or(Null);
            vm.set(o, "#server", server)?;
            if vm.obj(o)?.get("#id").is_none() {
                vm.set(o, "#id", I(0))?;
            }
            if vm.obj(o)?.get("#x").is_none() {
                vm.set(o, "#x", D(0.0))?;
                vm.set(o, "#y", D(0.0))?;
                vm.set(o, "#z", D(0.0))?;
                vm.set(o, "#yaw", F(0.0))?;
                vm.set(o, "#pitch", F(0.0))?;
                vm.set(o, "#vx", D(0.0))?;
                vm.set(o, "#vy", D(0.0))?;
                vm.set(o, "#vz", D(0.0))?;
                vm.set(o, "#air", I(300))?;
                vm.set(o, "#health", F(20.0))?;
                vm.set(o, "#maxHealth", F(20.0))?;
            }
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getX", []) => {
            D(vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0))
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getY", []) => {
            D(vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0))
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getZ", []) => {
            D(vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0))
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getEyeY", []) => {
            D(vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0) + 1.62)
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "position", []) => {
            let x = vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let y = vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let z = vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0);
            vec3_object(vm, x, y, z)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getEyePosition", []) => {
            let x = vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let y = vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0) + 1.62;
            let z = vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0);
            vec3_object(vm, x, y, z)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "blockPosition", []) => {
            let x = vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0).floor() as i32;
            let y = vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0).floor() as i32;
            let z = vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0).floor() as i32;
            pos_object(vm, x, y, z)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setPos", [x, y, z]) => {
            vm.set(o, "#x", D(x.double().unwrap_or(0.0)))?;
            vm.set(o, "#y", D(y.double().unwrap_or(0.0)))?;
            vm.set(o, "#z", D(z.double().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setPos", [vec]) => {
            vm.set(o, "#x", D(at(vm, *vec, "x")?.double().unwrap_or(0.0)))?;
            vm.set(o, "#y", D(at(vm, *vec, "y")?.double().unwrap_or(0.0)))?;
            vm.set(o, "#z", D(at(vm, *vec, "z")?.double().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setPosRaw", [x, y, z]) => {
            vm.set(o, "#x", D(x.double().unwrap_or(0.0)))?;
            vm.set(o, "#y", D(y.double().unwrap_or(0.0)))?;
            vm.set(o, "#z", D(z.double().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getYRot", []) => at(vm, o, "#yaw")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getXRot", []) => at(vm, o, "#pitch")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setYRot", [value]) => {
            vm.set(o, "#yaw", F(value.float().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setXRot", [value]) => {
            vm.set(o, "#pitch", F(value.float().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getYHeadRot", []) => at(vm, o, "#yaw")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setYHeadRot", [value]) => {
            vm.set(o, "#yaw", F(value.float().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getDeltaMovement", []) => {
            let x = vm.obj(o)?.get("#vx").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let y = vm.obj(o)?.get("#vy").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let z = vm.obj(o)?.get("#vz").and_then(|v| v.double().ok()).unwrap_or(0.0);
            vec3_object(vm, x, y, z)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setDeltaMovement", [x, y, z]) => {
            vm.set(o, "#vx", D(x.double().unwrap_or(0.0)))?;
            vm.set(o, "#vy", D(y.double().unwrap_or(0.0)))?;
            vm.set(o, "#vz", D(z.double().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setDeltaMovement", [vec]) => {
            vm.set(o, "#vx", D(at(vm, *vec, "x")?.double().unwrap_or(0.0)))?;
            vm.set(o, "#vy", D(at(vm, *vec, "y")?.double().unwrap_or(0.0)))?;
            vm.set(o, "#vz", D(at(vm, *vec, "z")?.double().unwrap_or(0.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "isPickable" | "isPushable" | "isInWater" | "isOnFire" | "isEffectiveAi", []) => I(1),
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "isPassenger" | "isVehicle", []) => I(0),
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getAirSupply", []) => at(vm, o, "#air")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setAirSupply", [value]) => {
            vm.set(o, "#air", I(value.int().unwrap_or(300)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getHealth", []) => at(vm, o, "#health")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getMaxHealth", []) => at(vm, o, "#maxHealth")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "setHealth", [value]) => {
            vm.set(o, "#health", F(value.float().unwrap_or(20.0)))?;
            Void
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getName" | "getDisplayName", []) => {
            let name = vm.obj(o)?.get("#name").and_then(|v| vm.text(v).ok()).unwrap_or("entity").to_owned();
            vm.named("net/minecraft/network/chat/MutableComponent", &name)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getUUID", []) => {
            let uuid = vm.obj(o)?.get("#uuid").and_then(|v| vm.text(v).ok()).map(str::to_owned)
                .unwrap_or_else(|| format!("{:032x}", vm.obj(o).ok().and_then(|obj| obj.get("#id")).and_then(|v| v.int().ok()).unwrap_or(0) as u32));
            vm.intern("java/util/UUID", &uuid)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getStringUUID", []) => {
            let uuid = vm.obj(o)?.get("#uuid").and_then(|v| vm.text(v).ok()).map(str::to_owned)
                .unwrap_or_else(|| format!("{:032x}", vm.obj(o).ok().and_then(|obj| obj.get("#id")).and_then(|v| v.int().ok()).unwrap_or(0) as u32));
            vm.string(&uuid)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getDirection" | "getMotionDirection", []) => {
            let yaw = vm.obj(o)?.get("#yaw").and_then(|v| v.float().ok()).unwrap_or(0.0);
            let dir = match ((yaw % 360.0 + 360.0) % 360.0) {
                a if (45.0..135.0).contains(&a) => "EAST",
                a if (135.0..225.0).contains(&a) => "SOUTH",
                a if (225.0..315.0).contains(&a) => "WEST",
                _ => "NORTH",
            };
            vm.intern(DIRECTION, dir)?
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getBoundingBox", []) => {
            let x = vm.obj(o)?.get("#x").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let y = vm.obj(o)?.get("#y").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let z = vm.obj(o)?.get("#z").and_then(|v| v.double().ok()).unwrap_or(0.0);
            let box_value = vm.alloc(AABB)?;
            vm.set(box_value, "minX", D(x - 0.3))?;
            vm.set(box_value, "minY", D(y))?;
            vm.set(box_value, "minZ", D(z - 0.3))?;
            vm.set(box_value, "maxX", D(x + 0.3))?;
            vm.set(box_value, "maxY", D(y + 1.8))?;
            vm.set(box_value, "maxZ", D(z + 0.3))?;
            box_value
        }
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "tick" | "baseTick", _) => Void,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "hurt" | "hurtServer", _) => I(1),
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "interact", _) => vm.intern(INTERACTION_RESULT, "PASS")?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getPassengers", []) => vm.sequence(LIST, &[])?,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "getFirstPassenger" | "getControllingPassenger" | "getRootVehicle", []) => Null,
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "startRiding", _) => I(0),
        (ENTITY | SERVER_PLAYER | LIVING_ENTITY, "stopRiding" | "ejectPassengers", _) => Void,
        (ENTITY | SERVER_PLAYER, "getLevel" | "level", []) => at(vm, o, "level")?,
        (ENTITY | SERVER_PLAYER, "getServer", []) => at(vm, o, "#server")?,
        (ENTITY | SERVER_PLAYER, "getBbWidth", []) => F(0.6),
        (ENTITY | SERVER_PLAYER, "getBbHeight", []) => F(1.8),
        (ENTITY | SERVER_PLAYER, "getEyeHeight", []) => F(1.62),
        (ENTITY | SERVER_PLAYER, "isRemoved", []) => {
            I(vm.obj(o)?.get("#removed").is_some_and(|v| v.boolean().unwrap_or(false)) as i32)
        }
        (ENTITY | SERVER_PLAYER, "isAlive", []) => {
            I(!vm.obj(o)?.get("#removed").is_some_and(|v| v.boolean().unwrap_or(false)) as i32)
        }
        (ENTITY | SERVER_PLAYER, "discard" | "remove", args) if args.len() <= 1 => {
            let id = vm.obj(o)?.get("#id").and_then(|v| v.int().ok()).unwrap_or(0);
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.remove_entity(id);
            }
            vm.set(o, "#removed", I(1))?;
            Void
        }
        (ENTITY_TYPE, "getDescription" | "getDescriptionId", []) => {
            let kind = vm.text(o).unwrap_or("minecraft:pig").to_owned();
            vm.named("net/minecraft/network/chat/MutableComponent", &kind)?
        }
        (ENTITY_TYPE, "toString", []) => {
            let text = vm.text(o)?.to_owned();
            vm.string(&text)?
        }
        (BLOCK_ENTITY, "saveWithoutMetadata" | "saveWithMetadata" | "saveWithFullMetadata" | "saveCustomOnly" | "getUpdateTag", _) => {
            let pos = at(vm, o, "worldPosition")?;
            let p = [pos_x(vm, pos)?, pos_y(vm, pos)?, pos_z(vm, pos)?];
            let level = at(vm, o, "level")?;
            let dimension = level_dimension(vm, level);
            let nbt = backend
                .as_deref_mut()
                .and_then(|backend| backend.block_entity_nbt(&dimension, p))
                .or_else(|| vm.obj(o).ok().and_then(|obj| obj.get("#nbt")).and_then(|v| vm.text(v).ok()).map(str::to_owned))
                .unwrap_or_else(|| "{}".into());
            compound_tag_object(vm, &nbt)?
        }
        (BLOCK_ENTITY, "loadWithComponents" | "loadCustomOnly", [tag, ..]) => {
            let pos = at(vm, o, "worldPosition")?;
            let p = [pos_x(vm, pos)?, pos_y(vm, pos)?, pos_z(vm, pos)?];
            let level = at(vm, o, "level")?;
            let dimension = level_dimension(vm, level);
            let nbt = match tag::snbt(vm, *tag) {
                Ok(text) => text,
                Err(_) => match vm.text(*tag) {
                    Ok(text) => text.to_owned(),
                    Err(_) => vm.display(*tag).unwrap_or_else(|_| "{}".into()),
                },
            };
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.set_block_entity_nbt(&dimension, p, &nbt);
            }
            set_str(vm, o, "#nbt", &nbt)?;
            Void
        }
        (BLOCK_ENTITY, "setChanged", []) => {
            let pos = at(vm, o, "worldPosition")?;
            let p = [pos_x(vm, pos)?, pos_y(vm, pos)?, pos_z(vm, pos)?];
            let level = at(vm, o, "level")?;
            let dimension = level_dimension(vm, level);
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.mark_block_entity_changed(&dimension, p);
            }
            Void
        }
        (BLOCK_ENTITY, "setRemoved", []) => {
            vm.set(o, "#removed", I(1))?;
            Void
        }
        (BLOCK_ENTITY, "isRemoved", []) => {
            I(vm.obj(o)?.get("#removed").is_some_and(|v| v.boolean().unwrap_or(false)) as i32)
        }
        (BLOCK_ENTITY, "getType", []) => {
            let kind = vm
                .obj(o)?
                .get("#type")
                .and_then(|v| vm.text(v).ok())
                .unwrap_or("minecraft:chest")
                .to_owned();
            vm.intern("net/minecraft/world/level/block/entity/BlockEntityType", &kind)?
        }
        (GAME_RULES, "get", [rule]) => {
            let name = vm.text(*rule).unwrap_or("").to_ascii_lowercase();
            let value = backend
                .as_deref_mut()
                .and_then(|backend| backend.game_rule(&name))
                .unwrap_or_default();
            let boxed = |vm: &mut Vm, class: &str, value: Value| -> Result<Value> {
                let object = vm.alloc(class)?;
                vm.set(object, "#value", value)?;
                Ok(object)
            };
            match value.as_str() {
                "true" | "TRUE" => boxed(vm, "java/lang/Boolean", I(1))?,
                "false" | "FALSE" | "" => boxed(vm, "java/lang/Boolean", I(0))?,
                other => match other.parse::<i32>() {
                    Ok(value) => boxed(vm, "java/lang/Integer", I(value))?,
                    Err(_) => vm.string(other)?,
                },
            }
        }
        (GAME_RULES, "getAsString", [rule]) => {
            let name = vm.text(*rule).unwrap_or("").to_ascii_lowercase();
            let value = backend
                .as_deref_mut()
                .and_then(|backend| backend.game_rule(&name))
                .unwrap_or_else(|| "false".into());
            vm.string(&value)?
        }
        (GAME_RULES, "set", [rule, value, _]) => {
            let name = vm.text(*rule).unwrap_or("").to_ascii_lowercase();
            let raw = vm
                .obj(*value)
                .ok()
                .and_then(|obj| obj.get("#value"))
                .unwrap_or(*value);
            let value = if let Ok(flag) = raw.boolean() {
                if flag { "true".to_owned() } else { "false".to_owned() }
            } else if let Ok(int) = raw.int() {
                int.to_string()
            } else if let Ok(long) = raw.long() {
                long.to_string()
            } else {
                match vm.text(raw) {
                    Ok(text) => text.to_owned(),
                    Err(_) => vm.display(raw).unwrap_or_else(|_| "false".into()),
                }
            };
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.set_game_rule(&name, &value);
            }
            Void
        }
        (GAME_RULE, "id" | "toString", _) => {
            let text = vm.text(o).unwrap_or("").to_ascii_lowercase();
            vm.string(&text)?
        }
        (GAME_RULE, "getIdentifier" | "getIdentifierWithFallback", []) => {
            let text = vm.text(o).unwrap_or("").to_ascii_lowercase();
            vm.intern("net/minecraft/resources/Identifier", &text)?
        }
        (GAME_RULE, "getDescriptionId", []) => {
            let text = format!("gamerule.{}", vm.text(o).unwrap_or("").to_ascii_lowercase());
            vm.string(&text)?
        }
        (GAME_RULE, "defaultValue", []) => I(0),
        (SOUND_EVENT, "value", []) => o,
        (SOUND_SOURCE, "getName", []) => {
            let text = vm.text(o)?.to_ascii_lowercase();
            vm.string(&text)?
        }
        (MOB_EFFECT_INSTANCE, "<init>", args) if !args.is_empty() => {
            let name = effect_name(vm, args[0])?;
            set_str(vm, o, "#effect", &name)?;
            let duration = args.get(1).and_then(|v| v.int().ok()).unwrap_or(200);
            let amplifier = args.get(2).and_then(|v| v.int().ok()).unwrap_or(0);
            let ambient = args.get(3).is_some_and(|v| v.boolean().unwrap_or(false));
            let visible = args.get(4).is_none_or(|v| v.boolean().unwrap_or(true));
            let show_icon = args.get(5).is_none_or(|v| v.boolean().unwrap_or(true));
            vm.set(o, "#duration", I(duration))?;
            vm.set(o, "#amplifier", I(amplifier))?;
            vm.set(o, "#ambient", I(ambient as i32))?;
            vm.set(o, "#visible", I(visible as i32))?;
            vm.set(o, "#showIcon", I(show_icon as i32))?;
            Void
        }
        (MOB_EFFECT_INSTANCE, "getEffect", []) => {
            let name = vm.obj(o)?.get("#effect").unwrap_or(Null);
            if name != Null {
                let text = vm.text(name)?.to_owned();
                vm.intern(MOB_EFFECT, &text)?
            } else {
                Null
            }
        }
        (MOB_EFFECT_INSTANCE, "getDuration", []) => at(vm, o, "#duration")?,
        (MOB_EFFECT_INSTANCE, "getAmplifier", []) => at(vm, o, "#amplifier")?,
        (MOB_EFFECT_INSTANCE, "isAmbient", []) => at(vm, o, "#ambient")?,
        (MOB_EFFECT_INSTANCE, "isVisible", []) => at(vm, o, "#visible")?,
        (MOB_EFFECT_INSTANCE, "showIcon", []) => at(vm, o, "#showIcon")?,
        (MOB_EFFECT, "getDescriptionId", []) => {
            let text = vm.text(o).unwrap_or("minecraft:speed").to_owned();
            vm.string(&text)?
        }
        (MOB_EFFECT, "value", []) => o,
        (GAME_MODE, "getName" | "getSerializedName", []) => {
            let text = vm.text(o)?.to_ascii_lowercase();
            vm.string(&text)?
        }
        (GAME_MODE, "isCreative", []) => I((vm.text(o)? == "CREATIVE") as i32),
        (GAME_MODE, "isSurvival", []) => I((vm.text(o)? == "SURVIVAL") as i32),
        (SERVER_LEVEL, "playSound", args) if args.len() >= 5 => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let mut position = None;
            let mut sound = None;
            let mut source = "master".to_owned();
            let mut volume = 1.0f32;
            let mut pitch = 1.0f32;
            let mut numbers = Vec::new();
            for arg in args {
                if let Ok(kind) = vm.kind(*arg) {
                    if kind == "net/minecraft/sounds/SoundEvent" || kind == "net/minecraft/core/Holder$Reference" {
                        sound = Some(sound_name(vm, *arg));
                    } else if kind == "net/minecraft/sounds/SoundSource" {
                        source = sound_source_name(vm, *arg);
                    }
                }
                if let Ok(value) = arg.double() {
                    numbers.push(value);
                } else if let Ok(value) = arg.float() {
                    numbers.push(value as f64);
                } else if let Ok(value) = arg.int() {
                    numbers.push(value as f64);
                }
            }
            if numbers.len() >= 3 {
                position = Some([numbers[0], numbers[1], numbers[2]]);
            }
            if numbers.len() >= 5 {
                volume = numbers[numbers.len() - 2] as f32;
                pitch = numbers[numbers.len() - 1] as f32;
            }
            let sound = sound.unwrap_or_else(|| "minecraft:ui.button.click".into());
            let position = position.unwrap_or([0.0, 0.0, 0.0]);
            if let Some(backend) = backend.as_deref_mut() {
                let _ = backend.play_sound(&dimension, &sound, position, &source, volume, pitch);
            }
            Void
        }
        (SERVER_LEVEL, "sendParticles", args) if args.len() >= 8 => {
            let dimension = vm.text(at(vm, o, "#dimension")?)?.to_owned();
            let mut particle = None;
            let mut numbers = Vec::new();
            for arg in args {
                if let Ok(kind) = vm.kind(*arg) {
                    if kind.contains("Particle") || kind == "net/minecraft/core/particles/ParticleOptions" {
                        particle = Some(particle_name(vm, *arg));
                    }
                }
                if let Ok(value) = arg.double() {
                    numbers.push(value);
                } else if let Ok(value) = arg.float() {
                    numbers.push(value as f64);
                } else if let Ok(value) = arg.int() {
                    numbers.push(value as f64);
                }
            }
            let particle = particle.unwrap_or_else(|| "minecraft:smoke".into());
            let position = if numbers.len() >= 3 {
                [numbers[0], numbers[1], numbers[2]]
            } else {
                [0.0, 0.0, 0.0]
            };
            let count = numbers.get(3).copied().unwrap_or(1.0) as i32;
            let spread = if numbers.len() >= 7 {
                [numbers[4], numbers[5], numbers[6]]
            } else {
                [0.0, 0.0, 0.0]
            };
            let speed = numbers.get(7).copied().unwrap_or(0.0);
            let sent = backend.as_deref_mut().is_some_and(|backend| {
                backend.send_particles(&dimension, &particle, position, spread, speed, count)
            });
            I(sent as i32)
        }
        (VEC2, "x", []) => at(vm, o, "x")?,
        (VEC2, "y", []) => at(vm, o, "y")?,
        (DAMAGE_SOURCE, "getMsgId" | "toString", []) => {
            let name = vm.obj(o)?.get("#msgId").or_else(|| vm.obj(o).ok().and_then(|v| v.get("#source"))).unwrap_or(Null);
            if name == Null { vm.string("generic")? } else { name }
        }
        (DAMAGE_SOURCE, "getEntity" | "getDirectEntity", []) => {
            vm.obj(o)?.get("entity").unwrap_or(Null)
        }
        (DAMAGE_SOURCE, "getWeaponItem", []) => game::empty(vm)?,
        (DAMAGE_SOURCE, "isDirect", []) => I(0),
        (DAMAGE_SOURCE, "isCreativePlayer", []) => I(0),
        (DAMAGE_SOURCE, "scalesWithDifficulty", []) => I(0),
        (DAMAGE_SOURCE, "getFoodExhaustion", []) => F(0.0),
        (DAMAGE_SOURCE, "getLocalizedDeathMessage", _) => {
            let name = vm.obj(o)?.get("#msgId").unwrap_or(Null);
            let text = if name == Null { String::new() } else { vm.text(name)?.to_owned() };
            vm.named("net/minecraft/network/chat/MutableComponent", &text)?
        }
        (DAMAGE_SOURCE, "is", [_]) => I(0),
        (LEVEL_CHUNK, "getLevel", []) => at(vm, o, "level")?,
        (LEVEL_CHUNK, "getPos", []) => at(vm, o, "#chunkPos")?,
        (LEVEL_CHUNK, "getFullStatus", []) => at(vm, o, "#fullStatus")?,
        (LEVEL_CHUNK, "getMinBlockX", []) => {
            let x = at(vm, o, "#x")?.int()?;
            I(x * 16)
        }
        (LEVEL_CHUNK, "getMinBlockZ", []) => {
            let z = at(vm, o, "#z")?.int()?;
            I(z * 16)
        }
        (LEVEL_CHUNK, "getMaxBlockX", []) => {
            let x = at(vm, o, "#x")?.int()?;
            I(x * 16 + 15)
        }
        (LEVEL_CHUNK, "getMaxBlockZ", []) => {
            let z = at(vm, o, "#z")?.int()?;
            I(z * 16 + 15)
        }
        (LEVEL_CHUNK, "getBlockState", [pos]) => {
            let level = at(vm, o, "level")?;
            let x = pos_x(vm, *pos)?;
            let y = pos_y(vm, *pos)?;
            let z = pos_z(vm, *pos)?;
            let key = format!("#block/{x},{y},{z}");
            if let Some(state) = vm.obj(level)?.get(&key) {
                state
            } else {
                state_object(vm, h, None)?
            }
        }
        (CHUNK_POS, "x", []) => at(vm, o, "x")?,
        (CHUNK_POS, "z", []) => at(vm, o, "z")?,
        (CHUNK_POS, "getMinBlockX", []) => {
            let x = at(vm, o, "x")?.int()?;
            I(x * 16)
        }
        (CHUNK_POS, "getMinBlockZ", []) => {
            let z = at(vm, o, "z")?.int()?;
            I(z * 16)
        }
        (FULL_CHUNK_STATUS, "isOrAfter", [other]) => {
            let rank = |name: &str| match name {
                "INACCESSIBLE" => 0,
                "FULL" => 1,
                "BLOCK_TICKING" => 2,
                "ENTITY_TICKING" => 3,
                _ => 0,
            };
            let a = rank(vm.text(o)?);
            let b = rank(vm.text(*other)?);
            I((a >= b) as i32)
        }
        (FULL_CHUNK_STATUS, "ordinal", []) => {
            let rank = match vm.text(o)? {
                "INACCESSIBLE" => 0,
                "FULL" => 1,
                "BLOCK_TICKING" => 2,
                "ENTITY_TICKING" => 3,
                _ => 0,
            };
            I(rank)
        }
        (LOOT_TABLE, "getPools", []) => at(vm, o, "#pools")?,
        (LOOT_TABLE, "getParamSet", []) => vm.alloc("net/minecraft/world/level/storage/loot/parameters/LootTableParamSet")?,
        (LOOT_TABLE, "getRandomItems" | "getRandomItemsRaw", args) => {
            let stacks = loot_table_roll(vm, h, o)?;
            if let Some(consumer) = args
                .last()
                .copied()
                .filter(|value| vm.obj(*value).ok().is_some_and(|obj| obj.lambda.is_some()))
            {
                for stack in stacks {
                    vm.apply(h, consumer, &[stack])?;
                }
                Void
            } else {
                vm.sequence(LIST, &stacks)?
            }
        }
        (LOOT_TABLE, "toString", []) => {
            let id = vm.obj(o)?.get("#id").unwrap_or(Null);
            if id == Null { vm.string("LootTable")? } else { vm.string(&format!("LootTable[{}]", vm.text(id)?))? }
        }
        (LOOT_TABLE_BUILDER, "pool" | "withPool", [pool]) => {
            let pools = at(vm, o, "#pools")?;
            vm.obj_mut(pools)?.elements.push(*pool);
            o
        }
        (LOOT_TABLE_BUILDER, "modifyPools", [consumer]) => {
            let pools = at(vm, o, "#pools")?;
            vm.apply(h, *consumer, &[pools])?;
            o
        }
        (LOOT_TABLE_BUILDER, "build", []) => {
            let table = vm.alloc(LOOT_TABLE)?;
            let id = vm.obj(o)?.get("#id").unwrap_or(Null);
            vm.set(table, "#id", id)?;
            let pools = at(vm, o, "#pools")?;
            vm.set(table, "#pools", pools)?;
            vm.set(o, "#table", table)?;
            table
        }
        (LOOT_TABLE_BUILDER, "copyPool" | "copyPoolUnsafe" | "setParamSet", _) => o,
        (REGISTRY_ACCESS, "registryOrThrow" | "registry" | "lookupOrThrow" | "lookup", [key]) => {
            let name = registry_access_name(vm, *key);
            let registry = vm.named(REGISTRY, &name)?;
            if n == "lookup" {
                let optional = vm.alloc("java/util/Optional")?;
                let known = name == "ITEM"
                    || name == "BLOCK"
                    || name == "LOOT_TABLE"
                    || h.game.registry.contains_key(&name)
                    || h.game
                        .registered
                        .keys()
                        .any(|entry| entry.starts_with(&format!("{name}/")));
                if known {
                    vm.set(optional, "#some", registry)?;
                }
                optional
            } else {
                registry
            }
        }
        (REGISTRY_ACCESS, "allRegistriesAccess" | "allRegistries" | "registries", []) => {
            let mut names: Vec<String> = h
                .game
                .registered
                .keys()
                .filter_map(|key| key.split_once('/').map(|(registry, _)| registry.to_owned()))
                .collect();
            names.sort();
            names.dedup();
            let mut entries = Vec::new();
            for name in names {
                let key = vm.named("net/minecraft/resources/ResourceKey", &registry_path(&name))?;
                let ident = vm.intern("net/minecraft/resources/Identifier", &registry_path(&name))?;
                vm.set(key, "#id", ident)?;
                let value = vm.named(REGISTRY, &name)?;
                let entry = vm.alloc("net/minecraft/core/RegistryAccess$RegistryEntry")?;
                vm.set(entry, "#key", key)?;
                vm.set(entry, "#value", value)?;
                entries.push(entry);
            }
            vm.sequence("java/util/stream/Stream", &entries)?
        }
        (REGISTRY_ACCESS, "listRegistryKeys", []) => {
            let mut names: Vec<String> = h
                .game
                .registered
                .keys()
                .filter_map(|key| key.split_once('/').map(|(registry, _)| registry.to_owned()))
                .collect();
            names.sort();
            names.dedup();
            let mut keys = Vec::new();
            for name in names {
                let key = vm.named("net/minecraft/resources/ResourceKey", &registry_path(&name))?;
                let ident = vm.intern("net/minecraft/resources/Identifier", &registry_path(&name))?;
                vm.set(key, "#id", ident)?;
                keys.push(key);
            }
            vm.sequence("java/util/stream/Stream", &keys)?
        }
        (RESOURCE_MANAGER_HELPER, "get", [pack_type]) => {
            let helper = vm.alloc(RESOURCE_MANAGER_HELPER)?;
            vm.set(helper, "#packType", *pack_type)?;
            helper
        }
        (RESOURCE_MANAGER_HELPER, "registerReloadListener", [listener]) => {
            let pack_type = misc::resource_pack_type(vm, o, a);
            add_reload_listener(h, vm, &pack_type, None, *listener, Null)?
        }
        (RESOURCE_MANAGER_HELPER, "registerReloadListener", [id, function]) => {
            let pack_type = misc::resource_pack_type(vm, o, a);
            let id = text_of(h, vm, *id)?;
            add_reload_listener(h, vm, &pack_type, Some(id), Null, *function)?
        }
        (RESOURCE_MANAGER_HELPER, "addReloadListener", [listener]) => {
            let pack_type = misc::resource_pack_type(vm, o, a);
            add_reload_listener(h, vm, &pack_type, None, *listener, Null)?
        }
        (SHARED_STATE, "get", [_]) => Null,
        (PREPARATION_BARRIER, "wait", [state]) => {
            let future = vm.alloc("java/util/concurrent/CompletableFuture")?;
            vm.set(future, "#done", I(1))?;
            vm.set(future, "#value", *state)?;
            future
        }
        (class, "call", _) if class.ends_with("/Operation") => at(vm, o, "#result")?,
        (class, "get", _) if class.ends_with("/Operation") => at(vm, o, "#result")?,
        (class, "toString" | "value" | "getValue" | "id", [])
            if h.server.argument_types.contains_key(class) || h.server.argument_type_classes.values().any(|c| c == class) =>
        {
            let value = vm.obj(o)?.get("#value").unwrap_or(Null);
            if value == Null {
                let text = vm.string("")?;
                text
            } else if vm.kind(value).ok() == Some("java/lang/String") {
                value
            } else {
                let text = vm.text(value)?.to_owned();
                vm.string(&text)?
            }
        }
        _ => {
            // ServerPlayer / ServerLevel share most of their API with the
            // client-side Player / Level bindings.
            let class = vm.kind(o).ok().map(str::to_owned);
            let mapped = match class.as_deref() {
                Some(SERVER_PLAYER) => Some(PLAYER),
                Some(SERVER_LEVEL) => Some(LEVEL),
                _ => None,
            };
            let mut resolved = None;
            if let Some(owner) = mapped {
                let mut method = m.clone();
                method.owner = owner.to_owned();
                if let Some(v) = game::binding(h, vm, &method, o, a)? {
                    resolved = Some(v);
                } else if let Some(v) = block::binding(h, vm, &method, o, a)? {
                    resolved = Some(v);
                } else if let Some(v) = misc::binding(h, vm, &method, o, a)? {
                    resolved = Some(v);
                }
            }
            match resolved {
                Some(value) => value,
                None => return Ok(None),
            }
        }
    };
    let value = if !mixin_hooks.is_empty() {
        mixin_after(vm, h, &mut backend, &mixin_hooks, o, a, value)?
    } else {
        value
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

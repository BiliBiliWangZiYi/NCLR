//! The server's side: `EventHandler`, the fabric entry point's payload handlers and tracking
//! event, `data/*.java`, `ArmorStandItemMixin` with `PoseDefaults`.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{
    Compound, EntityInteractEvent, EntityJoinLevelEvent, EntityRef, EntityUuid, EquipmentSlot, GameMode, Hand,
    Host, HostSide, IPayloadContext, IPayloadHandler, InteractionResult, ItemStack, PayloadBytes,
    PayloadHandleError, PayloadId, PlayerRef, PlayerStartTrackingEvent, Registrar, RightClickItemEvent,
    ServerHost, Tag, Text, UseItemOnBlockEvent,
};

use crate::config::{self, CONFIG};
use crate::net::{self, In, Out};
use crate::{nbt, reference};

const ARMOR_STAND: &str = "minecraft:armor_stand";
const GROUPS: &str = "armor_poser_groups";

/// `EventHandler.cancelRightClick`.
static CANCEL_RIGHT_CLICK: AtomicBool = AtomicBool::new(false);
/// The custom name of the armor stand item being used, for `ArmorStandItemMixin`.
static PLACING: Mutex<Option<String>> = Mutex::new(None);
/// Stands just placed under such a name, adjusted on the next server tick.
static PLACED: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn register_payloads(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    handlers
        .registrar("1")
        .optional()
        .play_to_server(PayloadId(net::SYNC.into()), Arc::new(Handler(Kind::Sync)))
        .play_to_server(PayloadId(net::SWAP.into()), Arc::new(Handler(Kind::Swap)))
        .play_to_server(PayloadId(net::RENAME.into()), Arc::new(Handler(Kind::Rename)))
        .play_to_server(PayloadId(net::UPDATE_GROUP.into()), Arc::new(Handler(Kind::Groups)))
        .play_to_client(PayloadId(net::SCREEN.into()), Some(Arc::new(crate::client::Receive(net::SCREEN))))
        .play_to_client(PayloadId(net::LOCKED.into()), Some(Arc::new(crate::client::Receive(net::LOCKED))))
        .play_to_client(PayloadId(net::SYNC_GROUP.into()), Some(Arc::new(crate::client::Receive(net::SYNC_GROUP))));
}

fn send(host: &mut dyn ServerHost, player: PlayerRef, id: &str, bytes: Out) {
    // `canSend`: a client without the mod has no channel.
    let _ = host.send_payload_to_players(&[player], &PayloadId(id.into()), PayloadBytes(bytes.0));
}

fn send_locked(host: &mut dyn ServerHost, player: PlayerRef, stand: EntityRef) {
    let locked = stand.nbt(host).is_some_and(|tag| nbt::boolean(&tag, "Invulnerable"));
    send(host, player, net::LOCKED, Out::default().int(stand.id() as i32).boolean(locked));
}

/// `Reference.getNearbyGroups`.
fn nearby_groups(host: &mut dyn ServerHost, player: PlayerRef) -> BTreeMap<u128, Vec<String>> {
    let mut out = BTreeMap::new();
    let Some(level) = player.level(host) else { return out };
    let Some([min, max]) = player.entity().bounding_box(host) else { return out };
    let d = reference::MAX_DISTANCE;
    let found = level.entities_in(host, min.map(|v| v - d), max.map(|v| v + d)).unwrap_or_default();
    for entity in found {
        if entity.kind(host).is_none_or(|k| k.id(host) != ARMOR_STAND) || entity.is_alive(host) == Some(false) {
            continue;
        }
        let Some(tag) = entity.nbt(host) else { continue };
        let Some(groups) = nbt::compound(&tag, "data").map(|data| nbt::strings(data, GROUPS)) else { continue };
        if groups.is_empty() {
            continue;
        }
        if let Some(uuid) = entity.uuid(host) {
            out.insert(uuid, groups);
        }
    }
    out
}

/// `ArmorStandMixin` on `ArmorStand.interact`: `EventHandler.onPlayerRightClickEntity`.
pub fn interact(side: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != ARMOR_STAND {
        return None;
    }
    match side {
        HostSide::Server(host) => {
            let player = host.acting_player()?;
            let outcome = decide(host, player, event)?;
            if let Outcome::Screen { main: true } = outcome {
                let stand = host.entity(event.entity as u32)?;
                send_locked(host, player, stand);
                let restricted = reference::restricted_features(host, player);
                send(
                    host,
                    player,
                    net::SCREEN,
                    Out::default()
                        .int(event.entity)
                        .strings(&restricted)
                        .double(config::min_scale())
                        .double(config::max_scale()),
                );
                let groups = nearby_groups(host, player);
                let out = groups
                    .iter()
                    .fold(Out::default().var_int(groups.len() as i32), |out, (uuid, g)| out.uuid(*uuid).strings(g));
                send(host, player, net::SYNC_GROUP, out);
            }
            if let Outcome::Name { main: true, name } = outcome {
                let stand = host.entity(event.entity as u32)?;
                let _ = stand.set_custom_name(host, Some(name));
                stand.set_custom_name_visible(host, true);
            }
            Some(InteractionResult::Success)
        }
        HostSide::Client(host) => {
            let player = host.local_player()?;
            decide(host, player, event)?;
            Some(InteractionResult::Success)
        }
    }
}

enum Outcome {
    Screen { main: bool },
    Name { main: bool, name: Text },
}

fn decide(host: &dyn Host, player: PlayerRef, event: &EntityInteractEvent<'_>) -> Option<Outcome> {
    // A spectator's click never reaches `ArmorStand.interact`.
    if player.game_mode(host) == Some(GameMode::Spectator) {
        return None;
    }
    let shift = player.entity().is_shift_key_down(host).unwrap_or(false);
    let main = event.hand == Hand::Main;
    if config::general("enableConfigGui") && shift {
        return Some(Outcome::Screen { main });
    }
    if config::general("enableNameTags") && !shift {
        // `getItemInHand(MAIN_HAND)`: the off hand is only asked after the main hand passed.
        let stack: &ItemStack = event.stack.filter(|_| main)?;
        if stack.item().id(host) == "minecraft:name_tag"
            && stack.components().is_some_and(|c| nbt::get(c.as_nbt(), "minecraft:custom_name").is_some())
        {
            CANCEL_RIGHT_CLICK.store(true, Ordering::Relaxed);
            let name = host.hover_name_text(stack).unwrap_or_else(|_| Text::literal(""));
            return Some(Outcome::Name { main, name });
        }
    }
    None
}

/// `UseItemCallback`: `EventHandler.onPlayerRightClickItem`.
pub fn right_click_item(event: &mut RightClickItemEvent<'_>) -> bool {
    if !CANCEL_RIGHT_CLICK.swap(false, Ordering::Relaxed) {
        return false;
    }
    *event.cancellation_result = InteractionResult::Success;
    event.cancelled = true;
    true
}

/// Records the name of an armor stand item about to be used.
pub fn use_item_on_block(side: HostSide, event: &UseItemOnBlockEvent<'_>) {
    let HostSide::Server(host) = side else { return };
    let Some(stack) = event.click.stack else { return };
    let named = stack.components().is_some_and(|c| nbt::get(c.as_nbt(), "minecraft:custom_name").is_some());
    let fits = stack.item().id(host) == ARMOR_STAND && named && config::general("nameBasedFeatures");
    let name = fits.then(|| host.hover_name_text(stack).ok().and_then(|t| host.text_string(&t).ok())).flatten();
    *lock(&PLACING) = name.map(|name| name.to_lowercase());
}

pub fn entity_join_level(event: &EntityJoinLevelEvent<'_>) {
    if event.kind == ARMOR_STAND
        && !event.loaded_from_disk
        && let Some(name) = lock(&PLACING).take()
    {
        lock(&PLACED).push((event.entity, name));
    }
}

/// `PoseDefaults.adjustArmorStand`.
fn adjust(host: &mut dyn ServerHost, stand: EntityRef, name: &str) {
    let mut tag = Compound::new();
    match name {
        "armstrong" | "arms" => nbt::put(&mut tag, "ShowArms", nbt::boolean_tag(true)),
        "based" | "baseless" => nbt::put(&mut tag, "NoBasePlate", nbt::boolean_tag(true)),
        "bdoubleo100" | "bdubz" | "small" => nbt::put(&mut tag, "Small", nbt::boolean_tag(true)),
        "levitation" => nbt::put(&mut tag, "NoGravity", nbt::boolean_tag(true)),
        "invincible" | "invulnerable" | "locked" => {
            nbt::put(&mut tag, "Invulnerable", nbt::boolean_tag(true));
            nbt::put(&mut tag, "DisabledSlots", Tag::Int(4144959));
        }
        _ => return,
    }
    stand.merge_nbt(host, tag);
}

pub fn server_tick(host: &mut dyn ServerHost) {
    CONFIG.sync(&*host);
    *lock(&PLACING) = None;
    for (id, name) in std::mem::take(&mut *lock(&PLACED)) {
        if let Some(stand) = host.entity(id) {
            adjust(host, stand, &name);
        }
    }
}

/// `EntityTrackingEvents.START_TRACKING`.
pub fn start_tracking(host: &mut dyn ServerHost, event: &PlayerStartTrackingEvent<'_>) {
    if event.kind == ARMOR_STAND
        && let Some(player) = host.player(event.player)
        && let Some(stand) = host.entity(event.entity)
    {
        send_locked(host, player, stand);
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Sync,
    Swap,
    Rename,
    Groups,
}

struct Handler(Kind);

impl IPayloadHandler for Handler {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = context.player() else { return Ok(()) };
        let Ok(host) = context.server_host() else { return Ok(()) };
        if receive(self.0, host, player, &payload.0).is_none() {
            eprintln!("[armorposer] {:?} packet from a player not applied: unreadable", self.0);
        }
        Ok(())
    }
}

/// The checks `data/*.java` share: the stand exists, in the player's level, within 64 blocks.
fn target(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128) -> Option<EntityRef> {
    let level = player.level(host)?;
    let stand = level.entity_by_uuid(host, EntityUuid(uuid))?;
    let kind = stand.kind(host)?;
    if kind.id(host) != ARMOR_STAND {
        return None;
    }
    let (a, b) = (player.entity().position(host)?, stand.position(host)?);
    let distance: f64 = (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum();
    if distance > reference::MAX_DISTANCE * reference::MAX_DISTANCE {
        let name = player.name(host).unwrap_or_default();
        eprintln!("[armorposer] Player {name} attempted to adjust an armor stand from too far away (>64 blocks).");
        return None;
    }
    Some(stand)
}

fn receive(kind: Kind, host: &mut dyn ServerHost, player: PlayerRef, bytes: &[u8]) -> Option<()> {
    let mut packet = In(bytes);
    let uuid = packet.uuid()?;
    match kind {
        Kind::Sync => {
            let tag = packet.compound()?;
            if let Some(stand) = target(host, player, uuid) {
                sync(host, player, stand, tag);
            }
        }
        Kind::Swap => {
            let action = packet.var_int()?;
            if let Some(stand) = target(host, player, uuid) {
                // `SWAP_WITH_HEAD`, `SWAP_HANDS`.
                let other = match action {
                    0 => EquipmentSlot::Head,
                    1 => EquipmentSlot::OffHand,
                    _ => return None,
                };
                swap(host, stand, other)?;
            }
        }
        Kind::Rename => {
            let name = packet.utf(50)?;
            if let Some(stand) = target(host, player, uuid) {
                rename(host, player, stand, &name);
            }
        }
        Kind::Groups => {
            let groups = packet.strings()?;
            if let Some(stand) = target(host, player, uuid) {
                save_groups(host, stand, groups);
            }
        }
    }
    Some(())
}

fn swap(host: &mut dyn ServerHost, stand: EntityRef, other: EquipmentSlot) -> Option<()> {
    let living = host.living(stand)?;
    let main = living.equipment(host, EquipmentSlot::MainHand);
    let held = living.equipment(host, other);
    let first = living.set_equipment(host, other, main);
    let second = living.set_equipment(host, EquipmentSlot::MainHand, held);
    for result in [first, second] {
        if let Err(e) = result {
            eprintln!("[armorposer] swap: {e:?}");
        }
    }
    Some(())
}

fn rename(host: &mut dyn ServerHost, player: PlayerRef, stand: EntityRef, name: &str) {
    // `StringUtil.filterText`.
    let name: String = name.chars().filter(|c| *c != '§' && *c >= ' ' && *c != '\u{7f}').collect();
    let creative = player.game_mode(host) == Some(GameMode::Creative);
    let level = player.experience(host).map_or(0, |e| e.level);
    if !name.is_empty() && (level >= 1 || creative) {
        if !creative {
            player.set_experience_levels(host, level - 1);
        }
        let _ = stand.set_custom_name(host, Some(Text::literal(name)));
    }
}

/// `GroupHelper.saveGroups`.
fn save_groups(host: &mut dyn ServerHost, stand: EntityRef, groups: Vec<String>) {
    let Some(tag) = stand.nbt(host) else { return };
    let old = nbt::compound(&tag, "data").map(|data| nbt::strings(data, GROUPS)).unwrap_or_default();
    if old == groups {
        return;
    }
    let mut data = Compound::new();
    nbt::put(&mut data, GROUPS, Tag::List(groups.iter().map(|g| Tag::String(g.as_str().into())).collect()));
    let mut changed = Compound::new();
    nbt::put(&mut changed, "data", Tag::Compound(data));
    stand.merge_nbt(host, changed);
}

/// `SyncData.handleData`.
fn sync(host: &mut dyn ServerHost, player: PlayerRef, stand: EntityRef, mut tag: Compound) {
    if tag.is_empty() {
        return;
    }
    const ALLOWED: [&str; 12] = [
        "Invisible", "NoBasePlate", "NoGravity", "ShowArms", "Small", "CustomNameVisible", "Invulnerable",
        "DisabledSlots", "Pose", "Scale", "Move", "Rotation",
    ];
    const PERMISSIONS: [(&str, &str); 9] = [
        ("Invisible", "invisible"),
        ("NoBasePlate", "base_plate"),
        ("NoGravity", "gravity"),
        ("ShowArms", "show_arms"),
        ("Small", "small"),
        ("CustomNameVisible", "name_visible"),
        ("Rotation", "rotation"),
        ("Scale", "resize"),
        ("Move", "position"),
    ];
    tag.retain(|k, _| ALLOWED.contains(&k.to_string_lossy().as_str()));
    let refused: HashMap<&str, bool> = PERMISSIONS
        .iter()
        .map(|(key, feature)| (*key, !reference::can_use_feature(host, player, feature)))
        .collect();
    tag.retain(|k, _| !refused.get(k.to_string_lossy().as_str()).copied().unwrap_or(false));

    let name = player.name(host).unwrap_or_default();
    let mut offset = [0.0; 3];
    if let Some(Tag::List(list)) = tag.remove(&"Move".into()) {
        let values: Vec<f64> = list.iter().filter_map(nbt::number).collect();
        if let [x, y, z] = values[..] {
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                eprintln!("[armorposer] Rejecting Move: offset contains non-finite values");
            } else if x.abs() > 8.0 || y.abs() > 8.0 || z.abs() > 8.0 {
                eprintln!("[armorposer] Rejecting Move: offset exceeds max bounds (>8.0): {x}, {y}, {z}");
            } else {
                offset = [x, y, z];
            }
        }
    }
    let mut scale = None;
    if let Some(value) = tag.remove(&"Scale".into()) {
        let value = nbt::number(&value).unwrap_or(0.0);
        if value.is_finite() && value >= config::min_scale() && value <= config::max_scale() {
            scale = Some(value);
        } else {
            eprintln!("[armorposer] Ignoring invalid Scale {value} from player {name}.");
        }
    }
    if !tag.is_empty() {
        stand.merge_nbt(host, tag);
    }
    if offset != [0.0; 3]
        && let Some(at) = stand.position(host)
    {
        stand.teleport_to(host, [at[0] + offset[0], at[1] + offset[1], at[2] + offset[2]], None);
    }
    if let Some(scale) = scale.filter(|s| *s > 0.0)
        && let Some(living) = host.living(stand)
    {
        living.set_attribute_base(host, "minecraft:scale", scale);
    }
}

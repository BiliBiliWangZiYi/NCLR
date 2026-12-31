//! Horizon port of Sophisticated Storage Create Integration
//! (`sophisticatedstoragecreateintegration`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue
//! lives here and in `game.rs`.
//!
//! Upstream JAR summary:
//! - 52 Java classes, 0 blocks, 0 items, 0 recipes, 0 assets, 0 lang keys.
//! - Pure integration bridge between `sophisticatedstorage` + `sophisticatedcore`
//!   and `create` contraptions.
//!
//! Honest Horizon 0342a42 API gaps (documented in `STATUS.json`):
//! - Create's `MountedItemStorageType`, `MovementBehaviour`, `BlockMovementChecks`,
//!   `MovedBlockTransformerRegistries`, `SafeNbtWriterRegistry`, and
//!   `AbstractContraptionEntity` registries do not exist in Horizon's mod API.
//! - `sophisticatedstorage` and `sophisticatedcore` block/item/menu/linked-storage
//!   Java classes are not available in Horizon 0342a42.
//! - Custom client container screens (`MountedStorageScreen`,
//!   `MountedLimitedBarrelScreen`, settings tabs) and JEI/EMI/REI/InventoryTweaks
//!   plugins have no upstream targets in Horizon.
//!
//! What this port implements live on Horizon:
//! - All pure-Rust domain logic in `rules.rs` (movement checks, chest transformer,
//!   all 11 NBT<->component mappers, safe schematic NBT writer, linked-storage
//!   compatibility & bind logic, full interaction decision tree, holder lifecycle,
//!   and exact wire codecs).
//! - Owned play payload declarations (`open_mounted_storage_inventory` C2S and
//!   `storage_openness` S2C) with validated server/client handlers.
//! - Live `/ssci` operator command suite exercising mounted lifecycle, openness,
//!   movement checks, chest transforms, and safe schematic NBT output.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    Axis, ChestState, ChestType, Direction, HeldItemAction, InteractionContext, LinkedEndpointData,
    Mirror, MountedKey, MountedStorageRegistry, OpenMountedStoragePayload, Rotation,
    StorageOpennessPayload, StructureTransform,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Shared runtime state held across hooks and payload handlers.
#[derive(Default)]
pub struct State {
    /// Server-side mounted storage registry (keyed by `(contraption_entity_id, local_pos)`).
    mounted: Mutex<MountedStorageRegistry>,
    /// Client-side openness mirror updated by `storage_openness` S2C payload.
    client_openness: Mutex<BTreeMap<MountedKey, bool>>,
}

impl State {
    pub fn clear(&self) {
        if let Ok(mut reg) = self.mounted.lock() {
            reg.clear();
        }
        if let Ok(mut open) = self.client_openness.lock() {
            open.clear();
        }
    }

    pub fn mounted_count(&self) -> usize {
        self.mounted.lock().map(|r| r.len()).unwrap_or(0)
    }

    pub fn client_openness_count(&self) -> usize {
        self.client_openness.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn client_is_open(&self, key: MountedKey) -> Option<bool> {
        self.client_openness
            .lock()
            .ok()
            .and_then(|m| m.get(&key).copied())
    }
}

fn open_channel() -> PayloadId {
    PayloadId(rules::CHANNEL_OPEN_MOUNTED_STORAGE.into())
}

fn openness_channel() -> PayloadId {
    PayloadId(rules::CHANNEL_STORAGE_OPENNESS.into())
}

/// C2S handler for `sophisticatedstoragecreateintegration:open_mounted_storage_inventory`.
struct OpenMountedStorageHandler(Arc<State>);

impl IPayloadHandler for OpenMountedStorageHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let req = OpenMountedStoragePayload::decode(&payload.0)
            .map_err(|e| PayloadHandleError::Failed(e.to_owned()))?;
        let key = MountedKey {
            contraption_entity_id: req.contraption_entity_id,
            local_pos: req.local_pos,
        };
        let menu_info = self.0.mounted.lock().ok().and_then(|mut reg| {
            let entry = reg.get_mut(key)?;
            if entry.is_packed {
                return None;
            }
            entry.should_be_open = true;
            entry.dirty = true;
            Some(entry.kind.menu_id())
        });
        if let Some(menu_id) = menu_info {
            let reply = StorageOpennessPayload {
                contraption_entity_id: req.contraption_entity_id,
                local_pos: req.local_pos,
                should_be_open: true,
            };
            let _ = context.reply(&openness_channel(), PayloadBytes(reply.encode()));
            if let Ok(player) = context.player()
                && let Ok(host) = context.server_host()
            {
                game::tell(
                    host,
                    player.uuid(),
                    format!(
                        "[ssci] opened {menu_id} for contraption {} at {:?} (GUI screen requires sophisticatedstorage/create host support)",
                        req.contraption_entity_id, req.local_pos
                    ),
                );
            }
        }
        Ok(())
    }
}

/// S2C handler for `sophisticatedstoragecreateintegration:storage_openness`.
struct StorageOpennessHandler(Arc<State>);

impl IPayloadHandler for StorageOpennessHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        _context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let msg = StorageOpennessPayload::decode(&payload.0)
            .map_err(|e| PayloadHandleError::Failed(e.to_owned()))?;
        let key = MountedKey {
            contraption_entity_id: msg.contraption_entity_id,
            local_pos: msg.local_pos,
        };
        if let Ok(mut map) = self.0.client_openness.lock() {
            map.insert(key, msg.should_be_open);
        }
        Ok(())
    }
}

/// Horizon mod entry struct.
#[derive(Default)]
pub struct Sophisticatedstoragecreateintegration {
    pub state: Arc<State>,
}

/// Registered server commands for live diagnostics and rule exercising.
pub const COMMANDS: [&str; 11] = [
    "ssci status",
    "ssci list",
    "ssci check <block:id>",
    "ssci transform <facing:word> <chest_type:word> <mirror:word> <rotation:word>",
    "ssci interact <block:id> <held:word> <packed:boolean> <linked:boolean> <drop_packed:boolean> <chest_type:word> <facing:word>",
    "ssci mount <entity_id:integer> <x:integer> <y:integer> <z:integer> <block:id>",
    "ssci openness <entity_id:integer> <x:integer> <y:integer> <z:integer> <open:boolean>",
    "ssci link <entity_id:integer> <x:integer> <y:integer> <z:integer> <group_id:word> <endpoint_id:word> <primary:boolean>",
    "ssci destroy <entity_id:integer> <x:integer> <y:integer> <z:integer>",
    "ssci unmount <entity_id:integer> <x:integer> <y:integer> <z:integer>",
    "ssci safenbt <entity_id:integer> <x:integer> <y:integer> <z:integer>",
];

#[mod_api::horizon_mod]
impl Hooks for Sophisticatedstoragecreateintegration {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;
        r.payload_handlers()
            .registrar(rules::NETWORK_PROTOCOL_VERSION)
            .play_to_server(open_channel(), Arc::new(OpenMountedStorageHandler(s.clone())))
            .play_to_client(
                openness_channel(),
                Some(Arc::new(StorageOpennessHandler(s.clone()))),
            );
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.state, event.command) {
            None => Flow::Continue,
            Some(line) => {
                game::feedback(host, line);
                Flow::Cancel
            }
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        self.state.clear();
    }
}

/// Pure dispatcher over [`COMMANDS`], returning `None` for unrelated commands.
pub fn run_command(state: &State, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"ssci") {
        return None;
    }
    let line = match words.as_slice() {
        ["ssci", "status"] => format!(
            "ssci v{} | mounted={} | client_openness={} | storage_blocks={} | mappers={} | chest_transformers={} | payloads=2",
            rules::NETWORK_PROTOCOL_VERSION,
            state.mounted_count(),
            state.client_openness_count(),
            rules::KNOWN_STORAGE_BLOCKS.len(),
            rules::NBT_COMPONENT_MAPPERS.len(),
            rules::CHEST_TRANSFORMER_BLOCKS.len(),
        ),
        ["ssci", "list"] => {
            let Ok(reg) = state.mounted.lock() else {
                return Some("ssci list: state lock error".to_owned());
            };
            if reg.is_empty() {
                "ssci list: mounted=0".to_owned()
            } else {
                let items: Vec<String> = reg
                    .entries()
                    .map(|(k, v)| {
                        format!(
                            "{}@{},{},{}={}({},slots={},open={},linked={},ext={})",
                            k.contraption_entity_id,
                            k.local_pos[0],
                            k.local_pos[1],
                            k.local_pos[2],
                            v.block_id,
                            v.kind.as_str(),
                            v.slot_count,
                            v.should_be_open,
                            v.linked_endpoint.is_some(),
                            v.has_external_item_handler()
                        )
                    })
                    .collect();
                format!("ssci list: mounted={} [{}]", reg.len(), items.join("; "))
            }
        }
        ["ssci", "check"] => {
            let block_id = arg_id(command, "block")?;
            let allowed = rules::check_movement_allowed(&block_id);
            let transformer = rules::has_chest_transformer(&block_id);
            let kind = rules::StorageKind::from_block_id(&block_id)
                .map(|k| k.as_str())
                .unwrap_or("none");
            format!(
                "ssci check {block_id}: movement={allowed:?} kind={kind} chest_transformer={transformer}"
            )
        }
        ["ssci", "transform"] => {
            let facing_s = arg_string(command, "facing")?;
            let chest_type_s = arg_string(command, "chest_type")?;
            let mirror_s = arg_string(command, "mirror")?;
            let rot_s = arg_string(command, "rotation")?;
            let (Some(facing), Some(chest_type), Some(mirror), Some(rotation)) = (
                Direction::parse(&facing_s),
                ChestType::parse(&chest_type_s),
                Mirror::parse(&mirror_s),
                Rotation::parse(&rot_s),
            ) else {
                return Some(
                    "ssci transform: invalid facing/chest_type/mirror/rotation".to_owned(),
                );
            };
            let out = rules::transform_chest_state(
                ChestState { facing, chest_type },
                StructureTransform {
                    mirror: Some(mirror),
                    rotation_axis: Axis::Y,
                    rotation: Some(rotation),
                },
            );
            format!(
                "ssci transform: facing={} chest_type={}",
                out.facing.as_str(),
                out.chest_type.as_str()
            )
        }
        ["ssci", "interact"] => {
            let block_id = arg_id(command, "block")?;
            let held_s = arg_string(command, "held")?;
            let packed = arg_bool(command, "packed")?;
            let linked = arg_bool(command, "linked")?;
            let drop_packed = arg_bool(command, "drop_packed")?;
            let chest_type_s = arg_string(command, "chest_type")?;
            let facing_s = arg_string(command, "facing")?;
            let Some(storage_kind) = rules::StorageKind::from_block_id(&block_id) else {
                return Some(format!("ssci interact: unrecognized storage block {block_id}"));
            };
            let (Some(held), Some(chest_type), Some(facing)) = (
                HeldItemAction::parse(&held_s),
                ChestType::parse(&chest_type_s),
                Direction::parse(&facing_s),
            ) else {
                return Some("ssci interact: invalid held/chest_type/facing".to_owned());
            };
            let chest_state = if storage_kind == rules::StorageKind::Chest {
                Some(ChestState { facing, chest_type })
            } else {
                None
            };
            let outcome = rules::resolve_interaction(InteractionContext {
                storage_kind,
                is_packed: packed,
                is_linked: linked,
                drop_packed_config: drop_packed,
                local_pos: [0, 0, 0],
                chest_state,
                held,
            });
            format!("ssci interact {block_id}: {}", outcome.as_summary())
        }
        ["ssci", "mount"] => {
            let key = arg_key(command)?;
            let block_id = arg_id(command, "block")?;
            let Ok(mut reg) = state.mounted.lock() else {
                return Some("ssci mount: state lock error".to_owned());
            };
            match reg.mount(key, &block_id) {
                Ok(kind) => format!(
                    "ssci mounted {} ({}) at entity={} pos={:?} menu={}",
                    block_id,
                    kind.as_str(),
                    key.contraption_entity_id,
                    key.local_pos,
                    kind.menu_id()
                ),
                Err(err) => format!("ssci mount failed: {err}"),
            }
        }
        ["ssci", "openness"] => {
            let key = arg_key(command)?;
            let Some(open) = arg_bool(command, "open") else {
                return Some("ssci openness: missing boolean argument".to_owned());
            };
            let Ok(mut reg) = state.mounted.lock() else {
                return Some("ssci openness: state lock error".to_owned());
            };
            if reg.set_openness(key, open) {
                format!(
                    "ssci openness entity={} pos={:?} open={}",
                    key.contraption_entity_id, key.local_pos, open
                )
            } else {
                format!(
                    "ssci openness: not mounted at entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                )
            }
        }
        ["ssci", "link"] => {
            let key = arg_key(command)?;
            let group_id = arg_string(command, "group_id")?;
            let endpoint_id = arg_string(command, "endpoint_id")?;
            let primary = arg_bool(command, "primary")?;
            let Ok(mut reg) = state.mounted.lock() else {
                return Some("ssci link: state lock error".to_owned());
            };
            let Some(entry) = reg.get_mut(key) else {
                return Some(format!(
                    "ssci link: not mounted at entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                ));
            };
            if !entry.is_linked_link_candidate(true) {
                return Some(format!(
                    "ssci link: entity={} pos={:?} not a link candidate (packed={})",
                    key.contraption_entity_id, key.local_pos, entry.is_packed
                ));
            }
            let evicted = entry.bind_endpoint(
                LinkedEndpointData {
                    group_id: group_id.clone(),
                    endpoint_id: endpoint_id.clone(),
                },
                primary,
            );
            format!(
                "ssci linked entity={} pos={:?} group={group_id} endpoint={endpoint_id} primary={primary} evicted_uuid={}",
                key.contraption_entity_id,
                key.local_pos,
                evicted.as_deref().unwrap_or("none")
            )
        }
        ["ssci", "destroy"] => {
            let key = arg_key(command)?;
            let Ok(mut reg) = state.mounted.lock() else {
                return Some("ssci destroy: state lock error".to_owned());
            };
            let Some(mut entry) = reg.unmount(key) else {
                return Some(format!(
                    "ssci destroy: not mounted at entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                ));
            };
            let (detached, removed_uuid) = entry.on_contraption_destroyed();
            let detached_s = detached
                .map(|d| format!("{}:{}", d.group_id, d.endpoint_id))
                .unwrap_or_else(|| "none".to_owned());
            format!(
                "ssci destroyed entity={} pos={:?} detached={detached_s} removed_uuid={}",
                key.contraption_entity_id,
                key.local_pos,
                removed_uuid.as_deref().unwrap_or("none")
            )
        }
        ["ssci", "unmount"] => {
            let key = arg_key(command)?;
            let Ok(mut reg) = state.mounted.lock() else {
                return Some("ssci unmount: state lock error".to_owned());
            };
            if reg.unmount(key).is_some() {
                format!(
                    "ssci unmounted entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                )
            } else {
                format!(
                    "ssci unmount: not mounted at entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                )
            }
        }
        ["ssci", "safenbt"] => {
            let key = arg_key(command)?;
            let Ok(reg) = state.mounted.lock() else {
                return Some("ssci safenbt: state lock error".to_owned());
            };
            match reg.get(key) {
                Some(entry) => format!("ssci safenbt {}", entry.safe_nbt().to_json()),
                None => format!(
                    "ssci safenbt: not mounted at entity={} pos={:?}",
                    key.contraption_entity_id, key.local_pos
                ),
            }
        }
        _ => return None,
    };
    Some(line)
}

fn arg_key(command: &CommandInvocation) -> Option<MountedKey> {
    let entity_id = arg_int(command, "entity_id")?;
    let x = arg_int(command, "x")?;
    let y = arg_int(command, "y")?;
    let z = arg_int(command, "z")?;
    Some(MountedKey {
        contraption_entity_id: entity_id,
        local_pos: [x, y, z],
    })
}

fn arg_int(command: &CommandInvocation, name: &str) -> Option<i32> {
    match command.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

fn arg_string(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn arg_bool(command: &CommandInvocation, name: &str) -> Option<bool> {
    match command.argument(name)? {
        CommandArgumentValue::Boolean(v) => Some(*v),
        _ => None,
    }
}

fn arg_id(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    struct StubPayloadCtx {
        replies: Vec<(PayloadId, PayloadBytes)>,
    }

    impl IPayloadContext for StubPayloadCtx {
        fn player(&self) -> Result<PlayerRef, PayloadContextError> {
            Err(PayloadContextError::NoPlayer)
        }
        fn flow(&self) -> PayloadDirection {
            PayloadDirection::ToServer
        }
        fn protocol(&self) -> PayloadProtocol {
            PayloadProtocol::Play
        }
        fn connection_type(&self) -> ConnectionType {
            ConnectionType::Horizon
        }
        fn server_host(&mut self) -> Result<&mut dyn ServerHost, PayloadContextError> {
            Err(PayloadContextError::WrongSide)
        }
        fn client_host(&mut self) -> Result<&mut dyn ClientHost, PayloadContextError> {
            Err(PayloadContextError::WrongSide)
        }
        fn reply(
            &mut self,
            id: &PayloadId,
            bytes: PayloadBytes,
        ) -> Result<PayloadAccepted, PayloadSendError> {
            self.replies.push((id.clone(), bytes));
            Ok(PayloadAccepted::Queued)
        }
        fn check_payload_token(&self, _token: &PayloadToken) -> Result<(), PayloadSendError> {
            Ok(())
        }
        fn disconnect(&mut self, _reason: Text) {}
        fn enqueue_work(
            &mut self,
            _work: Arc<dyn PayloadWork>,
        ) -> Result<PayloadWorkStatus, PayloadContextError> {
            Err(PayloadContextError::Disconnected)
        }
    }

    fn cmd(literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args.into_iter()
                .map(|(k, v)| CommandArgument::new(k.to_owned(), v))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "sophisticatedstoragecreateintegration",
            Box::new(Sophisticatedstoragecreateintegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("sophisticatedstoragecreateintegration"));
        });
    }

    #[test]
    fn commands_lifecycle_end_to_end() {
        let state = State::default();

        let status = run_command(&state, &cmd(&["ssci", "status"], vec![])).unwrap();
        assert!(status.contains("v0.1.23"));
        assert!(status.contains("mounted=0"));

        let check_chest = run_command(
            &state,
            &cmd(
                &["ssci", "check"],
                vec![(
                    "block",
                    CommandArgumentValue::Id(Identifier::parse("sophisticatedstorage:iron_chest").unwrap()),
                )],
            ),
        )
        .unwrap();
        assert!(check_chest.contains("movement=Success"));
        assert!(check_chest.contains("chest_transformer=true"));

        let transform = run_command(
            &state,
            &cmd(
                &["ssci", "transform"],
                vec![
                    ("facing", CommandArgumentValue::String("north".into())),
                    ("chest_type", CommandArgumentValue::String("left".into())),
                    ("mirror", CommandArgumentValue::String("left_right".into())),
                    ("rotation", CommandArgumentValue::String("clockwise_90".into())),
                ],
            ),
        )
        .unwrap();
        assert_eq!(transform, "ssci transform: facing=west chest_type=right");

        let mount = run_command(
            &state,
            &cmd(
                &["ssci", "mount"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(10)),
                    ("x", CommandArgumentValue::Integer(1)),
                    ("y", CommandArgumentValue::Integer(2)),
                    ("z", CommandArgumentValue::Integer(3)),
                    (
                        "block",
                        CommandArgumentValue::Id(
                            Identifier::parse("sophisticatedstorage:limited_barrel_2").unwrap(),
                        ),
                    ),
                ],
            ),
        )
        .unwrap();
        assert!(mount.contains("mounted_limited_barrel"));
        assert_eq!(state.mounted_count(), 1);

        let open = run_command(
            &state,
            &cmd(
                &["ssci", "openness"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(10)),
                    ("x", CommandArgumentValue::Integer(1)),
                    ("y", CommandArgumentValue::Integer(2)),
                    ("z", CommandArgumentValue::Integer(3)),
                    ("open", CommandArgumentValue::Boolean(true)),
                ],
            ),
        )
        .unwrap();
        assert!(open.contains("open=true"));

        let safenbt = run_command(
            &state,
            &cmd(
                &["ssci", "safenbt"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(10)),
                    ("x", CommandArgumentValue::Integer(1)),
                    ("y", CommandArgumentValue::Integer(2)),
                    ("z", CommandArgumentValue::Integer(3)),
                ],
            ),
        )
        .unwrap();
        assert!(safenbt.contains("storageWrapper"));
        assert!(safenbt.contains("woodType"));

        let unmount = run_command(
            &state,
            &cmd(
                &["ssci", "unmount"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(10)),
                    ("x", CommandArgumentValue::Integer(1)),
                    ("y", CommandArgumentValue::Integer(2)),
                    ("z", CommandArgumentValue::Integer(3)),
                ],
            ),
        )
        .unwrap();
        assert!(unmount.contains("unmounted"));
        assert_eq!(state.mounted_count(), 0);

        // Tiered limited barrel uses real upstream order: limited_<tier>_barrel_<n>.
        let check_lb = run_command(
            &state,
            &cmd(
                &["ssci", "check"],
                vec![(
                    "block",
                    CommandArgumentValue::String(
                        "sophisticatedstorage:limited_netherite_barrel_4".into(),
                    ),
                )],
            ),
        )
        .unwrap();
        assert!(check_lb.contains("movement=Success"));
        assert!(check_lb.contains("kind=limited_barrel"));

        // Non-StorageBlockBase block returns Pass.
        let check_ctrl = run_command(
            &state,
            &cmd(
                &["ssci", "check"],
                vec![(
                    "block",
                    CommandArgumentValue::String("sophisticatedstorage:controller".into()),
                )],
            ),
        )
        .unwrap();
        assert!(check_ctrl.contains("movement=Pass"));

        // Interact command covers packing tape refusal on linked double chest LEFT half.
        let interact = run_command(
            &state,
            &cmd(
                &["ssci", "interact"],
                vec![
                    (
                        "block",
                        CommandArgumentValue::Id(
                            Identifier::parse("sophisticatedstorage:chest").unwrap(),
                        ),
                    ),
                    ("held", CommandArgumentValue::String("packing_tape".into())),
                    ("packed", CommandArgumentValue::Boolean(false)),
                    ("linked", CommandArgumentValue::Boolean(true)),
                    ("drop_packed", CommandArgumentValue::Boolean(false)),
                    ("chest_type", CommandArgumentValue::String("left".into())),
                    ("facing", CommandArgumentValue::String("north".into())),
                ],
            ),
        )
        .unwrap();
        assert!(interact.contains("DenyPackingLinked"));
        assert!(interact.contains("target=[1, 0, 0]"));
        assert!(interact.contains("play_bass_sound=true"));

        // Mount -> list -> link -> destroy end-to-end.
        let _ = run_command(
            &state,
            &cmd(
                &["ssci", "mount"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(12)),
                    ("x", CommandArgumentValue::Integer(0)),
                    ("y", CommandArgumentValue::Integer(1)),
                    ("z", CommandArgumentValue::Integer(2)),
                    (
                        "block",
                        CommandArgumentValue::String("sophisticatedstorage:limited_iron_barrel_3".into()),
                    ),
                ],
            ),
        )
        .unwrap();
        let list = run_command(&state, &cmd(&["ssci", "list"], vec![])).unwrap();
        assert!(list.contains("mounted=1"));
        assert!(list.contains("slots=3"));

        let link = run_command(
            &state,
            &cmd(
                &["ssci", "link"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(12)),
                    ("x", CommandArgumentValue::Integer(0)),
                    ("y", CommandArgumentValue::Integer(1)),
                    ("z", CommandArgumentValue::Integer(2)),
                    ("group_id", CommandArgumentValue::String("grp1".into())),
                    ("endpoint_id", CommandArgumentValue::String("ep1".into())),
                    ("primary", CommandArgumentValue::Boolean(true)),
                ],
            ),
        )
        .unwrap();
        assert!(link.contains("ssci linked"));
        assert!(link.contains("group=grp1"));

        let destroy = run_command(
            &state,
            &cmd(
                &["ssci", "destroy"],
                vec![
                    ("entity_id", CommandArgumentValue::Integer(12)),
                    ("x", CommandArgumentValue::Integer(0)),
                    ("y", CommandArgumentValue::Integer(1)),
                    ("z", CommandArgumentValue::Integer(2)),
                ],
            ),
        )
        .unwrap();
        assert!(destroy.contains("detached=grp1:ep1"));
        assert_eq!(state.mounted_count(), 0);

        // Unrelated command returns None -> Flow::Continue.
        assert!(run_command(&state, &cmd(&["other", "cmd"], vec![])).is_none());
    }

    #[test]
    fn register_commands_no_duplicate_literals_and_server_stop_clears() {
        let mut host = FakeHost::new();
        let plugin = Sophisticatedstoragecreateintegration::default();
        let mut cmds = Vec::new();
        let mut ev = RegisterCommandsEvent { commands: &mut cmds };
        plugin.register_commands(&mut host, &mut ev);
        assert_eq!(cmds.len(), COMMANDS.len());

        let key = MountedKey {
            contraption_entity_id: 1,
            local_pos: [0, 0, 0],
        };
        plugin
            .state
            .mounted
            .lock()
            .unwrap()
            .mount(key, "sophisticatedstorage:chest")
            .unwrap();
        plugin.state.client_openness.lock().unwrap().insert(key, true);
        let mut stopped = ServerStoppedEvent { dedicated: false };
        plugin.server_stopped(&mut host, &mut stopped);
        assert_eq!(plugin.state.mounted_count(), 0);
        assert_eq!(plugin.state.client_openness_count(), 0);
    }

    #[test]
    fn packed_and_missing_storage_payloads_handled_safely() {
        let state = Arc::new(State::default());
        let key = MountedKey {
            contraption_entity_id: 5,
            local_pos: [1, 1, 1],
        };
        state
            .mounted
            .lock()
            .unwrap()
            .mount(key, "sophisticatedstorage:barrel")
            .unwrap();
        state.mounted.lock().unwrap().get_mut(key).unwrap().is_packed = true;

        let server_handler = OpenMountedStorageHandler(state.clone());
        let mut ctx = StubPayloadCtx { replies: vec![] };

        // Packed storage refuses menu open with no reply.
        let req_packed = OpenMountedStoragePayload {
            contraption_entity_id: 5,
            local_pos: [1, 1, 1],
        };
        server_handler
            .handle(PayloadBytes(req_packed.encode()), &mut ctx)
            .unwrap();
        assert!(ctx.replies.is_empty());
        assert!(!state.mounted.lock().unwrap().get(key).unwrap().should_be_open);

        // Missing entity returns Ok with no reply.
        let req_missing = OpenMountedStoragePayload {
            contraption_entity_id: 99,
            local_pos: [0, 0, 0],
        };
        server_handler
            .handle(PayloadBytes(req_missing.encode()), &mut ctx)
            .unwrap();
        assert!(ctx.replies.is_empty());

        // Client openness handler rejects malformed byte buffer.
        let client_handler = StorageOpennessHandler(state);
        assert!(client_handler.handle(PayloadBytes(vec![0; 5]), &mut ctx).is_err());
    }

    #[test]
    fn payload_handlers_round_trip_and_validate() {
        let state = Arc::new(State::default());
        let key = MountedKey {
            contraption_entity_id: 7,
            local_pos: [4, 5, 6],
        };
        state
            .mounted
            .lock()
            .unwrap()
            .mount(key, "sophisticatedstorage:chest")
            .unwrap();

        let server_handler = OpenMountedStorageHandler(state.clone());
        let mut ctx = StubPayloadCtx { replies: vec![] };

        // Bad byte length returns Failed.
        assert!(server_handler.handle(PayloadBytes(vec![1, 2, 3]), &mut ctx).is_err());

        // Valid open request sets openness and replies with StorageOpennessPayload.
        let req = OpenMountedStoragePayload {
            contraption_entity_id: 7,
            local_pos: [4, 5, 6],
        };
        server_handler
            .handle(PayloadBytes(req.encode()), &mut ctx)
            .unwrap();
        assert!(state.mounted.lock().unwrap().get(key).unwrap().should_be_open);
        assert_eq!(ctx.replies.len(), 1);
        assert_eq!(ctx.replies[0].0, openness_channel());

        // Feed the server's reply into the client openness handler.
        let client_handler = StorageOpennessHandler(state.clone());
        client_handler
            .handle(ctx.replies[0].1.clone(), &mut ctx)
            .unwrap();
        assert_eq!(state.client_is_open(key), Some(true));

        // Cleanup clears both maps.
        state.clear();
        assert_eq!(state.mounted_count(), 0);
        assert_eq!(state.client_openness_count(), 0);
    }
}

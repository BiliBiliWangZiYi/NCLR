//! CraftEngine Client — Horizon native client mod port of
//! `Xiao-MoMi/craft-engine-client-mod` (`fabric/26.3`, `0fbbcf8bf9`).
//!
//! Behaviour mapping and honest evidence notes live in `PORT.md` and `README.md`.

mod components;
mod config;
mod i18n;
mod item_wire;
mod models;
mod nbt;
mod proto;
mod session;

use config::{
    config_path, load_config, save_config, ModConfig, SETTING_CANCEL_BLOCK_UPDATE,
    SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN, SETTING_ENABLE_CUSTOM_BLOCK,
    SETTING_FORCE_GHOST_COUNT, SETTING_SERVER_SIDE_BLOCKS,
};
use models::{
    custom_block_id, custom_index_from_block_path, find_and_parse_facts, parse_server_variant_model,
    resolve_blockstate_model, server_blockstate_index, ModelSpec, VanillaStateTable,
    VISUAL_DEFINITION_TYPE,
};
use mod_api::{
    BlockKey, BlockPart, BlockSoundType, BlockStateModelPick, ClientHost, ClientReloadContext,
    ClientReloadListener, Compound, FileToIdConverter, Flow, Hooks, HostSide, Identifier, ItemKey,
    ItemStack, LoopContext, PackPosition, PackRegistration, PackSource, PackType,
    RegistrationContext, ReloadApply, ReloadResourceError, ServerboundPlayPacket, Text, HostBlockStates,
};
use session::{
    build_login_payloads, parse_command, CecCommand, SessionState, CUSTOM_TAB_ID,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const MOD_ID: &str = proto::NS;
const VISUAL_PACK_LOCATION: &str = "craftengine:data/craftengine/packs/visuals";
const RELOAD_LISTENER_ID: &str = "craftengine:visual_blockstates";
const VISUAL_BATCH_RETRY_INTERVAL: u64 = 20;
const MAX_HANDSHAKE_RETRIES: u32 = 20;

#[derive(Clone)]
struct CachedPhysics {
    friction: f32,
    sound: BlockSoundType,
    speed_factor: f32,
    jump_factor: f32,
}

type VanillaSpecCache = HashMap<(String, std::collections::BTreeMap<String, String>), Option<ModelSpec>>;

struct Core {
    config: RwLock<ModConfig>,
    instance_dir: OnceLock<PathBuf>,
    session: Mutex<SessionState>,
    facts: OnceLock<Option<Arc<VanillaStateTable>>>,
    /// Item network protocol id -> ItemKey, built once per session.
    item_id_cache: Mutex<Option<HashMap<i32, ItemKey>>>,
    creative_items: RwLock<Vec<ItemStack>>,
    custom_key_to_index: RwLock<HashMap<BlockKey, usize>>,
    physics_by_key: RwLock<HashMap<BlockKey, CachedPhysics>>,
    server_variant_models: RwLock<HashMap<usize, ModelSpec>>,
    vanilla_models: RwLock<HashMap<i32, ModelSpec>>,
    vanilla_blockstate_json: RwLock<HashMap<String, Arc<String>>>,
    vanilla_spec_cache: Mutex<VanillaSpecCache>,
    declared_blocks: AtomicU32,
    warned_facts: AtomicBool,
    tick_counter: AtomicU64,
}

impl Core {
    fn new() -> Self {
        Self {
            config: RwLock::new(ModConfig::default()),
            instance_dir: OnceLock::new(),
            session: Mutex::new(SessionState::new()),
            facts: OnceLock::new(),
            item_id_cache: Mutex::new(None),
            creative_items: RwLock::new(Vec::new()),
            custom_key_to_index: RwLock::new(HashMap::new()),
            physics_by_key: RwLock::new(HashMap::new()),
            server_variant_models: RwLock::new(HashMap::new()),
            vanilla_models: RwLock::new(HashMap::new()),
            vanilla_blockstate_json: RwLock::new(HashMap::new()),
            vanilla_spec_cache: Mutex::new(HashMap::new()),
            declared_blocks: AtomicU32::new(0),
            warned_facts: AtomicBool::new(false),
            tick_counter: AtomicU64::new(0),
        }
    }

    fn config_snapshot(&self) -> ModConfig {
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn ensure_loaded_config(&self, inst: &Path) {
        let _ = self.instance_dir.set(inst.to_path_buf());
        let path = config_path(inst);
        let (cfg, warnings) = load_config(&path);
        for w in warnings {
            eprintln!("[CraftEngine] config warning: {w}");
        }
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = cfg;
    }

    fn reload_config_from_disk(&self, host: &mut dyn ClientHost) -> Result<(), String> {
        let inst = self
            .instance_dir
            .get()
            .cloned()
            .ok_or_else(|| "instance directory not initialized".to_owned())?;
        let path = config_path(&inst);
        let previous = self.config_snapshot();
        let (mut cfg, warnings) = match fs::read_to_string(&path) {
            Ok(text) => ModConfig::parse_yaml(&text, &previous),
            Err(e) => return Err(format!("read {}: {e}", path.display())),
        };
        for w in warnings {
            eprintln!("[CraftEngine] reload warning: {w}");
        }
        cfg.server_side_blocks = cfg.server_side_blocks.min(PACKED_BLOCK_STATES_MAX);
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        s.cancel_enabled_runtime = cfg.enable_cancel_block_update;
        let armed = s.client_update_cancel_armed();
        drop(s);
        if armed && !previous.enable_cancel_block_update {
            let _ = send_raw_channel(host, proto::CH_CANCEL_UPDATE_REQ, &[]);
        }
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = cfg.clone();
        self.sync_settings_to_host(host);
        self.recompute_physics_cache(host);
        Ok(())
    }

    fn sync_settings_to_host(&self, host: &dyn ClientHost) {
        let cfg = self.config_snapshot();
        let values = [
            (SETTING_ENABLE_CUSTOM_BLOCK, cfg.enable_client_custom_block.to_string()),
            (SETTING_CANCEL_BLOCK_UPDATE, cfg.enable_cancel_block_update.to_string()),
            (SETTING_SERVER_SIDE_BLOCKS, cfg.server_side_blocks.to_string()),
            (
                SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN,
                cfg.disable_resource_pack_loading_screen.to_string(),
            ),
            (
                SETTING_FORCE_GHOST_COUNT,
                cfg.force_ghost_recipe_show_input_itemstack_count.to_string(),
            ),
        ];
        for (k, v) in values {
            host.set_setting(MOD_ID, k, &v);
        }
    }

    fn session_installed(&self) -> bool {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).server_installed
    }

    fn facts_table(&self) -> Option<Arc<VanillaStateTable>> {
        if let Some(cached) = self.facts.get() {
            return cached.clone();
        }
        let inst = self.instance_dir.get().map(PathBuf::as_path);
        let exe = std::env::current_exe().ok();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let loaded = find_and_parse_facts(exe.as_deref(), inst, &cwd);
        let value = match loaded {
            Ok((_p, table)) => Some(Arc::new(table)),
            Err(e) => {
                if !self.warned_facts.swap(true, Ordering::SeqCst) {
                    eprintln!("[CraftEngine] could not load vanilla facts.json ({e}); vanilla state lookup limited");
                }
                None
            }
        };
        let _ = self.facts.set(value.clone());
        value
    }

    fn send_login_sequence(&self, host: &mut dyn ClientHost) {
        let cfg = self.config_snapshot();
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if !s.in_play_session {
            return;
        }
        // Horizon's runtime registry already includes our `N` single-state placeholder blocks,
        // so vanilla_size = current registry size - declared custom block states.
        let registry_size = host.block_state_registry_size();
        let n_declared = self.declared_blocks.load(Ordering::SeqCst).min(registry_size);
        let vanilla_size = registry_size - n_declared;
        let block_list_size = registry_size;

        if vanilla_size < cfg.server_side_blocks {
            // Never send a bogus enable packet: server kicks if currentSize < vanillaSize.
            return;
        }
        let payloads = build_login_payloads(&cfg, vanilla_size, block_list_size);
        let mut sent_any = false;
        for p in payloads {
            if send_raw_channel(host, p.channel, &p.data).is_ok() {
                sent_any = true;
            }
        }
        if sent_any {
            s.handshake_attempts = s.handshake_attempts.saturating_add(1);
        }
    }

    fn recompute_physics_cache(&self, host: &dyn ClientHost) {
        let mappings = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .visual_mappings
            .clone();
        if mappings.is_empty() {
            return;
        }
        let Some(table) = self.facts_table() else {
            return;
        };
        let bs_host = host.block_states();
        let mut physics_map = HashMap::new();
        let mut block_keys = HashMap::new();
        for (i, vanilla_id) in mappings.iter().enumerate() {
            if *vanilla_id < 0 || (*vanilla_id as usize) >= table.vanilla_state_count() {
                continue;
            }
            let idx_u32 = match u32::try_from(i) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let Some(custom_bs) = host.block_state_id(&custom_block_id(idx_u32)) else {
                continue;
            };
            let ckey = custom_bs.block();
            block_keys.insert(ckey, i);
            if physics_map.contains_key(&ckey) {
                continue;
            }
            let Some((b_id, props)) = table.lookup(*vanilla_id) else {
                continue;
            };
            let state_str = if props.is_empty() {
                b_id.clone()
            } else {
                let kv = props
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{b_id}[{kv}]")
            };
            if let Some(vbs) = host.block_state_id(&state_str)
                && let (Some(fr), Some(snd)) = (bs_host.friction(vbs), bs_host.sound(vbs)) {
                    let speed = bs_host.speed_factor(vbs).unwrap_or(1.0);
                    let jump = bs_host.jump_factor(vbs).unwrap_or(1.0);
                    physics_map.insert(ckey, CachedPhysics { friction: fr, sound: snd, speed_factor: speed, jump_factor: jump });
                }
        }
        *self.custom_key_to_index.write().unwrap_or_else(|e| e.into_inner()) = block_keys;
        *self.physics_by_key.write().unwrap_or_else(|e| e.into_inner()) = physics_map;
    }

    fn rebuild_item_id_cache(&self, host: &dyn ClientHost) {
        let mut cache = self.item_id_cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.is_some() {
            return;
        }
        let Some(reg) = Identifier::parse("minecraft:item").ok() else {
            return;
        };
        let mut map = HashMap::new();
        for id in host.item_ids() {
            if let Some(num) = host.registry_protocol_id(&reg, &id)
                && let Some(key) = host.item_key(&id) {
                    map.insert(num, key);
                }
        }
        *cache = Some(map);
    }

    fn apply_creative_tab_packet(&self, host: &dyn ClientHost, data: &[u8]) {
        let Ok((action, body)) = proto::decode_tab_header(data) else {
            eprintln!("[CraftEngine] invalid creative_mode_tab_items header; ignored");
            return;
        };
        self.rebuild_item_id_cache(host);
        let id_map = self.item_id_cache.lock().unwrap_or_else(|e| e.into_inner());
        let mut decoded_stacks = Vec::new();
        if action != proto::TabAction::Clear {
            let wire_list = match item_wire::decode_item_list(body) {
                Ok(list) => list,
                Err(e) => {
                    eprintln!("[CraftEngine] creative_mode_tab_items decode failed: {e}");
                    return;
                }
            };
            for ws in wire_list {
                if ws.item_num < 0 || ws.count <= 0 {
                    continue;
                }
                let Some(id_map) = id_map.as_ref() else { continue };
                let Some(key) = id_map.get(&ws.item_num).copied() else {
                    continue;
                };
                let count = ws.count.max(1) as u32;
                if let Some(mut stack) = ItemStack::new(key, count) {
                    if !ws.patch.is_empty() && stack.set_components(ws.patch).is_err() {
                        // Retry on a clean stack without conflicting patches so item still appears.
                        if let Some(mut fallback) = ItemStack::new(key, count) {
                            let _ = fallback.set_components(Compound::new());
                            stack = fallback;
                        }
                    }
                    decoded_stacks.push(stack);
                }
            }
        }
        drop(id_map);

        let mut current = self.creative_items.write().unwrap_or_else(|e| e.into_inner());
        let next = match action {
            proto::TabAction::Add => {
                let mut merged = current.clone();
                merged.extend(decoded_stacks);
                merged
            }
            proto::TabAction::Clear => Vec::new(),
            proto::TabAction::Set => decoded_stacks,
        };
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        s.apply_tab_action(action, Vec::new());
        // Mirror exact counts in session raw list for consistency (decoded stacks are authoritative).
        s.creative_items_raw = next.iter().map(|st| (0, st.count() as i32, Vec::new())).collect();
        drop(s);
        *current = next;
        // Upstream resets selected tab to default when list becomes empty; Horizon has no
        // public selected-creative-tab setter (documented difference D6).
        let _ = session::should_reset_selected_tab(current.is_empty());
    }

    fn is_custom_tab(tab: &str) -> bool {
        tab == CUSTOM_TAB_ID || tab == "craftengine:tab" || tab.ends_with(":tab") && tab.starts_with("craftengine:")
    }

    fn refresh_models_from_context(&self, ctx: &ClientReloadContext) {
        let mut variants: HashMap<usize, ModelSpec> = HashMap::new();
        let mut vanilla_json: HashMap<String, Arc<String>> = HashMap::new();
        let ids: Vec<Identifier> = ctx.list().cloned().collect();
        for id in &ids {
            let Some(bytes) = ctx.read(id) else { continue };
            // ClientReloadContext keys strip the "blockstates/" directory and ".json" suffix.
            if id.namespace() == "craftengine" {
                if let Some(idx) = server_blockstate_index(id.namespace(), id.path())
                    && idx < PACKED_BLOCK_STATES_MAX as usize
                    && let Some(spec) = parse_server_variant_model(bytes)
                {
                    variants.insert(idx, spec);
                }
            } else if let Ok(text) = std::str::from_utf8(bytes) {
                vanilla_json.insert(
                    format!("{}:{}", id.namespace(), id.path()),
                    Arc::new(text.to_owned()),
                );
            }
        }

        // Pre-resolve vanilla blockstate models for any visual mappings already known.
        let mappings = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .visual_mappings
            .clone();
        let mut vanilla_models: HashMap<i32, ModelSpec> = HashMap::new();
        if let Some(table) = self.facts_table() {
            for vid in mappings.iter().copied() {
                if vid < 0 || vanilla_models.contains_key(&vid) {
                    continue;
                }
                let Some((b_id, props)) = table.lookup(vid) else { continue };
                if let Some(text) = vanilla_json.get(b_id.as_str())
                    && let Some(spec) = resolve_blockstate_model(text.as_str(), props)
                {
                    vanilla_models.insert(vid, spec);
                }
            }
        }

        *self.server_variant_models.write().unwrap_or_else(|e| e.into_inner()) = variants;
        *self.vanilla_models.write().unwrap_or_else(|e| e.into_inner()) = vanilla_models;
        *self.vanilla_blockstate_json.write().unwrap_or_else(|e| e.into_inner()) = vanilla_json;
        self.vanilla_spec_cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

const PACKED_BLOCK_STATES_MAX: u32 = config::PACKED_BLOCK_STATES;

struct VisualReloadListener {
    core: Arc<Core>,
}

impl ClientReloadListener for VisualReloadListener {
    fn prepare(
        &self,
        context: &ClientReloadContext,
    ) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        self.core.refresh_models_from_context(context);
        Ok(<dyn ReloadApply>::new(|| {}))
    }
}

struct VisualPhysicsPart {
    core: Arc<Core>,
}

#[mod_api::horizon_part]
impl BlockPart for VisualPhysicsPart {
    fn friction(&self, _: &dyn LoopContext, event: &mut mod_api::FrictionEvent<'_>) {
        let map = self.core.physics_by_key.read().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = map.get(&event.state.block()) {
            event.friction = p.friction;
        }
    }

    fn sound_type(&self, _: &dyn LoopContext, event: &mut mod_api::SoundTypeEvent<'_>) {
        let map = self.core.physics_by_key.read().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = map.get(&event.state.block()) {
            *event.sound = p.sound.clone();
        }
    }

    fn block_speed_factor(&self, _: &dyn LoopContext, event: &mut mod_api::BlockSpeedFactorEvent) {
        let map = self.core.physics_by_key.read().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = map.get(&event.state.block()) {
            event.factor = p.speed_factor;
        }
    }

    fn block_jump_factor(&self, _: &dyn LoopContext, event: &mut mod_api::BlockJumpFactorEvent) {
        let map = self.core.physics_by_key.read().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = map.get(&event.state.block()) {
            event.factor = p.jump_factor;
        }
    }
}

fn should_cancel_reload_overlay(cfg: &ModConfig) -> bool {
    cfg.disable_resource_pack_loading_screen
}

fn preferred_model_for_custom_index(
    index: usize,
    mappings: &[i32],
    vanilla_models: &HashMap<i32, ModelSpec>,
    server_variants: &HashMap<usize, ModelSpec>,
) -> ModelSpec {
    if let Some(vid) = mappings.get(index).filter(|v| **v >= 0)
        && let Some(spec) = vanilla_models.get(vid) {
            return spec.clone();
        }
    if let Some(spec) = server_variants.get(&index) {
        return spec.clone();
    }
    ModelSpec::fallback_stone()
}

fn model_for_vanilla_id(
    vid: i32,
    vanilla_json: &HashMap<String, Arc<String>>,
    facts: Option<&VanillaStateTable>,
    cache: &Mutex<VanillaSpecCache>,
) -> Option<ModelSpec> {
    let (b_id, props) = facts?.lookup(vid)?.clone();
    let key = (b_id.clone(), props.clone());
    if let Some(cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return cached.clone();
    }
    let resolved = vanilla_json
        .get(&b_id)
        .and_then(|text| resolve_blockstate_model(text.as_str(), &props));
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, resolved.clone());
    resolved
}

pub struct CraftEngineMod {
    core: Arc<Core>,
}

impl Default for CraftEngineMod {
    fn default() -> Self {
        Self::new()
    }
}

impl CraftEngineMod {
    pub fn new() -> Self {
        Self {
            core: Arc::new(Core::new()),
        }
    }
}

fn instance_dir_to_path(dir: &mod_api::InstanceDirectory) -> Option<PathBuf> {
    match dir {
        #[cfg(unix)]
        mod_api::InstanceDirectory::Unix(bytes) => {
            use std::os::unix::ffi::OsStringExt;
            Some(PathBuf::from(std::ffi::OsString::from_vec(bytes.clone())))
        }
        #[cfg(windows)]
        mod_api::InstanceDirectory::Windows(units) => {
            use std::os::windows::ffi::OsStringExt;
            Some(PathBuf::from(std::ffi::OsString::from_wide(units)))
        }
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

fn build_custom_payload_body(channel: &str, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(channel.len() + data.len() + 5);
    proto::push_varint(&mut out, channel.len() as i32);
    out.extend_from_slice(channel.as_bytes());
    out.extend_from_slice(data);
    out
}

fn send_raw_channel(host: &mut dyn ClientHost, channel: &str, data: &[u8]) -> Result<(), mod_api::SendPacketError> {
    let Some(id) = Identifier::parse("minecraft:custom_payload").ok() else {
        return Err(mod_api::SendPacketError::NotInPlay);
    };
    host.send_packet(ServerboundPlayPacket::new(id, build_custom_payload_body(channel, data)))
}

#[mod_api::horizon_mod]
impl Hooks for CraftEngineMod {
    fn blocks(&self, cx: &RegistrationContext, event: &mut mod_api::BlocksEvent<'_>) {
        if let Ok(dir) = cx.instance_dir()
            && let Some(path) = instance_dir_to_path(dir) {
                self.core.ensure_loaded_config(&path);
            }
        let n = self.core.config_snapshot().server_side_blocks.min(PACKED_BLOCK_STATES_MAX);
        event.blocks.reserve(n as usize);
        for i in 0..n {
            let mut b = mod_api::Block::new(custom_block_id(i), "minecraft:stone").with_item(false);
            b.properties.occludes = Some(false);
            event.blocks.push(b);
        }
        self.core.declared_blocks.store(n, Ordering::SeqCst);
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, cx: &RegistrationContext) {
        if let Ok(dir) = cx.instance_dir()
            && let Some(path) = instance_dir_to_path(dir)
                && !self.core.instance_dir.get().is_some() {
                    self.core.ensure_loaded_config(&path);
                }

        // Native Options -> Mods -> craftengine -> Config settings page (replaces Cloth Config + Mod Menu).
        let _ = r.register_setting(
            mod_api::SettingSpec::toggle(
                SETTING_ENABLE_CUSTOM_BLOCK,
                "option.craftengine.enable_network",
                false,
            )
            .tooltip("tooltip.craftengine.enable_network"),
        );
        let _ = r.register_setting(
            mod_api::SettingSpec::toggle(
                SETTING_CANCEL_BLOCK_UPDATE,
                "option.craftengine.enable_cancel_block_update",
                false,
            )
            .tooltip("tooltip.craftengine.enable_cancel_block_update"),
        );
        let _ = r.register_setting(
            mod_api::SettingSpec::range(
                SETTING_SERVER_SIDE_BLOCKS,
                "option.craftengine.server_side_blocks",
                0.0,
                PACKED_BLOCK_STATES_MAX as f64,
                100.0,
                config::DEFAULT_SERVER_SIDE_BLOCKS as f64,
            )
            .tooltip("tooltip.craftengine.server_side_blocks"),
        );
        let _ = r.register_setting(
            mod_api::SettingSpec::toggle(
                SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN,
                "option.craftengine.disable_resourcepack_loading_screen",
                false,
            )
            .tooltip("tooltip.craftengine.disable_resourcepack_loading_screen"),
        );
        let _ = r.register_setting(
            mod_api::SettingSpec::toggle(
                SETTING_FORCE_GHOST_COUNT,
                "option.craftengine.force_ghost_recipe_show_input_itemstack_count",
                false,
            )
            .tooltip("tooltip.craftengine.force_ghost_recipe_show_input_itemstack_count"),
        );

        // Attach physics/sound override parts to every declared placeholder block.
        let n = self.core.config_snapshot().server_side_blocks.min(PACKED_BLOCK_STATES_MAX);
        let mut key_map = HashMap::with_capacity(n as usize);
        for i in 0..n {
            let id_str = custom_block_id(i);
            let key = r.block_key(&id_str);
            key_map.insert(key, i as usize);
            r.block_part(key, VisualPhysicsPart { core: self.core.clone() });
        }
        *self.core.custom_key_to_index.write().unwrap_or_else(|e| e.into_inner()) = key_map;
    }

    fn add_pack_finders(&self, _side: HostSide, event: &mut mod_api::AddPackFindersEvent<'_>) {
        if event.packs.pack_type() != PackType::ClientResources {
            return;
        }
        let Some(loc) = Identifier::parse(VISUAL_PACK_LOCATION).ok() else {
            return;
        };
        let mut reg = PackRegistration::new(
            loc,
            PackType::ClientResources,
            Text::literal(session::CUSTOM_TAB_TITLE),
        );
        reg.source = PackSource::BuiltIn;
        reg.always_active = true;
        reg.hidden = true;
        reg.position = PackPosition::Bottom;
        if let Err(e) = event.packs.add_pack_finders(reg) {
            eprintln!("[CraftEngine] failed to register built-in visual blockstate pack: {e:?}");
        }
    }

    fn add_client_reload_listeners(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::AddClientReloadListenersEvent<'_>,
    ) {
        if let Ok(conv) = FileToIdConverter::json("blockstates")
            && let Ok(id) = Identifier::parse(RELOAD_LISTENER_ID) {
                let listener = Arc::new(VisualReloadListener { core: self.core.clone() });
                if let Err(e) = event.listeners.add_listener(id, conv, listener) {
                    eprintln!("[CraftEngine] failed to add reload listener: {e:?}");
                }
            }
    }

    fn register_block_state_models(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::RegisterBlockStateModelsEvent<'_>,
    ) {
        event.definitions.push(VISUAL_DEFINITION_TYPE.to_owned());
    }

    fn instantiate_block_state_definition(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::InstantiateBlockStateDefinitionEvent<'_>,
    ) {
        if event.definition_type != VISUAL_DEFINITION_TYPE {
            return;
        }
        if event.states.is_empty() {
            event.models.push(BlockStateModelPick::Refuse {
                reason: "custom placeholder block has no states".into(),
            });
            return;
        }
        let Some(index) = custom_index_from_block_path(event.block.path()) else {
            event.models.push(BlockStateModelPick::Refuse {
                reason: "not a craftengine placeholder block".into(),
            });
            return;
        };
        let mappings = self.core.session.lock().unwrap_or_else(|e| e.into_inner()).visual_mappings.clone();
        let vanilla_models = self.core.vanilla_models.read().unwrap_or_else(|e| e.into_inner());
        let vanilla_json = self.core.vanilla_blockstate_json.read().unwrap_or_else(|e| e.into_inner());
        let variants = self.core.server_variant_models.read().unwrap_or_else(|e| e.into_inner());
        let table = self.core.facts_table();
        let fallback = preferred_model_for_custom_index(index, &mappings, &vanilla_models, &variants);
        let spec = match mappings.get(index).filter(|v| **v >= 0) {
            Some(vid) if !vanilla_models.contains_key(vid) => {
                model_for_vanilla_id(*vid, &vanilla_json, table.as_deref(), &self.core.vanilla_spec_cache)
                    .unwrap_or(fallback)
            }
            _ => fallback,
        };

        event.models.push(BlockStateModelPick::Model {
            state: 0,
            model: spec.model,
            turns: spec.turns,
            uvlock: spec.uvlock,
        });
    }

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingInEvent) {
        self.apply_translations(host);
        self.core.rebuild_item_id_cache(host);
        self.core.facts_table();
        {
            let mut s = self.core.session.lock().unwrap_or_else(|e| e.into_inner());
            s.on_login(&self.core.config_snapshot());
        }
        // Upstream sends handshake on configuration START; Horizon's send_packet requires Play
        // (`remote.joined && reconfiguring.is_none()`), so send on Play login and retry on ticks.
        self.core.send_login_sequence(host);
    }

    fn client_level_load(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientLevelLoadEvent<'_>) {
        let s = self.core.session.lock().unwrap_or_else(|e| e.into_inner());
        let need = !s.in_play_session || s.handshake_attempts == 0;
        drop(s);
        if need {
            self.core.session.lock().unwrap_or_else(|e| e.into_inner()).in_play_session = true;
            self.core.send_login_sequence(host);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPreEvent) {
        let tick = self.core.tick_counter.fetch_add(1, Ordering::Relaxed);
        let retry_due = {
            let s = self.core.session.lock().unwrap_or_else(|e| e.into_inner());
            s.in_play_session
                && tick.is_multiple_of(VISUAL_BATCH_RETRY_INTERVAL)
                && s.handshake_attempts < MAX_HANDSHAKE_RETRIES
                && s.visual_mappings.is_empty()
        };
        if retry_due {
            self.core.send_login_sequence(host);
        }
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        let Some(payload) = event.packet.custom_payload.as_ref() else {
            return;
        };
        match payload.channel.as_str() {
            proto::CH_VISUAL_BATCH_START => match proto::decode_batch_start(&payload.data) {
                Ok(size) => {
                    self.core
                        .session
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .handle_visual_batch_start(size);
                }
                Err(e) => eprintln!("[CraftEngine] visual_block_state_batch_start decode error: {e}"),
            },
            proto::CH_VISUAL_BLOCK_STATES => match proto::decode_visual_chunk(&payload.data) {
                Ok((start, values)) => {
                    self.core
                        .session
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .handle_visual_chunk(start, &values);
                }
                Err(e) => eprintln!("[CraftEngine] visual_block_states decode error: {e}"),
            },
            proto::CH_VISUAL_BATCH_FINISHED => {
                let finished = self
                    .core
                    .session
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .handle_visual_batch_finished();
                if let Some(table) = finished {
                    self.core
                        .session
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .visual_mappings = table;
                    self.core.recompute_physics_cache(host);
                }
            }
            proto::CH_CANCEL_UPDATE_RESP => {
                self.core
                    .session
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .on_cancel_update_response(&self.core.config_snapshot());
            }
            proto::CH_CREATIVE_TAB_ITEMS => {
                self.core.apply_creative_tab_packet(host, &payload.data);
            }
            _ => {}
        }
    }

    fn client_disconnecting(&self, _host: &dyn ClientHost, _event: &mut mod_api::ClientDisconnectingEvent) {
        self.core.session.lock().unwrap_or_else(|e| e.into_inner()).on_disconnect();
        self.core.creative_items.write().unwrap_or_else(|e| e.into_inner()).clear();
        self.core.physics_by_key.write().unwrap_or_else(|e| e.into_inner()).clear();
        self.core.server_variant_models.write().unwrap_or_else(|e| e.into_inner()).clear();
        self.core.vanilla_models.write().unwrap_or_else(|e| e.into_inner()).clear();
        self.core.vanilla_blockstate_json.write().unwrap_or_else(|e| e.into_inner()).clear();
        self.core.vanilla_spec_cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.core.item_id_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn client_level_unload(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientLevelUnloadEvent<'_>) {
        self.core.session.lock().unwrap_or_else(|e| e.into_inner()).in_play_session = false;
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingOutEvent) {
        self.core.session.lock().unwrap_or_else(|e| e.into_inner()).on_disconnect();
        self.core.creative_items.write().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn build_creative_mode_tab_contents(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut mod_api::BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if !Core::is_custom_tab(event.tab) {
            return;
        }
        let items = self.core.creative_items.read().unwrap_or_else(|e| e.into_inner());
        event.items.extend(items.iter().cloned());
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        if event.mod_id != MOD_ID {
            return;
        }
        let mut cfg = self.core.config_snapshot();
        let old_cancel = cfg.enable_cancel_block_update;
        match event.key {
            SETTING_ENABLE_CUSTOM_BLOCK => {
                if let Some(v) = host.setting_bool(event.key) {
                    cfg.enable_client_custom_block = v;
                }
            }
            SETTING_CANCEL_BLOCK_UPDATE => {
                if let Some(v) = host.setting_bool(event.key) {
                    cfg.enable_cancel_block_update = v;
                }
            }
            SETTING_SERVER_SIDE_BLOCKS => {
                if let Some(v) = host.setting_f64(event.key) {
                    cfg.server_side_blocks = ModConfig::clamp_server_side_blocks(v.round() as i64)
                        .min(PACKED_BLOCK_STATES_MAX);
                }
            }
            SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN => {
                if let Some(v) = host.setting_bool(event.key) {
                    cfg.disable_resource_pack_loading_screen = v;
                }
            }
            SETTING_FORCE_GHOST_COUNT => {
                if let Some(v) = host.setting_bool(event.key) {
                    cfg.force_ghost_recipe_show_input_itemstack_count = v;
                }
            }
            _ => return,
        }
        let mut s = self.core.session.lock().unwrap_or_else(|e| e.into_inner());
        s.cancel_enabled_runtime = cfg.enable_cancel_block_update;
        drop(s);

        if !old_cancel && cfg.enable_cancel_block_update && self.core.session_installed() {
            let _ = send_raw_channel(host, proto::CH_CANCEL_UPDATE_REQ, &[]);
        }

        if let Some(inst) = self.core.instance_dir.get()
            && let Err(e) = save_config(&config_path(inst), &cfg) {
                eprintln!("[CraftEngine] failed to save config: {e}");
            }
        *self.core.config.write().unwrap_or_else(|e| e.into_inner()) = cfg;
    }

    fn reload_overlay(&self, _host: &dyn ClientHost, event: &mut mod_api::ReloadOverlayEvent<'_>) -> Flow {
        let _ = event.progress;
        if should_cancel_reload_overlay(&self.core.config_snapshot()) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        event.commands.extend([
            mod_api::Command::new("craftengine-client reload"),
            mod_api::Command::new("cec reload"),
            mod_api::Command::new("craftengine-client settings"),
            mod_api::Command::new("cec settings"),
        ]);
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> Flow {
        match parse_command(event.command) {
            Some(CecCommand::Reload) => {
                match self.core.reload_config_from_disk(host) {
                    Ok(()) => {
                        self.apply_translations(host);
                        let msg = host
                            .translate("craftengine.reload.success")
                            .unwrap_or_else(|| "The configuration file has been reloaded.".to_owned());
                        let _ = host.chat_line(Text::literal(msg));
                    }
                    Err(e) => {
                        eprintln!("[CraftEngine] reload failed: {e}");
                        let _ = host.chat_line(Text::literal(format!("CraftEngine reload failed: {e}")));
                    }
                }
                Flow::Cancel
            }
            Some(CecCommand::OpenSettings) => {
                let _ = host.open_mod_settings(MOD_ID);
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }
}


impl CraftEngineMod {
    fn apply_translations(&self, host: &dyn ClientHost) {
        let _ = host.set_translations("en_us", &i18n::en_us());
        let _ = host.set_translations("zh_cn", &i18n::zh_cn());
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_overlay_cancellation_follows_config_flag() {
        let mut cfg = ModConfig::default();
        assert!(!should_cancel_reload_overlay(&cfg));
        cfg.disable_resource_pack_loading_screen = true;
        assert!(should_cancel_reload_overlay(&cfg));
    }

    #[test]
    fn vanilla_custom_payload_body_frames_channel_length_and_bytes() {
        let body = build_custom_payload_body("craftengine:handshake", &[1, 0, 2]);
        assert_eq!(body[0], (b"craftengine:handshake".len() as u8));
        assert_eq!(&body[1..1 + b"craftengine:handshake".len()], b"craftengine:handshake");
        assert_eq!(&body[1 + b"craftengine:handshake".len()..], &[1, 0, 2]);
    }

    #[test]
    fn creative_tab_filter_matches_craftengine_tab_only() {
        assert!(Core::is_custom_tab("craftengine:tab"));
        assert!(!Core::is_custom_tab("minecraft:building_blocks"));
        assert!(!Core::is_custom_tab("othermod:tab"));
    }

    #[test]
    fn preferred_model_uses_vanilla_visual_mapping_before_server_json_and_stone() {
        let mut vanilla = HashMap::new();
        vanilla.insert(42, ModelSpec { model: "minecraft:block/note_block".into(), turns: [0, 1, 0], uvlock: true });
        let mut server = HashMap::new();
        server.insert(0usize, ModelSpec { model: "craftengine:block/custom".into(), turns: [0, 0, 0], uvlock: false });
        let m = vec![42, -1];
        let picked = preferred_model_for_custom_index(0, &m, &vanilla, &server);
        assert_eq!(picked.model, "minecraft:block/note_block");
        let fallback_server = preferred_model_for_custom_index(1, &[0, 1], &vanilla, &server);
        assert_eq!(fallback_server.model, ModelSpec::fallback_stone().model);
        let server_hit = preferred_model_for_custom_index(0, &[-1], &vanilla, &server);
        assert_eq!(server_hit.model, "craftengine:block/custom");
        let unmapped = preferred_model_for_custom_index(5, &m, &vanilla, &server);
        assert_eq!(unmapped.model, "minecraft:block/stone");
    }

    #[test]
    fn vanilla_model_for_late_mapping_uses_cached_blockstate_json_and_facts() {
        let facts_json = br#"{
            "states": [
                ["minecraft:stone", false, false, "Stone", "minecraft:stone"],
                ["minecraft:oak_log", false, false, "Oak Log", {"id": "minecraft:oak_log", "properties": {"axis": "y"}}]
            ]
        }"#;
        let table = VanillaStateTable::parse(facts_json).unwrap();
        let mut vanilla_json = HashMap::new();
        vanilla_json.insert("minecraft:oak_log".to_string(), Arc::new(
            r#"{"variants":{"axis=y":{"model":"minecraft:block/oak_log"},"axis=x":{"model":"minecraft:block/oak_log_horizontal"}}}"#.to_string(),
        ));
        let cache = Mutex::new(HashMap::new());
        let got = model_for_vanilla_id(1, &vanilla_json, Some(&table), &cache).unwrap();
        assert_eq!(got.model, "minecraft:block/oak_log");
        assert!(model_for_vanilla_id(0, &vanilla_json, Some(&table), &cache).is_none());
        assert!(model_for_vanilla_id(99, &vanilla_json, Some(&table), &cache).is_none());
    }
}

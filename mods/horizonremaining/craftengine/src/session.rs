//! Pure session state machine, creative tab list merging, and command parsing.
//!
//! Mirrors upstream `NetworkManager.initChannel`, `BlockManager`, `ItemManager`,
//! `ClientboundCancelBlockUpdateResponsePacket`, `ModMenuIntegration`, and
//! `ReloadCommands` behaviours, unit-tested without a running game.

use crate::config::ModConfig;
use crate::proto::{
    self, TabAction, VisualAssembler, encode_cancel_block_update_request,
    encode_enable_client_custom_block, encode_handshake,
};

/// Custom creative tab id registered by `data/craftengine/horizon/creative_tab/tab.json`
/// (upstream `ItemManager` also uses `craftengine:tab`).
pub const CUSTOM_TAB_ID: &str = "craftengine:tab";
pub const CUSTOM_TAB_TITLE: &str = "CraftEngine";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundPayload {
    pub channel: &'static str,
    pub data: Vec<u8>,
}

/// Upstream `NetworkManager.initChannel`:
/// 1. always send `handshake(protocolVersion, blockListSize)`;
/// 2. if `enableClientCustomBlock`, send `enable_client_custom_block(vanillaSize, blockListSize)`;
/// 3. else if `enableCancelBlockUpdate`, send `cancel_block_update_request` (empty body).
pub fn build_login_payloads(
    cfg: &ModConfig,
    vanilla_size: u32,
    block_list_size: u32,
) -> Vec<OutboundPayload> {
    let mut out = vec![OutboundPayload {
        channel: proto::CH_HANDSHAKE,
        data: encode_handshake(block_list_size as i32),
    }];
    if cfg.enable_client_custom_block {
        out.push(OutboundPayload {
            channel: proto::CH_ENABLE_CUSTOM_BLOCK,
            data: encode_enable_client_custom_block(vanilla_size as i32, block_list_size as i32),
        });
    } else if cfg.enable_cancel_block_update {
        out.push(OutboundPayload {
            channel: proto::CH_CANCEL_UPDATE_REQ,
            data: encode_cancel_block_update_request(),
        });
    }
    out
}

#[derive(Debug)]
pub struct SessionState {
    pub server_installed: bool,
    /// Runtime mirror of `enableCancelBlockUpdate`, which upstream also flips
    /// to `true` (in memory only) on `cancel_block_update_response`.
    pub cancel_enabled_runtime: bool,
    pub in_play_session: bool,
    pub handshake_attempts: u32,
    pub visual_assembler: VisualAssembler,
    pub creative_items_raw: Vec<(i32, i32, Vec<u8>)>,
    pub visual_mappings: Vec<i32>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionState {
    pub fn new() -> Self {
        Self {
            server_installed: false,
            cancel_enabled_runtime: false,
            in_play_session: false,
            handshake_attempts: 0,
            visual_assembler: VisualAssembler::new(),
            creative_items_raw: Vec::new(),
            visual_mappings: Vec::new(),
        }
    }

    pub fn on_login(&mut self, cfg: &ModConfig) {
        self.server_installed = false;
        self.cancel_enabled_runtime = cfg.enable_cancel_block_update;
        self.in_play_session = true;
        self.handshake_attempts = 0;
        self.visual_assembler.reset();
        self.visual_mappings.clear();
    }

    /// Upstream `ClientboundCancelBlockUpdateResponsePacket.handle`.
    pub fn on_cancel_update_response(&mut self, cfg: &ModConfig) {
        self.cancel_enabled_runtime = true;
        self.server_installed = true;
        let _ = cfg;
    }

    /// Upstream guard shared by `BlockStateBaseMixin`, `FluidStateMixin`, `BaseRailBlockMixin`:
    /// `enableCancelBlockUpdate() && serverInstalled()`.
    pub fn client_update_cancel_armed(&self) -> bool {
        self.cancel_enabled_runtime && self.server_installed
    }

    pub fn on_disconnect(&mut self) {
        self.server_installed = false;
        self.in_play_session = false;
        self.handshake_attempts = 0;
        self.visual_assembler.reset();
        self.creative_items_raw.clear();
        self.visual_mappings.clear();
    }

    pub fn handle_visual_batch_start(&mut self, size: usize) -> bool {
        self.visual_assembler.batch_start(size)
    }

    pub fn handle_visual_chunk(&mut self, start: usize, values: &[i32]) -> bool {
        self.visual_assembler.receive_chunk(start, values)
    }

    /// Returns `Some(visual_mappings)` once per completed batch.
    pub fn handle_visual_batch_finished(&mut self) -> Option<Vec<i32>> {
        self.visual_assembler.finish()
    }

    pub fn apply_tab_action(
        &mut self,
        action: TabAction,
        list: Vec<(i32, i32, Vec<u8>)>,
    ) {
        match action {
            TabAction::Add => self.creative_items_raw.extend(list),
            TabAction::Clear => self.creative_items_raw.clear(),
            TabAction::Set => self.creative_items_raw = list,
        }
    }
}

/// Upstream `ItemManager.loadFromNetwork` / `clearCreativeTabItems`:
/// when the resulting list is empty (including `CLEAR`) upstream resets selected
/// tab to the default tab (`CreativeModeTabs.getDefaultTab()`).
pub fn should_reset_selected_tab(creative_items_is_empty: bool) -> bool {
    creative_items_is_empty
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CecCommand {
    Reload,
    OpenSettings,
}

/// Parse `craftengine-client` / alias `cec` commands (leading `/` optional).
pub fn parse_command(line: &str) -> Option<CecCommand> {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let mut parts = trimmed.split_whitespace();
    let root = parts.next()?;
    if root != "craftengine-client" && root != "cec" {
        return None;
    }
    match (parts.next(), parts.next()) {
        (Some("reload"), None) => Some(CecCommand::Reload),
        (Some("settings"), None) => Some(CecCommand::OpenSettings),
        _ => None,
    }
}

/// Translate vanilla block state string (`"minecraft:stone[axis=x]"` or
/// `"minecraft:stone"`) into `(block_identifier, properties map)`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_payloads_match_initchannel_four_branches() {
        // Default: handshake only
        let p = build_login_payloads(&ModConfig::default(), 24_000, 34_000);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].channel, proto::CH_HANDSHAKE);
        let mut r = proto::Reader::new(&p[0].data);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 34_000);

        // Custom blocks only -> handshake + enable
        let cfg_cb = ModConfig {
            enable_client_custom_block: true,
            ..ModConfig::default()
        };
        let p = build_login_payloads(&cfg_cb, 24_000, 34_000);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].channel, proto::CH_ENABLE_CUSTOM_BLOCK);

        // Cancel only -> handshake + cancel_request (empty)
        let cfg_cancel = ModConfig {
            enable_cancel_block_update: true,
            ..ModConfig::default()
        };
        let p = build_login_payloads(&cfg_cancel, 24_000, 24_000);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].channel, proto::CH_CANCEL_UPDATE_REQ);
        assert!(p[1].data.is_empty());

        // Both enabled -> custom block branch wins (`else if` in upstream)
        let both = ModConfig {
            enable_client_custom_block: true,
            enable_cancel_block_update: true,
            ..ModConfig::default()
        };
        let p = build_login_payloads(&both, 24_000, 34_000);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].channel, proto::CH_ENABLE_CUSTOM_BLOCK);
    }

    #[test]
    fn cancel_response_sets_runtime_flag_and_server_installed_without_touching_disk_cfg() {
        let cfg = ModConfig::default();
        let mut s = SessionState::new();
        s.on_login(&cfg);
        assert!(!s.client_update_cancel_armed());
        s.on_cancel_update_response(&cfg);
        assert!(s.server_installed);
        assert!(s.cancel_enabled_runtime);
        assert!(s.client_update_cancel_armed());
        assert!(!cfg.enable_cancel_block_update, "config struct unchanged");

        // disconnect resets session guard (upstream ClientPlayConnectionEvents.DISCONNECT)
        s.on_disconnect();
        assert!(!s.server_installed);
        assert!(!s.client_update_cancel_armed());
    }

    #[test]
    fn creative_tab_add_set_clear_semantics() {
        let mut s = SessionState::new();
        let item = |id| (id, 1, Vec::new());
        s.apply_tab_action(TabAction::Set, vec![item(1), item(2)]);
        assert_eq!(s.creative_items_raw.len(), 2);
        assert!(!should_reset_selected_tab(s.creative_items_raw.is_empty()));

        s.apply_tab_action(TabAction::Add, vec![item(3)]);
        assert_eq!(s.creative_items_raw.len(), 3);
        assert_eq!(s.creative_items_raw.last().unwrap().0, 3);

        s.apply_tab_action(TabAction::Set, vec![item(9)]);
        assert_eq!(s.creative_items_raw.len(), 1);
        assert_eq!(s.creative_items_raw[0].0, 9);

        s.apply_tab_action(TabAction::Clear, Vec::new());
        assert!(s.creative_items_raw.is_empty());
        assert!(should_reset_selected_tab(s.creative_items_raw.is_empty()));

        s.apply_tab_action(TabAction::Add, Vec::new());
        assert!(should_reset_selected_tab(s.creative_items_raw.is_empty()));
    }

    #[test]
    fn command_parser_supports_reload_settings_and_cec_alias() {
        assert_eq!(parse_command("craftengine-client reload"), Some(CecCommand::Reload));
        assert_eq!(parse_command("/craftengine-client reload"), Some(CecCommand::Reload));
        assert_eq!(parse_command("cec reload"), Some(CecCommand::Reload));
        assert_eq!(parse_command("cec settings"), Some(CecCommand::OpenSettings));
        assert_eq!(parse_command("/cec settings"), Some(CecCommand::OpenSettings));
        assert_eq!(parse_command("minekumusic reload"), None);
        assert_eq!(parse_command("cec reload extra"), None);
        assert_eq!(parse_command("cec"), None);
        assert_eq!(parse_command(""), None);
    }


    #[test]
    fn visual_batch_end_to_end_maps_server_index_to_visual_id() {
        let mut s = SessionState::new();
        assert!(s.handle_visual_batch_start(4));
        assert!(s.handle_visual_chunk(0, &[101, -1, 103, 104]));
        assert!(s.handle_visual_chunk(2, &[303]));
        let table = s.handle_visual_batch_finished().unwrap();
        assert_eq!(table, vec![101, -1, 303, 104]);
        assert!(s.handle_visual_batch_finished().is_none());
        s.on_disconnect();
        assert!(s.handle_visual_batch_finished().is_none());
    }
}

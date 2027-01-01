//! `ServerConfigData.kt`, `ClientConfigHandler.kt` and `ClientNetworkHandler.kt`: what a server
//! with the mod allows.
use std::cell::RefCell;
use std::rc::Rc;

use crate::malilib::config::ConfigFile;
use crate::malilib::json::Json;
use crate::mc::{self, tr};
use crate::options::{self, SERVER_ALLOW_LIST, SERVER_BLOCK_LIST, SERVER_LIST_MODE};

const PROTOCOL_VERSION: i32 = 1;
pub const CHANNEL: &str = "bedrock-miner:config_sync";
pub const SPECIAL_BLOCKS: [&str; 7] = [
    "minecraft:barrier",
    "minecraft:command_block",
    "minecraft:chain_command_block",
    "minecraft:repeating_command_block",
    "minecraft:structure_block",
    "minecraft:structure_void",
    "minecraft:jigsaw",
];

pub struct Config {
    pub has_mod: bool,
    pub block_list: Vec<String>,
    pub allow_list: Vec<String>,
    pub mode: String,
}

fn special() -> Vec<String> {
    SPECIAL_BLOCKS.map(String::from).to_vec()
}

impl Default for Config {
    fn default() -> Self {
        Self { has_mod: false, block_list: special(), allow_list: Vec::new(), mode: "ALLOWED".into() }
    }
}

thread_local!(static CONFIG: RefCell<Rc<Config>> = RefCell::default());

pub fn config() -> Rc<Config> {
    CONFIG.with_borrow(Rc::clone)
}

/// `applyFromPacket`: also shown in the config screen's Server tab.
fn apply(config: Config) {
    options::with(|c: &mut ConfigFile| {
        SERVER_BLOCK_LIST.set_list(c, &config.block_list);
        SERVER_ALLOW_LIST.set_list(c, &config.allow_list);
        let mode = if config.mode == "ALLOWED" { "ALLOWED" } else { "BLOCKED" };
        c.set(SERVER_LIST_MODE.section, SERVER_LIST_MODE.name, Json::Str(mode.to_string()));
    });
    CONFIG.set(Rc::new(config));
}

/// `resetOnDisconnect`.
pub fn reset() {
    apply(Config { has_mod: false, block_list: Vec::new(), allow_list: Vec::new(), mode: "BLOCKED".into() });
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn var_int(&mut self) -> Option<i32> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let (byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u32::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value as i32);
            }
        }
        None
    }
    fn utf(&mut self) -> Option<String> {
        let len = usize::try_from(self.var_int()?).ok()?;
        let (text, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
    fn set(&mut self) -> Option<Vec<String>> {
        let mut set = Vec::new();
        for _ in 0..self.var_int()? {
            let s = self.utf()?;
            if !set.contains(&s) {
                set.push(s);
            }
        }
        Some(set)
    }
}

/// `ConfigSyncPayload`: version, block list, allow list, mode.
fn read(data: &[u8]) -> Option<(i32, Config)> {
    let mut r = Reader(data);
    Some((r.var_int()?, Config { has_mod: true, block_list: r.set()?, allow_list: r.set()?, mode: r.utf()? }))
}

pub fn receive(data: &[u8]) {
    let Some((version, config)) = read(data) else { return };
    if version != PROTOCOL_VERSION {
        mc::chat(tr("bedrockminer.message.protocol_mismatch", &[&version, &PROTOCOL_VERSION]));
        return apply(Config { has_mod: true, ..Config::default() });
    }
    let names = |list: &[String]| {
        if list.is_empty() { tr("bedrockminer.message.empty", &[]) } else { list.iter().map(|b| mc::block_name(b)).collect::<Vec<_>>().join(", ") }
    };
    mc::chat(tr("bedrockminer.message.server_installed", &[]));
    mc::chat(tr("bedrockminer.message.server_block_list", &[&names(&config.block_list)]));
    mc::chat(tr("bedrockminer.message.server_allow_list", &[&names(&config.allow_list)]));
    mc::chat(tr("bedrockminer.message.server_block_list_mode", &[&config.mode]));
    apply(config);
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_servers_config() {
        let mut data = vec![1, 1, 3];
        data.extend(b"a:b");
        data.extend([0, 7]);
        data.extend(b"BLOCKED");
        let (version, c) = super::read(&data).unwrap();
        assert_eq!((version, c.block_list, c.allow_list.len(), c.mode.as_str()), (1, vec!["a:b".to_string()], 0, "BLOCKED"));
        assert!(super::read(&data[..6]).is_none());
    }
}

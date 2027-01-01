//! JackFredLib's GPS: which world this is, and the sidebar's and the player list's lines.
use crate::text::string;
use crate::util::sanitize;
use mod_api::*;
use std::sync::Mutex;

/// `Coordinate`. A realm cannot be joined here.
#[derive(Clone, Debug, PartialEq)]
pub enum Coordinate {
    Singleplayer { id: String, name: String },
    Multiplayer { id: String, name: String, address: String },
}

impl Coordinate {
    pub fn id(&self) -> &str {
        match self {
            Self::Singleplayer { id, .. } | Self::Multiplayer { id, .. } => id,
        }
    }
    pub fn friendly_name(&self) -> &str {
        match self {
            Self::Singleplayer { name, .. } | Self::Multiplayer { name, .. } => name,
        }
    }
    /// The record's `toString`.
    pub fn record(&self) -> String {
        let (id, name) = (self.id(), self.friendly_name());
        let own = name.split_once(": ").map_or(name, |n| n.1);
        match self {
            Self::Singleplayer { .. } => format!("Singleplayer[id={id}, userFriendlyName={name}, worldName={own}]"),
            Self::Multiplayer { address, .. } => {
                format!("Multiplayer[id={id}, userFriendlyName={name}, address={address}, serverEntryName={own}]")
            }
        }
    }
    /// `CoordinateGrabber.get`.
    pub fn current(h: &dyn ClientHost) -> Option<Self> {
        let server = h.client_session().client_server()?;
        let tr = |key: &str| string(h, &crate::util::tr(key));
        if server.integrated_local {
            let folder = server.save_folder?;
            let level = server.name.unwrap_or_else(|| folder.clone());
            return Some(Self::Singleplayer {
                id: format!("singleplayer/{}", sanitize(&folder)),
                name: format!("{}: {level}", tr("menu.singleplayer")),
            });
        }
        let address = server.address?;
        let name = server.name.unwrap_or_else(|| address.clone());
        Some(Self::Multiplayer {
            id: format!("multiplayer/{}", sanitize(&address)),
            name: format!("{}: {name}", tr("menu.multiplayer")),
            address,
        })
    }
}

/// The sidebar's title and rows from the top; filled by `src/native/sidebar.rs`.
static SIDEBAR: Mutex<Option<(String, Vec<String>)>> = Mutex::new(None);

pub fn set_sidebar(sidebar: Option<(String, Vec<String>)>) {
    *SIDEBAR.lock().unwrap_or_else(|e| e.into_inner()) = sidebar;
}
/// `ScoreboardUtils.getRow(0)`.
pub fn scoreboard_title(_h: &dyn ClientHost) -> Option<String> {
    SIDEBAR.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.0.clone())
}
/// `ScoreboardUtils.getRow(-1)`.
pub fn scoreboard_bottom(_h: &dyn ClientHost) -> Option<String> {
    let sidebar = SIDEBAR.lock().unwrap_or_else(|e| e.into_inner());
    sidebar.as_ref().map(|s| s.1.last().unwrap_or(&s.0).clone())
}

/// `PlayerListUtils.getPrefixed`: the rest of the first entry that starts with `prefix`.
pub fn player_list_entry(h: &dyn ClientHost, prefix: &str) -> Option<String> {
    let list = h.client_session().client_tab_list()?;
    let rows = list.entries.iter().map(|e| string(h, &e.display));
    rows.filter_map(|row| row.strip_prefix(prefix).map(str::to_owned)).next()
}

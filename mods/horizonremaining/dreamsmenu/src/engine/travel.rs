// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Where the player is in space: among their worlds, or among their servers.
use super::{
    Game,
    fnr_dreams_camera::Pose,
    fnr_dreams_debris::Tile,
    fnr_dreams_layout::Layout,
    fnr_dreams_orbit::Orbit,
    fnr_dreams_servers::{self as servers, Servers},
    fnr_dreams_worlds::{self as worlds, Worlds},
};
use horizon_client::title::Title;

pub enum Travel {
    Worlds(Worlds),
    Servers(Servers),
}

/// Begins the scene if one of the game's two lists was opened.
pub fn begin(title: Option<&Title>, room: &Layout, pose: Pose, tiles: &[Tile]) -> Option<Travel> {
    // The worlds' part remembers any other screen as the last one.
    if let Some(scene) = servers::begin(title, room, pose, tiles) {
        return Some(Travel::Servers(scene));
    }
    worlds::begin(title, room, pose, tiles).map(Travel::Worlds)
}

/// Tells that there is nothing to write over.
pub fn hide() {
    mod_dreamsmenu::worlds::show(None);
    mod_dreamsmenu::worlds::servers::show(None);
}

impl Travel {
    pub fn orbit(&mut self) -> &mut Orbit {
        match self {
            Self::Worlds(scene) => &mut scene.orbit,
            Self::Servers(scene) => &mut scene.orbit,
        }
    }

    /// Follows the game's screen and does what was asked. False once the scene is over.
    pub fn serve(&mut self, game: &mut Game<'_>, loads: bool) -> bool {
        let is_away = game.title.is_none() && !loads;
        match self {
            Self::Servers(scene) if is_away => scene.is_away(),
            _ if is_away => {}
            Self::Worlds(scene) => return worlds::serve(game, scene, loads),
            Self::Servers(scene) => return servers::serve(game, scene, loads),
        }
        true
    }

    /// Tells the mod what is to be written. `hides`: addresses are not to be seen.
    pub fn tell(&mut self, hides: bool, aspect: f32, gui: [f32; 2]) {
        match self {
            Self::Worlds(scene) => scene.tell(aspect, gui),
            Self::Servers(scene) => scene.tell(hides, aspect, gui),
        }
    }
}

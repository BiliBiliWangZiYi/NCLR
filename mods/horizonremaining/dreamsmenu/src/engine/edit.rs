// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Shows the mod's panels while the game's screens for editing or deleting a world are open, and
//! presses the buttons of those screens: the game itself renames, backs up and deletes.
use super::{Game, fnr_dreams_worlds::press};
use horizon_client::title::{Mode, Title};
use mod_dreamsmenu::{
    lang::game as words,
    worlds::{self, Act, Ask, Panel, icons},
};

const NO_ACCESS: &str = "selectWorld.access_failure";
/// The buttons of the game's two screens.
const BUTTONS: [&str; 9] =
    ["button-30", "button-31", "button-32", "button-33", "button-34", "button-35", "button-36", "button-37", "button-98"];

#[derive(Default)]
pub struct Desk {
    pub panel: Option<Panel>,
    /// One of these screens was there a frame ago.
    was_open: bool,
    /// The player was asked about optimizing.
    optimizes: bool,
    /// The folder of the world to delete.
    erases: Option<String>,
    /// What to say if the game can't do what it was asked last.
    wrong: &'static str,
}

pub enum Step {
    /// The game shows something else.
    Other,
    /// The planets stay as they are.
    Stays,
    /// The world in this folder is deleted.
    Gone(String),
}

impl Desk {
    pub fn serve(&mut self, game: &mut Game<'_>, asks: &[Ask]) -> Step {
        let Some(title) = game.title.as_mut() else { return Step::Other };
        let act = |folder: &str| {
            asks.iter().find_map(|ask| match ask {
                Ask::Press(of, act) if of == folder => Some(*act),
                _ => None,
            })
        };
        if matches!(title.mode, Mode::Edit { .. } | Mode::Delete { .. }) {
            hide_buttons(title);
        }
        match &mut title.mode {
            Mode::Edit { world, name, focused, adopt_regions } => {
                let folder = world.folder.clone();
                if let Some(typed) = worlds::typed_name(&folder) {
                    *name = typed;
                }
                // Or the game has no use for letters.
                *focused = true;
                self.optimizes = false;
                self.panel = Some(Panel::Edit {
                    name: name.clone(),
                    has_icon: title.saves.join(&folder).join("icon.png").is_file(),
                    offers_regions: *adopt_regions,
                    folder: folder.clone(),
                });
                if let Some(act) = act(&folder) {
                    self.press(game, act);
                }
            }
            Mode::Delete { world } => {
                let folder = world.folder.clone();
                let name = if world.name.is_empty() { folder.clone() } else { world.name.clone() };
                let place = title.saves.join(&folder);
                // The game stands still until the world is gone, so the panel said so a frame ago.
                if self.erases.take().is_some_and(|erased| erased == folder) {
                    self.press(game, Act::Erase);
                    if !place.exists() {
                        (self.panel, self.was_open) = (None, true);
                        return Step::Gone(folder);
                    }
                } else {
                    match act(&folder) {
                        Some(Act::Erase) => self.erases = Some(folder.clone()),
                        Some(Act::Cancel) => title.escape(),
                        _ => {}
                    }
                }
                self.panel = Some(Panel::Delete { folder, name, busy: self.erases.is_some() });
            }
            Mode::Error { message, return_to, .. }
                if self.was_open && matches!(**return_to, Mode::Edit { .. } | Mode::Delete { .. } | Mode::Main) =>
            {
                eprintln!("dreamsmenu: the game couldn't do that to the world: {message}");
                worlds::say(words(self.wrong));
                if matches!(**return_to, Mode::Main) {
                    title.enter_singleplayer();
                } else {
                    title.escape();
                }
            }
            // The game leaves for its title when it can't.
            Mode::Main if self.optimizes => {
                self.optimizes = false;
                worlds::say(words("dreamsmenu.space.optimize_failed"));
                title.enter_singleplayer();
            }
            // These have no panel in the original either.
            Mode::OptimizeConfirm { .. } => (self.panel, self.optimizes) = (None, true),
            Mode::Optimize { .. } | Mode::AdoptBiomeRegions { .. } => self.panel = None,
            Mode::Backup { .. } | Mode::Error { .. } if self.was_open => self.panel = None,
            _ => {
                *self = Self::default();
                return Step::Other;
            }
        }
        self.was_open = true;
        Step::Stays
    }

    /// Gives the game's screen its buttons back, if a panel is over it.
    pub fn free_buttons(&self, game: &mut Game<'_>) {
        if let Some(title) = game.title.as_mut().filter(|_| self.panel.is_some()) {
            title.clear_removed_children();
        }
    }

    fn press(&mut self, game: &mut Game<'_>, act: Act) {
        self.wrong = match act {
            Act::Backups => "dreamsmenu.space.backup_folder_failed",
            Act::Erase => "selectWorld.delete_failure",
            _ => NO_ACCESS,
        };
        self.free_buttons(game);
        press(game, None, &[button(act)]);
        if let Some(title) = game.title.as_mut() {
            hide_buttons(title);
        }
        if act == Act::ResetIcon {
            icons::forget();
        }
    }
}

/// A controller's clicks come to the game past the mods, and would press what can't be seen.
fn hide_buttons(title: &mut Title) {
    title.set_removed_children(BUTTONS.map(str::to_owned).into());
}

/// The game's name for the button that does it.
fn button(act: Act) -> &'static str {
    match act {
        Act::ResetIcon => "button-30",
        Act::Folder => "button-31",
        Act::Backup => "button-32",
        Act::Backups => "button-33",
        Act::Optimize => "button-34",
        Act::Save => "button-35",
        Act::Cancel => "button-36",
        Act::Erase => "button-37",
        Act::Regions => "button-98",
    }
}

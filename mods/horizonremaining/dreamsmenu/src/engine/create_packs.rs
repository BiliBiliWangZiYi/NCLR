// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The data packs a new world can have, in the game's own model of its screen for them.
use super::Game;
use horizon_client::{
    datapack,
    pack_screen::{Compat, PackInfo, Source},
    packs::{DirectoryValidator, SelectionModel},
};
use mod_dreamsmenu::{
    lang::{fill, game as words, tr},
    worlds::{
        self,
        create::{Pack, Packs, icon},
        icons::SIDE,
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

/// How often the folder is looked at for new packs.
const LOOKS: Duration = Duration::from_secs(2);

pub struct PackList {
    dir: PathBuf,
    infos: Vec<PackInfo>,
    model: SelectionModel,
    stamp: Vec<(String, Option<SystemTime>)>,
    looked: Instant,
    pub shown: Arc<Packs>,
}

impl PackList {
    pub fn open(game: &mut Game<'_>, dir: PathBuf, selected: &[String]) -> Self {
        let infos = infos(game, &dir);
        let model = SelectionModel::new(infos.iter().map(PackInfo::selectable).collect(), selected);
        let stamp = datapack::folder_stamp(&dir);
        let mut list = Self { dir, infos, model, stamp, looked: Instant::now(), shown: Arc::default() };
        list.show();
        list
    }

    /// Finds packs that were put into the folder.
    pub fn look_again(&mut self, game: &mut Game<'_>) {
        if self.looked.elapsed() < LOOKS {
            return;
        }
        self.looked = Instant::now();
        if datapack::folder_stamp(&self.dir) != self.stamp {
            *self = Self::open(game, self.dir.clone(), &self.chosen());
        }
    }

    /// The ids of the packs that are taken, the weakest first.
    pub fn chosen(&self) -> Vec<String> {
        self.model.commit()
    }

    /// Whether the pack is for an older version than this one, or for a newer.
    pub fn unfit(&self, id: &str) -> Option<&'static str> {
        unfit(self.infos.iter().find(|info| info.id == id)?)
    }

    pub fn take(&mut self, id: &str) {
        if let Some(i) = self.model.unselected.iter().position(|p| p.id == id) {
            self.model.activate(false, i, true);
            self.show();
        }
    }

    pub fn leave(&mut self, id: &str) {
        if let Some(i) = self.place(id) {
            self.model.activate(true, i, true);
            self.show();
        }
    }

    pub fn shift(&mut self, id: &str, up: bool) {
        if let Some(i) = self.place(id) {
            self.model.move_by(true, i, up);
            self.show();
        }
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.model.selected.iter().position(|p| p.id == id)
    }

    pub fn open_folder(&self) {
        if let Err(e) = horizon_client::desktop::open_path(&self.dir) {
            eprintln!("dreamsmenu: the folder of the data packs can't be opened: {e}");
            worlds::say(tr("create.packs_unavailable"));
        }
    }

    /// Copies packs into the folder.
    pub fn bring(&mut self, game: &mut Game<'_>, files: &[PathBuf]) {
        let outcome = horizon_client::packs::import_dropped(files, &self.dir, &DirectoryValidator::game());
        match () {
            () if outcome.symlink => worlds::say(words("symlink_warning.title.pack")),
            () if !outcome.rejected.is_empty() => {
                worlds::say(fill(&words("pack.dropRejected.message"), &[&outcome.rejected.join(", ")]));
            }
            () if outcome.copy_failed => worlds::say(words("pack.copyFailure")),
            () => {}
        }
        *self = Self::open(game, self.dir.clone(), &self.chosen());
    }

    /// The picture of the pack `icons` knows by this name.
    pub fn icon(&self, name: &str) -> Option<Vec<u8>> {
        smaller(self.infos.iter().find(|info| icon(&info.id) == name)?.icon.as_deref()?)
    }

    fn show(&mut self) {
        let is_shown = |info: &&PackInfo| !info.hidden && info.source != Source::Feature;
        let info = |id: &str| self.infos.iter().find(|info| info.id == id).filter(is_shown);
        let model = &self.model;
        let available = model.unselected.iter().filter_map(|p| Some(pack(info(&p.id)?))).collect();
        let selected = model.selected.iter().enumerate().filter_map(|(i, p)| {
            Some(Pack {
                moves_up: model.can_move_up(true, i),
                moves_down: model.can_move_down(true, i),
                leaves: model.can_unselect(true, i),
                ..pack(info(&p.id)?)
            })
        });
        let selected = selected.collect();
        self.shown = Arc::new(Packs { available, selected });
    }
}

fn infos(game: &mut Game<'_>, dir: &Path) -> Vec<PackInfo> {
    let mut infos = datapack::screen_packs(dir, &game.vanilla_root());
    let of_mods = game.discover_mod_packs(mod_api::PackType::ServerData);
    infos.extend(of_mods.into_iter().filter_map(|pack| pack.selection));
    infos
}

fn unfit(info: &PackInfo) -> Option<&'static str> {
    match info.compat {
        Compat::Compatible => None,
        Compat::TooOld => Some("old"),
        Compat::TooNew => Some("new"),
        Compat::Unknown => Some("unknown"),
    }
}

fn pack(info: &PackInfo) -> Pack {
    let about = info.description.plain();
    let source = match info.source {
        Source::Default => None,
        Source::BuiltIn => Some("builtin"),
        Source::Feature => Some("feature"),
        Source::World => Some("world"),
        Source::Server => Some("server"),
    };
    let more = source.map(|source| fill(&words("pack.nameAndSource"), &[&about, &words(&format!("pack.source.{source}"))]));
    Pack {
        id: info.id.clone(),
        title: info.title.plain(),
        more: more.unwrap_or_else(|| about.clone()),
        about,
        unfit: unfit(info).map(|kind| words(&format!("pack.incompatible.{kind}"))),
        ..Pack::default()
    }
}

/// The game's square picture in the size `icons` takes.
fn smaller(rgba: &[u8]) -> Option<Vec<u8>> {
    let pixels = rgba.as_chunks::<4>().0;
    let side = pixels.len().isqrt();
    let from = |i: usize| i * side / SIDE;
    (side > 0).then(|| (0..SIDE * SIDE).flat_map(|i| pixels[from(i / SIDE) * side + from(i % SIDE)]).collect())
}

// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The game's blocks and textures without the player's resource packs, for when the scene is to be shown without them.
use super::Game;
use crate::game::{PackResources, packs};
use horizon_assets::resource_source::ResourceSource;
use horizon_client::streaming::WorkerContext;
use std::sync::{Arc, Mutex, mpsc::{Receiver, TryRecvError, sync_channel}};

/// What a scene is made from.
#[derive(Clone)]
pub struct Look {
    pub context: Arc<WorkerContext>,
    pub source: ResourceSource,
}

/// The look without packs, made once it is first asked for.
enum Plain {
    Unmade,
    Making(Receiver<Option<Look>>),
    Made(Look),
    /// It can't be made. The packs are shown then.
    Failed,
}

static PLAIN: Mutex<Plain> = Mutex::new(Plain::Unmade);

/// What the scene is to be made from now, and whether something better is still on its way.
pub fn look(game: &Game<'_>) -> (Look, bool) {
    let packs = || Look { context: game.pack.context.clone(), source: game.pack.source.clone() };
    let has_packs = !game.settings.resource_packs.is_empty() || !game.server_packs.active.is_empty();
    if !has_packs || mod_dreamsmenu::config::read(|c| c.resource_packs) {
        forget();
        return (packs(), false);
    }
    let mut plain = PLAIN.lock().unwrap_or_else(|e| e.into_inner());
    if let Plain::Unmade = *plain {
        *plain = make(game).map_or(Plain::Failed, Plain::Making);
    }
    if let Plain::Making(made) = &*plain {
        let next = match made.try_recv() {
            Ok(Some(look)) => Plain::Made(look),
            Err(TryRecvError::Empty) => return (packs(), true),
            Ok(None) | Err(TryRecvError::Disconnected) => Plain::Failed,
        };
        *plain = next;
    }
    match &*plain {
        Plain::Made(look) => (look.clone(), false),
        _ => (packs(), false),
    }
}

/// Gives the memory of the look without packs back.
pub fn forget() {
    let mut plain = PLAIN.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(*plain, Plain::Unmade) {
        *plain = Plain::Unmade;
    }
}

/// Loads the game's own files on a thread of its own: it takes seconds.
fn make(game: &Game<'_>) -> Option<Receiver<Option<Look>>> {
    let (root, mods) = (game.vanilla_root(), game.mods.clone());
    let (assets, res, context) = (game.pack.assets.clone(), game.res.clone(), game.pack.context.clone());
    let seat = horizon_hooks::seat();
    let (done, made) = sync_channel(1);
    let load = move || -> horizon_client::Result<Look> {
        horizon_hooks::engine::set_seat(seat);
        let root = packs::startup_root(&root, &[], &[], &mods)?;
        let render = Arc::new(assets.reload(&root)?);
        let (biomes, light) = (context.biomes.clone(), context.light.clone());
        let pack = PackResources::load(&root, assets, render, res.facts(), biomes, light, &res.core.item_data)?;
        Ok(Look { context: pack.context.clone(), source: pack.source.clone() })
    };
    horizon_guest_stack::builder()
        .name("Dreams Menu without packs".into())
        .spawn(move || {
            let look = load().inspect_err(|e| eprintln!("dreamsmenu: the scene can't be made without resource packs: {e}"));
            // Nobody waits any more if the setting was changed back.
            let _ = done.send(look.ok());
        })
        .inspect_err(|e| eprintln!("dreamsmenu: can't start a thread: {e}"))
        .ok()?;
    Some(made)
}

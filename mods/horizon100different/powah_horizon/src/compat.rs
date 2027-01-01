//! The calls that have changed shape between Horizon builds, in one place:
//! containers, menu slots, the placer's view and capability providers.

use mod_api::{BlockEntityRef, BlockKey, BlockSide, BlockState, CapabilityKey, Direction, Host, LevelRef, ModContainer,
    PlacementContext, Registrar, ServerHost, Tag,
};

/// A container whose faces all reach the slots `face`.
pub(crate) fn container(
    slots: usize,
    face: Vec<usize>,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    menu: Option<String>,
) -> ModContainer {
    ModContainer { facing: None, slots, faces: std::array::from_fn(|_| face.clone()), inputs, outputs, menu }
}

/// A menu slot at `(x, y)` of a [`mod_api::Screen`].
pub(crate) fn slot(x: f32, y: f32) -> Option<mod_api::ScreenSlot> {
    Some(mod_api::ScreenSlot { position: [x, y], no_item_icon: None })
}

/// The placer's yaw and pitch, in degrees.
pub(crate) fn view(ctx: &PlacementContext) -> (f32, f32) {
    (ctx.yaw, ctx.pitch)
}

/// The block a capability is asked of, read only.
pub(crate) struct Asked<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    pub side: Option<Direction>,
    state: BlockState,
    entity: BlockEntityRef,
}

impl Asked<'_> {
    /// Property `name` of the block's state.
    pub(crate) fn property(&self, name: &str) -> Option<String> {
        let state = self.host.block_state_string(self.state)?;
        state.split(['[', ',', ']']).find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(str::to_owned)
    }

    /// Property `name` of the state at `pos`, in the same level.
    pub(crate) fn property_at(&self, pos: [i32; 3], name: &str) -> Option<String> {
        self.level.block_property(self.host, pos, name).map(|v| v.to_string())
    }

    /// The block entity's saved data.
    pub(crate) fn data(&self) -> Option<Tag> {
        self.entity.data(self.host).map(Tag::Compound)
    }
}

/// Answers `key` for `block`, while its block entity stands there and `present`
/// finds something; `build` makes the handler from it. `first` asks ahead of
/// the game's own provider.
pub(crate) fn provide<T, F>(
    registrar: &mut dyn Registrar,
    key: &CapabilityKey<T>,
    block: &BlockKey,
    first: bool,
    present: impl Fn(&Asked<'_>) -> Option<F> + Send + Sync + 'static,
    build: impl Fn(BlockSide, F) -> Box<T> + Copy + Send + Sync + 'static,
) where
    T: ?Sized + 'static,
    F: 'static,
{
    let provider = move |host: &mut dyn ServerHost, at: BlockSide, state: BlockState, entity: Option<BlockEntityRef>| {
        let asked = Asked { host: &*host, level: at.level, side: at.side, state, entity: entity? };
        let found = present(&asked)?;
        Some(build(at, found))
    };
    if first {
        registrar.block_capability_before_game(key, block, provider);
    } else {
        registrar.block_capability(key, block, provider);
    }
}

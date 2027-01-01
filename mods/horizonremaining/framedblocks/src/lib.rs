//! FramedBlocks for Horizon — twenty frame shapes whose camo is a real block.
//!
//! Upstream's `FramedBlockEntity` keeps a camo in the framed block's block entity, and the
//! client draws the camo block's model in the frame's place. The camo is a block **state**
//! (`minecraft:grass_block[snowy=true]`), split by [`camo_state`] and drawn with the properties
//! the state carries; a block item still gives its block's default state. The full cube wears
//! the camo block's own model; the slab, stairs, fence, fence gate, slope, slope panel and
//! extended slope panel and panel and corner pillar and pillar and post and slab edge and slab corner and half pillar and threeway corner pillar wear its faces cut to
//! their own shape, and a camo whose model draws nothing (a chest, a bed, a sign) draws the
//! frame instead, so a frame is never invisible. The double panel wears two camos, one cut
//! to each of its two half panels. This is the same shape at the SDK: a
//! [`BlockEntityPart`] on the twenty frames owns the saved data, sends it to clients, and draws
//! it, and a [`BlockPart`] answers a frame's right click. The camo item a break gives back
//! rides the loot roll; a frame placed with a block item in the off hand takes it as its camo
//! through the frame item's [`ItemPart`].
//!
//! The rules themselves live in [`runtime`] and are tested by `cargo test` without the game.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mod_api::{
    self, BlockDropsEvent, BlockEntityDrawContext, BlockEntityEvent, BlockEntityPart,
    BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockFace, BlockKey, BlockPart,
    BlockSprites, BlockState, BlockUpdateFlags, ClientHost, Command, CommandArgument,
    CommandArgumentValue, Compound, CubeFace, Direction, ExplosionDetonateEvent, FaceSprite, Flow,
    Hand, Hooks, HostBlockStates, HostSide, Identifier, InteractionResult, ItemDrop, ItemKey,
    ItemPart, ItemStack, LevelHost, LevelRef, LevelSide, LevelTicksHost, LivingRef, LootDropsEvent,
    MenuClickedEvent, MenuClosedEvent, MenuReplace, MenuSlotBacking, OnBlockPlacedByEvent,
    OnDestroyedByPlayerEvent, PlayerRef, RegisterCommandsEvent, RegisterSpecialModelRendererEvent,
    Registrar, RegistrationContext, RightClickBlockEvent, RunModCommandEvent, ServerHost,
    ServerTickEvent, ServerTickPhase, SettingSpec, SpecialModelPart, SpecialModelRenderer, Tag,
    Text, TriState, UpdateShapeEvent, UseItemEvent, UseItemOnEvent,
};

pub mod camo_state;
pub mod runtime;

use camo_state::{CamoState, render_state};
use runtime::{
    APPLICATOR_COUNT_TAG, APPLICATOR_ITEM_TAG, APPLICATOR_KEY, APPLICATOR_SELECTED_TAG,
    APPLICATOR_SLOTS, ApplicatorContent, ApplicatorGesture, BLUEPRINT_BLOCK_TAG,
    BLUEPRINT_CAMO_TAG, BLUEPRINT_ITEM_TAG, BLUEPRINT_KEY, BLUEPRINT_TYPE, BlueprintConsume,
    BlueprintCopy, BlueprintGesture, BlueprintStamp, BreakSource, CAMO_ITEM_TAG, CAMO_ITEM_TWO_TAG,
    CAMO_READ_USAGE, CAMO_TAG, CAMO_TWO_TAG, CAMO_WRITE_LEVEL, CAMO_WRITE_USAGE,
    COLLAPSIBLE_VERTICES, CUSTOM_DATA_COMPONENT, CamoAction, CollapsibleQuad, ContextStair, Cuboid,
    DoubleHalf, FRAME_SPRITE, FRAMED_APPLICATOR, FRAMED_BLUEPRINT, FRAMED_BOUNCY_CUBE,
    FRAMED_COLLAPSIBLE_BLOCK, FRAMED_CORNER_PILLAR, FRAMED_CUBE, FRAMED_DOUBLE_PANEL,
    FRAMED_DOUBLE_SLAB, FRAMED_DOUBLE_SLOPE, FRAMED_DOUBLE_STAIRS, FRAMED_EXTENDED_SLOPE_PANEL,
    FRAMED_HALF_PILLAR, FRAMED_HAMMER, FRAMED_PANEL, FRAMED_PILLAR, FRAMED_PILLAR_SOCKET,
    FRAMED_POST, FRAMED_REDSTONE_BLOCK, FRAMED_SCREWDRIVER, FRAMED_SLAB_CORNER, FRAMED_SLAB_EDGE,
    FRAMED_SLOPE, FRAMED_SLOPE_PANEL, FRAMED_SPLIT_PILLAR_SOCKET, FRAMED_THREEWAY_CORNER_PILLAR,
    FRAMED_VERTICAL_DOUBLE_STAIRS, FRAMED_VERTICAL_STAIRS, FRAMED_WRENCH, FRAMES, Held,
    ITEM_CAMO_KEY, ITEM_CAMO_SETTING, ITEM_CAMO_TAG, ITEM_CAMO_TYPE, ItemPreview,
    MARKED_ITEM_AUX_TRANSFORM, MARKED_OVERLAY_BOX, NULLABLE_FACE_PROPERTY, OFFSETS_TAG,
    ROTATE_SPLIT_LINE_PROPERTY, Render, SHOW_SPECIAL_CUBE_OVERLAY_SETTING, SIDES, Spin,
    applicator_apply, applicator_click, applicator_deposit, applicator_slot_key,
    applicator_withdraw, blueprint_click, blueprint_consume, blueprint_copy, blueprint_model,
    blueprint_stamp, camo_cycle, camo_item_model, carrier_rotate, collapsible_quads, context_stair,
    deform_offsets, divided_panel_half, divided_panel_halves, divided_vertical_half,
    divided_vertical_halves, double_panel_half, double_panel_halves, double_panel_replacement,
    double_slab_half, double_slab_halves, double_slope_half, double_slope_halves,
    double_slope_placement, double_stairs_half, double_stairs_halves, frame_boxes,
    frame_item_model, half_pillar_facing_for_face, is_frame_block, is_frame_block_entity,
    is_marked_cube, item_preview, marked_overlay, may_be_camo, may_write_camo_by_command,
    opposite_horizontal, pack_offsets, pillar_axis_for_face, placed_waterlogged,
    slab_corner_placement, slab_edge_placement, split_pillar_socket_half,
    split_pillar_socket_halves, threeway_placement, turn_horizontal, unpack_offsets,
    vertex_from_hit, vertical_double_stairs_half, vertical_double_stairs_halves,
    vertical_double_stairs_placement, vertical_stairs_type,
};

/// The last slot of the player's main inventory (`Inventory`: 0 to 35, the hotbar 0 to 8).
const MAIN_INVENTORY_END: u32 = 35;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// The frame's block entity type, its two Parts, and the frame item that applies an
    /// off-hand camo on placement.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // One block entity type for every frame shape: the saved camo is the same
        // compound whatever shape wears it.
        let kind = r
            .block_entity_type("framed_cube")
            .blocks(&[
                "framed_cube",
                "framed_slab",
                "framed_stairs",
                "framed_fence",
                "framed_fence_gate",
                FRAMED_BOUNCY_CUBE,
                FRAMED_REDSTONE_BLOCK,
                FRAMED_SLOPE,
                FRAMED_SLOPE_PANEL,
                FRAMED_EXTENDED_SLOPE_PANEL,
                FRAMED_PANEL,
                FRAMED_DOUBLE_PANEL,
                FRAMED_CORNER_PILLAR,
                FRAMED_PILLAR,
                FRAMED_POST,
                FRAMED_SLAB_CORNER,
                FRAMED_HALF_PILLAR,
                FRAMED_SLAB_EDGE,
                FRAMED_THREEWAY_CORNER_PILLAR,
                FRAMED_PILLAR_SOCKET,
                FRAMED_SPLIT_PILLAR_SOCKET,
                FRAMED_DOUBLE_SLOPE,
                FRAMED_DOUBLE_STAIRS,
                FRAMED_VERTICAL_DOUBLE_STAIRS,
                FRAMED_VERTICAL_STAIRS,
                runtime::FRAMED_CENTERED_PANEL,
                runtime::FRAMED_CENTERED_SLAB,
                FRAMED_DOUBLE_SLAB,
                runtime::FRAMED_ADJ_DOUBLE_SLAB,
                runtime::FRAMED_ADJ_DOUBLE_PANEL,
                FRAMED_COLLAPSIBLE_BLOCK,
                runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL,
                runtime::FRAMED_DIVIDED_PANEL_VERTICAL,
                runtime::FRAMED_DIVIDED_SLAB,
                runtime::FRAMED_DIVIDED_SLOPE,
            ])
            .build();
        // The type was declared on the line above; a refusal here is a programming error.
        r.block_entity_part(&kind, Frame)
            .expect("the frame's block entity type is declared just above");
        // Upstream's `showSpecialCubeTypeOverlay` client config (spec default true):
        // the marked cubes' aux frame over a camo, read back at draw time.
        r.register_setting(
            SettingSpec::toggle(
                SHOW_SPECIAL_CUBE_OVERLAY_SETTING,
                "config.framedblocks.client.showSpecialCubeTypeOverlay",
                true,
            )
            .tooltip("config.framedblocks.client.showSpecialCubeTypeOverlay.tooltip"),
        )
        .expect("the special-cube overlay setting key and label are well-formed");
        // Upstream's `renderItemModelsWithCamo` client config (spec default
        // true): a camo'd framed item previews its camo, or always draws the
        // frame when off (`FramedBlockItemModel.java:123`).
        r.register_setting(
            SettingSpec::toggle(
                ITEM_CAMO_SETTING,
                "config.framedblocks.client.renderItemModelsWithCamo",
                true,
            )
            .tooltip("config.framedblocks.client.renderItemModelsWithCamo.tooltip"),
        )
        .expect("the item-camo setting key and label are well-formed");
        for frame in FRAMES {
            let frame_item = r.item_key(frame);
            r.item_part(frame_item, FrameItem);
        }
        // The blueprint item: sneak-use in air clears its carried copy
        // (`FramedBlueprintItem.use`); the copy/apply clicks ride the frame's
        // own `use_item_on`, like the wrench's and screwdriver's.
        let blueprint_item = r.item_key(FRAMED_BLUEPRINT);
        r.item_part(blueprint_item, BlueprintItem);
        // The camo applicator item: sneak-use in the main hand queues its
        // load menu (`CamoApplicatorItem.use` opens the GUI); the apply
        // clicks ride the frame's own `use_item_on`, like the blueprint's.
        let applicator_item = r.item_key(FRAMED_APPLICATOR);
        r.item_part(applicator_item, ApplicatorItem);
    }

    /// The framed items' special model type (`framedblocks:camo`): the
    /// renderer answers the frame's own model, or the camo block's model
    /// (with the marked aux over it) for a stack carrying a camo — upstream's
    /// `framedblocks:block` item model (`FramedBlockItemModel.java:123-167`).
    fn register_special_model_renderer(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterSpecialModelRendererEvent<'_>,
    ) {
        event
            .renderers
            .register(ITEM_CAMO_TYPE.into(), Arc::new(FrameItemPreview));
        // The blueprint's blank/written sheets (`framedblocks:blueprint`,
        // upstream's `blueprint_has_data` condition property).
        event
            .renderers
            .register(BLUEPRINT_TYPE.into(), Arc::new(BlueprintPreview));
    }

    /// Sneaking must still reach a frame's `use_item_on` with the wrench or
    /// screwdriver in hand, or neither tool could read the player's sneak
    /// state (turn the other way; leave the camo alone). The game's sneak
    /// skip would otherwise eat the click before the Part is asked.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        tools_use_while_sneaking(host, event)
    }

    /// The framed hammer's left click on the adjustable double slab or panel
    /// moves its split one texel (`FramedAdjustableDoubleBlock.handleBlockLeftClick`
    /// -> `FramedAdjustableDoubleBlockEntity.handleDeform`): only on the split
    /// axis (the slab's is vertical, the panel's follows its facing), and the
    /// click is cancelled so the frame is not dug.
    fn left_click_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LeftClickBlockEvent,
    ) -> Flow {
        let Some(block) = host.block_state_string(event.state) else {
            return Flow::Continue;
        };
        let Some(block) = CamoState::parse(&block) else {
            return Flow::Continue;
        };
        if block.block() == FRAMED_COLLAPSIBLE_BLOCK {
            return collapsible_left_click(host, event, &block);
        }
        if block.block() != runtime::FRAMED_ADJ_DOUBLE_SLAB
            && block.block() != runtime::FRAMED_ADJ_DOUBLE_PANEL
        {
            return Flow::Continue;
        }
        // The slab's split axis is vertical; the panel's is its horizontal
        // facing (`FramedAdjustableDoubleBlockEntity.handleDeform` reads the
        // block's facing for both).
        let facing = state_property(host, event.state, "facing");
        let facing = if block.block() == runtime::FRAMED_ADJ_DOUBLE_PANEL {
            facing.as_str()
        } else {
            "up"
        };
        if !runtime::split_axis_face(facing, event.face) {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let Some(stack) = living.hand_item(&*host, Hand::Main) else {
            return Flow::Continue;
        };
        if stack.item().id(&*host) != FRAMED_HAMMER {
            return Flow::Continue;
        }
        let Some(level) = player.level(&*host) else {
            return Flow::Continue;
        };
        let pos = event.pos;
        let height = first_height_at(host, level, pos);
        let sneak = sneaking(host, player);
        if let Some(next) = runtime::deform_first_height(height, facing, event.face, sneak)
            && !write_first_height(host, level, pos, next)
        {
            return Flow::Continue;
        }
        Flow::Cancel
    }

    /// `/framedblocks camo <x> <y> <z> [state]`: without a state, the readout the e2e and a
    /// player use to see what the frame's block entity really stores; with one, the way a command
    /// or a blueprint puts a **state-specific** camo on a frame (a stair's facing, a log's axis)
    /// that a block item cannot supply.
    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        // Prime the level-side drop cache while a full ServerHost is at hand
        // (block_drops gets only a LevelHost, which cannot name an item).
        prime_item_keys(&*host);
        // Split by form (PR #1946 review item 5): the readout mutates nothing
        // and stays a level-0 usage, while the form that carries a state
        // writes a camo without consuming an item — an operator usage, so a
        // survival player cannot conjure free block items by writing a camo
        // and breaking or hammering it back. Usages of one command merge
        // into one tree and each keeps its own level; the handler re-checks
        // the level too (`may_write_camo_by_command`).
        event.commands.push(Command::new(CAMO_READ_USAGE));
        event
            .commands
            .push(Command::op(CAMO_WRITE_USAGE, CAMO_WRITE_LEVEL));
    }

    /// Answers the readout from the server's block entity, so it proves the camo is stored and
    /// not only drawn.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.cancelled || !is_camo_command(&event.command.literals) {
            return Flow::Continue;
        }
        let Some(pos) = camo_position(&event.command.arguments) else {
            return Flow::Continue;
        };
        let Some(dimension) = event.command.dimension.id(host) else {
            return Flow::Continue;
        };
        let Some(level) = host.level(&dimension) else {
            return Flow::Continue;
        };
        let line = match camo_state_argument(&event.command.arguments) {
            Some(state) if may_write_camo_by_command(event.source.permission().level()) => {
                set_camo(host, level, pos, &state)
            }
            Some(_) => {
                let [x, y, z] = pos;
                format!(
                    "framedblocks camo {x} {y} {z} = only an operator may write a camo \
                     (permission level {CAMO_WRITE_LEVEL})"
                )
            }
            None => describe_camo(host, level, pos),
        };
        // Routed to the command's source, as vanilla's own feedback is.
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }

    /// An explosion is about to break its blocks: remember each camo'd frame's camo item
    /// while its block entity still exists, so this blast's loot roll returns it beside
    /// the frame — upstream's loot dynamic drop (`IFramedBlock.getCamoDrops`), which
    /// fires for a blast's loot roll exactly as for a player's. A frame another listener
    /// spares keeps its camo: no loot rolls for it, and the stash is forgotten at the
    /// tick's end like a creative break's.
    fn explosion_detonate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        let Some(level) = host.level(event.dimension) else {
            return;
        };
        for pos in event.blocks.clone() {
            let stacks = explosion_camo_stacks(&*host, level, pos);
            if !stacks.is_empty() {
                stash_broken(pos, stacks);
            }
        }
    }

    /// The camo item a break of the frame gives back, beside the frame's own loot: the
    /// stash a player break (`on_destroyed_by_player`) or an explosion
    /// (`explosion_detonate`) left for this position.
    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let Some((pos, state)) = event.context.block else {
            return;
        };
        if !is_frame(host, state) {
            return;
        }
        for stack in take_broken(pos) {
            event.drops.push(stack);
        }
    }

    /// A level-side break (`/setblock … destroy`, a removed support) or a mob
    /// break that drops loot: neither fills the one-tick stash (a level-side
    /// break is never asked `loot_drops`; a mob's break passes it without a
    /// stash), so the camo return upstream appends as a dynamic drop happens
    /// here instead — only where `level_side_break` / `mob_break` say this
    /// path owns it, which keeps the player and explosion returns single.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let present = event.block_entity.is_some();
        let source = if runtime::mob_break(
            event.breaker.is_some(),
            event.breaker_entity.is_some(),
            present,
        ) {
            BreakSource::Mob
        } else if runtime::level_side_break(
            event.breaker.is_some(),
            event.breaker_entity.is_some(),
            present,
        ) {
            BreakSource::LevelSide
        } else {
            return Flow::Continue;
        };
        block_drops_camo(level, event, source);
        Flow::Continue
    }

    /// A break that rolled no loot (creative) leaves its camo stashed; forget it at the tick's
    /// end so it can never attach to a later break at the same position.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let ServerTickPhase::ServerTickEnd { .. } = event.phase else {
            return;
        };
        // Registration may run before the item table completes (item_keys is
        // empty until then); retry until the level-side cache is primed.
        prime_item_keys(&*host);
        broken_frames()
            .lock()
            .expect("the broken-frame stash lock is held for one map clear")
            .clear();
        bump_tick_clock();
        let tick = tick_clock();
        copied_this_tick()
            .lock()
            .expect("the copy-mark lock is held for one set clear")
            .retain(|_, at| tick.saturating_sub(*at) <= 1);
        applied_this_tick()
            .lock()
            .expect("the applied-mark lock is held for one set clear")
            .retain(|_, at| tick.saturating_sub(*at) <= 1);
        // Open the applicator menus sneak-uses queued (a menu cannot open
        // inside a use hook), then redraw the open ones from their stacks.
        let pending: Vec<(u128, u32)> = {
            let mut queued = applicator_pending()
                .lock()
                .expect("the applicator pending lock is held for one drain");
            std::mem::take(&mut *queued).into_iter().collect()
        };
        for (uuid, slot) in pending {
            open_applicator_menu(host, uuid, slot);
        }
        let open: Vec<u128> = applicator_menus()
            .lock()
            .expect("the applicator menu lock is held for one list")
            .keys()
            .copied()
            .collect();
        for uuid in open {
            refresh_applicator_menu(host, uuid);
        }
    }

    /// A click in an open applicator menu: the pin's native menus move
    /// nothing themselves (`menu_clicked` hears the click), so a click on a
    /// player stack deposits it into the applicator and a click on an
    /// applicator slot withdraws it — the manual router the gate re-derived.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        applicator_menu_clicked(host, event);
    }

    /// The applicator menu closed (or another menu replaced it): forget it.
    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        let mut menus = applicator_menus()
            .lock()
            .expect("the applicator menu lock is held for one forget");
        if menus
            .get(&event.uuid)
            .is_some_and(|(window, _)| *window == event.window)
        {
            menus.remove(&event.uuid);
        }
    }
}

/// The frame: its saved camo, the tag clients draw from, the renderer, and the right click that
/// applies or removes a camo.
struct Frame;

#[mod_api::horizon_part]
impl BlockPart for Frame {
    /// `FramedBlockEntity.handleInteraction`: a block item on an empty frame applies its block;
    /// the framed hammer removes a set camo; anything else leaves the click to the game. The
    /// framed wrench is checked first (`IFramedBlock.handleUse` rotates the frame before the
    /// block entity is asked) and the framed screwdriver rotates the camo inside the
    /// interaction, after the removal tool.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let (camo, camo_item) = camo_at(host, level, click.pos);
        let held_id = click.stack.map(|stack| stack.item().id(host));
        // The double blocks' two halves: which camo this click addresses is
        // the half it touched (`hitSecondary`,
        // `FramedDoubleBlockEntity.java:249-275`, as the pure rules read the
        // pin's face + hit point) — the double panel by its facing axis, the
        // split pillar socket by which of its plate/column parts lies there.
        // Every other frame has the one camo `camo_at` read.
        let (own_block, own_facing) = state_block_and_facing(host, event.state);
        let is_double = matches!(
            own_block.as_deref(),
            Some(
                FRAMED_DOUBLE_PANEL
                    | FRAMED_SPLIT_PILLAR_SOCKET
                    | FRAMED_DOUBLE_SLOPE
                    | FRAMED_DOUBLE_STAIRS
                    | FRAMED_VERTICAL_DOUBLE_STAIRS
                    | FRAMED_DOUBLE_SLAB
                    | runtime::FRAMED_ADJ_DOUBLE_SLAB
                    | runtime::FRAMED_ADJ_DOUBLE_PANEL
                    | runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL
                    | runtime::FRAMED_DIVIDED_PANEL_VERTICAL
                    | runtime::FRAMED_DIVIDED_SLAB
                    | runtime::FRAMED_DIVIDED_SLOPE
            )
        );
        let local = [
            click.hit.point[0] - f64::from(click.pos[0]),
            click.hit.point[1] - f64::from(click.pos[1]),
            click.hit.point[2] - f64::from(click.pos[2]),
        ];
        let facing = own_facing.as_deref().unwrap_or_default();
        let half = if own_block.as_deref() == Some(FRAMED_SPLIT_PILLAR_SOCKET) {
            split_pillar_socket_half(facing, click.hit.face, local)
        } else if own_block.as_deref() == Some(FRAMED_DOUBLE_SLOPE) {
            double_slope_half(
                facing,
                &state_property(host, event.state, "slope_type"),
                click.hit.face,
                local,
            )
        } else if own_block.as_deref() == Some(FRAMED_DOUBLE_STAIRS) {
            double_stairs_half(
                facing,
                state_property(host, event.state, "half") == "top",
                &state_property(host, event.state, "shape"),
                click.hit.face,
                local,
            )
        } else if own_block.as_deref() == Some(FRAMED_VERTICAL_DOUBLE_STAIRS) {
            vertical_double_stairs_half(
                facing,
                &state_property(host, event.state, "stairs_type"),
                click.hit.face,
                local,
            )
        } else if own_block.as_deref() == Some(FRAMED_DOUBLE_SLAB) {
            double_slab_half(click.hit.face, local)
        } else if own_block.as_deref() == Some(runtime::FRAMED_ADJ_DOUBLE_SLAB) {
            runtime::adjustable_double_half(
                "up",
                first_height_at(host, level, click.pos),
                click.hit.face,
                local,
            )
        } else if own_block.as_deref() == Some(runtime::FRAMED_ADJ_DOUBLE_PANEL) {
            runtime::adjustable_double_half(
                facing,
                first_height_at(host, level, click.pos),
                click.hit.face,
                local,
            )
        } else if own_block.as_deref() == Some(runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL) {
            // The divided panel's split plane is the block's centre, the same
            // cut as the double slab's (`hitSecondary` against the two
            // slab-edge parts).
            divided_panel_half(click.hit.face, local)
        } else if own_block.as_deref() == Some(runtime::FRAMED_DIVIDED_PANEL_VERTICAL) {
            // The vertical divided panel's parts are the two corner pillars
            // on the counter-clockwise and clockwise sides of `facing`
            // (`calculateCamoGetter:96-111`), split by the vertical plane.
            divided_vertical_half(facing, click.hit.face, local)
        } else if own_block.as_deref() == Some(runtime::FRAMED_DIVIDED_SLAB) {
            // The divided slab's parts are the two slab edges facing away
            // from and towards `facing` (`calculateCamoGetter`), split along
            // the facing axis at the block's centre.
            runtime::divided_slab_half(facing, click.hit.face, local)
        } else if own_block.as_deref() == Some(runtime::FRAMED_DIVIDED_SLOPE) {
            // The divided slope's parts are the two half slopes either side
            // of the plane perpendicular to `facing` (the bottom and top
            // vertical half slopes for the horizontal type), selected by the
            // ray clip (`hitSecondary`).
            runtime::divided_slope_half(
                facing,
                &state_property(host, event.state, "slope_type"),
                click.hit.face,
                local,
            )
        } else {
            double_panel_half(facing, click.hit.face, local)
        };
        let (camo_two, camo_item_two) = if is_double {
            camo_two_at(host, level, click.pos)
        } else {
            (None, None)
        };
        let second = is_double && half == DoubleHalf::Second;
        let routed_camo = if second {
            camo_two.as_deref()
        } else {
            camo.as_deref()
        };
        let routed_item = if second {
            camo_item_two.as_deref()
        } else {
            camo_item.as_deref()
        };
        if held_id.as_deref() == Some(FRAMED_WRENCH) {
            return wrench_click(
                host,
                event.state,
                level,
                click.pos,
                click.player,
                (camo.as_deref(), camo_item.as_deref()),
                (camo_two.as_deref(), camo_item_two.as_deref()),
            );
        }
        if held_id.as_deref() == Some(FRAMED_SCREWDRIVER) {
            return screwdriver_click(
                host,
                level,
                click.pos,
                click.player,
                routed_camo,
                routed_item,
                second,
            );
        }
        if is_double
            && (held_id.as_deref() == Some(FRAMED_BLUEPRINT)
                || held_id.as_deref() == Some(FRAMED_APPLICATOR))
        {
            // The blueprint's copied form and the applicator's stamp carry
            // one camo in this port; upstream's per-double-block copy
            // behaviour (`DoublePanelCopyBehaviour.java:11-13` and the split
            // socket's) and its per-half applicator handler are
            // `blocked(BlueprintData camo list)` /
            // `blocked(applicator secondary handler)` here, so neither tool
            // touches a double block rather than half-copying it.
            return None;
        }
        if held_id.as_deref() == Some(FRAMED_BLUEPRINT) {
            return blueprint_click_frame(
                host,
                event,
                level,
                camo.as_deref(),
                camo_item.as_deref(),
            );
        }
        if held_id.as_deref() == Some(FRAMED_APPLICATOR) {
            return applicator_click_frame(host, event, level, camo.as_deref());
        }
        // Placing a panel into this panel's inner half replaces it with the
        // double panel (`FramedPanelBlock.canBeReplaced` +
        // `FramedSpecialBlockItem.tryReplace`): the pin has no
        // `can_be_replaced` override a mod can answer
        // (`blocked(can_be_replaced)`), so the click is claimed here instead —
        // a panel item on a panel is never a camo application, and falling
        // through places the panel beside this one as upstream does when the
        // rule does not fire.
        if own_block.as_deref() == Some(FRAMED_PANEL)
            && held_id.as_deref() == Some(FRAMED_PANEL)
            && let Some(result) = panel_replacement_click(
                host,
                event,
                level,
                own_facing.as_deref().unwrap_or_default(),
                camo.as_deref(),
                camo_item.as_deref(),
            )
        {
            return Some(result);
        }
        match camo_plan(host, click.stack, routed_camo) {
            Plan::Apply { state, item } => {
                let written = if second {
                    write_camo_two(host, level, click.pos, &state, &item)
                } else {
                    write_camo(host, level, click.pos, &state, &item)
                };
                if !written {
                    return None;
                }
                let player = host.player(click.player)?;
                if runtime::consumes(player.is_creative(&*host) == Some(true)) {
                    let living = host.living(player.entity())?;
                    consume_one(host, living, click.hand, click.stack);
                }
                Some(InteractionResult::SuccessServer)
            }
            Plan::Remove => {
                let item = runtime::camo_drop(routed_item)?;
                let key = host.item_key(&Identifier::parse(item).ok()?)?;
                let player = host.player(click.player)?;
                // Upstream keeps the camo when the player has no room for the item.
                if !give_back(host, player, ItemStack::of(key)) {
                    return None;
                }
                let cleared = if second {
                    clear_camo_two(host, level, click.pos)
                } else {
                    clear_camo(host, level, click.pos)
                };
                if !cleared {
                    return None;
                }
                Some(InteractionResult::SuccessServer)
            }
            Plan::None => None,
        }
    }

    /// A player break: remember the camo while the block entity is still in the world, for this
    /// tick's loot roll.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let entity = host.block_entity(level, event.pos)?;
        let data = entity.data(host)?;
        let (camo, camo_item) = read_camo(&data);
        let (_, camo_item_two) = read_camo_two(&data);
        // The camo block itself is only kept for the readout; the item is what drops.
        let _ = camo;
        // A double panel returns both its camos (upstream's two split panel
        // drops carry one camo item each); every other frame has no second.
        let mut stacks = Vec::new();
        for held in [camo_item, camo_item_two].into_iter().flatten() {
            let Some(item) = runtime::break_camo_drop(BreakSource::Player, Some(&held)) else {
                continue;
            };
            let Some(key) = host.item_key(&Identifier::parse(item).ok()?) else {
                continue;
            };
            stacks.push(ItemStack::of(key));
        }
        if stacks.is_empty() {
            return None;
        }
        stash_broken(event.pos, stacks);
        // The break itself is unchanged.
        None
    }

    /// The vertical stairs' `stairs_type` follows its neighbours
    /// (`FramedVerticalStairsBlock.updateShape:56-71` feeding
    /// `getStateFromContext`, `:73-144`): recompute it when a neighbour other
    /// than the back or the clockwise one changes. The pin asks this of every
    /// block on the frame's block entity type, so another frame answers
    /// nothing.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        if level.state_block(event.state)? != FRAMED_VERTICAL_STAIRS {
            return None;
        }
        let facing = level.state_property(event.state, "facing")?.to_owned();
        let side = match event.direction {
            Direction::North => "north",
            Direction::South => "south",
            Direction::East => "east",
            Direction::West => "west",
            _ => "",
        };
        // The back and the clockwise neighbour never change the type
        // (`updateShape:66-70`); up and down always recompute.
        if side == opposite_horizontal(&facing) {
            return None;
        }
        if side == turn_horizontal(&facing, Spin::Clockwise) {
            return None;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let front = shifted(pos, horizontal_offset(&facing));
        let ccw = turn_horizontal(&facing, Spin::Counterclockwise);
        let left = shifted(pos, horizontal_offset(ccw));
        let above = shifted(pos, [0, 1, 0]);
        let below = shifted(pos, [0, -1, 0]);
        let stairs_type = vertical_stairs_type(
            &facing,
            context_stair_at(&*level, front),
            context_stair_at(&*level, left),
            is_vertical_stairs_at(&*level, above),
            is_vertical_stairs_at(&*level, below),
        );
        if level.state_property(event.state, "stairs_type") == Some(stairs_type) {
            return None;
        }
        level.state_with_property(event.state, "stairs_type", stairs_type)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Frame {
    /// `EntityBlock.newBlockEntity`: the frame's saved data starts empty.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// `BlockEntity.getUpdateTag`: always both keys, so a removal's empty values reach a client
    /// whose copy still shows the old camo (an update tag merges field by field). A double
    /// block's second pair rides along always (empty on every other frame, whose renderer
    /// never reads it), so a second-camo removal clears the same way.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let (camo, camo_item) = read_camo(&event.entity.nbt);
        let (camo_two, camo_item_two) = read_camo_two(&event.entity.nbt);
        let mut tag = Compound::new();
        tag.insert(
            CAMO_TAG.into(),
            Tag::String(camo.as_deref().unwrap_or("").into()),
        );
        tag.insert(
            CAMO_ITEM_TAG.into(),
            Tag::String(camo_item.as_deref().unwrap_or("").into()),
        );
        tag.insert(
            CAMO_TWO_TAG.into(),
            Tag::String(camo_two.as_deref().unwrap_or("").into()),
        );
        tag.insert(
            CAMO_ITEM_TWO_TAG.into(),
            Tag::String(camo_item_two.as_deref().unwrap_or("").into()),
        );
        // The adjustable double slab's split height rides the same tag: a
        // client's copy merges field by field, so a deform reaches it.
        tag.insert(
            runtime::FIRST_HEIGHT_TAG.into(),
            Tag::Int(stored_first_height(&event.entity.nbt)),
        );
        // The collapsible's packed vertex offsets, for the same reason.
        tag.insert(
            OFFSETS_TAG.into(),
            Tag::Int(pack_offsets(stored_offsets(&event.entity.nbt))),
        );
        Some(tag)
    }

    /// `BlockEntityRenderer.submit`: the camo on the frame's own shape — the cube wears the
    /// camo state's model, the other shapes wear its faces cut to their boxes — or the frame's
    /// own texture when no camo is set, when the camo's block is not in this client's
    /// resources, or when the camo's model draws nothing anywhere (a chest, a bed, a sign is
    /// drawn by its own block entity), so a frame is never invisible.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let (camo, _) = read_camo(&event.entity.nbt);
        let state = camo.as_deref().and_then(CamoState::parse);
        let block = state.as_ref().map(CamoState::block);
        // The frame's own boxes, from its state's properties (`type=bottom`, `facing=east`).
        let own = host.block_state_string(event.state);
        let own_state = own.as_deref().and_then(CamoState::parse);
        let boxes = frame_boxes(event.block, &|key| {
            own_state
                .as_ref()
                .and_then(|state| state.properties().iter().find(|(name, _)| *name == key))
                .map(|(_, value)| (*value).to_owned())
        });
        if event.block == FRAMED_DOUBLE_PANEL
            || event.block == FRAMED_SPLIT_PILLAR_SOCKET
            || event.block == FRAMED_DOUBLE_SLOPE
            || event.block == FRAMED_DOUBLE_STAIRS
            || event.block == FRAMED_VERTICAL_DOUBLE_STAIRS
            || event.block == FRAMED_DOUBLE_SLAB
            || event.block == runtime::FRAMED_ADJ_DOUBLE_SLAB
            || event.block == runtime::FRAMED_ADJ_DOUBLE_PANEL
            || event.block == runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL
            || event.block == runtime::FRAMED_DIVIDED_PANEL_VERTICAL
            || event.block == runtime::FRAMED_DIVIDED_SLAB
            || event.block == runtime::FRAMED_DIVIDED_SLOPE
        {
            // Two camos, each cut to its own part (`FBClient.java:291`
            // merged double model; the split socket's two part shapes; the
            // double slope's two slope states): the double panel's two half
            // panels, the split socket's plate and seated column, the double
            // slope's back-to-back wedges; an empty or model-less part draws
            // the frame texture on its part, as the single frames do.
            let (camo_two, _) = read_camo_two(&event.entity.nbt);
            let prop = |name: &str| {
                own_state
                    .as_ref()
                    .and_then(|state| {
                        state
                            .properties()
                            .iter()
                            .find(|(key, _)| *key == name)
                            .map(|(_, value)| *value)
                    })
                    .unwrap_or("north")
            };
            let facing = prop("facing");
            let (first_boxes, second_boxes) = if event.block == FRAMED_SPLIT_PILLAR_SOCKET {
                split_pillar_socket_halves(facing)
            } else if event.block == FRAMED_DOUBLE_SLOPE {
                double_slope_halves(facing, prop("slope_type"))
            } else if event.block == FRAMED_DOUBLE_STAIRS {
                double_stairs_halves(facing, prop("half") == "top", prop("shape"))
            } else if event.block == FRAMED_VERTICAL_DOUBLE_STAIRS {
                vertical_double_stairs_halves(facing, prop("stairs_type"))
            } else if event.block == FRAMED_DOUBLE_SLAB {
                double_slab_halves()
            } else if event.block == runtime::FRAMED_ADJ_DOUBLE_SLAB {
                runtime::adjustable_double_halves("up", stored_first_height(&event.entity.nbt))
            } else if event.block == runtime::FRAMED_ADJ_DOUBLE_PANEL {
                runtime::adjustable_double_halves(facing, stored_first_height(&event.entity.nbt))
            } else if event.block == runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL {
                divided_panel_halves(facing)
            } else if event.block == runtime::FRAMED_DIVIDED_PANEL_VERTICAL {
                divided_vertical_halves(facing)
            } else if event.block == runtime::FRAMED_DIVIDED_SLAB {
                runtime::divided_slab_halves(facing, prop("top") == "true")
            } else if event.block == runtime::FRAMED_DIVIDED_SLOPE {
                runtime::divided_slope_halves(facing, prop("slope_type"))
            } else {
                double_panel_halves(facing)
            };
            for (slot_camo, half_boxes) in [
                (camo.as_deref(), &first_boxes),
                (camo_two.as_deref(), &second_boxes),
            ] {
                let drawn = slot_camo.is_some_and(|held| {
                    draw_camo_cut(host, event.pos, held, event.draw, half_boxes)
                });
                if !drawn {
                    draw_frame(event.draw, half_boxes);
                }
            }
            return;
        }
        if event.block == FRAMED_COLLAPSIBLE_BLOCK {
            // `FramedCollapsibleBlockGeometry`: the camo cut to the 12-vertex
            // cube the stored offsets make, or the frame on the same surface.
            let face = own_state
                .as_ref()
                .and_then(|state| parsed_state_property(state, NULLABLE_FACE_PROPERTY));
            let face = face.as_deref().filter(|side| SIDES.contains(side));
            let offsets = stored_offsets(&event.entity.nbt);
            let quads = collapsible_quads(face, offsets);
            let drawn = camo.as_deref().is_some_and(|held| {
                draw_collapsible_camo(host, event.pos, held, event.draw, &quads)
            });
            if !drawn {
                draw_collapsible_frame(event.draw, &quads);
            }
            return;
        }
        match runtime::render(block) {
            Render::Camo(block) => {
                let drawn = if event.block == FRAMED_CUBE || is_marked_cube(event.block) {
                    // `draw.block` answers true for a known block whose model draws
                    // nothing (a chest), so the empty-model check comes first here too:
                    // the frame, never nothing.
                    match (&camo, &state) {
                        (Some(camo), Some(state)) => {
                            camo_model_draws(host, camo)
                                && host
                                    .block_key(block)
                                    .is_some_and(|key| event.draw.block(key, state.properties()))
                        }
                        _ => false,
                    }
                } else {
                    match (&camo, &state) {
                        (Some(camo), Some(_)) => {
                            draw_camo_cut(host, event.pos, camo, event.draw, &boxes)
                        }
                        _ => false,
                    }
                };
                if !drawn {
                    draw_frame(event.draw, &boxes);
                }
                // The marked special cubes wear their aux frame model over the
                // camo (`FramedMarkedCubeGeometry:40-42`): the slime/redstone
                // corner ticks at the face edges, centre transparent. Like
                // upstream's, it follows any camo, drawn or fallen back.
                let enabled = host
                    .setting_bool(SHOW_SPECIAL_CUBE_OVERLAY_SETTING)
                    .unwrap_or(true);
                if let Some(sprite) = marked_overlay(event.block, state.is_some(), enabled) {
                    let (from, to) = MARKED_OVERLAY_BOX;
                    let face = CubeFace::new(sprite);
                    event.draw.cube(from, to, [Some(face); 6], 0x00FF_FFFF);
                }
            }
            Render::Frame => draw_frame(event.draw, &boxes),
        }
    }
}

/// Placing a panel into a panel's inner half replaces it with the double
/// panel (`FramedPanelBlock.createBlockItem` +
/// `FramedSpecialBlockItem.tryReplace`, `FramedPanelBlock.java:67-82`,
/// `FramedSpecialBlockItem.java:39-84`): the replaced state keeps the
/// panel's facing, its camo stays the first camo, a camo the placed stack
/// itself carries lands on the second half, and one panel item is consumed
/// in survival. The pin cannot answer vanilla's `can_be_replaced` for a
/// mod block (`blocked(can_be_replaced)` — the engine's replaceable test,
/// `place.rs:214-290`, has no mod override), so the click is claimed in
/// `use_item_on` before the placement falls through, which is also where a
/// camo application would be. A sneaking click never replaces (upstream's
/// `canBeReplaced` shift gate, `FramedPanelBlock.java:52`).
fn panel_replacement_click(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
    level: LevelRef,
    facing: &str,
    camo: Option<&str>,
    camo_item: Option<&str>,
) -> Option<InteractionResult> {
    let click = event.click;
    let player = host.player(click.player)?;
    if sneaking(host, player) {
        return None;
    }
    let local = [
        click.hit.point[0] - f64::from(click.pos[0]),
        click.hit.point[1] - f64::from(click.pos[1]),
        click.hit.point[2] - f64::from(click.pos[2]),
    ];
    if !double_panel_replacement(facing, click.hit.face, local) {
        return None;
    }
    let new_state = host.block_state_id(&format!("{FRAMED_DOUBLE_PANEL}[facing={facing}]"))?;
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if !matches!(
        level.set_block(&mut *host, click.pos, new_state, flags),
        Ok(true)
    ) {
        return None;
    }
    // The replaced panel's camo stays the first camo (upstream's
    // `wrapInStateCopy` copies the block entity; the swap may have recreated
    // it, so it is written again either way).
    if let (Some(state), Some(item)) = (camo, camo_item) {
        write_camo(host, level, click.pos, state, item);
    }
    if let Some(stack) = click.stack
        && item_camo_state(stack).is_some()
    {
        apply_stack_camo(host, level, click.pos, stack, true);
    }
    if runtime::consumes(player.is_creative(&*host) == Some(true)) {
        let living = host.living(player.entity())?;
        consume_one(host, living, click.hand, click.stack);
    }
    Some(InteractionResult::SuccessServer)
}

/// The frame item: a frame placed with a block item in the off hand takes it as its camo
/// (upstream's `AbstractFramedBlock.setPlacedBy` -> `tryApplyCamoImmediately`).
struct FrameItem;

#[mod_api::horizon_part]
impl ItemPart for FrameItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let face = match event.face {
            BlockFace::Down => "down",
            BlockFace::Up => "up",
            BlockFace::North => "north",
            BlockFace::South => "south",
            BlockFace::West => "west",
            BlockFace::East => "east",
            _ => "",
        };
        // A framed pillar or post takes its axis from the clicked face
        // (`FramedPillarBlock.getStateForPlacement`, `:43-49`; one class
        // for both, `FBContent.java:278,282`): the face's axis, written
        // over the template default before anything else reads the
        // placed state.
        if event.stack.item().id(&*host) == FRAMED_PILLAR
            || event.stack.item().id(&*host) == FRAMED_POST
        {
            let axis = pillar_axis_for_face(face);
            if !axis.is_empty() {
                host.set_block_property(event.pos, "axis", axis);
            }
        }
        // A framed slab corner takes its quarter and half from the
        // clicked face and click point (`FramedSlabCornerBlock
        // .getStateForPlacement:37-43`, `withHalfOrQuarterFacing` +
        // `withTop`): written over the template default before
        // anything else reads the placed state.
        if event.stack.item().id(&*host) == FRAMED_SLAB_CORNER
            && let Some((facing, top)) = slab_corner_placement(face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
            host.set_block_property(event.pos, "top", if top { "true" } else { "false" });
        }
        // A framed half pillar takes the opposite of the clicked face as
        // its facing (`FramedHalfPillarBlock.getStateForPlacement`,
        // `:43-48`, `withTargetFacing`): written over the template
        // default before anything else reads the placed state.
        if event.stack.item().id(&*host) == FRAMED_HALF_PILLAR {
            let facing = half_pillar_facing_for_face(face);
            if !facing.is_empty() {
                host.set_block_property(event.pos, "facing", facing);
            }
        }
        // A framed slab edge takes the placer's horizontal facing and
        // the clicked half (`FramedSlabEdgeBlock.getStateForPlacement`,
        // `:39-45`, `withHorizontalFacing` + `withTop`): the facing is
        // `Entity.getDirection` of the placer (the pin's
        // `EntityRef::direction`), written over the template default
        // before anything else reads the placed state. A placement
        // with no placer writes nothing and keeps north/false.
        if event.stack.item().id(&*host) == FRAMED_SLAB_EDGE
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some((facing, top)) = slab_edge_placement(dir, face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
            host.set_block_property(event.pos, "top", if top { "true" } else { "false" });
        }
        // A framed threeway corner pillar takes its facing and half
        // from the placer direction, clicked face and click point
        // (`FramedThreewayCornerPillarBlock.getStateForPlacement`,
        // `:36-42`, `withHalfFacing` + `withTop`): on a Y face the
        // placer's direction (turned clockwise past the clicked half)
        // picks the facing, on a vertical face the slab corner's
        // shipped rule applies. Written over the template default
        // before anything else reads the placed state. A placement
        // with no placer writes nothing and keeps north/false.
        if event.stack.item().id(&*host) == FRAMED_THREEWAY_CORNER_PILLAR
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some((facing, top)) = threeway_placement(dir, face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
            host.set_block_property(event.pos, "top", if top { "true" } else { "false" });
        }
        // A framed pillar socket (and the split pillar socket, which
        // inherits its placement) takes the opposite of the clicked
        // face as its facing (`FramedPillarSocketBlock
        // .getStateForPlacement`, `:36-41`, `withTargetFacing`) — the
        // half pillar's shipped rule (`half_pillar_facing_for_face`).
        // Written over the template default before anything else reads
        // the placed state; an unknown face writes nothing.
        if event.stack.item().id(&*host) == FRAMED_PILLAR_SOCKET
            || event.stack.item().id(&*host) == FRAMED_SPLIT_PILLAR_SOCKET
        {
            let facing = half_pillar_facing_for_face(face);
            if !facing.is_empty() {
                host.set_block_property(event.pos, "facing", facing);
            }
        }
        // A framed double slope takes its facing and slope type from the
        // placer's direction, the clicked face and the click point
        // (`FramedDoubleSlopeBlock.getStateForPlacement:44-47`,
        // `withHorizontalFacingAndSlopeType`): written over the template
        // default before anything else reads the placed state.
        if event.stack.item().id(&*host) == FRAMED_DOUBLE_SLOPE
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some((facing, slope_type)) = double_slope_placement(dir, face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
            host.set_block_property(event.pos, "slope_type", slope_type);
        }
        // A framed vertical double stairs takes its facing from the placer
        // direction, the clicked face and the click point
        // (`FramedVerticalStairsBlock.getStateForPlacement` ->
        // `withHalfFacing`, `PlacementStateBuilder.java:228-246`), written
        // over the template default. The neighbour-derived stairs type
        // (`getStateFromContext`) is not ported: the declared default stands.
        if event.stack.item().id(&*host) == FRAMED_VERTICAL_DOUBLE_STAIRS
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some(facing) = vertical_double_stairs_placement(dir, face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
        }
        // A framed vertical stairs takes its facing the same way and then
        // its `stairs_type` from the neighbours
        // (`FramedVerticalStairsBlock.getStateForPlacement:47-53` ->
        // `withHalfFacing` + `getStateFromContext`, `:73-144`), written over
        // the template default.
        if event.stack.item().id(&*host) == FRAMED_VERTICAL_STAIRS
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some(facing) = vertical_double_stairs_placement(dir, face, event.click)
        {
            host.set_block_property(event.pos, "facing", facing);
            if let Some(level) = placer.level(&*host) {
                let front = shifted(event.pos, horizontal_offset(facing));
                let ccw = turn_horizontal(facing, Spin::Counterclockwise);
                let left = shifted(event.pos, horizontal_offset(ccw));
                let above = shifted(event.pos, [0, 1, 0]);
                let below = shifted(event.pos, [0, -1, 0]);
                let stairs_type = vertical_stairs_type(
                    facing,
                    context_stair_of(host, level, front),
                    context_stair_of(host, level, left),
                    is_vertical_stairs_of(host, level, above),
                    is_vertical_stairs_of(host, level, below),
                );
                host.set_block_property(event.pos, "stairs_type", stairs_type);
            }
        }
        // A framed centered panel takes its facing from the placer's
        // horizontal direction, with SOUTH and WEST flipped to the opposite
        // (`FramedCenteredPanelBlock.getStateForPlacement`), written over the
        // template default; only north and east ever occur.
        if event.stack.item().id(&*host) == runtime::FRAMED_CENTERED_PANEL
            && let Some(placer) = event.placer
            && let Some(dir) = placer.entity().direction(&*host)
            && let Some(facing) = runtime::centered_panel_facing(dir)
        {
            host.set_block_property(event.pos, "facing", facing);
        }
        // The double stairs keeps its oak_stairs template's `waterlogged`
        // property although upstream removes it (`FramedDoubleStairsBlock
        // .java:41-44`): clear what the template's placement set in water,
        // so the frame never holds water upstream's block cannot.
        let block_id = event.stack.item().id(&*host);
        let template = match state_property(host, event.state, "waterlogged").as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
        let wanted = placed_waterlogged(&block_id, template).filter(|want| Some(*want) != template);
        if let Some(want) = wanted {
            host.set_block_property(
                event.pos,
                "waterlogged",
                if want { "true" } else { "false" },
            );
        }
        let Some(placer) = event.placer else {
            return;
        };
        let Some(level) = placer.level(&*host) else {
            return;
        };
        // A stack carrying its own camo places it (upstream's
        // `applyImplicitComponents`); an off-hand block item then applies
        // only to a frame still uncamo'd, as `tryApplyCamoImmediately` does.
        if camo_at(host, level, event.pos).0.is_none() {
            apply_stack_camo(host, level, event.pos, event.stack, false);
        }
        if camo_at(host, level, event.pos).0.is_some() {
            return;
        }
        let Some(living) = host.living(placer.entity()) else {
            return;
        };
        let Some(offhand) = living.hand_item(&*host, Hand::Off) else {
            return;
        };
        // Upstream's applicator branch (`tryApplyCamoImmediately`): a loaded
        // applicator in the off hand stamps its selected slot on placement,
        // ahead of the block-item route, and a blank one ends the try.
        if offhand.item().id(&*host) == FRAMED_APPLICATOR {
            if applicator_data(&offhand).selected_stack().is_some() {
                let creative = placer.is_creative(&*host) == Some(true);
                applicator_stamp(
                    host,
                    level,
                    event.pos,
                    living,
                    Hand::Off,
                    &offhand,
                    creative,
                );
            }
            return;
        }
        let Plan::Apply { state, item } = camo_plan(host, Some(&offhand), None) else {
            return;
        };
        if !write_camo(host, level, event.pos, &state, &item) {
            return;
        }
        if runtime::consumes(placer.is_creative(&*host) == Some(true)) {
            consume_one(host, living, Hand::Off, Some(&offhand));
        }
    }
}

/// The framed items' special model renderer: from the stack's carried camo
/// (`minecraft:custom_data` `{framedblocks: {camo: "<state>"}}`, upstream's
/// `DC_TYPE_CAMO_LIST`), answer the camo block's model over the frame — or
/// the frame's own model when the stack carries none, the client setting is
/// off, the camo's model draws nothing (a chest), or the frame is shaped
/// (a part is one whole model, so no cut to the shape exists for items).
struct FrameItemPreview;

impl SpecialModelRenderer for FrameItemPreview {
    fn extract(
        &self,
        host: &dyn ClientHost,
        stack: &ItemStack,
        _config: &Tag,
    ) -> Result<Vec<SpecialModelPart>, String> {
        let frame = stack.item().id(host);
        let frame_part = frame_item_model(&frame)
            .map(SpecialModelPart::new)
            .ok_or_else(|| format!("{frame} has no framed item model"))?;
        let carried = item_camo_state(stack);
        let block = carried
            .as_deref()
            .and_then(CamoState::parse)
            .map(|state| state.block().to_owned());
        let render_camo = host.setting_bool(ITEM_CAMO_SETTING).unwrap_or(true);
        let marked_on = host
            .setting_bool(SHOW_SPECIAL_CUBE_OVERLAY_SETTING)
            .unwrap_or(true);
        let preview = item_preview(frame.as_str(), block.as_deref(), render_camo, marked_on);
        // The camo part only when its model draws something: naming a model
        // the packs have but that shows no face (a chest) would draw nothing
        // instead of the frame — the same fallback the block entity draws.
        let camo_part = match &preview {
            ItemPreview::Frame => None,
            ItemPreview::Camo(block_id) | ItemPreview::CamoOverMarked(block_id) => {
                let draws = carried
                    .as_deref()
                    .is_some_and(|state| camo_model_draws(host, state));
                draws
                    .then(|| camo_item_model(block_id))
                    .flatten()
                    .map(SpecialModelPart::new)
            }
        };
        let mut parts = vec![camo_part.unwrap_or(frame_part)];
        if let ItemPreview::CamoOverMarked(_) = preview
            && let Some(sprite) = marked_overlay(&frame, true, true)
        {
            // The aux sprite id is the aux model id (cube_all of the same
            // texture under models/block/), posed at the 1.002 centre scale.
            parts.push(SpecialModelPart::new(sprite).with_transform(MARKED_ITEM_AUX_TRANSFORM));
        }
        Ok(parts)
    }
}

/// The camo state a stack carries in its component patch, if any:
/// `minecraft:custom_data` holding `{framedblocks: {camo: "<state>"}}`.
fn item_camo_state(stack: &ItemStack) -> Option<String> {
    let patch = stack.components()?.as_nbt();
    item_camo_in_patch(patch)
}

/// The carried camo state in a component patch compound.
fn item_camo_in_patch(patch: &Compound) -> Option<String> {
    let Tag::Compound(data) = patch.get(&CUSTOM_DATA_COMPONENT.into())? else {
        return None;
    };
    let Tag::Compound(framed) = data.get(&ITEM_CAMO_KEY.into())? else {
        return None;
    };
    string_tag(framed, ITEM_CAMO_TAG)
}

/// Puts the camo a placed stack carries on the frame it just placed
/// (upstream's `applyImplicitComponents`, `FramedBlockEntity.java:932-940`):
/// the state is canonicalised through the registry like the command writes
/// one, and the item a break gives back is the camo block's item.
fn apply_stack_camo(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: &ItemStack,
    second: bool,
) -> bool {
    let Some(state) = item_camo_state(stack) else {
        return false;
    };
    let Some(parsed) = host.block_state_id(&state) else {
        return false;
    };
    let Some(canonical) = host.block_state_string(parsed) else {
        return false;
    };
    let Some(camo) = CamoState::parse(&canonical) else {
        return false;
    };
    if !runtime::is_camo_block(camo.block()) {
        return false;
    }
    let item = host
        .block_key(camo.block())
        .and_then(|block| host.block_item(block))
        .map(|item| item.id(host))
        .unwrap_or_default();
    if second {
        write_camo_two(host, level, pos, &canonical, &item)
    } else {
        write_camo(host, level, pos, &canonical, &item)
    }
}

/// The blueprint on a frame (`FramedBlueprintItem.useOn`): a sneak click
/// copies this frame's block and camo onto the held blueprint (written back
/// through the hand — the clone-write route `consume_one` already persists),
/// and a plain click with a written blueprint stamps its camo here. A blank
/// blueprint falls through, leaving the frame untouched. A survival stamp
/// consumes exactly one matching camo item from the inventory (upstream's
/// `consumeItems`; the held stack is the blueprint, not the camo) and is
/// refused when none is held (`checkMissingMaterials`); creative is exempt.
fn blueprint_click_frame(
    host: &mut dyn ServerHost,
    event: &UseItemOnEvent<'_>,
    level: LevelRef,
    camo: Option<&str>,
    camo_item: Option<&str>,
) -> Option<InteractionResult> {
    let click = event.click;
    let stack = click.stack?;
    let player = host.player(click.player)?;
    let data = blueprint_data(stack);
    match blueprint_click(data.is_some(), sneaking(host, player), true) {
        BlueprintGesture::Copy => {
            let own = host.block_state_string(event.state)?;
            let frame_block = CamoState::parse(&own)?.block().to_owned();
            let copy = blueprint_copy(&frame_block, camo, camo_item)?;
            let written = with_blueprint(stack, &copy)?;
            let living = host.living(player.entity())?;
            let wrote = matches!(
                living.set_hand_item(host, click.hand, Some(written)),
                Ok(true)
            );
            if wrote {
                // The same click goes on to the item's own use, which would
                // read the just-written copy as a sneak-clear. Mark this
                // player copy-just-now so that clear stands down; the mark
                // lives one tick past the copy (the click straddles a tick
                // boundary in game: the tick's end runs between the block
                // hook and the item use, measured 2026-12-12).
                let tick = tick_clock();
                copied_this_tick()
                    .lock()
                    .expect("the copy-mark lock is held for one insert")
                    .insert(click.player, tick);
            }
            wrote.then_some(InteractionResult::SuccessServer)
        }
        BlueprintGesture::Apply => match blueprint_stamp(&data?) {
            BlueprintStamp::Camo { state, item } => {
                let parsed = host.block_state_id(state)?;
                let canonical = host.block_state_string(parsed)?;
                let parsed_camo = CamoState::parse(&canonical)?;
                if !runtime::is_camo_block(parsed_camo.block()) {
                    return None;
                }
                // Upstream refuses the apply when the camo material is
                // missing (`checkMissingMaterials`) and consumes it only
                // after a successful place in survival (`consumeItems`):
                // here that is exactly one matching camo item from the
                // inventory (the held stack is the blueprint). Creative
                // and a camo with no item are free (`blueprint_consume`).
                let creative = player.is_creative(&*host) == Some(true);
                let held = inventory_count_of(host, player, item);
                match blueprint_consume(creative, Some(item), held) {
                    BlueprintConsume::Refuse => None,
                    BlueprintConsume::StampFree => {
                        write_camo(host, level, click.pos, &canonical, item)
                            .then_some(InteractionResult::SuccessServer)
                    }
                    BlueprintConsume::ConsumeOne => {
                        if !write_camo(host, level, click.pos, &canonical, item) {
                            return None;
                        }
                        if !take_one_from_inventory(host, player, item) {
                            // The stamp landed but its item could not be
                            // taken: clear it again rather than duplicate
                            // (the applicator stamp's rollback, above).
                            clear_camo(host, level, click.pos);
                            return None;
                        }
                        Some(InteractionResult::SuccessServer)
                    }
                }
            }
            BlueprintStamp::Clear => {
                clear_camo(host, level, click.pos).then_some(InteractionResult::SuccessServer)
            }
        },
        BlueprintGesture::Clear | BlueprintGesture::Pass => None,
    }
}

/// The copy a blueprint stack carries, if any: `minecraft:custom_data`
/// holding `{framedblocks: {blueprint: {block, camo, item}}}`.
fn blueprint_data(stack: &ItemStack) -> Option<BlueprintCopy> {
    blueprint_in_patch(stack.components()?.as_nbt())
}

/// The carried copy in a component patch compound.
fn blueprint_in_patch(patch: &Compound) -> Option<BlueprintCopy> {
    let Tag::Compound(data) = patch.get(&CUSTOM_DATA_COMPONENT.into())? else {
        return None;
    };
    let Tag::Compound(framed) = data.get(&ITEM_CAMO_KEY.into())? else {
        return None;
    };
    let Tag::Compound(copy) = framed.get(&BLUEPRINT_KEY.into())? else {
        return None;
    };
    Some(BlueprintCopy {
        block: string_tag(copy, BLUEPRINT_BLOCK_TAG)?,
        camo: string_tag(copy, BLUEPRINT_CAMO_TAG),
        camo_item: string_tag(copy, BLUEPRINT_ITEM_TAG),
    })
}

/// `stack` with `copy` written into its `custom_data` patch (the merge keeps
/// any other component overrides the stack carries).
fn with_blueprint(stack: &ItemStack, copy: &BlueprintCopy) -> Option<ItemStack> {
    let mut inner = Compound::new();
    inner.insert(
        BLUEPRINT_BLOCK_TAG.into(),
        Tag::String(copy.block.as_str().into()),
    );
    if let Some(camo) = &copy.camo {
        inner.insert(BLUEPRINT_CAMO_TAG.into(), Tag::String(camo.as_str().into()));
    }
    if let Some(item) = &copy.camo_item {
        inner.insert(BLUEPRINT_ITEM_TAG.into(), Tag::String(item.as_str().into()));
    }
    let mut framed = Compound::new();
    framed.insert(BLUEPRINT_KEY.into(), Tag::Compound(inner));
    let mut data = Compound::new();
    data.insert(ITEM_CAMO_KEY.into(), Tag::Compound(framed));
    let mut patch = Compound::new();
    patch.insert(CUSTOM_DATA_COMPONENT.into(), Tag::Compound(data));
    let mut out = stack.clone();
    out.apply_components(&patch).ok()?;
    Some(out)
}

/// `stack` with its carried copy erased (upstream's sneak-use clear writes
/// the empty data back): the rest of the patch survives.
fn without_blueprint(stack: &ItemStack) -> Option<ItemStack> {
    let mut patch = stack.components()?.as_nbt().clone();
    if let Some(Tag::Compound(data)) = patch.get(&CUSTOM_DATA_COMPONENT.into()).cloned() {
        let mut data = data;
        if let Some(Tag::Compound(framed)) = data.get(&ITEM_CAMO_KEY.into()).cloned() {
            let mut framed = framed;
            framed.remove(&BLUEPRINT_KEY.into());
            if framed.is_empty() {
                data.remove(&ITEM_CAMO_KEY.into());
            } else {
                data.insert(ITEM_CAMO_KEY.into(), Tag::Compound(framed));
            }
        }
        if data.is_empty() {
            patch.remove(&CUSTOM_DATA_COMPONENT.into());
        } else {
            patch.insert(CUSTOM_DATA_COMPONENT.into(), Tag::Compound(data));
        }
    }
    let mut out = stack.clone();
    out.set_components(patch).ok()?;
    Some(out)
}

/// The blueprint item: sneak-use erases its carried copy
/// (`FramedBlueprintItem.use` — the server's empty data). The event carries
/// no click target, so a sneak click that reached the item at all clears;
/// on a frame the copy branch of `use_item_on` answers first.
struct BlueprintItem;

#[mod_api::horizon_part]
impl ItemPart for BlueprintItem {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let player = server.player(event.player)?;
        if !sneaking(server, player) {
            return None;
        }
        // A copy written by this same click's block hook (measured in game:
        // the item use runs right after it, stack refreshed, even across a
        // tick boundary) is not a clear — a mark at most one tick old
        // stands the clear down, once.
        let tick = tick_clock();
        let mut marks = copied_this_tick()
            .lock()
            .expect("the copy-mark lock is held for one lookup");
        if marks
            .get(&event.player)
            .is_some_and(|at| tick.saturating_sub(*at) <= 1)
        {
            marks.remove(&event.player);
            return None;
        }
        drop(marks);
        blueprint_data(event.stack)?;
        let cleared = without_blueprint(event.stack)?;
        let living = server.living(player.entity())?;
        matches!(
            living.set_hand_item(server, event.hand, Some(cleared)),
            Ok(true)
        )
        .then_some(InteractionResult::SuccessServer)
    }
}

/// The blueprint items' special model renderer: the written sheet when the
/// stack carries a copy, the blank sheet when it does not (upstream's
/// `blueprint_has_data` condition over the same two models).
struct BlueprintPreview;

impl SpecialModelRenderer for BlueprintPreview {
    fn extract(
        &self,
        _host: &dyn ClientHost,
        stack: &ItemStack,
        _config: &Tag,
    ) -> Result<Vec<SpecialModelPart>, String> {
        Ok(vec![SpecialModelPart::new(blueprint_model(
            blueprint_data(stack).is_some(),
        ))])
    }
}

/// The applicator on a frame (`FramedBlockEntity.handleInteraction`'s
/// applicator branch): on an empty frame a loaded applicator stamps its
/// selected slot's camo (survival shrinks the internal stack by one, the
/// selection advancing when it empties, creative shrinks nothing), a blank
/// one FAILs the click, and on a camo'd frame the click falls through.
fn applicator_click_frame(
    host: &mut dyn ServerHost,
    event: &UseItemOnEvent<'_>,
    level: LevelRef,
    camo: Option<&str>,
) -> Option<InteractionResult> {
    let click = event.click;
    let stack = click.stack?;
    let loaded = applicator_data(stack).selected_stack().is_some();
    match applicator_click(camo.is_some(), loaded) {
        ApplicatorGesture::Apply => {
            let player = host.player(click.player)?;
            let living = host.living(player.entity())?;
            let creative = player.is_creative(&*host) == Some(true);
            let applied =
                applicator_stamp(host, level, click.pos, living, click.hand, stack, creative);
            if applied {
                // The same click goes on to the item's own use, which would
                // read the sneak as a menu open; stand that down once, as
                // the blueprint copy mark does for its clear.
                let tick = tick_clock();
                applied_this_tick()
                    .lock()
                    .expect("the applied-mark lock is held for one insert")
                    .insert(click.player, tick);
                Some(InteractionResult::SuccessServer)
            } else {
                None
            }
        }
        ApplicatorGesture::Fail => Some(InteractionResult::Fail),
        ApplicatorGesture::Pass => None,
    }
}

/// Stamps the applicator `stack`'s selected slot on the frame at `pos` and
/// writes the shrunk content back through `hand`. The frame write lands
/// first (on this port's own Part it cannot fail for a frame block entity);
/// if the hand write-back is refused the fresh camo is cleared again, so an
/// application never duplicates or loses the internal item silently.
fn applicator_stamp(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    living: LivingRef,
    hand: Hand,
    stack: &ItemStack,
    creative: bool,
) -> bool {
    let mut content = applicator_data(stack);
    let Some((_, item_id, _)) = content.selected_stack() else {
        return false;
    };
    let item_id = item_id.to_owned();
    let Ok(parsed_id) = Identifier::parse(&item_id) else {
        return false;
    };
    let Some(item_key) = host.item_key(&parsed_id) else {
        return false;
    };
    let Some(block_key) = host.item_block(item_key) else {
        return false;
    };
    if !runtime::is_camo_block(&block_key.id(host)) {
        return false;
    }
    let state = default_state(host, block_key);
    let Some(used) = applicator_apply(&mut content, creative) else {
        return false;
    };
    debug_assert_eq!(used.item, item_id);
    if !write_camo(host, level, pos, &state, &item_id) {
        return false;
    }
    let written = with_applicator(stack, &content)
        .is_some_and(|built| matches!(living.set_hand_item(host, hand, Some(built)), Ok(true)));
    if !written {
        clear_camo(host, level, pos);
        return false;
    }
    true
}

/// The content an applicator stack carries, blank when it carries none:
/// `minecraft:custom_data` holding `{framedblocks: {applicator: {selected,
/// slot0..slot15: {item, count}}}}`.
fn applicator_data(stack: &ItemStack) -> ApplicatorContent {
    stack
        .components()
        .map(|patch| applicator_in_patch(patch.as_nbt()))
        .unwrap_or_else(ApplicatorContent::blank)
}

/// The carried applicator content in a component patch compound. Malformed
/// entries (a slot with no item or a non-positive count) read as empty, and
/// an out-of-range selection reads as slot 0, so a damaged patch degrades
/// to a blank applicator rather than stamping the wrong slot.
fn applicator_in_patch(patch: &Compound) -> ApplicatorContent {
    let mut content = ApplicatorContent::blank();
    let Some(Tag::Compound(data)) = patch.get(&CUSTOM_DATA_COMPONENT.into()) else {
        return content;
    };
    let Some(Tag::Compound(framed)) = data.get(&ITEM_CAMO_KEY.into()) else {
        return content;
    };
    let Some(Tag::Compound(applicator)) = framed.get(&APPLICATOR_KEY.into()) else {
        return content;
    };
    if let Some(selected) = int_tag(applicator, APPLICATOR_SELECTED_TAG)
        && selected >= 0
        && (selected as usize) < APPLICATOR_SLOTS
    {
        content.selected = selected as usize;
    }
    for slot in 0..APPLICATOR_SLOTS {
        let slot_key = applicator_slot_key(slot);
        let Some(Tag::Compound(entry)) = applicator.get(&slot_key.as_str().into()) else {
            continue;
        };
        let Some(item) = string_tag(entry, APPLICATOR_ITEM_TAG) else {
            continue;
        };
        let Some(count) = int_tag(entry, APPLICATOR_COUNT_TAG) else {
            continue;
        };
        if count > 0 && !item.is_empty() {
            content.slots[slot] = Some((item, count as u32));
        }
    }
    content
}

/// An integer tag's value (`Tag::Int`, with a `Tag::Long` read the same way
/// the refinedstorage carrier reads its counts).
fn int_tag(compound: &Compound, key: &str) -> Option<i64> {
    match compound.get(&key.into()) {
        Some(Tag::Int(value)) => Some(i64::from(*value)),
        Some(Tag::Long(value)) => Some(*value),
        _ => None,
    }
}

/// `stack` with `content` written into its `custom_data` patch (the rest of
/// the patch survives); a blank content with slot 0 selected erases the key,
/// so a spent applicator reads clean.
fn with_applicator(stack: &ItemStack, content: &ApplicatorContent) -> Option<ItemStack> {
    let mut patch = stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default();
    let mut data = match patch.get(&CUSTOM_DATA_COMPONENT.into()).cloned() {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    let mut framed = match data.get(&ITEM_CAMO_KEY.into()).cloned() {
        Some(Tag::Compound(framed)) => framed,
        _ => Compound::new(),
    };
    if content.is_blank() && content.selected == 0 {
        framed.remove(&APPLICATOR_KEY.into());
    } else {
        let mut applicator = Compound::new();
        applicator.insert(
            APPLICATOR_SELECTED_TAG.into(),
            Tag::Int(content.selected as i32),
        );
        for (slot, entry) in content.slots.iter().enumerate().take(APPLICATOR_SLOTS) {
            if let Some((item, count)) = entry {
                let mut stored = Compound::new();
                stored.insert(
                    APPLICATOR_ITEM_TAG.into(),
                    Tag::String(item.as_str().into()),
                );
                stored.insert(APPLICATOR_COUNT_TAG.into(), Tag::Int(*count as i32));
                applicator.insert(
                    applicator_slot_key(slot).as_str().into(),
                    Tag::Compound(stored),
                );
            }
        }
        framed.insert(APPLICATOR_KEY.into(), Tag::Compound(applicator));
    }
    if framed.is_empty() {
        data.remove(&ITEM_CAMO_KEY.into());
    } else {
        data.insert(ITEM_CAMO_KEY.into(), Tag::Compound(framed));
    }
    if data.is_empty() {
        patch.remove(&CUSTOM_DATA_COMPONENT.into());
    } else {
        patch.insert(CUSTOM_DATA_COMPONENT.into(), Tag::Compound(data));
    }
    let mut out = stack.clone();
    out.set_components(patch).ok()?;
    Some(out)
}

/// The applicator item: sneak-use in the main hand queues its load menu for
/// the next server tick (`CamoApplicatorItem.use` opens the GUI; a menu
/// cannot open inside a use hook). A sneak-use right after an application
/// in the same click stands down once (the applied mark above).
struct ApplicatorItem;

#[mod_api::horizon_part]
impl ItemPart for ApplicatorItem {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        if event.hand != Hand::Main {
            return None;
        }
        let player = server.player(event.player)?;
        if !sneaking(server, player) {
            return None;
        }
        let tick = tick_clock();
        let mut marks = applied_this_tick()
            .lock()
            .expect("the applied-mark lock is held for one lookup");
        if marks
            .get(&event.player)
            .is_some_and(|at| tick.saturating_sub(*at) <= 1)
        {
            marks.remove(&event.player);
            return None;
        }
        drop(marks);
        let slot = u32::try_from(player.selected_slot(&*server)?).ok()?;
        applicator_pending()
            .lock()
            .expect("the applicator pending lock is held for one insert")
            .insert(event.player, slot);
        Some(InteractionResult::SuccessServer)
    }
}

/// Players whose applicator menu a sneak-use queued, by inventory slot, for
/// the next server tick's open.
static APPLICATOR_PENDING: Mutex<BTreeMap<u128, u32>> = Mutex::new(BTreeMap::new());

fn applicator_pending() -> &'static Mutex<BTreeMap<u128, u32>> {
    &APPLICATOR_PENDING
}

/// The applicator menus open, by player: `(window id, inventory slot of the
/// applicator stack)`. The stack in that slot is the menu's storage; the
/// menu itself only displays it.
static APPLICATOR_MENUS: Mutex<BTreeMap<u128, (i32, u32)>> = Mutex::new(BTreeMap::new());

fn applicator_menus() -> &'static Mutex<BTreeMap<u128, (i32, u32)>> {
    &APPLICATOR_MENUS
}

/// Players whose held applicator stamped a frame in the last tick, by tick:
/// the same click's item use must not also open the menu.
static APPLIED_THIS_TICK: Mutex<BTreeMap<u128, u64>> = Mutex::new(BTreeMap::new());

fn applied_this_tick() -> &'static Mutex<BTreeMap<u128, u64>> {
    &APPLIED_THIS_TICK
}

/// A player's stack in main-inventory slot `slot`, if it holds one.
fn inventory_stack_at(host: &dyn ServerHost, player: PlayerRef, slot: u32) -> Option<ItemStack> {
    player
        .inventory_slots(host)?
        .into_iter()
        .find(|(index, _)| *index == slot)
        .map(|(_, stack)| stack)
}

/// The applicator stack a menu is bound to, when its slot still holds one.
fn bound_applicator(host: &dyn ServerHost, player: PlayerRef, slot: u32) -> Option<ItemStack> {
    let stack = inventory_stack_at(host, player, slot)?;
    (stack.item().id(host) == FRAMED_APPLICATOR).then_some(stack)
}

/// The menu's items: the applicator's 16 slots over a 2-row chest (18),
/// rebuilt as plain stacks from the carrier (item id + count).
fn applicator_menu_items(
    host: &dyn ServerHost,
    content: &ApplicatorContent,
) -> Vec<Option<ItemStack>> {
    let mut items: Vec<Option<ItemStack>> = vec![None; 18];
    for (slot, entry) in content.slots.iter().enumerate().take(APPLICATOR_SLOTS) {
        if let Some((item, count)) = entry
            && let Ok(id) = Identifier::parse(item)
            && let Some(key) = host.item_key(&id)
        {
            let mut stack = ItemStack::of(key);
            if stack.set_count(*count).is_ok() {
                items[slot] = Some(stack);
            }
        }
    }
    items
}

/// Opens the bound applicator's menu for a player (a 2-row chest listing its
/// internal slots) and records it for the click router.
fn open_applicator_menu(host: &mut dyn ServerHost, uuid: u128, slot: u32) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(stack) = bound_applicator(host, player, slot) else {
        return;
    };
    let items = applicator_menu_items(host, &applicator_data(&stack));
    let Ok(Some(window)) = host.open_menu(
        uuid,
        2,
        Text::literal("Camo Applicator"),
        items,
        MenuReplace::CloseFirst,
    ) else {
        return;
    };
    applicator_menus()
        .lock()
        .expect("the applicator menu lock is held for one insert")
        .insert(uuid, (window, slot));
}

/// Redraws an open applicator menu from its bound stack, closing it when
/// the slot no longer holds an applicator.
fn refresh_applicator_menu(host: &mut dyn ServerHost, uuid: u128) {
    let Some((window, slot)) = applicator_menus()
        .lock()
        .expect("the applicator menu lock is held for one read")
        .get(&uuid)
        .copied()
    else {
        return;
    };
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(stack) = bound_applicator(host, player, slot) else {
        host.close_menu(uuid);
        applicator_menus()
            .lock()
            .expect("the applicator menu lock is held for one forget")
            .remove(&uuid);
        return;
    };
    let _ = host.menu_set_items(
        uuid,
        window,
        applicator_menu_items(host, &applicator_data(&stack)),
    );
}

/// Gives `count` of `item` to the player's main inventory (a matching
/// partial stack first, then free slots, as `Inventory.add` does) and
/// answers how many fitted; only what fitted may leave the applicator.
fn give_count_to_inventory(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    item: &str,
    count: u32,
) -> u32 {
    let Ok(id) = Identifier::parse(item) else {
        return 0;
    };
    let Some(key) = host.item_key(&id) else {
        return 0;
    };
    let max = host.max_stack_size(key).unwrap_or(64).max(1);
    let mut moved = 0;
    // Top up matching partial stacks first.
    if let Some(slots) = player.inventory_slots(&*host) {
        for (slot, stack) in &slots {
            if moved >= count {
                break;
            }
            if stack.item() != key || stack.count() >= max {
                continue;
            }
            let add = max.saturating_sub(stack.count()).min(count - moved);
            let mut grown = stack.clone();
            if grown.set_count(stack.count() + add).is_ok()
                && player.set_inventory_slot(host, *slot, Some(grown)).is_ok()
            {
                moved += add;
            }
        }
    }
    // Then free main-inventory slots, recomputed each round.
    while moved < count {
        let Some(slots) = player.inventory_slots(&*host) else {
            break;
        };
        let occupied: Vec<u32> = slots.into_iter().map(|(slot, _)| slot).collect();
        let Some(slot) = free_main_slot(&occupied) else {
            break;
        };
        let amount = max.min(count - moved);
        let mut stack = ItemStack::of(key);
        if stack.set_count(amount).is_err() {
            break;
        }
        if player.set_inventory_slot(host, slot, Some(stack)).is_err() {
            break;
        }
        moved += amount;
    }
    moved
}

/// Takes `count` of `item` back out of the player's main inventory (the undo
/// of a withdraw whose applicator write-back was refused).
fn take_count_from_inventory(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    item: &str,
    mut count: u32,
) {
    let Ok(id) = Identifier::parse(item) else {
        return;
    };
    let Some(key) = host.item_key(&id) else {
        return;
    };
    let Some(slots) = player.inventory_slots(&*host) else {
        return;
    };
    for (slot, stack) in &slots {
        if count == 0 {
            break;
        }
        if stack.item() != key {
            continue;
        }
        let take = stack.count().min(count);
        let left = stack.count() - take;
        let kept = if left == 0 {
            None
        } else {
            let mut reduced = stack.clone();
            if reduced.set_count(left).is_err() {
                continue;
            }
            Some(reduced)
        };
        if player.set_inventory_slot(host, *slot, kept).is_ok() {
            count -= take;
        }
    }
}

/// How many of `item` the player's main inventory holds (`Inventory
/// .countItem`, upstream's missing-materials check), summed over its slots.
fn inventory_count_of(host: &mut dyn ServerHost, player: PlayerRef, item: &str) -> u32 {
    let Ok(id) = Identifier::parse(item) else {
        return 0;
    };
    let Some(key) = host.item_key(&id) else {
        return 0;
    };
    let Some(slots) = player.inventory_slots(&*host) else {
        return 0;
    };
    slots
        .iter()
        .filter(|(_, stack)| stack.item() == key)
        .map(|(_, stack)| stack.count())
        .sum()
}

/// Takes exactly one of `item` out of the player's main inventory (the first
/// matching slot shrinks by one), answering whether it was taken. The
/// blueprint stamp's consume route: the camo item is not the held stack, so
/// `consume_one` (the hand route) cannot take it.
fn take_one_from_inventory(host: &mut dyn ServerHost, player: PlayerRef, item: &str) -> bool {
    let Ok(id) = Identifier::parse(item) else {
        return false;
    };
    let Some(key) = host.item_key(&id) else {
        return false;
    };
    let Some(slots) = player.inventory_slots(&*host) else {
        return false;
    };
    for (slot, stack) in &slots {
        if stack.item() != key || stack.count() == 0 {
            continue;
        }
        let left = stack.count() - 1;
        let kept = if left == 0 {
            None
        } else {
            let mut reduced = stack.clone();
            if reduced.set_count(left).is_err() {
                continue;
            }
            Some(reduced)
        };
        return player.set_inventory_slot(host, *slot, kept).is_ok();
    }
    false
}

/// One click in an open applicator menu, routed by the slot's backing: a
/// click on a player-inventory stack deposits it whole into the applicator
/// (plain block items only); a click on an applicator slot withdraws what
/// the inventory takes. The menu refills from the carrier afterwards.
fn applicator_menu_clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent) {
    let Some((window, bound_slot)) = applicator_menus()
        .lock()
        .expect("the applicator menu lock is held for one read")
        .get(&event.uuid)
        .copied()
    else {
        return;
    };
    if window != event.window {
        return;
    }
    let Some(menu) = host.menu(event.uuid, window) else {
        return;
    };
    let Ok(slot) = usize::try_from(event.slot) else {
        return;
    };
    let Some(backing) = menu.slot_backing(host, slot) else {
        return;
    };
    let Some(player) = host.player(event.uuid) else {
        return;
    };
    match backing {
        MenuSlotBacking::Native(index) if index < APPLICATOR_SLOTS => {
            let Some(bound) = bound_applicator(host, player, bound_slot) else {
                return;
            };
            let mut content = applicator_data(&bound);
            let Some((item, count)) = content.slots[index].clone() else {
                return;
            };
            let moved = give_count_to_inventory(host, player, &item, count);
            if moved == 0 {
                return;
            }
            let _ = applicator_withdraw(&mut content, index, moved);
            let written = with_applicator(&bound, &content).is_some_and(|built| {
                player
                    .set_inventory_slot(host, bound_slot, Some(built))
                    .is_ok()
            });
            if !written {
                // The carrier refused the shrink: take the gift back rather
                // than duplicate the stack.
                take_count_from_inventory(host, player, &item, moved);
                return;
            }
        }
        MenuSlotBacking::Player(inventory) if inventory <= 35 => {
            let inventory = u32::try_from(inventory).ok().unwrap_or(u32::MAX);
            if inventory == bound_slot {
                return;
            }
            let Some(bound) = bound_applicator(host, player, bound_slot) else {
                return;
            };
            let Some(clicked) = inventory_stack_at(host, player, inventory) else {
                return;
            };
            let item_id = clicked.item().id(host);
            let Some(block_key) = host.item_block(clicked.item()) else {
                return;
            };
            if !runtime::is_camo_block(&block_key.id(host))
                || !may_be_camo(clicked.components().is_some(), clicked.damage())
            {
                return;
            }
            let max = host.max_stack_size(clicked.item()).unwrap_or(64).max(1);
            let mut content = applicator_data(&bound);
            let leftover = applicator_deposit(&mut content, &item_id, clicked.count(), max);
            if leftover == clicked.count() {
                return;
            }
            let written = with_applicator(&bound, &content).is_some_and(|built| {
                player
                    .set_inventory_slot(host, bound_slot, Some(built))
                    .is_ok()
            });
            if !written {
                return;
            }
            let kept = if leftover == 0 {
                None
            } else {
                let mut reduced = clicked.clone();
                if reduced.set_count(leftover).is_err() {
                    return;
                }
                Some(reduced)
            };
            let _ = player.set_inventory_slot(host, inventory, kept);
        }
        _ => return,
    }
    refresh_applicator_menu(host, event.uuid);
}

/// Lets a wrench/screwdriver/blueprint click reach a frame while sneaking
/// (`use_block: True overrides sneak`): without it the game skips the block's
/// use entirely for a sneaking player holding either hand full, and the
/// tools could never read the sneak state their semantics turn on (the
/// blueprint's copy is a sneak click). Only a frame under a tool click is
/// overridden; everything else keeps vanilla's answer.
fn tools_use_while_sneaking(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let HostSide::Server(server) = host else {
        return Flow::Continue;
    };
    let click = event.click;
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    let item = stack.item().id(&*server);
    if item != FRAMED_WRENCH
        && item != FRAMED_SCREWDRIVER
        && item != FRAMED_BLUEPRINT
        && item != FRAMED_APPLICATOR
    {
        return Flow::Continue;
    }
    let Some(level) = server.level(click.dimension.key().id()) else {
        return Flow::Continue;
    };
    let Some(block) = level.block(&*server, click.pos) else {
        return Flow::Continue;
    };
    if !is_frame_block(&block.id(&*server)) {
        return Flow::Continue;
    }
    *event.use_block = TriState::True;
    Flow::Continue
}

/// Whether the player is sneaking (`Player.isSecondaryUseActive`): the
/// server's shift-key flag, as the wrench's direction and the screwdriver's
/// gate read it.
fn sneaking(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player.is_secondary_use_active(host).unwrap_or(false)
}

/// A stored camo's block, its registry definition (name, legal values in
/// declaration order) and its stored properties, owned for the rotation rules.
type CamoParts = (String, Vec<(String, Vec<String>)>, Vec<(String, String)>);

/// None when the camo does not parse or its block has no definition.
fn camo_parts(host: &dyn ServerHost, camo: &str) -> Option<CamoParts> {
    let parsed = CamoState::parse(camo)?;
    let defs = host
        .block_states()
        .definition(host.block_key(parsed.block())?)?
        .into_iter()
        .map(|def| (def.name, def.values))
        .collect();
    let props = parsed
        .properties()
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    Some((parsed.block().to_owned(), defs, props))
}

/// The camo state after `writes` are applied to it, canonicalised through
/// the registry like every other camo write.
fn rotated_camo(host: &dyn ServerHost, camo: &str, writes: &[(String, String)]) -> Option<String> {
    let parsed = CamoState::parse(camo)?;
    let mut props: Vec<(String, String)> = parsed
        .properties()
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    for (name, value) in writes {
        if let Some(slot) = props.iter_mut().find(|(key, _)| key == name) {
            slot.1.clone_from(value);
        }
    }
    Some(canonical_state(host, &render_state(parsed.block(), &props)))
}

/// The framed wrench on a frame (`IFramedBlock.handleUse`'s wrench branch):
/// rotate the frame's own state (sneaking turns the other way), and when the
/// shape notifies its block entity, carrier-rotate the camo with it. A
/// shape that does not turn answers `Fail`, as upstream's unchanged state
/// does — the click ends there and never reaches the camo rules.
fn wrench_click(
    host: &mut dyn ServerHost,
    state: BlockState,
    level: LevelRef,
    pos: [i32; 3],
    player_uuid: u128,
    camo: (Option<&str>, Option<&str>),
    camo_two: (Option<&str>, Option<&str>),
) -> Option<InteractionResult> {
    let player = host.player(player_uuid)?;
    let spin = if sneaking(host, player) {
        Spin::Counterclockwise
    } else {
        Spin::Clockwise
    };
    let own = host.block_state_string(state)?;
    let parsed = CamoState::parse(&own)?;
    let props: Vec<(String, String)> = parsed
        .properties()
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let plan = runtime::frame_wrench(parsed.block(), &props, spin)?;
    for (name, value) in &plan.writes {
        host.set_block_property(pos, name, value);
    }
    if let Some(carrier) = plan.carrier {
        // Both camos of a double panel carrier-rotate with the frame
        // (`FramedDoubleBlockEntity.applyExternalRotation` rotates its second
        // container too); every other frame has no second to rotate.
        for (held, held_item, second) in [(camo.0, camo.1, false), (camo_two.0, camo_two.1, true)] {
            let Some(held) = held else { continue };
            let Some((_, defs, camo_props)) = camo_parts(host, held) else {
                continue;
            };
            let writes = carrier_rotate(&camo_props, &defs, carrier);
            if writes.is_empty() {
                continue;
            }
            let Some(rotated) = rotated_camo(host, held, &writes) else {
                continue;
            };
            if second {
                write_camo_two(host, level, pos, &rotated, held_item.unwrap_or_default());
            } else {
                write_camo(host, level, pos, &rotated, held_item.unwrap_or_default());
            }
        }
    }
    Some(InteractionResult::SuccessServer)
}

/// The framed screwdriver on a frame (`FramedBlockEntity.rotateCamo`): with
/// a camo set and the player not sneaking, cycle the camo state's rotatable
/// property. Sneaking, or no camo, leaves the click to the game; a camo with
/// nothing to cycle answers `Fail`.
fn screwdriver_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player_uuid: u128,
    camo: Option<&str>,
    camo_item: Option<&str>,
    second: bool,
) -> Option<InteractionResult> {
    let camo = camo?;
    let player = host.player(player_uuid)?;
    if sneaking(host, player) {
        return None;
    }
    let (block, defs, props) = camo_parts(host, camo)?;
    let Some(writes) = camo_cycle(&block, &props, &defs) else {
        return Some(InteractionResult::Fail);
    };
    let rotated = rotated_camo(host, camo, &writes)?;
    // On a double block the screwdriver turns the camo of the part clicked
    // (`rotateCamo(camo, secondary)`, `FramedBlockEntity.java:132-134`).
    let written = if second {
        write_camo_two(host, level, pos, &rotated, camo_item.unwrap_or_default())
    } else {
        write_camo(host, level, pos, &rotated, camo_item.unwrap_or_default())
    };
    written.then_some(InteractionResult::SuccessServer)
}

/// What the glue does with a click, in owned strings: [`runtime::camo_action`] borrows its
/// inputs, and a camo state is a fresh string from the registry.
enum Plan {
    /// Store the camo `state` (the held block's default state) and remember `item` for the drop.
    Apply {
        state: String,
        item: String,
    },
    Remove,
    None,
}

/// `FramedBlockEntity.handleInteraction`'s decision, with the registry lookups the runtime does
/// not do itself.
fn camo_plan(host: &dyn ServerHost, stack: Option<&ItemStack>, camo: Option<&str>) -> Plan {
    let Some(stack) = stack else {
        return Plan::None;
    };
    let item_id = stack.item().id(host);
    if item_id == FRAMED_HAMMER {
        return match runtime::camo_action(Held::Hammer, camo) {
            CamoAction::Remove => Plan::Remove,
            _ => Plan::None,
        };
    }
    // Only a plain stack is stored: the frame keeps the camo's block and item ids, so a
    // stack carrying components or damage would be handed back as a plain one.
    if !runtime::may_be_camo(stack.components().is_some(), stack.damage()) {
        return Plan::None;
    }
    let Some(block_key) = host.item_block(stack.item()) else {
        return Plan::None;
    };
    let block_id = block_key.id(host);
    let held = Held::BlockItem {
        block: &block_id,
        item: &item_id,
    };
    // A camo set before this slice was a bare block id, which is still a state (the block's
    // default), so the rules test the block part of whatever is stored.
    let stored = camo.and_then(CamoState::parse);
    match runtime::camo_action(held, stored.as_ref().map(CamoState::block)) {
        CamoAction::Apply { item, .. } => Plan::Apply {
            state: default_state(host, block_key),
            item: item.to_owned(),
        },
        _ => Plan::None,
    }
}

/// The state a block item gives a frame: its block's default state, as the state string a client
/// draws (`BlockItem.getBlock().defaultBlockState()` in `applyCamo`). The bare block id when the
/// registry cannot serialise it, which is the same state for a block with no properties.
fn default_state(host: &dyn ServerHost, block: BlockKey) -> String {
    host.block_state_default(block)
        .and_then(|state| host.block_state_string(state))
        .unwrap_or_else(|| block.id(host))
}

/// The literal path of `/framedblocks camo`, without its arguments.
fn is_camo_command(literals: &[String]) -> bool {
    literals == ["framedblocks", "camo"]
}

/// The three integers `/framedblocks camo <x> <y> <z>` carries.
fn camo_position(arguments: &[CommandArgument]) -> Option<[i32; 3]> {
    let coordinate = |name: &str| {
        let argument = arguments.iter().rev().find(|entry| entry.name == name)?;
        match &argument.value {
            CommandArgumentValue::Integer(value) => Some(*value),
            _ => None,
        }
    };
    Some([coordinate("x")?, coordinate("y")?, coordinate("z")?])
}

/// The state `/framedblocks camo <x> <y> <z> <state>` was given, if any.
fn camo_state_argument(arguments: &[CommandArgument]) -> Option<String> {
    let argument = arguments.iter().rev().find(|entry| entry.name == "state")?;
    match &argument.value {
        CommandArgumentValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

/// Stores `state` on the frame at `pos` and answers what the block entity now holds. The game
/// parses and serialises the state, so a property the block does not have (or a value it cannot
/// take) is refused here rather than stored for a client to draw wrong.
fn set_camo(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: &str) -> String {
    let [x, y, z] = pos;
    let Some(parsed) = host.block_state_id(state) else {
        return format!("framedblocks camo {x} {y} {z} = '{state}' is not a block state");
    };
    let Some(canonical) = host.block_state_string(parsed) else {
        return format!("framedblocks camo {x} {y} {z} = '{state}' is not a block state");
    };
    let Some(camo) = CamoState::parse(&canonical) else {
        return format!("framedblocks camo {x} {y} {z} = '{state}' is not a block state");
    };
    if !runtime::is_camo_block(camo.block()) {
        return format!(
            "framedblocks camo {x} {y} {z} = {} is never a camo",
            camo.block()
        );
    }
    let item = host
        .block_key(camo.block())
        .and_then(|block| host.block_item(block))
        .map(|item| item.id(host))
        .unwrap_or_default();
    if !write_camo(host, level, pos, &canonical, &item) {
        return format!("framedblocks camo {x} {y} {z} = no framed block there");
    }
    describe_camo(host, level, pos)
}

/// What `/framedblocks camo <x> <y> <z>` answers for the block entity at `pos`.
fn describe_camo(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    let [x, y, z] = pos;
    let Some(entity) = host.block_entity(level, pos) else {
        return format!("framedblocks camo {x} {y} {z} = no block entity");
    };
    let ours = entity
        .kind(host)
        .is_some_and(|kind| is_frame_block_entity(Some(&kind.id(host))));
    if !ours {
        return format!("framedblocks camo {x} {y} {z} = another block entity");
    }
    let data = entity.data(host);
    // A double block stores two camos; its readout names both, first part
    // then second, each slot in the single-frame form or `none`.
    let is_double = matches!(
        level
            .block_state(host, pos)
            .and_then(|state| host.block_state_string(state))
            .and_then(|text| CamoState::parse(&text).map(|parsed| parsed.block().to_owned()))
            .as_deref(),
        Some(
            FRAMED_DOUBLE_PANEL
                | FRAMED_SPLIT_PILLAR_SOCKET
                | FRAMED_DOUBLE_SLOPE
                | FRAMED_DOUBLE_STAIRS
                | FRAMED_VERTICAL_DOUBLE_STAIRS
                | FRAMED_DOUBLE_SLAB
                | runtime::FRAMED_ADJ_DOUBLE_SLAB
                | runtime::FRAMED_ADJ_DOUBLE_PANEL
                | runtime::FRAMED_DIVIDED_PANEL_HORIZONTAL
                | runtime::FRAMED_DIVIDED_PANEL_VERTICAL
                | runtime::FRAMED_DIVIDED_SLAB
                | runtime::FRAMED_DIVIDED_SLOPE
        )
    );
    if is_double {
        let slot = |pair: Option<(Option<String>, Option<String>)>| match pair {
            Some((Some(camo), Some(item))) => {
                format!("{} (item {item})", canonical_state(host, &camo))
            }
            Some((Some(camo), None)) => {
                format!("{} (no item)", canonical_state(host, &camo))
            }
            _ => "none".to_owned(),
        };
        let first = data.as_ref().map(read_camo);
        let second = data.as_ref().map(read_camo_two);
        return format!(
            "framedblocks camo {x} {y} {z} = {} / {}",
            slot(first),
            slot(second)
        );
    }
    let stored = data.and_then(|data| {
        let (camo, item) = read_camo(&data);
        Some((camo?, item))
    });
    match stored {
        Some((camo, Some(item))) => format!(
            "framedblocks camo {x} {y} {z} = {} (item {item})",
            canonical_state(host, &camo)
        ),
        Some((camo, None)) => format!(
            "framedblocks camo {x} {y} {z} = {} (no item)",
            canonical_state(host, &camo)
        ),
        None => format!("framedblocks camo {x} {y} {z} = none"),
    }
}

/// The state as the game writes it back (`BlockStateParser.serialize`), or the stored string
/// when the registry no longer knows it: the readout must never replace a stored camo with a
/// different one.
fn canonical_state(host: &dyn ServerHost, stored: &str) -> String {
    host.block_state_id(stored)
        .and_then(|state| host.block_state_string(state))
        .unwrap_or_else(|| stored.to_owned())
}

/// A frame state's block id and its `facing` value (empty when the state
/// carries none), for the double panel's half routing and the panel
/// placement replacement.
fn state_block_and_facing(
    host: &dyn ServerHost,
    state: BlockState,
) -> (Option<String>, Option<String>) {
    let text = host.block_state_string(state).unwrap_or_default();
    let Some(parsed) = CamoState::parse(&text) else {
        return (None, None);
    };
    let facing = parsed
        .properties()
        .iter()
        .find(|(name, _)| *name == "facing")
        .map(|(_, value)| (*value).to_owned());
    (Some(parsed.block().to_owned()), facing)
}

/// One property of a block state by name, as the game writes it (empty when
/// the state or the property is absent), for the double slope's part routing
/// and its two-part draw.
fn state_property(host: &dyn ServerHost, state: BlockState, name: &str) -> String {
    host.block_state_string(state)
        .and_then(|text| {
            let parsed = CamoState::parse(&text)?;
            parsed
                .properties()
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
        .unwrap_or_default()
}

/// The offset one horizontal step in `dir` (none for a vertical or unknown
/// one), for the vertical stairs' context reads.
fn horizontal_offset(dir: &str) -> [i32; 3] {
    match dir {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        "west" => [-1, 0, 0],
        _ => [0, 0, 0],
    }
}

/// `pos` moved by `offset`.
fn shifted(pos: [i32; 3], offset: [i32; 3]) -> [i32; 3] {
    [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]]
}

/// The neighbour state at `pos` classified for the vertical stairs' context
/// rule, read through a level host (`getStateFromContext`'s
/// `level.getBlockState` calls).
fn context_stair_at(level: &dyn LevelHost, pos: [i32; 3]) -> ContextStair {
    let Some(state) = level.block_state(pos) else {
        return ContextStair::NotAStair;
    };
    let Some(block) = level.state_block(state) else {
        return ContextStair::NotAStair;
    };
    let names = ["facing", "half", "shape", "top", "right"];
    let props: Vec<(&str, &str)> = names
        .into_iter()
        .filter_map(|name| level.state_property(state, name).map(|value| (name, value)))
        .collect();
    context_stair(block, &props)
}

/// Whether a framed vertical stairs sits at `pos` (`getStateFromContext`'s
/// `above`/`below` checks).
fn is_vertical_stairs_at(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    level
        .block_state(pos)
        .and_then(|state| level.state_block(state))
        .is_some_and(|block| block == FRAMED_VERTICAL_STAIRS)
}

/// The neighbour state at `pos` classified for the vertical stairs' context
/// rule, read through a level handle (`getStateFromContext`'s
/// `level.getBlockState` calls).
fn context_stair_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> ContextStair {
    let Some(state) = level.block_state(host, pos) else {
        return ContextStair::NotAStair;
    };
    let Some(text) = host.block_state_string(state) else {
        return ContextStair::NotAStair;
    };
    let Some(parsed) = CamoState::parse(&text) else {
        return ContextStair::NotAStair;
    };
    context_stair(parsed.block(), parsed.properties())
}

/// Whether a framed vertical stairs sits at `pos`, through a level handle.
fn is_vertical_stairs_of(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|state| host.block_state_string(state))
        .and_then(|text| CamoState::parse(&text).map(|parsed| parsed.block().to_owned()))
        .is_some_and(|block| block == FRAMED_VERTICAL_STAIRS)
}

/// Whether `state` is one of this port's frames, whatever shape or properties it carries.
fn is_frame(host: &dyn ServerHost, state: BlockState) -> bool {
    host.block_state_string(state)
        .as_deref()
        .and_then(CamoState::parse)
        .is_some_and(|state| is_frame_block(state.block()))
}

/// The frame's camo block and camo item, from its block entity's saved data.
fn camo_at(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> (Option<String>, Option<String>) {
    let Some(entity) = host.block_entity(level, pos) else {
        return (None, None);
    };
    let Some(data) = entity.data(host) else {
        return (None, None);
    };
    read_camo(&data)
}

/// A double block's second camo block and camo item, from its block
/// entity's saved data (the double panel's or the split pillar socket's;
/// empty on every other frame).
fn camo_two_at(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> (Option<String>, Option<String>) {
    let Some(entity) = host.block_entity(level, pos) else {
        return (None, None);
    };
    let Some(data) = entity.data(host) else {
        return (None, None);
    };
    read_camo_two(&data)
}

/// The camo's state string (`minecraft:grass_block[snowy=true]`) and the item a break gives
/// back, from a saved compound.
fn read_camo(compound: &Compound) -> (Option<String>, Option<String>) {
    (
        string_tag(compound, CAMO_TAG),
        string_tag(compound, CAMO_ITEM_TAG),
    )
}

/// The second camo's state string and item, from a saved compound.
fn read_camo_two(compound: &Compound) -> (Option<String>, Option<String>) {
    (
        string_tag(compound, CAMO_TWO_TAG),
        string_tag(compound, CAMO_ITEM_TWO_TAG),
    )
}

fn string_tag(compound: &Compound, key: &str) -> Option<String> {
    let Tag::String(value) = compound.get(&key.into())? else {
        return None;
    };
    let value = value.to_string_lossy();
    (!value.is_empty()).then_some(value)
}

/// Stores the camo state on the frame's block entity, through the vanilla write that also saves
/// and syncs it to clients (`/data merge block`'s path).
fn write_camo(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: &str,
    item: &str,
) -> bool {
    patch_camo(host, level, pos, state, item)
}

/// Clears the camo with empty values a client merges over the old ones.
fn clear_camo(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    patch_camo(host, level, pos, "", "")
}

/// Stores the second camo on a double block's block entity.
fn write_camo_two(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: &str,
    item: &str,
) -> bool {
    patch_camo_keys(
        host,
        level,
        pos,
        CAMO_TWO_TAG,
        CAMO_ITEM_TWO_TAG,
        state,
        item,
    )
}

/// Clears the second camo with empty values a client merges over the old ones.
fn clear_camo_two(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    patch_camo_keys(host, level, pos, CAMO_TWO_TAG, CAMO_ITEM_TWO_TAG, "", "")
}

fn patch_camo(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: &str,
    item: &str,
) -> bool {
    patch_camo_keys(host, level, pos, CAMO_TAG, CAMO_ITEM_TAG, state, item)
}

fn patch_camo_keys(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state_tag: &str,
    item_tag: &str,
    state: &str,
    item: &str,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    // Only this port's frame block entity may carry a camo: a patch onto any
    // other block's block entity (a chest, a spawner) would scribble camo
    // tags into foreign saved data (PR #1946 review item 5). Every frame
    // shape shares the one `framed_cube` type, as the readout checks.
    let ours = entity
        .kind(host)
        .is_some_and(|kind| is_frame_block_entity(Some(&kind.id(host))));
    if !ours {
        return false;
    }
    let mut patch = Compound::new();
    patch.insert(state_tag.into(), Tag::String(state.into()));
    patch.insert(item_tag.into(), Tag::String(item.into()));
    matches!(entity.merge_data(host, patch), Ok(true))
}

/// The adjustable double slab's split height from a frame block entity's saved
/// data (`first_height`, 1..=15, default 8).
fn stored_first_height(compound: &Compound) -> i32 {
    match compound.get(&runtime::FIRST_HEIGHT_TAG.into()) {
        Some(Tag::Int(value)) => runtime::clamp_first_height(*value),
        _ => runtime::ADJUSTABLE_SLAB_CENTRE_HEIGHT,
    }
}

/// The adjustable double slab's split height at `pos`, read from its block
/// entity (the default when the block has none).
fn first_height_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let Some(entity) = host.block_entity(level, pos) else {
        return runtime::ADJUSTABLE_SLAB_CENTRE_HEIGHT;
    };
    let Some(data) = entity.data(host) else {
        return runtime::ADJUSTABLE_SLAB_CENTRE_HEIGHT;
    };
    stored_first_height(&data)
}

/// Stores the adjustable double slab's split height on the frame block entity
/// (the `first_height` int, through the vanilla write that saves and syncs it).
fn write_first_height(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    height: i32,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let ours = entity
        .kind(host)
        .is_some_and(|kind| is_frame_block_entity(Some(&kind.id(host))));
    if !ours {
        return false;
    }
    let mut patch = Compound::new();
    patch.insert(runtime::FIRST_HEIGHT_TAG.into(), Tag::Int(height));
    matches!(entity.merge_data(host, patch), Ok(true))
}

/// Takes one of `stack` from `hand`; creative is handled by the caller. An emptied hand becomes
/// empty, as `ItemStack.consume` leaves it.
fn consume_one(
    host: &mut dyn ServerHost,
    living: LivingRef,
    hand: Hand,
    stack: Option<&ItemStack>,
) {
    let Some(stack) = stack else {
        return;
    };
    let left = stack.count().saturating_sub(1);
    let held = if left == 0 {
        None
    } else {
        let mut held = stack.clone();
        if held.set_count(left).is_err() {
            return;
        }
        Some(held)
    };
    let _ = living.set_hand_item(host, hand, held);
}

/// `Inventory.add`: the camo item goes into a free main-inventory slot, and the camo stays when
/// there is none (`AbstractBlockCamoContainerFactory.removeCamo`).
fn give_back(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) -> bool {
    let Some(slots) = player.inventory_slots(&*host) else {
        return false;
    };
    let occupied: Vec<u32> = slots.into_iter().map(|(slot, _)| slot).collect();
    let Some(slot) = free_main_slot(&occupied) else {
        return false;
    };
    player.set_inventory_slot(host, slot, Some(stack)).is_ok()
}

/// The first empty main-inventory slot (`Inventory` slots 0 to 35), from the slots that hold a
/// stack.
fn free_main_slot(occupied: &[u32]) -> Option<u32> {
    (0..=MAIN_INVENTORY_END).find(|slot| !occupied.contains(slot))
}

/// The frame's own boxes: the frame sprite on every face of each box (upstream's frame model,
/// cut to the shape).
fn draw_frame(draw: &mut dyn BlockEntityDrawContext, boxes: &[Cuboid]) {
    let face = CubeFace::new(FRAME_SPRITE);
    for (from, to) in boxes {
        draw.cube(*from, *to, [Some(face); 6], 0x00FF_FFFF);
    }
}

/// Whether the camo state's model shows any face at all, for a caller that draws the model
/// itself (`draw.block` answers true for a known block even when its model is empty).
fn camo_model_draws(host: &dyn ClientHost, camo: &str) -> bool {
    let Some(state) = host.block_state_id(camo) else {
        return false;
    };
    host.block_sprites(&[state])
        .into_iter()
        .next()
        .flatten()
        .is_some_and(|sprites| has_any_face(&sprites))
}

/// Whether a camo block's model shows any face at all. A chest, a bed or a sign is drawn by
/// its block entity, so its block model is empty; a frame wearing one would be invisible, so
/// the caller draws the frame instead.
fn has_any_face(sprites: &BlockSprites) -> bool {
    sprites.sides.iter().any(|faces| !faces.is_empty())
}

/// A box in texels (16 to a block, as `draw.cube` takes them) as [`FaceSprite::quad_on`] takes
/// it: in blocks.
fn in_blocks(cuboid: Cuboid) -> Cuboid {
    (
        cuboid.0.map(|texel| texel / 16.0),
        cuboid.1.map(|texel| texel / 16.0),
    )
}

/// The camo's faces on the frame's boxes, side by side as a model element's faces are: each
/// face of the camo state's model drawn on the box side it belongs to, cut where the box
/// covers that side and tinted as the mesher tints it at this position. False when the camo
/// block is unknown to this client or its model draws nothing, so the caller draws the frame.
fn draw_camo_cut(
    host: &dyn ClientHost,
    pos: [i32; 3],
    camo: &str,
    draw: &mut dyn BlockEntityDrawContext,
    boxes: &[Cuboid],
) -> bool {
    let Some(camo_state) = host.block_state_id(camo) else {
        return false;
    };
    let Some(sprites) = host
        .block_sprites(&[camo_state])
        .into_iter()
        .next()
        .flatten()
    else {
        return false;
    };
    if !has_any_face(&sprites) {
        return false;
    }
    let mut drawn = false;
    for cuboid in boxes {
        let (from, to) = in_blocks(*cuboid);
        for (side, faces) in Direction::ALL.iter().zip(sprites.sides.iter()) {
            for face in faces {
                let Some((corners, uv)) = face.quad_on(*side, from, to) else {
                    continue;
                };
                let tint = if face.tint_index >= 0 {
                    host.block_tint_color(camo_state, face.tint_index, pos)
                        .unwrap_or(0x00FF_FFFF)
                } else {
                    0x00FF_FFFF
                };
                drawn |= draw.quad(&face.texture, corners, uv, tint);
            }
        }
    }
    drawn
}

/// A property's value from a parsed state, by name.
fn parsed_state_property(state: &CamoState, name: &str) -> Option<String> {
    state
        .properties()
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| (*value).to_owned())
}

/// The collapsible's stored vertex offsets from a saved compound.
fn stored_offsets(compound: &Compound) -> [u8; COLLAPSIBLE_VERTICES] {
    match compound.get(&OFFSETS_TAG.into()) {
        Some(Tag::Int(packed)) => unpack_offsets(*packed),
        _ => [0; COLLAPSIBLE_VERTICES],
    }
}

/// The collapsible's vertex offsets at `pos`, from its block entity.
fn offsets_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> [u8; COLLAPSIBLE_VERTICES] {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| stored_offsets(&data))
        .unwrap_or([0; COLLAPSIBLE_VERTICES])
}

/// Stores the collapsible's vertex offsets on the frame block entity (the
/// `offsets` int, through the vanilla write that saves and syncs it).
fn write_offsets(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    offsets: [u8; COLLAPSIBLE_VERTICES],
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let ours = entity
        .kind(host)
        .is_some_and(|kind| is_frame_block_entity(Some(&kind.id(host))));
    if !ours {
        return false;
    }
    let mut patch = Compound::new();
    patch.insert(OFFSETS_TAG.into(), Tag::Int(pack_offsets(offsets)));
    matches!(entity.merge_data(host, patch), Ok(true))
}

/// The collapsible camo: the camo state's faces on the collapsible surface,
/// each quad textured from where it lies. False when the camo block is
/// unknown to this client or its model draws nothing, so the caller draws the
/// frame.
fn draw_collapsible_camo(
    host: &dyn ClientHost,
    pos: [i32; 3],
    camo: &str,
    draw: &mut dyn BlockEntityDrawContext,
    quads: &[CollapsibleQuad],
) -> bool {
    let Some(camo_state) = host.block_state_id(camo) else {
        return false;
    };
    let Some(sprites) = host
        .block_sprites(&[camo_state])
        .into_iter()
        .next()
        .flatten()
    else {
        return false;
    };
    if !has_any_face(&sprites) {
        return false;
    }
    let mut drawn = false;
    for (index, faces) in sprites.sides.iter().enumerate() {
        let side_quads: Vec<&CollapsibleQuad> =
            quads.iter().filter(|quad| quad.side == index).collect();
        if side_quads.is_empty() {
            continue;
        }
        for face in faces {
            let tint = if face.tint_index >= 0 {
                host.block_tint_color(camo_state, face.tint_index, pos)
                    .unwrap_or(0x00FF_FFFF)
            } else {
                0x00FF_FFFF
            };
            drawn |= draw_quads(draw, &face.texture, &side_quads, tint, &|ab| {
                face_uv(face, ab)
            });
        }
    }
    drawn
}

/// The frame on the collapsible surface, for a frame with no camo (or a camo
/// that cannot draw): the frame texture on every quad.
fn draw_collapsible_frame(draw: &mut dyn BlockEntityDrawContext, quads: &[CollapsibleQuad]) {
    let all: Vec<&CollapsibleQuad> = quads.iter().collect();
    draw_quads(draw, FRAME_SPRITE, &all, 0x00FF_FFFF, &|ab| {
        [ab[0] * 16.0, ab[1] * 16.0]
    });
}

/// Draws `quads` with `sprite`, their (a, b) corners mapped to texture
/// coordinates by `uv_of`, and the `tint`.
fn draw_quads(
    draw: &mut dyn BlockEntityDrawContext,
    sprite: &str,
    quads: &[&CollapsibleQuad],
    tint: u32,
    uv_of: &dyn Fn([f32; 2]) -> [f32; 2],
) -> bool {
    let mut drawn = false;
    for quad in quads {
        let uv = quad.ab.map(uv_of);
        let Some((order, rect)) = quad_uv_order(uv) else {
            continue;
        };
        drawn |= draw.quad(sprite, order.map(|i| quad.corners[i]), rect, tint);
    }
    drawn
}

/// The corner order and uv rectangle `draw.quad` wants for a face whose
/// corners carry `uv`: the rectangle's (u0, v0), (u0, v1), (u1, v1), (u1, v0)
/// in turn, so the order starts at a corner whose next edge keeps u and whose
/// second keeps v (as `FaceSprite::quad_on` orders its corners).
fn quad_uv_order(uv: [[f32; 2]; 4]) -> Option<([usize; 4], [f32; 4])> {
    let same = |p: f32, q: f32| (p - q).abs() < 1e-4;
    let k = (0..4).find(|&i| {
        same(uv[i][0], uv[(i + 1) % 4][0]) && same(uv[(i + 1) % 4][1], uv[(i + 2) % 4][1])
    })?;
    let order = [k, k + 1, k + 2, k + 3].map(|i| i % 4);
    let (first, opposite) = (uv[k], uv[(k + 2) % 4]);
    Some((order, [first[0], first[1], opposite[0], opposite[1]]))
}

/// Where the (a, b) point of a side lies in a face sprite's texture.
fn face_uv(face: &FaceSprite, ab: [f32; 2]) -> [f32; 2] {
    let [u0, v0, du_u, du_v, dv_u, dv_v] = face.uv;
    [
        u0 + ab[0] * du_u + ab[1] * dv_u,
        v0 + ab[0] * du_v + ab[1] * dv_v,
    ]
}

/// The point a player's look ray hits the clicked face of the block at `pos`,
/// in block-local fractions: the game's clip named the block and the face, and
/// the eye and rotation give the same ray's hit point.
fn hit_local(
    host: &dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    face: [i32; 3],
) -> Option<[f64; 3]> {
    let eye = player.entity().eye_position(host)?;
    let dir = player.entity().view_vector(host)?;
    let axis = face.iter().position(|step| *step != 0)?;
    let plane = f64::from(pos[axis]) + if face[axis] > 0 { 1.0 } else { 0.0 };
    let t = (plane - eye[axis]) / dir[axis];
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    let hit = [0, 1, 2].map(|i| eye[i] + dir[i] * t);
    Some([
        (hit[0] - f64::from(pos[0])).clamp(0.0, 1.0),
        (hit[1] - f64::from(pos[1])).clamp(0.0, 1.0),
        (hit[2] - f64::from(pos[2])).clamp(0.0, 1.0),
    ])
}

/// The side name of a game face vector.
fn face_name(face: [i32; 3]) -> &'static str {
    match face {
        [0, -1, 0] => "down",
        [0, 1, 0] => "up",
        [0, 0, -1] => "north",
        [0, 0, 1] => "south",
        [-1, 0, 0] => "west",
        _ => "east",
    }
}

/// The hammer deforms a collapsible face one texel and the wrench flips its
/// split line (`FramedCollapsibleBlock.handleBlockLeftClick`); the click is
/// cancelled so the frame is not dug.
fn collapsible_left_click(
    host: &mut dyn ServerHost,
    event: &mut mod_api::LeftClickBlockEvent,
    state: &CamoState,
) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    let Some(living) = host.living(player.entity()) else {
        return Flow::Continue;
    };
    let Some(stack) = living.hand_item(&*host, Hand::Main) else {
        return Flow::Continue;
    };
    let held = stack.item().id(&*host);
    let pos = event.pos;
    if held == FRAMED_WRENCH {
        let rotate =
            parsed_state_property(state, ROTATE_SPLIT_LINE_PROPERTY).as_deref() == Some("true");
        host.set_block_property(
            pos,
            ROTATE_SPLIT_LINE_PROPERTY,
            if rotate { "false" } else { "true" },
        );
        return Flow::Cancel;
    }
    if held != FRAMED_HAMMER {
        return Flow::Continue;
    }
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let face = face_name(event.face);
    let Some(local) = hit_local(&*host, player, pos, event.face) else {
        return Flow::Cancel;
    };
    let offsets = offsets_at(&*host, level, pos);
    let has_face =
        parsed_state_property(state, NULLABLE_FACE_PROPERTY).is_some_and(|face| face != "none");
    let sneaking = sneaking(host, player);
    if let Some(next) = deform_offsets(offsets, vertex_from_hit(face, local), sneaking, has_face) {
        if !write_offsets(host, level, pos, next) {
            return Flow::Continue;
        }
        let next_face = if next.iter().all(|offset| *offset == 0) {
            "none"
        } else {
            face
        };
        let current = parsed_state_property(state, NULLABLE_FACE_PROPERTY)
            .unwrap_or_else(|| "none".to_owned());
        if current != next_face {
            host.set_block_property(pos, NULLABLE_FACE_PROPERTY, next_face);
        }
    }
    Flow::Cancel
}

/// The camo item stacks a frame at `pos` returns on an explosion break, resolved while its
/// block entity still exists (`explosion_detonate` runs before any block is hit): one per
/// set camo, so a double panel returns both. Empty for a position that is not one of this
/// port's frames, and for an uncamo'd frame.
fn explosion_camo_stacks(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<ItemStack> {
    let Some(entity) = host.block_entity(level, pos) else {
        return Vec::new();
    };
    let ours = entity
        .kind(host)
        .is_some_and(|kind| is_frame_block_entity(Some(&kind.id(host))));
    if !ours {
        return Vec::new();
    }
    let Some(data) = entity.data(host) else {
        return Vec::new();
    };
    let (_, camo_item) = read_camo(&data);
    let (_, camo_item_two) = read_camo_two(&data);
    let mut stacks = Vec::new();
    for held in [camo_item, camo_item_two].into_iter().flatten() {
        let Some(item) = runtime::break_camo_drop(BreakSource::Explosion, Some(&held)) else {
            continue;
        };
        let Some(id) = Identifier::parse(item).ok() else {
            continue;
        };
        let Some(key) = host.item_key(&id) else {
            continue;
        };
        stacks.push(ItemStack::of(key));
    }
    stacks
}

/// Appends the camo item to a level-side or mob break's drops. The block
/// entity's saved data is still readable through the level host at this
/// point (for both breaks the removal has not happened yet — a mob's block
/// is set to air only after its drops spawn), and the frame's own loot is
/// already in the list.
fn block_drops_camo(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>, source: BreakSource) {
    let Some(entity) = event.block_entity else {
        return;
    };
    if !level.state_block(event.state).is_some_and(is_frame_block) {
        return;
    }
    let Some(data) = level.block_entity_data(entity) else {
        return;
    };
    let (_, camo_item) = read_camo(&data);
    let (_, camo_item_two) = read_camo_two(&data);
    let [x, y, z] = [event.pos.x, event.pos.y, event.pos.z];
    let (position, velocity, pickup_delay) = event.drops.first().map_or_else(
        || {
            (
                [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5],
                [0.0, 0.0, 0.0],
                10,
            )
        },
        |first| (first.position, first.velocity, first.pickup_delay),
    );
    // One drop per set camo: both for a double panel, the one for the rest.
    for held in [camo_item, camo_item_two].into_iter().flatten() {
        let Some(item) = runtime::break_camo_drop(source, Some(&held)) else {
            continue;
        };
        let Some(key) = cached_item_key(item) else {
            continue;
        };
        event.drops.push(ItemDrop::new(
            ItemStack::of(key),
            position,
            velocity,
            pickup_delay,
        ));
    }
}

/// Item identities by registry id, resolved from a `ServerHost` — the only
/// host that can name an item. `block_drops` runs with a read-only
/// `LevelHost`, which has no `item_key` (only the hidden
/// `mod_api::__private` resolver exists there), so every item id is primed
/// once, at command registration and retried at the tick's end until the
/// item table is complete; the level-side path then reads its camo item's
/// key back. Keys are load-owned slots, stable for the life of the process.
static ITEM_KEYS: Mutex<BTreeMap<String, ItemKey>> = Mutex::new(BTreeMap::new());

/// Fills [`ITEM_KEYS`] from `host` if it is still empty.
fn prime_item_keys(host: &dyn ServerHost) {
    let mut keys = ITEM_KEYS
        .lock()
        .expect("the item-key cache lock is held for one prime pass");
    if !keys.is_empty() {
        return;
    }
    for key in host.item_keys() {
        keys.insert(key.id(host), key);
    }
}

/// The primed key for item `id`, if the prime pass has named it.
fn cached_item_key(id: &str) -> Option<ItemKey> {
    ITEM_KEYS
        .lock()
        .expect("the item-key cache lock is held for one lookup")
        .get(id)
        .copied()
}

/// Players whose held blueprint was written by a copy click, by tick: the
/// same click continues to the item's own use (`ItemPart::use_item`), which
/// would otherwise read the fresh copy as a sneak-clear and erase it in the
/// same click (measured in game, 2026-12-12 — the two hooks straddle a tick
/// boundary, so the mark outlives one tick end but no more).
static COPIED_THIS_TICK: Mutex<BTreeMap<u128, u64>> = Mutex::new(BTreeMap::new());

fn copied_this_tick() -> &'static Mutex<BTreeMap<u128, u64>> {
    &COPIED_THIS_TICK
}

/// Completed server ticks, bumped at each tick's end: the copy marks' clock.
static TICK_CLOCK: Mutex<u64> = Mutex::new(0);

fn tick_clock() -> u64 {
    *TICK_CLOCK
        .lock()
        .expect("the tick clock lock is held for one read")
}

fn bump_tick_clock() {
    let mut clock = TICK_CLOCK
        .lock()
        .expect("the tick clock lock is held for one bump");
    *clock = clock.saturating_add(1);
}

/// The frames broken this tick — by a player or by a blast — by position, with the camo
/// items the loot roll gives back (both camos of a double panel, the one of every other
/// frame). The block entity is gone by the time `loot_drops` runs, so the items are
/// resolved while the block entity is still readable.
static BROKEN_FRAMES: Mutex<BTreeMap<[i32; 3], Vec<ItemStack>>> = Mutex::new(BTreeMap::new());

fn broken_frames() -> &'static Mutex<BTreeMap<[i32; 3], Vec<ItemStack>>> {
    &BROKEN_FRAMES
}

fn stash_broken(pos: [i32; 3], stacks: Vec<ItemStack>) {
    broken_frames()
        .lock()
        .expect("the broken-frame stash lock is held for one map insert")
        .insert(pos, stacks);
}

fn take_broken(pos: [i32; 3]) -> Vec<ItemStack> {
    broken_frames()
        .lock()
        .expect("the broken-frame stash lock is held for one map removal")
        .remove(&pos)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_slot_is_the_first_one_no_stack_holds() {
        assert_eq!(free_main_slot(&[]), Some(0));
        assert_eq!(free_main_slot(&[0, 1, 2]), Some(3));
        assert_eq!(free_main_slot(&[0, 1, 3]), Some(2));
    }

    #[test]
    fn only_the_main_inventory_counts_for_a_free_slot() {
        // A full main inventory with equipment slots free still has no room: 36 to 42 are the
        // armour, off-hand and body slots, which the camo item never goes into.
        let full: Vec<u32> = (0..=MAIN_INVENTORY_END).collect();
        assert_eq!(free_main_slot(&full), None);
        let mut with_equipment = full.clone();
        with_equipment.extend(36..=42);
        assert_eq!(free_main_slot(&with_equipment), None);
        let mut one_free = full;
        one_free.retain(|slot| *slot != 35);
        assert_eq!(free_main_slot(&one_free), Some(35));
    }

    #[test]
    fn the_camo_command_is_the_three_integers_one() {
        let words = |literals: &[&str]| -> Vec<String> {
            literals.iter().map(|word| (*word).to_owned()).collect()
        };
        assert!(is_camo_command(&words(&["framedblocks", "camo"])));
        assert!(!is_camo_command(&words(&["framedblocks"])));
        assert!(!is_camo_command(&words(&["other", "camo"])));
        assert!(!is_camo_command(&words(&["framedblocks", "camo", "1"])));
    }

    #[test]
    fn the_camo_command_takes_a_state_after_the_position() {
        let string = |name: &str, value: &str| {
            CommandArgument::new(
                name.to_owned(),
                CommandArgumentValue::String(value.to_owned()),
            )
        };
        assert_eq!(
            camo_state_argument(&[string("state", "minecraft:grass_block[snowy=true]")]).as_deref(),
            Some("minecraft:grass_block[snowy=true]")
        );
        // The readout form carries no state, and a state argument of another type is not one.
        assert_eq!(camo_state_argument(&[]), None);
        let integer = |name: &str, value| CommandArgument::new(name.to_owned(), value);
        assert_eq!(
            camo_state_argument(&[integer("state", CommandArgumentValue::Integer(1))]),
            None
        );
    }

    #[test]
    fn the_camo_position_reads_three_integers() {
        let position = |arguments: &[CommandArgument]| camo_position(arguments);
        let integer = |name: &str, value| CommandArgument::new(name.to_owned(), value);
        assert_eq!(
            position(&[
                integer("x", CommandArgumentValue::Integer(100)),
                integer("y", CommandArgumentValue::Integer(200)),
                integer("z", CommandArgumentValue::Integer(-3)),
            ]),
            Some([100, 200, -3])
        );
        // A missing or wrongly typed argument is not the command's position.
        assert_eq!(
            position(&[
                integer("x", CommandArgumentValue::Integer(1)),
                integer("y", CommandArgumentValue::Integer(2)),
            ]),
            None
        );
        assert_eq!(
            position(&[
                integer("x", CommandArgumentValue::Integer(1)),
                integer("y", CommandArgumentValue::String("2".to_owned())),
                integer("z", CommandArgumentValue::Integer(3)),
            ]),
            None
        );
    }

    #[test]
    fn an_empty_camo_model_has_no_face_to_draw() {
        // A chest's block model is empty (its block entity draws it): every side is empty,
        // so the frame falls back to its own texture instead of vanishing.
        let empty = BlockSprites {
            sides: Default::default(),
            particle: None,
            cube: false,
        };
        assert!(!has_any_face(&empty));
        let face = mod_api::FaceSprite {
            sprite: mod_api::SpriteRef {
                array: 0,
                layer: 0,
                animated: false,
                cutout: false,
            },
            texture: "block/stone".to_owned(),
            rect: [0.0, 0.0, 1.0, 1.0],
            inset: 0.0,
            uv: [0.0, 0.0, 16.0, 0.0, 0.0, 16.0],
            tint: None,
            tint_index: -1,
            translucent: false,
        };
        let mut one_face = empty;
        one_face.sides[0].push(face);
        assert!(has_any_face(&one_face));
    }

    #[test]
    fn the_item_camo_reads_from_the_custom_data_patch() {
        // The carrier is `minecraft:custom_data` holding
        // `{framedblocks: {camo: "<state>"}}` — upstream's
        // DC_TYPE_CAMO_LIST in the patch a stack can carry and sync.
        let patch_with = |camo: Tag| {
            let mut inner = Compound::new();
            inner.insert("camo".into(), camo);
            let mut framed = Compound::new();
            framed.insert("framedblocks".into(), Tag::Compound(inner));
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(framed));
            patch
        };
        assert_eq!(
            item_camo_in_patch(&patch_with(Tag::String("minecraft:gold_block".into()))),
            Some("minecraft:gold_block".to_owned())
        );
        // A state string rides along whole (the placed frame draws its
        // properties; the item preview uses its block).
        assert_eq!(
            item_camo_in_patch(&patch_with(Tag::String(
                "minecraft:grass_block[snowy=true]".into()
            )))
            .as_deref(),
            Some("minecraft:grass_block[snowy=true]")
        );
        // No patch, a non-compound custom_data, a missing key and a
        // non-string camo all read as uncamo'd.
        assert_eq!(item_camo_in_patch(&Compound::new()), None);
        let mut bare = Compound::new();
        bare.insert("minecraft:custom_data".into(), Tag::String("x".into()));
        assert_eq!(item_camo_in_patch(&bare), None);
        assert_eq!(item_camo_in_patch(&patch_with(Tag::Int(3))), None);
    }

    #[test]
    fn the_blueprint_copy_reads_from_the_custom_data_patch() {
        // `{framedblocks: {blueprint: {block, camo, item}}}` — the carrier
        // the copy click writes and the apply click reads back.
        let patch_with = |entries: &[(&str, Tag)]| {
            let mut inner = Compound::new();
            for (key, value) in entries {
                inner.insert((*key).into(), value.clone());
            }
            let mut framed = Compound::new();
            framed.insert("blueprint".into(), Tag::Compound(inner));
            let mut mid = Compound::new();
            mid.insert("framedblocks".into(), Tag::Compound(framed));
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(mid));
            patch
        };
        let gold = patch_with(&[
            ("block", Tag::String("framedblocks:framed_stairs".into())),
            ("camo", Tag::String("minecraft:gold_block".into())),
            ("item", Tag::String("minecraft:gold_block".into())),
        ]);
        assert_eq!(
            blueprint_in_patch(&gold),
            Some(BlueprintCopy {
                block: "framedblocks:framed_stairs".to_owned(),
                camo: Some("minecraft:gold_block".to_owned()),
                camo_item: Some("minecraft:gold_block".to_owned()),
            })
        );
        // A copied uncamo'd frame carries only the block.
        let empty = patch_with(&[("block", Tag::String(FRAMED_CUBE.into()))]);
        assert_eq!(
            blueprint_in_patch(&empty),
            Some(BlueprintCopy {
                block: FRAMED_CUBE.to_owned(),
                camo: None,
                camo_item: None,
            })
        );
        // Blank, keyless and blockless patches read as carrying nothing.
        assert_eq!(blueprint_in_patch(&Compound::new()), None);
        assert_eq!(blueprint_in_patch(&patch_with(&[])), None);
    }

    #[test]
    fn the_applicator_content_reads_from_the_custom_data_patch() {
        // `{framedblocks: {applicator: {selected, slot0: {item, count}}}}` —
        // the carrier the deposit router writes and the apply click reads.
        let slot = |item: &str, count: Tag| {
            let mut entry = Compound::new();
            entry.insert("item".into(), Tag::String(item.into()));
            entry.insert("count".into(), count);
            entry
        };
        let mut applicator = Compound::new();
        applicator.insert("selected".into(), Tag::Int(1));
        applicator.insert(
            "slot1".into(),
            Tag::Compound(slot("minecraft:gold_block", Tag::Int(3))),
        );
        applicator.insert(
            "slot2".into(),
            Tag::Compound(slot("minecraft:stone", Tag::Long(0))),
        );
        let mut framed = Compound::new();
        framed.insert("applicator".into(), Tag::Compound(applicator));
        let mut mid = Compound::new();
        mid.insert("framedblocks".into(), Tag::Compound(framed));
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_data".into(), Tag::Compound(mid));
        let content = applicator_in_patch(&patch);
        assert_eq!(content.selected, 1);
        assert_eq!(
            content.slots[1],
            Some(("minecraft:gold_block".to_owned(), 3))
        );
        assert_eq!(content.slots[2], None, "a zero count reads as empty");
        assert_eq!(content.slots[0], None);
        // Blank, keyless and out-of-range patches read as a blank applicator
        // on slot 0 rather than stamping the wrong slot.
        assert_eq!(
            applicator_in_patch(&Compound::new()),
            ApplicatorContent::blank()
        );
        let mut far = Compound::new();
        far.insert("selected".into(), Tag::Int(99));
        let mut framed_far = Compound::new();
        framed_far.insert("applicator".into(), Tag::Compound(far));
        let mut mid_far = Compound::new();
        mid_far.insert("framedblocks".into(), Tag::Compound(framed_far));
        let mut patch_far = Compound::new();
        patch_far.insert("minecraft:custom_data".into(), Tag::Compound(mid_far));
        assert_eq!(applicator_in_patch(&patch_far).selected, 0);
    }

    #[test]
    fn a_frame_box_in_texels_is_the_same_box_in_blocks() {
        assert_eq!(
            in_blocks(([0.0, 8.0, 0.0], [16.0, 16.0, 16.0])),
            ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0])
        );
    }

    #[test]
    fn a_horizontal_step_moves_only_horizontally() {
        // The vertical stairs' context reads step one block toward its
        // facing and one counter-clockwise for the left neighbour.
        assert_eq!(horizontal_offset("north"), [0, 0, -1]);
        assert_eq!(horizontal_offset("east"), [1, 0, 0]);
        assert_eq!(horizontal_offset("west"), [-1, 0, 0]);
        assert_eq!(horizontal_offset("south"), [0, 0, 1]);
        assert_eq!(horizontal_offset("up"), [0, 0, 0]);
        assert_eq!(shifted([100, 200, 100], [0, 1, 0]), [100, 201, 100]);
        assert_eq!(shifted([100, 200, 100], [-1, 0, 0]), [99, 200, 100]);
    }
}

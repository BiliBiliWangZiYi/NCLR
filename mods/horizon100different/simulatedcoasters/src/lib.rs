//! Horizon port of Create: Coasters Simulated (`simulatedcoasters`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon host glue (`Hooks`, `BlockEntityPart`, `BlockPart`, commands, projectile pops, ticks,
//! creative tab registration, break cleanup) lives here.
//!
//! Honest Horizon 0342a42 API boundaries:
//! - Sable sub-level rigid-body physics, Flywheel instanced shaders, Create kinetic shaft networks,
//!   and Mixin bytecode patches are absent in Horizon 0342a42.
//! - Track Bezier math, anchor linking/dyeing/disconnecting, chain lift kinematics, cart
//!   train-linking (max 2, loop-free), rivet rotation stepping (0..75 deg in 15 deg steps), and
//!   per-dimension red balloon projectile + 3-tick cascade popping are ported cleanly in Rust.

pub mod rules;
mod game;

use mod_api::*;
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "simulatedcoasters status",
    "simulatedcoasters clear",
    "simulatedcoasters bezier <x1:integer> <y1:integer> <z1:integer> <x2:integer> <y2:integer> <z2:integer>",
    "simulatedcoasters anchor link <x1:integer> <y1:integer> <z1:integer> <x2:integer> <y2:integer> <z2:integer>",
    "simulatedcoasters anchor unlink <x:integer> <y:integer> <z:integer>",
    "simulatedcoasters anchor dye <x:integer> <y:integer> <z:integer> <dye:word>",
    "simulatedcoasters cart link <x1:integer> <y1:integer> <z1:integer> <x2:integer> <y2:integer> <z2:integer>",
    "simulatedcoasters cart unlink <x:integer> <y:integer> <z:integer>",
    "simulatedcoasters chainlift <rpm:integer>",
    "simulatedcoasters chainlift step <speed_bps:integer> <rpm:integer>",
    "simulatedcoasters rivet cycle <deg:integer>",
    "simulatedcoasters rivet get <x:integer> <y:integer> <z:integer>",
    "simulatedcoasters balloon hover <clearance:integer>",
    "simulatedcoasters balloon pop <x:integer> <y:integer> <z:integer>",
];

const CREATIVE_ITEMS: &[&str] = &[
    rules::ITEM_ANCHORPOINT,
    rules::ITEM_CART,
    rules::ITEM_TRACK,
    rules::ITEM_RED_BALLOON,
    rules::ITEM_RIVET,
];

#[derive(Default)]
pub struct State {
    pub net: Mutex<rules::CoasterNetwork>,
}

#[derive(Default)]
pub struct Simulatedcoasters {
    state: Arc<State>,
}

fn drain_due_balloons(state: &State, phase: ServerTickPhase) -> Vec<(String, rules::BlockPos)> {
    if !matches!(phase, ServerTickPhase::ServerTickEnd { .. }) {
        return Vec::new();
    }
    state.net.lock().unwrap().dim_balloon_cascade.tick()
}

fn sync_anchor_connected_prop(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: rules::BlockPos,
    connected: bool,
) {
    if game::block_name_at(host, level, pos).as_deref() == Some(rules::BLOCK_ANCHORPOINT) {
        let _ = game::set_block_prop(
            host,
            level,
            pos,
            "track_connected",
            if connected { "true" } else { "false" },
        );
    }
}

fn disconnect_anchor_and_sync(
    state: &State,
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: rules::BlockPos,
) -> usize {
    let mut net = state.net.lock().unwrap();
    let peers = net.disconnect_anchor(pos);
    let still_connected = net.is_anchor_connected(pos);
    let peer_states: Vec<(rules::BlockPos, bool)> = peers
        .into_iter()
        .map(|p| (p, net.is_anchor_connected(p)))
        .collect();
    drop(net);
    sync_anchor_connected_prop(host, level, pos, still_connected);
    for (p, conn) in &peer_states {
        sync_anchor_connected_prop(host, level, *p, *conn);
    }
    peer_states.len()
}

fn pop_balloon_at(
    state: &State,
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim_id: &str,
    pos: [i32; 3],
) -> bool {
    if game::block_name_at(host, level, pos).as_deref() != Some(rules::BLOCK_RED_BALLOON) {
        return false;
    }
    let _ = game::set_block(host, level, pos, "minecraft:air");
    game::play_sound_at(host, level, pos, rules::SOUND_BALLOON_POP, 1.0, 1.0);

    // Discover neighboring red_balloon blocks within TETHER_RADIUS_BLOCKS (4.0)
    // and schedule them in the per-dimension 3-tick cascade queue.
    let r = rules::TETHER_RADIUS_BLOCKS.ceil() as i32;
    let mut nearby = Vec::new();
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let d2 = (dx * dx + dy * dy + dz * dz) as f64;
                if d2 <= rules::TETHER_RADIUS_BLOCKS * rules::TETHER_RADIUS_BLOCKS {
                    let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                    if game::block_name_at(host, level, p).as_deref()
                        == Some(rules::BLOCK_RED_BALLOON)
                    {
                        nearby.push(p);
                    }
                }
            }
        }
    }
    let mut net = state.net.lock().unwrap();
    net.balloon_positions.remove(&pos);
    for p in nearby {
        net.balloon_positions.insert(p);
        net.dim_balloon_cascade.schedule(dim_id, p);
    }
    true
}

fn normalize_dye_id(raw: &str) -> String {
    if raw.contains(':') {
        raw.to_string()
    } else {
        format!("minecraft:{raw}")
    }
}

fn run_command_with_dim(
    state: &State,
    host: &mut dyn ServerHost,
    dim_id: Option<&str>,
    command: &CommandInvocation,
) -> Option<String> {
    if command.literals.first().map(String::as_str) != Some(rules::MOD_ID) {
        return None;
    }
    let int_arg = |idx: usize| -> Option<i32> {
        match command.arguments.get(idx)?.value {
            CommandArgumentValue::Integer(v) => Some(v),
            _ => None,
        }
    };
    let str_arg = |idx: usize| -> Option<&str> {
        match &command.arguments.get(idx)?.value {
            CommandArgumentValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    };
    let sub = command.literals.get(1).map(String::as_str).unwrap_or("");
    let sub2 = command.literals.get(2).map(String::as_str).unwrap_or("");
    match (sub, sub2) {
        ("status", "") => {
            let net = state.net.lock().unwrap();
            Some(format!(
                "simulatedcoasters: anchors_linked={} dyed_links={} train_links={} rivets={} balloons_pending={} max_span={} max_chain_lift={}m",
                net.anchor_edges.len(),
                net.anchor_edge_dyes.len(),
                net.train_links.total_edges(),
                net.rivet_angles.len(),
                net.dim_balloon_cascade.pending_count() + net.balloon_cascade.pending_count(),
                rules::DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS,
                rules::DEFAULT_MAX_CHAIN_LIFT_SPAN_BLOCKS,
            ))
        }
        ("clear", "") => {
            state.net.lock().unwrap().clear_all();
            Some("simulatedcoasters: cleared all links, dyes, rivets, and pending balloons".into())
        }
        ("bezier", "") => {
            let a = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let b = [int_arg(3)?, int_arg(4)?, int_arg(5)?];
            let straight = rules::Vec3::from_block_center(a)
                .distance(rules::Vec3::from_block_center(b));
            let ok = rules::can_connect_anchors(
                a,
                b,
                rules::DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS,
            );
            let len = rules::CubicBezier::between_anchors(a, b).arc_length(32);
            Some(format!(
                "bezier valid={ok} straight={straight:.2} arc_len={len:.2} max_span={}",
                rules::DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS
            ))
        }
        ("anchor", "link") => {
            let a = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let b = [int_arg(3)?, int_arg(4)?, int_arg(5)?];
            let result = state.net.lock().unwrap().connect_anchors(a, b);
            match result {
                Ok(len) => {
                    if let Some(id) = dim_id
                        && let Some(level) = host.level(id)
                    {
                        sync_anchor_connected_prop(host, level, a, true);
                        sync_anchor_connected_prop(host, level, b, true);
                    }
                    Some(format!("anchor link ok=true arc_len={len:.2}"))
                }
                Err(err) => Some(format!("anchor link ok=false err={err:?}")),
            }
        }
        ("anchor", "unlink") => {
            let pos = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let removed = if let Some(id) = dim_id
                && let Some(level) = host.level(id)
            {
                disconnect_anchor_and_sync(state, host, level, pos)
            } else {
                state.net.lock().unwrap().disconnect_anchor(pos).len()
            };
            Some(format!("anchor unlink pos={pos:?} removed={removed}"))
        }
        ("anchor", "dye") => {
            let pos = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let dye_id = normalize_dye_id(str_arg(3)?);
            let Some(rgb) = rules::dye_rgb_for_item(&dye_id) else {
                return Some(format!("anchor dye ok=false unknown_dye={dye_id}"));
            };
            let count = state.net.lock().unwrap().dye_anchor_edges(pos, rgb);
            let muted = rules::mute_curve_diffuse_rgb(rgb);
            Some(format!(
                "anchor dye ok={} updated={count} color=#{muted:06x}",
                count > 0
            ))
        }
        ("cart", "link") => {
            let a = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let b = [int_arg(3)?, int_arg(4)?, int_arg(5)?];
            let (result, total) = {
                let mut net = state.net.lock().unwrap();
                let res = net.train_links.link(a, b);
                (res, net.train_links.total_edges())
            };
            match result {
                Ok(()) => Some(format!("cart link ok=true total_links={total}")),
                Err(err) => Some(format!("cart link ok=false err={err:?}")),
            }
        }
        ("cart", "unlink") => {
            let pos = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let removed = state.net.lock().unwrap().unlink_cart(pos);
            Some(format!("cart unlink pos={pos:?} removed={removed}"))
        }
        ("chainlift", "") => {
            let rpm = int_arg(0)? as f32;
            let bps = rules::chain_speed_bps(rpm);
            let accel = rules::chain_drive_accel(0.0, bps);
            Some(format!(
                "chainlift rpm={} speed={bps:.2}bps accel={accel:.1}bps2 max_span={}m",
                rpm.clamp(-rules::MAX_SHAFT_RPM, rules::MAX_SHAFT_RPM),
                rules::DEFAULT_MAX_CHAIN_LIFT_SPAN_BLOCKS
            ))
        }
        ("chainlift", "step") => {
            let current = int_arg(0)? as f64;
            let rpm = int_arg(1)? as f32;
            let next = rules::step_chain_lift_speed(current, rpm, 0.05);
            let target = rules::chain_speed_bps(rpm);
            Some(format!(
                "chainlift step from={current:.2} to={next:.2} target={target:.2}bps dt=0.05s"
            ))
        }
        ("rivet", "cycle") => {
            let deg = int_arg(0)?;
            let next = rules::cycle_rivet_y_rotation(deg);
            Some(format!("rivet deg={deg} next={next}"))
        }
        ("rivet", "get") => {
            let pos = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let deg = state.net.lock().unwrap().rivet_angle(pos);
            Some(format!("rivet pos={pos:?} deg={deg}"))
        }
        ("balloon", "hover") => {
            let clearance = int_arg(0)? as f64;
            let factor = rules::balloon_ground_hover_factor(clearance);
            Some(format!(
                "balloon clearance={clearance:.1} hover_factor={factor:.3} tether_radius={:.1}",
                rules::TETHER_RADIUS_BLOCKS
            ))
        }
        ("balloon", "pop") => {
            let pos = [int_arg(0)?, int_arg(1)?, int_arg(2)?];
            let popped = match dim_id {
                Some(id) => host
                    .level(id)
                    .is_some_and(|lvl| pop_balloon_at(state, host, lvl, id, pos)),
                None => false,
            };
            Some(format!("balloon pop pos={pos:?} popped={popped}"))
        }
        _ => None,
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    command: &CommandInvocation,
) -> Option<String> {
    if command.literals.first().map(String::as_str) != Some(rules::MOD_ID) {
        return None;
    }
    let dim_id = command.dimension.id(host);
    run_command_with_dim(state, host, dim_id.as_deref(), command)
}

/// Block entity part for `simulatedcoasters:coaster_anchorpoint`.
struct AnchorpointPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for AnchorpointPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let current = game::block_prop_at(host, level, click.pos, "chain_lift_shaft")
            .as_deref()
            == Some("true");
        let next = if current { "false" } else { "true" };
        let _ = game::set_block_prop(host, level, click.pos, "chain_lift_shaft", next);
        game::tell(
            host,
            click.player,
            format!("Track Anchorpoint chain lift shaft: {next}"),
        );
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let item_id = click.stack?.item().id(host);
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        if item_id == rules::ITEM_TRACK {
            let mut net = self.0.net.lock().unwrap();
            let Some(first) = net.selected_anchor.remove(&click.player) else {
                net.selected_anchor.insert(click.player, click.pos);
                drop(net);
                game::tell(
                    host,
                    click.player,
                    format!("Selected anchorpoint at {:?}. Right-click another to link.", click.pos),
                );
                return Some(InteractionResult::Success);
            };
            if first == click.pos {
                drop(net);
                game::tell(host, click.player, "Anchorpoint selection cleared.");
                return Some(InteractionResult::Success);
            }
            match net.connect_anchors(first, click.pos) {
                Ok(len) => {
                    drop(net);
                    sync_anchor_connected_prop(host, level, first, true);
                    sync_anchor_connected_prop(host, level, click.pos, true);
                    game::tell(
                        host,
                        click.player,
                        format!("Linked coaster track ({len:.2} blocks Bezier arc)."),
                    );
                }
                Err(rules::AnchorLinkError::OutOfRange) => {
                    drop(net);
                    game::tell(
                        host,
                        click.player,
                        format!(
                            "Anchorpoints out of range (max {} blocks).",
                            rules::DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS
                        ),
                    );
                }
                Err(rules::AnchorLinkError::ExceedsMaxConnections) => {
                    drop(net);
                    game::tell(
                        host,
                        click.player,
                        "Anchorpoint already has two connections.",
                    );
                }
                Err(rules::AnchorLinkError::AlreadyConnected) => {
                    drop(net);
                    game::tell(host, click.player, "Anchorpoints are already connected.");
                }
                Err(rules::AnchorLinkError::SameAnchor) => {
                    drop(net);
                    game::tell(host, click.player, "Anchorpoint selection cleared.");
                }
            }
            return Some(InteractionResult::Success);
        }
        if let Some(rgb) = rules::dye_rgb_for_item(&item_id) {
            let mut net = self.0.net.lock().unwrap();
            let count = net.dye_anchor_edges(click.pos, rgb);
            let muted = rules::mute_curve_diffuse_rgb(rgb);
            drop(net);
            if count > 0 {
                game::tell(
                    host,
                    click.player,
                    format!("Tinted {count} coaster track link(s) to #{muted:06x}."),
                );
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if rules::is_axe_item(&item_id) {
            let count = self.0.net.lock().unwrap().undye_anchor_edges(click.pos);
            if count > 0 {
                game::tell(
                    host,
                    click.player,
                    format!("Removed dye from {count} coaster track link(s)."),
                );
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if item_id == "minecraft:shears" {
            let removed = disconnect_anchor_and_sync(&self.0, host, level, click.pos);
            game::tell(
                host,
                click.player,
                format!("Disconnected {removed} track link(s)."),
            );
            return Some(InteractionResult::Success);
        }
        None
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        if let Some(player) = host.player(event.player)
            && let Some(level) = player.level(host)
        {
            disconnect_anchor_and_sync(&self.0, host, level, event.pos);
        } else {
            self.0.net.lock().unwrap().disconnect_anchor(event.pos);
        }
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for AnchorpointPart {}

/// Block entity part for `simulatedcoasters:rivet`.
struct RivetPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for RivetPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let deg = self.0.net.lock().unwrap().cycle_rivet(click.pos);
        game::play_sound_at(host, level, click.pos, rules::SOUND_RIVET_ROTATE, 0.8, 1.0);
        game::tell(host, click.player, format!("Rivet rotated to {deg} deg"));
        Some(InteractionResult::Success)
    }

    fn on_destroyed_by_player(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        self.0.net.lock().unwrap().remove_rivet(event.pos);
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for RivetPart {}

/// Block entity part for `simulatedcoasters:red_balloon`.
struct BalloonPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for BalloonPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let dim_id = host.dimension();
        if pop_balloon_at(&self.0, host, level, dim_id, click.pos) {
            game::tell(host, click.player, "Pop! Nearby balloons will cascade.");
            return Some(InteractionResult::Success);
        }
        None
    }

    fn on_destroyed_by_player(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        self.0.net.lock().unwrap().balloon_positions.remove(&event.pos);
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BalloonPart {}

/// Block part (no BE) for `simulatedcoasters:coaster_cart`.
struct CoasterCartPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CoasterCartPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let engaged =
            game::block_prop_at(host, level, click.pos, "snap_engaged").as_deref() == Some("true");
        let next = if engaged { "false" } else { "true" };
        let _ = game::set_block_prop(host, level, click.pos, "snap_engaged", next);
        game::tell(
            host,
            click.player,
            format!(
                "Coaster Cart snap_engaged={next} (offset={:.4}b)",
                rules::SNAP_OFFSET_ALONG_TRACK_UP_BLOCKS
            ),
        );
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let item_id = click.stack?.item().id(host);
        if matches!(item_id.as_str(), "minecraft:iron_chain" | "minecraft:lead") {
            let mut net = self.0.net.lock().unwrap();
            let Some(first) = net.selected_cart.remove(&click.player) else {
                net.selected_cart.insert(click.player, click.pos);
                drop(net);
                game::tell(
                    host,
                    click.player,
                    format!("Selected coaster cart at {:?}. Right-click another to link.", click.pos),
                );
                return Some(InteractionResult::Success);
            };
            let result = net.train_links.link(first, click.pos);
            drop(net);
            match result {
                Ok(()) => game::tell(
                    host,
                    click.player,
                    format!("Linked carts into train (max {}).", rules::TRAIN_LINK_MAX_LINKS),
                ),
                Err(err) => game::tell(host, click.player, format!("Cannot link carts: {err:?}")),
            }
            return Some(InteractionResult::Success);
        }
        if item_id == "minecraft:shears" {
            let removed = self.0.net.lock().unwrap().unlink_cart(click.pos);
            game::tell(
                host,
                click.player,
                format!("Unlinked {removed} train coupling(s)."),
            );
            return Some(InteractionResult::Success);
        }
        None
    }

    fn on_destroyed_by_player(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        self.0.net.lock().unwrap().unlink_cart(event.pos);
        None
    }
}

#[mod_api::horizon_mod]
impl Hooks for Simulatedcoasters {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;
        // Blocks with BlockEntities: attach ONLY block_entity_part (never also block_part).
        let anchor_be = r
            .block_entity_type(rules::BLOCK_ANCHORPOINT)
            .blocks(&[rules::BLOCK_ANCHORPOINT])
            .build();
        let _ = r.block_entity_part(&anchor_be, AnchorpointPart(s.clone()));

        let rivet_be = r
            .block_entity_type(rules::BLOCK_RIVET)
            .blocks(&[rules::BLOCK_RIVET])
            .build();
        let _ = r.block_entity_part(&rivet_be, RivetPart(s.clone()));

        let balloon_be = r
            .block_entity_type(rules::BLOCK_RED_BALLOON)
            .blocks(&[rules::BLOCK_RED_BALLOON])
            .build();
        let _ = r.block_entity_part(&balloon_be, BalloonPart(s.clone()));

        // Block without BlockEntity.
        let cart_block = r.block_key(rules::BLOCK_CART);
        let _ = r.block_part(cart_block, CoasterCartPart(s.clone()));
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != "minecraft:functional_blocks" {
            return;
        }
        for id in CREATIVE_ITEMS {
            if let Some((ns, path)) = id.split_once(':')
                && let Ok(ident) = Identifier::from_parts(ns, path)
                && let Some(key) = host.item_key(&ident)
            {
                event.items.push(ItemStack::of(key));
            }
        }
    }

    fn hears_projectile_impacts(
        &self,
        _host: &dyn Host,
        event: &mut HearsProjectileImpactsEvent,
    ) {
        event.hears = true;
    }

    fn projectile_impact(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ProjectileImpactEvent<'_>,
    ) -> Flow {
        let Some(level) = host.level(event.dimension) else {
            return Flow::Continue;
        };
        let _ = pop_balloon_at(&self.state, host, level, event.dimension, event.block);
        Flow::Continue
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let due = drain_due_balloons(&self.state, event.phase);
        for (dim_id, pos) in due {
            if let Some(level) = host.level(&dim_id) {
                pop_balloon_at(&self.state, host, level, &dim_id, pos);
            }
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if let Some(line) = run_command(&self.state, host, event.command) {
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(Simulatedcoasters::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_id(rules::BLOCK_ANCHORPOINT));
            assert!(rules::is_valid_id(rules::BLOCK_CART));
            assert!(rules::is_valid_id(rules::BLOCK_RED_BALLOON));
            assert!(rules::is_valid_id(rules::BLOCK_RIVET));
        });
    }

    #[test]
    fn hears_projectile_impacts_opts_in() {
        let mod_inst = Simulatedcoasters::default();
        let host = FakeHost::new();
        let mut ev = HearsProjectileImpactsEvent { hears: false };
        mod_inst.hears_projectile_impacts(&host, &mut ev);
        assert!(ev.hears);
    }

    #[test]
    fn register_commands_exposes_all_subcommands() {
        let mod_inst = Simulatedcoasters::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut ev = RegisterCommandsEvent {
            commands: &mut cmds,
        };
        mod_inst.register_commands(&mut host, &mut ev);
        assert_eq!(cmds.len(), COMMANDS.len());
    }

    #[test]
    fn run_command_status_bezier_chainlift_rivet_balloon() {
        let state = State::default();
        {
            let mut net = state.net.lock().unwrap();
            assert!(net.connect_anchors([0, 64, 0], [10, 64, 0]).is_ok());
            assert_eq!(net.dye_anchor_edges([0, 64, 0], 0xB02E26), 1);
            assert!(net.train_links.link([0, 64, 0], [3, 64, 0]).is_ok());
            assert_eq!(net.cycle_rivet([5, 64, 5]), 15);
        }
        let mut host = FakeHost::new();
        let dim = Some("minecraft:overworld");

        let status = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "status".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(status.contains("anchors_linked=1"));
        assert!(status.contains("dyed_links=1"));
        assert!(status.contains("train_links=1"));
        assert!(status.contains("rivets=1"));
        assert!(status.contains("max_span=45"));
        assert!(status.contains("max_chain_lift=64"));

        let arg = |n: &str, v: i32| CommandArgument::new(n.into(), CommandArgumentValue::Integer(v));
        let bezier = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "bezier".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 64),
                    arg("z1", 0),
                    arg("x2", 20),
                    arg("y2", 64),
                    arg("z2", 0),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(bezier.contains("valid=true"));

        let bezier_far = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "bezier".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 64),
                    arg("z1", 0),
                    arg("x2", 60),
                    arg("y2", 64),
                    arg("z2", 0),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(bezier_far.contains("valid=false"));

        let lift = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "chainlift".into()],
                vec![arg("rpm", 256)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(lift.contains("speed=16.00bps"));
        assert!(lift.contains("accel=32.0bps2"));

        let step = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "chainlift".into(), "step".into()],
                vec![arg("speed_bps", 0), arg("rpm", 256)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(step.contains("to=1.60"));

        let rivet = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec![
                    "simulatedcoasters".into(),
                    "rivet".into(),
                    "cycle".into(),
                ],
                vec![arg("deg", 75)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(rivet.contains("next=0"));

        let rivet_get = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "rivet".into(), "get".into()],
                vec![arg("x", 5), arg("y", 64), arg("z", 5)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(rivet_get.contains("deg=15"));

        let hover = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec![
                    "simulatedcoasters".into(),
                    "balloon".into(),
                    "hover".into(),
                ],
                vec![arg("clearance", 3)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(hover.contains("hover_factor=1.000"));

        let hover_high = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec![
                    "simulatedcoasters".into(),
                    "balloon".into(),
                    "hover".into(),
                ],
                vec![arg("clearance", 5)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(hover_high.contains("hover_factor=0.000"));

        // Unknown subcommand returns None (Flow::Continue)
        let unknown = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "nope".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        );
        assert!(unknown.is_none());
    }

    #[test]
    fn run_command_anchor_cart_dye_and_clear() {
        let state = State::default();
        let mut host = FakeHost::new();
        let dim = Some("minecraft:overworld");
        let arg = |n: &str, v: i32| CommandArgument::new(n.into(), CommandArgumentValue::Integer(v));
        let sarg = |n: &str, v: &str| {
            CommandArgument::new(n.into(), CommandArgumentValue::String(v.into()))
        };

        let link_ok = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "anchor".into(), "link".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 100),
                    arg("z1", 0),
                    arg("x2", 12),
                    arg("y2", 100),
                    arg("z2", 0),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(link_ok.contains("ok=true"));

        let link_far = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "anchor".into(), "link".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 100),
                    arg("z1", 0),
                    arg("x2", 60),
                    arg("y2", 100),
                    arg("z2", 0),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(link_far.contains("OutOfRange"));

        let dye_ok = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "anchor".into(), "dye".into()],
                vec![
                    arg("x", 0),
                    arg("y", 100),
                    arg("z", 0),
                    sarg("dye", "red_dye"),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(dye_ok.contains("ok=true"));
        assert!(dye_ok.contains("updated=1"));

        let dye_bad = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "anchor".into(), "dye".into()],
                vec![
                    arg("x", 0),
                    arg("y", 100),
                    arg("z", 0),
                    sarg("dye", "cobblestone"),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(dye_bad.contains("unknown_dye"));

        let clink = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "cart".into(), "link".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 100),
                    arg("z1", 2),
                    arg("x2", 3),
                    arg("y2", 100),
                    arg("z2", 2),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(clink.contains("ok=true"));
        assert!(clink.contains("total_links=1"));

        let cloop = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "cart".into(), "link".into()],
                vec![
                    arg("x1", 0),
                    arg("y1", 100),
                    arg("z1", 2),
                    arg("x2", 3),
                    arg("y2", 100),
                    arg("z2", 2),
                ],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(cloop.contains("AlreadyLinked"));

        let cunlink = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "cart".into(), "unlink".into()],
                vec![arg("x", 0), arg("y", 100), arg("z", 2)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(cunlink.contains("removed=1"));

        let aunlink = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "anchor".into(), "unlink".into()],
                vec![arg("x", 0), arg("y", 100), arg("z", 0)],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(aunlink.contains("removed=1"));

        let cleared = run_command_with_dim(
            &state,
            &mut host,
            dim,
            &CommandInvocation::new(
                vec!["simulatedcoasters".into(), "clear".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(cleared.contains("cleared"));
    }

    #[test]
    fn server_tick_end_drains_dimension_balloon_cascade_safely() {
        let state = State::default();
        {
            let mut net = state.net.lock().unwrap();
            net.dim_balloon_cascade
                .schedule("minecraft:overworld", [1, 64, 1]);
            net.dim_balloon_cascade
                .schedule("minecraft:the_nether", [2, 70, 2]);
            assert_eq!(net.dim_balloon_cascade.pending_count(), 2);
        }
        assert!(drain_due_balloons(
            &state,
            ServerTickPhase::ServerTickStart {
                world_running: true,
            },
        )
        .is_empty());
        assert_eq!(
            state
                .net
                .lock()
                .unwrap()
                .dim_balloon_cascade
                .pending_count(),
            2
        );

        let end = ServerTickPhase::ServerTickEnd {
            world_running: true,
        };
        assert!(drain_due_balloons(&state, end).is_empty());
        assert!(drain_due_balloons(&state, end).is_empty());
        let popped = drain_due_balloons(&state, end);
        assert_eq!(
            popped,
            vec![
                ("minecraft:overworld".to_string(), [1, 64, 1]),
                ("minecraft:the_nether".to_string(), [2, 70, 2]),
            ]
        );
        assert_eq!(
            state
                .net
                .lock()
                .unwrap()
                .dim_balloon_cascade
                .pending_count(),
            0
        );
    }

    #[test]
    fn anchor_and_cart_parts_enforce_domain_rules_and_cleanup_selections() {
        let state = State::default();
        let mut net = state.net.lock().unwrap();
        let a = [0, 64, 0];
        let b = [10, 64, 0];
        let c = [20, 64, 0];
        let d = [30, 64, 0];
        assert!(net.connect_anchors(a, b).is_ok());
        assert!(net.connect_anchors(a, c).is_ok());
        assert_eq!(
            net.connect_anchors(a, d),
            Err(rules::AnchorLinkError::ExceedsMaxConnections)
        );
        net.selected_anchor.insert(42, a);
        assert_eq!(net.disconnect_anchor(a).len(), 2);
        assert!(!net.is_anchor_connected(a));
        assert!(net.selected_anchor.is_empty());

        assert!(net.train_links.link(a, b).is_ok());
        assert!(net.train_links.link(b, c).is_ok());
        assert_eq!(
            net.train_links.link(a, c),
            Err(rules::LinkError::WouldFormLoop)
        );
        assert_eq!(
            net.train_links.link(b, d),
            Err(rules::LinkError::ExceedsMaxLinks)
        );
        net.selected_cart.insert(99, b);
        assert_eq!(net.unlink_cart(b), 2);
        assert!(net.selected_cart.is_empty());
    }
}

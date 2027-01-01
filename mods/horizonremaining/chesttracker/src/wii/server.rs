//! Where Is It on the server: `SearchHandler`, the default searchers, `RateLimiter` and
//! `ClientCapabilities`.
use super::criteria::SearchRequest;
use super::net::{self, SearchResult};
use crate::config::wii;
use crate::util::{Pos, as_long, lit, styled};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    /// `ENTITY_ID_SUPPORT`.
    entity_ids: HashMap<u128, bool>,
    /// `RateLimiter.rateMap`.
    rates: HashMap<u128, Vec<i64>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub fn left(player: u128) {
    with(|s| {
        s.entity_ids.remove(&player);
        s.rates.remove(&player);
    });
}

pub fn set_supports_entity_ids(player: u128, supports: bool) {
    with(|s| s.entity_ids.insert(player, supports));
}
pub fn supports_entity_ids(player: u128) -> bool {
    with(|s| s.entity_ids.get(&player).copied().unwrap_or(false))
}

/// `ServerPlayNetworking.canSend(player, ClientboundResultsPacket.TYPE)`. Horizon lists no channels
/// for the world's owner, but only a client with Where Is It sends its capabilities.
fn can_send_results(h: &dyn ServerHost, player: PlayerRef) -> bool {
    with(|s| s.entity_ids.contains_key(&player.uuid()))
        || player.announced_channels(h).is_some_and(|c| c.iter().any(|c| c == net::RESULTS))
}

/// `RateLimiter`: whether the player asked too often; otherwise this request is counted.
fn rate_limited(player: u128, time: i64) -> bool {
    with(|s| {
        let times = s.rates.entry(player).or_default();
        times.retain(|t| time - t <= 5 * 20);
        let limited = times.len() >= 5;
        if !limited {
            times.push(time);
        }
        limited
    })
}

/// `ConnectedBlocksGrabber.getConnected`: the block and a double chest's other half, sorted.
pub fn connected(h: &dyn Host, state: BlockState, pos: Pos) -> Vec<Pos> {
    let mut out = vec![pos];
    if crate::util::is_chest(h, state) {
        let value = |name: &str| crate::util::block_property(h, state, name);
        // `ChestBlock.getConnectedDirection`: clockwise of the facing for a left half.
        let (dx, dz) = match value("facing").as_deref() {
            Some("north") => (1, 0),
            Some("east") => (0, 1),
            Some("south") => (-1, 0),
            _ => (0, -1),
        };
        match value("type").as_deref() {
            Some("left") => out.push([pos[0] + dx, pos[1], pos[2] + dz]),
            Some("right") => out.push([pos[0] - dx, pos[1], pos[2] - dz]),
            _ => {}
        }
    }
    out.sort_by_key(|p| as_long(*p));
    out
}

/// `Nameable.getCustomName` of a block entity.
fn custom_name(h: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<Text> {
    let data = h.block_entity(level, pos)?.data(h)?;
    h.text_from_nbt(data.get(&"CustomName".into())?).ok()?
}

/// `DefaultBlockSearchers`: the ender chest and the shulker box itself, then any container.
fn search_block(
    h: &mut dyn ServerHost,
    request: &SearchRequest,
    player: PlayerRef,
    level: LevelRef,
    state: BlockState,
    pos: Pos,
) -> Option<SearchResult> {
    if !wii().common.debug.enable_default_searchers {
        return None;
    }
    let name = h.block_state_string(state)?;
    let block = name.split('[').next()?;
    if block == "minecraft:ender_chest" {
        let items = player.ender_chest(h)?;
        let h = &*h;
        let found = crate::cx::server_scope(h, || items.iter().any(|(_, s)| request.check(h, s)));
        return found.then(|| SearchResult::new(pos));
    }
    if block.ends_with("shulker_box") {
        let mut own = crate::item::of(h, block)?;
        let custom = custom_name(h, level, pos);
        if let Some(tag) = custom.as_ref().and_then(|t| h.text_to_nbt(t).ok()) {
            let patch: Compound = [("minecraft:custom_name".into(), tag)].into_iter().collect();
            own.apply_components(&patch).ok()?;
        }
        let h = &*h;
        if crate::cx::server_scope(h, || request.check(h, &own)) {
            return Some(SearchResult { name: custom, ..SearchResult::new(pos) });
        }
    }
    let items = level.capability(h, &ITEMS, pos, None).map(|i| super::stacks(h, &*i))?;
    let h = &*h;
    let found = crate::cx::server_scope(h, || items.iter().any(|s| request.check(h, s)));
    found.then(|| SearchResult { name: custom_name(h, level, pos), ..SearchResult::new(pos) })
}

/// `SearchHandler.handle`.
pub fn handle(h: &mut dyn ServerHost, id: i64, request: &SearchRequest, player: PlayerRef, entities: bool) {
    let config = wii();
    super::displays::fade(h, player);
    let Some(level) = player.level(h) else { return };
    let uuid = player.uuid();
    if h.dist() == Dist::DedicatedServer && config.server.rate_limit {
        let time = level.game_time(h).unwrap_or(0);
        if rate_limited(uuid, time) {
            super::command::tell(h, player, styled(lit("[WhereIsIt] Slow down!"), |s| s.color = Some("red".into())));
            return;
        }
    }
    if !request.has_criteria() {
        log::warn!("Empty request from {}", player.name(h).unwrap_or_default());
        return;
    }
    let started = std::time::Instant::now();
    let entity = player.entity();
    let Some(at) = entity.position(h) else { return };
    let start = at.map(|v| v.floor() as i32);
    let range = config.common.search_range_blocks;
    let max = range * range;
    let mut results: Vec<(Pos, SearchResult)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for x in -range..=range {
        for y in -range..=range {
            for z in -range..=range {
                if x * x + y * y + z * z > max {
                    continue;
                }
                let pos = [start[0] + x, start[1] + y, start[2] + z];
                let Some(state) = level.block_state(h, pos) else { continue };
                // A block with no block entity holds nothing that can be found.
                if h.block_states().has_block_entity(state) != Some(true) {
                    continue;
                }
                let all = connected(h, state, pos);
                if seen.contains(&all[0]) {
                    continue;
                }
                if let Some(found) = search_block(h, request, player, level, state, all[0]) {
                    seen.insert(all[0]);
                    results.push((all[0], found.with_others(&all)));
                }
            }
        }
    }
    let channel = PayloadId(net::RESULTS.to_owned());
    let server_side = config.common.debug.force_server_side_highlights_only || !can_send_results(h, player);
    if entities || server_side {
        search_entities(h, request, (player, entity), level, f64::from(range), &mut results);
    }
    let time = started.elapsed().as_nanos();
    if config.common.debug.print_search_time {
        let text = format!("[Where Is It] Search time: {:.2}ms ({time}ns)", time as f64 / 1e6);
        super::command::tell(h, player, styled(lit(text), |s| s.color = Some("yellow".into())));
    }
    if results.is_empty() {
        return;
    }
    let results: Vec<_> = results.into_iter().map(|r| r.1).collect();
    if server_side {
        super::displays::show(h, player, level, &results);
        return;
    }
    let bytes = net::write_results(h, id, &results, request, !entities);
    if let Err(e) = player.send_payload(h, &channel, PayloadBytes(bytes)) {
        log::debug!("results not sent: {e:?}");
    }
}

/// `DefaultEntitySearchers`: chest boats, minecarts and what else is a `Container`.
fn search_entities(
    h: &mut dyn ServerHost,
    request: &SearchRequest,
    (player, own): (PlayerRef, EntityRef),
    level: LevelRef,
    range: f64,
    results: &mut Vec<(Pos, SearchResult)>,
) {
    let (Some([min, max]), Some(from)) = (own.bounding_box(h), own.position(h)) else { return };
    let found = level.entities_in(h, min.map(|v| v - range), max.map(|v| v + range)).unwrap_or_default();
    for entity in found {
        if entity == own || entity.known_uuid(h) == Some(player.uuid()) {
            continue;
        }
        let Some(at) = entity.position(h) else { continue };
        if (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f64>() > range * range {
            continue;
        }
        if !crate::providers::is_container_entity(h, entity) {
            continue;
        }
        let items = super::entity_items(h, entity);
        let h = &*h;
        if crate::cx::server_scope(h, || items.iter().any(|s| request.check(h, s))) {
            let pos = at.map(|v| v.floor() as i32);
            let id = Some(entity.id() as i32);
            let result = SearchResult { entity_id: id, ..SearchResult::new(pos) };
            match results.iter_mut().find(|r| r.0 == pos) {
                Some(old) => old.1 = result,
                None => results.push((pos, result)),
            }
        }
    }
}

//! The player detector: who is where, and who comes, goes and clicks it.

mod rules;

use std::sync::Arc;

use mod_api::{BlockPart, InteractionResult, LivingRef, PlayerRef, Registrar, ServerHost, UseItemOnEvent, UseWithoutItemEvent};
use mainframe::computers::addon::{PeripheralType, Site, Value, attached, queue_event, register_peripheral};

use crate::shared::args::Args;
use crate::shared::entity::uuid;
use crate::shared::{Answer, answer, events, table};
use rules::Area;

pub const BLOCK: &str = "advancedperipherals:player_detector";
const KIND: &str = "player_detector";

pub fn register(r: &mut dyn Registrar) {
    register_peripheral(Arc::new(PlayerDetector));
    let block = r.block_key(BLOCK);
    r.block_part(block, Clicked);
}

fn dimension(host: &dyn ServerHost, player: u128) -> Value {
    host.player(player).and_then(|p| p.level(host)).map(|l| l.dimension_id()).into()
}

pub fn joined(host: &dyn ServerHost, player: u128, name: &str) {
    events::tell_all(host, KIND, "playerJoin", &[name.into(), dimension(host, player)]);
}

pub fn left(host: &dyn ServerHost, player: u128, name: &str) {
    events::tell_all(host, KIND, "playerLeave", &[name.into(), dimension(host, player)]);
}

pub fn moved(host: &dyn ServerHost, name: &str, from: &str, to: &str) {
    events::tell_all(host, KIND, "playerChangedDimension", &[name.into(), from.into(), to.into()]);
}

struct Clicked;

#[mod_api::horizon_part]
impl BlockPart for Clicked {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let name = host.player(click.player)?.name(host)?;
        let here = host.level(host.dimension())?;
        let beside = attached(host, KIND);
        for (computer, side, _) in beside.into_iter().filter(|(.., at)| *at == Some(click.pos)) {
            // The same place in another dimension is another block.
            let near = mainframe::computers::addon::computers(host).iter().any(|c| c.id == computer && host.level(c.dimension) == Some(here));
            if near {
                queue_event(host, computer, "playerClick", vec![name.as_str().into(), side.into()]);
            }
        }
        Some(InteractionResult::Success)
    }

    fn use_item_on(&self, _: &mut dyn ServerHost, _: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::TryWithEmptyHand)
    }
}

struct PlayerDetector;

impl PeripheralType for PlayerDetector {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn methods(&self) -> &'static [&'static str] {
        &[
            "getOnlinePlayers", "getPlayer", "getPlayerPos", "getPlayersInRange", "getPlayersInCoords", "getPlayersInCubic", "isPlayerInRange", "isPlayerInCoords",
            "isPlayerInCubic", "isPlayersInRange", "isPlayersInCoords", "isPlayersInCubic",
        ]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let args = Args(args);
        let host = &*host;
        match method {
            "getOnlinePlayers" => return answer(names(host, host.players().server_players())),
            "getPlayer" | "getPlayerPos" => {
                let player = host.players().player_by_name(&args.text(0)?);
                return answer(player.and_then(|p| describe(host, p)).unwrap_or(Value::Nil));
            }
            _ => {}
        }
        let centre = site.pos.map(|c| f64::from(c) + 0.5);
        let (area, taken) = if method.ends_with("Range") {
            (Area::range(centre, args.number(0)?), 1)
        } else if method.ends_with("Coords") {
            (Area::corners(args.place(0)?, args.place(1)?), 2)
        } else {
            (Area::cubic(centre, [args.number(0)?, args.number(1)?, args.number(2)?]), 3)
        };
        let inside = |p: &PlayerRef| p.level(host) == Some(site.level) && p.entity().position(host).is_some_and(|at| area.has(at));
        let found = host.players().server_players().into_iter().filter(inside).collect::<Vec<_>>();
        if method.starts_with("getPlayers") {
            return answer(names(host, found));
        }
        if method.starts_with("isPlayers") {
            return answer(!found.is_empty());
        }
        let name = args.text(taken)?;
        answer(found.iter().any(|p| p.name(host).is_some_and(|n| n.eq_ignore_ascii_case(&name))))
    }
}

fn names(host: &dyn ServerHost, players: Vec<PlayerRef>) -> Value {
    Value::list(players.into_iter().filter_map(|p| p.name(host)).map(Value::from))
}

/// Everything the page says of a player.
fn describe(host: &dyn ServerHost, player: PlayerRef) -> Option<Value> {
    let (entity, living) = (player.entity(), LivingRef::new(player.entity()));
    let [x, y, z] = entity.position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let respawn = player.respawn_config(host).flatten();
    let respawn_at = respawn.as_ref().map(|r| {
        let at = r.position.pos();
        table([("x", at.x.into()), ("y", at.y.into()), ("z", at.z.into())])
    });
    let number = |n: Option<f32>| Value::from(n.map(f64::from));
    Some(table([
        ("uuid", uuid(player.uuid()).into()),
        ("name", player.name(host).into()),
        ("x", x.into()),
        ("y", y.into()),
        ("z", z.into()),
        ("dimension", player.level(host).map(|l| l.dimension_id()).into()),
        ("eyeHeight", entity.eye_height(host).into()),
        ("yaw", f64::from(yaw).into()),
        ("pitch", f64::from(pitch).into()),
        ("health", number(living.health(host))),
        ("maxHealth", number(living.max_health(host))),
        ("airSupply", entity.air_supply(host).into()),
        ("respawnPosition", respawn_at.unwrap_or(Value::Nil)),
        ("respawnDimension", respawn.as_ref().map(|r| r.position.dimension().to_string()).into()),
        ("respawnAngle", number(respawn.as_ref().map(|r| r.yaw))),
    ]))
}

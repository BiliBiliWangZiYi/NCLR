//! The server's players, blocks and inventories as the server half reads and writes them.

use mod_api::*;

#[derive(Clone, Debug)]
pub struct Player {
    pub uuid: u128,
    pub name: String,
    pub dimension: String,
    pub position: [f64; 3],
    pub eye: [f64; 3],
    pub yaw: f32,
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub game_mode: i32,
    pub selected_slot: usize,
}

pub fn players(host: &dyn ServerHost) -> Vec<Player> {
    host.players().server_players().into_iter().filter_map(|p| player(host, p)).collect()
}

fn player(host: &dyn ServerHost, p: PlayerRef) -> Option<Player> {
    let e = p.entity();
    let position = e.position(host)?;
    Some(Player {
        uuid: p.uuid(),
        name: p.name(host)?,
        dimension: p.dimension(host)?.to_string(),
        position,
        eye: e.eye_position(host).unwrap_or([position[0], position[1] + 1.62, position[2]]),
        yaw: e.rotation(host).map_or(0.0, |r| r[0]),
        game_mode: match p.game_mode(host).map(|m| format!("{m:?}").to_ascii_lowercase()) {
            Some(m) if m.contains("creative") => 1,
            Some(m) if m.contains("adventure") => 2,
            Some(m) if m.contains("spectator") => 3,
            _ => 0,
        },
        selected_slot: p.selected_slot(host).unwrap_or(0),
    })
}

/// The item in the main hand.
pub fn held(host: &dyn ServerHost, uuid: u128) -> Option<String> {
    let p = host.player(uuid)?;
    let l = host.living(p.entity())?;
    Some(l.hand_item(host, Hand::Main)?.item().id(host))
}

/// The slots that can pay (0..36 and the off hand, 40): number, item, count, the stack itself.
pub fn slots(host: &dyn ServerHost, uuid: u128) -> Vec<(usize, ItemStack)> {
    let Some(p) = host.player(uuid) else { return Vec::new() };
    p.inventory_slots(host).unwrap_or_default().into_iter().map(|(n, s)| (n as usize, s)).filter(|(n, _)| *n < 36 || *n == 40).collect()
}

/// A stack with no components of its own.
pub fn plain(host: &dyn ServerHost, s: &ItemStack) -> bool {
    s.damage() == 0
        && !s.to_nbt(host).is_some_and(|n| {
            n.iter().any(|(k, v)| String::from_utf16_lossy(&k.0) == "components" && matches!(v, Tag::Compound(c) if !c.is_empty()))
        })
}

pub fn is_block(host: &dyn ServerHost, id: &str) -> bool {
    crate::core::orient::safe_id(id) && id != "minecraft:air" && host.block_key(id).is_some()
}

pub fn block_state(host: &dyn ServerHost, dimension: &str, p: [i32; 3]) -> Option<String> {
    let level = host.level(dimension)?;
    host.block_state_string(level.block_state(host, p)?)
}

/// Blocks whose own state follows their neighbours: `/setblock` works that out, a plain write
/// doesn't.
fn connects(state: &str) -> bool {
    const WORDS: &[&str] = &["_fence", "_wall", "_pane", "iron_bars", "_bars", "_stairs", "tripwire", "redstone_wire", "vine", "chorus", "mushroom", "_leaves", "grass_block", "mycelium", "podzol", "scaffolding", "chest", "sculk"];
    let id = state.split('[').next().unwrap_or(state);
    WORDS.iter().any(|w| id.contains(w))
}

/// Puts `state` at `p`, telling the neighbours. The common blocks are written directly (a
/// command a block would cost several times as much of the tick).
pub fn set_block(host: &mut dyn ServerHost, dimension: &str, p: [i32; 3], state: &str) -> bool {
    if !connects(state)
        && let (Some(level), Some(s)) = (host.level(dimension), host.block_state_id(state))
    {
        return level.set_block(host, p, s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).unwrap_or(false);
    }
    host.commands().run_command(&format!("execute in {dimension} run setblock {} {} {} {state} replace", p[0], p[1], p[2]))
}

/// Gives `count` of `item`; what doesn't fit drops at the player.
pub fn give(host: &mut dyn ServerHost, uuid: u128, item: &str, count: u32) {
    let (Some(p), Some(key)) = (host.player(uuid), Identifier::parse(item).ok().and_then(|i| host.item_key(&i))) else { return };
    let mut left = count;
    while left > 0 {
        let n = left.min(64);
        left -= n;
        if let Some(s) = ItemStack::new(key, n) {
            let _ = p.give_stack(host, s);
        }
    }
}

/// Takes `take` off slot `slot`, which held `stack`.
pub fn shrink(host: &mut dyn ServerHost, uuid: u128, slot: usize, stack: ItemStack, take: u32) -> bool {
    let Some(p) = host.player(uuid) else { return false };
    p.set_inventory_slot(host, slot as u32, stack.shrink(take)).is_ok()
}

pub fn send(host: &mut dyn ServerHost, uuid: u128, text: &str) -> bool {
    let Some(p) = host.player(uuid) else { return false };
    p.send_payload(host, &PayloadId(crate::core::protocol::S2C.to_owned()), PayloadBytes(text.as_bytes().to_vec())).is_ok()
}

pub fn sound(host: &mut dyn ServerHost, dimension: &str, p: [i32; 3], sound: &str) {
    if let Some(level) = host.level(dimension) {
        let _ = level.play_sound(host, sound, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5], SoundSource::Blocks, 1.0, 0.8);
    }
}

//! `ServerSideRenderer`: glowing blocks only one player sees, for a client without the mod.
use super::net::SearchResult;
use crate::colour::hsv;
use crate::config::wii;
use crate::util::{Pos, random};
use mod_api::*;
use std::sync::Mutex;

const HIGHLIGHT: f32 = 0.7;

enum Lie {
    Display(i32),
    Glow { entity: EntityRef, team: String, member: String },
}
struct Shown {
    player: PlayerRef,
    until: i64,
    lie: Lie,
}

static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());
fn shown() -> std::sync::MutexGuard<'static, Vec<Shown>> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// `ENTITY_GLOW_COLOURS`: colour and `TeamColor` ordinal.
const GLOWS: [(u32, i32); 8] = [
    (0x55FFFF, 11),
    (0x55FF55, 10),
    (0xFFFF55, 14),
    (0xFFAA00, 6),
    (0xFF5555, 12),
    (0xFF55FF, 13),
    (0x5555FF, 9),
    (0xFFFFFF, 15),
];

/// `toClosestEntityGlowColour`.
fn closest_glow(colour: u32) -> i32 {
    let part = |c: u32, shift: u32| (c >> shift & 0xFF) as i32;
    let distance = |c: u32| [16, 8, 0].iter().map(|s| (part(colour, *s) - part(c, *s)).pow(2)).sum::<i32>();
    GLOWS.iter().min_by_key(|g| distance(g.0)).map_or(15, |g| g.1)
}

fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|v| v.to_be_bytes()).collect()
}
fn var(mut v: u32) -> Vec<u8> {
    let mut out = Vec::new();
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
    out
}

/// A `BlockDisplay`'s data: its indexes and serializers in 26.3.
fn display(h: &dyn Host, block: &str, translation: [f32; 3], colour: u32, name: Option<&Text>) -> Vec<EntityDataItem> {
    let mut data = vec![EntityDataItem::new(0, 0, vec![0x40])];
    if let Some(tag) = name.and_then(|n| h.text_to_nbt(n).ok()) {
        data.push(EntityDataItem::new(2, 6, super::net::optional_tag(&tag)));
        data.push(EntityDataItem::new(3, 8, vec![1]));
    }
    data.push(EntityDataItem::new(11, 39, floats(&translation)));
    data.push(EntityDataItem::new(12, 39, floats(&[HIGHLIGHT; 3])));
    data.push(EntityDataItem::new(22, 1, var(colour)));
    if let Some(state) = crate::native::block_state_network_id(h, block) {
        data.push(EntityDataItem::new(23, 14, var(state)));
    }
    data
}

fn spawn(h: &mut dyn ServerHost, player: PlayerRef, at: [f64; 3], data: Vec<EntityDataItem>, until: i64) {
    let Ok(kind) = Identifier::parse("minecraft:block_display") else { return };
    let mut spec = ClientEntitySpec::new(kind, at);
    spec.data = data;
    match player.spawn_client_entity(h, spec) {
        Ok(id) => shown().push(Shown { player, until, lie: Lie::Display(id) }),
        Err(e) => log::debug!("highlight not shown: {e:?}"),
    }
}

/// `sendForcedGlowPacket`.
fn glow_packet(h: &mut dyn ServerHost, player: PlayerRef, entity: EntityRef, on: bool) {
    let mut body = var(entity.id());
    let flags = u8::from(entity.is_on_fire(h) == Some(true)) | if on { 0x40 } else { 0 };
    body.extend([0, 0, flags, 0xFF]);
    send(h, player, "minecraft:set_entity_data", body);
}
fn send(h: &mut dyn ServerHost, player: PlayerRef, packet: &str, body: Vec<u8>) {
    if let Ok(id) = Identifier::parse(packet) {
        if let Err(e) = h.player_send_packet(player, ClientboundPlayPacket::new(id, body)) {
            log::debug!("{packet} not sent: {e:?}");
        }
    }
}
fn team(h: &mut dyn ServerHost, player: PlayerRef, spec: TeamPacketSpec) {
    if let Ok(body) = h.team_packet_body(spec) {
        send(h, player, "minecraft:set_player_team", body);
    }
}

fn fade_one(h: &mut dyn ServerHost, s: Shown) {
    match s.lie {
        Lie::Display(id) => _ = s.player.remove_client_entity(h, id),
        Lie::Glow { entity, team: name, member } => {
            glow_packet(h, s.player, entity, false);
            team(h, s.player, TeamPacketSpec::Leave { name: name.clone(), players: vec![member] });
            team(h, s.player, TeamPacketSpec::Remove { name });
        }
    }
}

/// `fadeServerSide`.
pub fn fade(h: &mut dyn ServerHost, player: PlayerRef) {
    let gone: Vec<_> = shown().extract_if(.., |s| s.player.uuid() == player.uuid()).collect();
    gone.into_iter().for_each(|s| fade_one(h, s));
}
pub fn left(player: u128) {
    shown().retain(|s| s.player.uuid() != player);
}
pub fn stopped() {
    shown().clear();
}

/// The overworld's time, which every level shares.
fn game_time(h: &dyn ServerHost) -> i64 {
    h.level("minecraft:overworld").and_then(|l| l.game_time(h)).unwrap_or(0)
}

/// Every server tick: the glow again, and the end of what is over.
pub fn tick(h: &mut dyn ServerHost) {
    if shown().is_empty() {
        return;
    }
    let now = game_time(h);
    let over: Vec<_> = shown().extract_if(.., |s| now >= s.until).collect();
    over.into_iter().for_each(|s| fade_one(h, s));
    let glowing: Vec<_> = shown()
        .iter()
        .filter_map(|s| match &s.lie {
            Lie::Glow { entity, .. } => Some((s.player, *entity)),
            Lie::Display(_) => None,
        })
        .collect();
    for (player, entity) in glowing {
        if entity.is_alive(h) == Some(true) {
            glow_packet(h, player, entity, true);
        }
    }
}

/// `doServersideRendering`.
pub fn show(h: &mut dyn ServerHost, player: PlayerRef, _level: LevelRef, results: &[SearchResult]) {
    static NONCE: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let now = game_time(h);
    let half = HIGHLIGHT / 2.0;
    for r in results {
        let colour = hsv(random() as f32, 1.0, 1.0);
        // `randomFadeTime`: two seconds more or less.
        let until = now + i64::from(wii().common.fadeout_time_ticks) + (80.0 * random() - 40.0) as i64;
        if let Some(id) = r.entity_id {
            let entity = EntityRef::new(player.entity().epoch(), id as u32);
            let Some(uuid) = entity.known_uuid(h) else { continue };
            let nonce = NONCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let name = format!("wii{id:08x}{nonce:04x}");
            let member = uuid::hyphenated(uuid);
            let mut parameters = TeamParameters::new();
            parameters.color = Some(closest_glow(colour));
            team(h, player, TeamPacketSpec::Create { name: name.clone(), parameters, players: vec![member.clone()] });
            glow_packet(h, player, entity, true);
            shown().push(Shown { player, until, lie: Lie::Glow { entity, team: name, member } });
            continue;
        }
        // The main block's entity stands where the name goes, one block up; the block is moved back.
        let off = if r.name.is_some() { r.offset() } else { [0.0, 1.0, 0.0] };
        let off = [off[0], off[1] - 1.0, off[2]];
        let at = [
            f64::from(r.pos[0]) + 0.5 + off[0],
            f64::from(r.pos[1]) + 1.0 + off[1],
            f64::from(r.pos[2]) + 0.5 + off[2],
        ];
        let back = [-half - off[0] as f32, -half - 0.5 - off[1] as f32, -half - off[2] as f32];
        let data = display(h, "minecraft:structure_block", back, colour, r.name.as_ref());
        spawn(h, player, at, data, until);
        for other in &r.other_positions {
            let center = |p: &Pos| p.map(|v| f64::from(v) + 0.5);
            let data = display(h, "minecraft:jigsaw", [-half; 3], colour, None);
            spawn(h, player, center(other), data, until);
        }
    }
}

pub mod uuid {
    pub fn hyphenated(v: u128) -> String {
        let s = format!("{v:032x}");
        format!("{}-{}-{}-{}-{}", &s[..8], &s[8..12], &s[12..16], &s[16..20], &s[20..])
    }
}

//! Loopback-only end-to-end checks. Run through tools/multiversion/vanilla.py.
//! This example is never linked into the client. It never receives account data.
use horizon_protocol::{
    Direction, PROTOCOL_VERSION, State,
    connection::Connection,
    ids,
    packets::{
        Empty, configuration as cfg, handshake, login,
        play::{self, Clientbound as C, Serverbound as S},
    },
    registry::{Builtin, Dynamic, ceil_log2},
};
use std::{
    error::Error,
    io::Write,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const NAME: &str = "HorizonProbe";
fn announce(message: &str) {
    println!("FIXTURE {message}");
    std::io::stdout().flush().unwrap();
}
fn seen() -> play::LastSeenUpdate {
    play::LastSeenUpdate {
        offset: 0,
        acknowledged: [0; 3],
        checksum: 1,
    }
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}
fn send(c: &mut Connection, s: S) -> Result<()> {
    c.send(&s.encode())?;
    Ok(())
}
fn connect(port: u16, protocol: i32, name: &str) -> Result<(Connection, Dynamic)> {
    let host = "127.0.0.1";
    let mut c = Connection::connect(host, port, Duration::from_secs(5))?;
    c.reader.set_read_timeout(Some(Duration::from_secs(15)))?;
    c.adapt_protocol(protocol)?;
    c.send(
        &handshake::Serverbound::Intention(handshake::Intention {
            protocol: PROTOCOL_VERSION,
            host: host.into(),
            port,
            intent: handshake::LOGIN,
        })
        .encode(),
    )?;
    c.send(
        &login::Serverbound::Hello(login::ServerHello {
            name: name.into(),
            uuid: horizon_protocol::crypto::offline_uuid(name),
        })
        .encode(),
    )?;
    loop {
        let (id, bytes) = c.recv()?;
        match login::Clientbound::decode(id, &bytes)? {
            login::Clientbound::LoginFinished(_) => {
                c.send(&login::Serverbound::LoginAcknowledged(Empty).encode())?;
                break;
            }
            login::Clientbound::Compression(p) => c.set_compression(p.threshold),
            _ => return Err("fixture did not accept the local test profile".into()),
        }
    }
    let mut regs = Dynamic::default();
    c.send(&cfg::Serverbound::ClientInformation(cfg::ClientInformation::new(4)).encode())?;
    loop {
        let (id, bytes) = c.recv()?;
        match cfg::Clientbound::decode(id, &bytes)? {
            cfg::Clientbound::RegistryData(p) => regs.add(p),
            cfg::Clientbound::SelectKnownPacks(_) => c.send(
                &cfg::Serverbound::SelectKnownPacks(cfg::SelectKnownPacks { packs: vec![] })
                    .encode(),
            )?,
            cfg::Clientbound::KeepAlive(a) => c.send(&cfg::Serverbound::KeepAlive(a).encode())?,
            cfg::Clientbound::Ping(a) => c.send(&cfg::Serverbound::Pong(a).encode())?,
            cfg::Clientbound::Disconnect(_) => return Err("configuration disconnected".into()),
            cfg::Clientbound::FinishConfiguration(_) => {
                c.send(&cfg::Serverbound::FinishConfiguration(Empty).encode())?;
                break;
            }
            _ => {}
        }
    }
    c.reader.set_read_timeout(Some(Duration::from_millis(80)))?;
    Ok((c, regs))
}

#[derive(Default, Debug)]
struct Evidence {
    login: bool,
    position: bool,
    spawn: bool,
    chunks: usize,
    solid: bool,
    keep_alive: usize,
    inventory: bool,
    pickup: bool,
    chat: bool,
    command: bool,
    moved: bool,
    entity: bool,
    hurt: bool,
    place: bool,
    dig: bool,
    chest: bool,
    transfer: bool,
    died: bool,
    respawn: bool,
    other_dimension: bool,
    returned: bool,
}
impl Evidence {
    fn update(&mut self, pos: [i32; 3], state: i32, target: [i32; 3]) {
        if pos == target {
            if !self.place && state > 0 {
                self.place = true;
            }
            if self.place && state == 0 {
                self.dig = true;
            }
        }
    }
    fn line(&mut self, s: &str) {
        if s.contains("nclr_moved") {
            self.moved = true;
        }
        if s.contains("nclr_chat_test") {
            self.chat = true;
        }
        if s.contains("commands.help.header")
            || s.contains("commands.list")
            || (s.contains(NAME) && s.contains("online"))
            || s.contains("commands.players.list")
        {
            self.command = true;
        }
    }
}
fn hit(c: &mut Connection, pos: [i32; 3], seq: i32) -> Result<()> {
    send(
        c,
        S::UseItemOn(play::UseItemOn {
            hand: 0,
            pos,
            face: 1,
            cursor: [0.5, 1., 0.5],
            inside: false,
            world_border: false,
            sequence: seq,
        }),
    )?;
    send(c, S::Punch(Empty))
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port: u16 = args.next().ok_or("port")?.parse()?;
    let protocol: i32 = args.next().ok_or("protocol")?.parse()?;
    let registry = args.next().ok_or("registries.json")?;
    let builtin = Builtin::load(std::path::Path::new(&registry))?;
    let stone = builtin
        .get("minecraft:item")
        .and_then(|m| m.id("minecraft:stone"))
        .ok_or("no stone")?;
    let pig = builtin
        .get("minecraft:entity_type")
        .and_then(|m| m.id("minecraft:pig"))
        .ok_or("no pig")?;
    match args.next().as_deref() {
        Some("--combat") => return combat(port, protocol, &builtin),
        Some("--records") => return records(port, protocol, &builtin),
        Some("--menus") => return menus(port, protocol, &builtin),
        Some(_) => return Err("unknown test mode".into()),
        None => {}
    }
    let (mut c, regs) = connect(port, protocol, NAME)?;
    let mut dim = regs.dimension(0);
    let start = Instant::now();
    let mut ev = Evidence::default();
    let mut origin: Option<[i32; 3]> = None;
    let mut point = [0.; 3];
    let mut seq = 0;
    let mut next = 0;
    let mut stage = 0;
    let mut slot = None;
    let mut target_id = None;
    let mut last_tick = Instant::now();
    let mut request_death = false;
    let mut move_requested = false;
    let mut spawn_confirmed = false;
    let mut switch_sent = false;
    let mut sent_back = false;
    let mut second_death = false;
    let mut movement_check = false;
    let mut player_id = -1;
    let lang = horizon_protocol::text::Language::from([
        ("chat.type.text".to_string(), "<%s> %s".to_string()),
        ("chat.type.announcement".to_string(), "[%s] %s".to_string()),
    ]);
    let mut last_stage = 100;
    let mut is_nether = false;
    let mut nether_tick = None;
    let mut nether_ready = false;
    let mut columns = 0;
    while start.elapsed() < Duration::from_secs(34) {
        let elapsed = start.elapsed().as_millis();
        if last_stage != stage {
            println!("stage {stage} {elapsed}ms");
            last_stage = stage;
        }
        if let Some([x, y, z]) = origin {
            if spawn_confirmed
                && (!request_death || protocol < 477)
                && last_tick.elapsed() > Duration::from_millis(48)
            {
                last_tick = Instant::now();
                if request_death {
                    send(
                        &mut c,
                        S::MovePlayerStatus(play::MovePlayerStatus { flags: 1 }),
                    )?;
                } else {
                    send(
                        &mut c,
                        S::MovePlayerPos(play::MovePlayerPos {
                            x: point[0],
                            y: point[1],
                            z: point[2],
                            flags: 1,
                        }),
                    )?;
                }
                send(&mut c, S::ClientTickEnd(Empty))?;
            }
            if stage == 1 && spawn_confirmed && elapsed >= next {
                point[0] += 0.20;
                move_requested = true;
                send(
                    &mut c,
                    S::Chat(play::Chat {
                        message: "nclr_chat_test".into(),
                        timestamp: now(),
                        salt: 0,
                        signature: None,
                        last_seen: seen(),
                    }),
                )?;
                if protocol < 766 {
                    send(
                        &mut c,
                        S::ChatCommandSigned(play::ChatCommandSigned {
                            command: if protocol < 393 {
                                "help".into()
                            } else {
                                "list".into()
                            },
                            timestamp: now(),
                            salt: 0,
                            arguments: vec![],
                            last_seen: seen(),
                        }),
                    )?;
                } else {
                    send(
                        &mut c,
                        S::ChatCommand(play::ChatCommand {
                            command: "list".into(),
                        }),
                    )?;
                }
                stage = 2;
                next = elapsed + 350;
            }
            if stage == 2 && elapsed >= next && !movement_check {
                announce("move");
                movement_check = true;
                next = elapsed + 250;
            }
            if stage == 2
                && elapsed >= next
                && let Some(hotbar) = slot
            {
                send(
                    &mut c,
                    S::SetCarriedItem(play::SetCarriedItem { slot: hotbar }),
                )?;
                seq += 1;
                hit(&mut c, [x + 2, y - 1, z], seq)?;
                stage = 3;
                next = elapsed + 400;
            }
            if stage == 3 && elapsed >= next {
                seq += 1;
                send(
                    &mut c,
                    S::PlayerAction(play::PlayerAction {
                        action: 0,
                        pos: [x + 2, y, z],
                        direction: 1,
                        sequence: seq,
                    }),
                )?;
                send(&mut c, S::Punch(Empty))?;
                stage = 4;
                next = elapsed + 350;
            }
            if stage == 4 && elapsed >= next {
                if let Some(id) = target_id {
                    attack(&mut c, protocol, id)?;
                }
                stage = 5;
                next = elapsed + 300;
            }
            if matches!(stage, 5 | 7) && elapsed >= next {
                seq += 1;
                hit(&mut c, [x, y, z + 2], seq)?;
                stage += 1;
            }
            if stage == 9 && elapsed >= next {
                request_death = true;
                announce("death");
                stage = 10;
            }
            if stage == 10 && ev.died {
                send(&mut c, S::ClientCommand(play::ClientCommand { action: 0 }))?;
                stage = 11;
            }
            if stage == 11 && ev.respawn && elapsed >= next && !switch_sent {
                announce("nether");
                switch_sent = true;
                stage = 12;
            }
            if stage == 12
                && ev.other_dimension
                && is_nether
                && columns > 0
                && elapsed >= next
                && !sent_back
                && (protocol >= 477 || nether_ready)
            {
                announce("overworld");
                sent_back = true;
                stage = 13;
            }
            if stage == 13 && second_death {
                send(&mut c, S::ClientCommand(play::ClientCommand { action: 0 }))?;
                stage = 14;
            }
        }
        if ev.returned && ev.keep_alive > 0 && columns > 0 && elapsed > 4500 {
            break;
        }
        let (id, bytes) = match c.recv() {
            Ok(a) => a,
            Err(e) if e.is_timed_out() => continue,
            Err(e) => {
                eprintln!("connection ended in stage {stage} {ev:?}");
                return Err(e.into());
            }
        };
        let name = ids::name(State::Play, Direction::Clientbound, id).unwrap_or("?");
        let decoded = C::decode(id, &bytes)
            .map_err(|e| format!("decode {id} {name} in stage {stage}: {e}"))?;
        match decoded {
            C::Login(a) => {
                ev.login = true;
                player_id = a.player_id;
                dim = regs.dimension(a.spawn.dimension_type);
                send(&mut c, S::PlayerLoaded(Empty))?;
            }
            C::SetDefaultSpawnPosition(_) => ev.spawn = true,
            C::PlayerPosition(a) => {
                ev.position = true;
                let [x, y, z] = std::array::from_fn(|i| {
                    if a.relatives & (1 << i) != 0 {
                        point[i] + a.position[i]
                    } else {
                        a.position[i]
                    }
                });
                send(
                    &mut c,
                    S::AcceptTeleportation(play::AcceptTeleportation {
                        id: a.teleport,
                        x,
                        y,
                        z,
                        yaw: a.yaw,
                        pitch: a.pitch,
                    }),
                )?;
                send(&mut c, S::ClientTickEnd(Empty))?;
                println!("position {x:.2} {y:.2} {z:.2}");
                if let Some([ox, _, _]) = origin
                    && protocol < 393
                    && stage == 2
                    && movement_check
                    && (x - (ox as f64 + 0.7)).abs() < 0.01
                {
                    ev.moved = true;
                }
                point = [x, y, z];
                if origin.is_none() {
                    let (x, z) = (x.floor() as i32, z.floor() as i32);
                    let y = y.round() as i32 + 4;
                    origin = Some([x, y, z]);
                    announce(&format!("setup {x} {y} {z}"));
                    stage = 1;
                    next = elapsed + 1100;
                } else if (y - origin.unwrap()[1] as f64).abs() < 0.01 && stage == 1 {
                    spawn_confirmed = true;
                }
            }
            // Old releases return via a second death. World generation may
            // stall a tick, so measure portal immunity in server ticks.
            C::SetTime(t) if is_nether && columns > 0 => {
                let first = *nether_tick.get_or_insert(t.game_time);
                nether_ready = t.game_time.saturating_sub(first) >= 60;
            }
            C::KeepAlive(a) => {
                ev.keep_alive += 1;
                send(&mut c, S::KeepAlive(a))?;
            }
            C::Ping(a) => send(&mut c, S::Pong(a))?,
            C::ChunkBatchFinished(_) => send(
                &mut c,
                S::ChunkBatchReceived(play::ChunkBatchReceived {
                    chunks_per_tick: 32.,
                }),
            )?,
            C::LevelChunkWithLight(a) => {
                let sections = a.chunk.sections(
                    dim.sections(),
                    16,
                    ceil_log2(regs.len("minecraft:worldgen/biome")),
                )?;
                ev.solid |= sections.iter().any(|s| s.states.get(0) > 0);
                ev.chunks += 1;
                columns += 1;
            }
            C::Respawn(a) => {
                dim = regs.dimension(a.spawn.dimension_type);
                println!("respawn {}", a.spawn.dimension);
                columns = 0;
                is_nether = a.spawn.dimension == "minecraft:the_nether";
                if is_nether {
                    ev.other_dimension = true;
                } else if ev.other_dimension {
                    ev.returned = true;
                } else if ev.died {
                    ev.respawn = true;
                }
                next = elapsed + 950;
                send(&mut c, S::PlayerLoaded(Empty))?;
            }
            C::SetHealth(a) => {
                println!("health {}", a.health);
                if a.health <= 0. {
                    ev.died = true;
                    if sent_back {
                        second_death = true;
                    }
                }
            }
            C::PlayerCombatKill(_) => {
                ev.died = true;
                if sent_back {
                    second_death = true;
                }
            }
            C::SystemChat(a) => {
                let s = horizon_protocol::text::plain(&a.content, &lang);
                ev.line(&s);
                if !ev.command && format!("{:?}", a.content).contains("commands.list") {
                    ev.command = true;
                }
                println!("system {}", s.chars().take(90).collect::<String>());
            }
            C::PlayerChat(a) => ev.line(&a.content),
            C::DisguisedChat(a) => ev.line(&horizon_protocol::text::plain(
                &a.message,
                &Default::default(),
            )),
            C::AddEntity(a)
                if a.kind == pig
                    && origin.is_some_and(|[x, y, z]| {
                        (a.position[1] - y as f64).abs() < 1.
                            && (a.position[0] - x as f64 + 0.5).abs() < 0.2
                            && (a.position[2] - z as f64 - 0.5).abs() < 0.2
                    }) =>
            {
                println!("pig {} {:?}", a.id, a.position);
                ev.entity = true;
                target_id = Some(a.id);
            }
            C::EntityEvent(a) => {
                println!("entity event {} {}", a.id, a.event);
                if Some(a.id) == target_id && a.event == 2 {
                    ev.hurt = true;
                }
            }
            C::HurtAnimation(a) if Some(a.id) == target_id => ev.hurt = true,
            C::DamageEvent(a) if Some(a.id) == target_id => ev.hurt = true,
            C::BlockUpdate(a) => {
                if let Some([x, y, z]) = origin
                    && stage >= 3
                {
                    ev.update(a.pos, a.state, [x + 2, y, z]);
                }
            }
            C::SectionBlocksUpdate(a) => {
                if let Some([x, y, z]) = origin
                    && stage >= 3
                {
                    let [sx, sy, sz] = a.section;
                    for value in a.changes {
                        let v = value as i32;
                        let pos = [
                            sx * 16 + (v >> 8 & 15),
                            sy * 16 + (v & 15),
                            sz * 16 + (v >> 4 & 15),
                        ];
                        ev.update(pos, v >> 12, [x + 2, y, z]);
                    }
                }
            }
            C::TakeItemEntity(a) if a.player == player_id => {
                ev.pickup = true;
                println!("pickup {}", a.amount);
            }
            C::ContainerSetSlot(a) if a.container == 0 && (36..45).contains(&a.slot) => {
                if a.item.is_some_and(|i| i.item == stone) {
                    ev.inventory = true;
                    slot = Some(a.slot - 36);
                }
            }
            C::SetPlayerInventory(a) if (0..9).contains(&a.slot) => {
                if a.item.is_some_and(|i| i.item == stone) {
                    ev.inventory = true;
                    slot = Some(a.slot as i16);
                }
            }
            C::ContainerSetContent(a) => {
                if a.container == 0 {
                    if let Some(index) = a.items.iter().enumerate().find_map(|(i, s)| {
                        ((36..45).contains(&i) && s.as_ref().is_some_and(|s| s.item == stone))
                            .then_some(i)
                    }) {
                        slot = Some(index as i16 - 36);
                        ev.inventory = true;
                    }
                } else if matches!(stage, 6 | 8) {
                    let chest = a.items.len().saturating_sub(36);
                    ev.chest = chest == 27;
                    if stage == 6 {
                        if let Some(index) =
                            a.items.iter().enumerate().skip(chest).find_map(|(i, s)| {
                                s.as_ref().filter(|s| s.item == stone).map(|_| i)
                            })
                        {
                            send(
                                &mut c,
                                S::ContainerClick(play::ContainerClick {
                                    container: a.container,
                                    state: a.state,
                                    slot: index as i16,
                                    button: 0,
                                    input: 1,
                                    changed: vec![],
                                    carried: None,
                                }),
                            )?;
                        }
                    } else {
                        ev.transfer = a.items[..chest].iter().flatten().any(|s| s.item == stone);
                    }
                    send(
                        &mut c,
                        S::ContainerClose(play::ContainerClose {
                            container: a.container,
                        }),
                    )?;
                    stage += 1;
                    next = elapsed + 450;
                }
            }
            C::Disconnect(_) => return Err(format!("server rejected stage {stage} {ev:?}").into()),
            _ => {}
        }
    }
    println!(
        "RESULT {protocol} {stage} {}ms {ev:?}",
        start.elapsed().as_millis()
    );
    if !(ev.login
        && ev.position
        && ev.spawn
        && ev.solid
        && ev.chunks > 0
        && ev.keep_alive > 0
        && ev.inventory
        && ev.chat
        && ev.command
        && ev.pickup
        && ev.moved
        && move_requested
        && ev.entity
        && ev.hurt
        && ev.place
        && ev.dig
        && ev.chest
        && ev.transfer
        && ev.died
        && ev.respawn
        && ev.other_dimension
        && ev.returned
        && columns > 0)
    {
        return Err("incomplete gameplay checks".into());
    }
    Ok(())
}

fn attack(c: &mut Connection, protocol: i32, id: i32) -> Result<()> {
    let swing_first =
        horizon_protocol::adapter::pre_config::CombatMode::for_protocol(protocol).swing_first();
    if swing_first {
        send(c, S::Punch(Empty))?;
    }
    send(c, S::Attack(play::Attack { id }))?;
    if !swing_first {
        send(c, S::Punch(Empty))?;
    }
    Ok(())
}

// Independent targets isolate attack charge from a single target's immunity
// window. Only health received by the two other local connections counts.
struct Participant {
    c: Connection,
    id: Option<i32>,
    pos: Option<[f64; 3]>,
    health: f32,
    sword: Option<i16>,
    shield: Option<i16>,
    offhand: bool,
    columns: usize,
    last_tick: Instant,
}

impl Participant {
    fn observe_slot(&mut self, slot: i16, item: Option<i32>, ids: [i32; 2]) {
        if (36..45).contains(&slot)
            && let Some(item) = item
        {
            if ids[0] == item {
                self.sword = Some(slot - 36);
            }
            if ids[1] == item {
                self.shield = Some(slot - 36);
            }
        }
        if slot == 45 {
            self.offhand = item == Some(ids[1]);
        }
    }
    fn enter(port: u16, p: i32, name: &str) -> Result<Self> {
        let (c, _) = connect(port, p, name)?;
        c.reader.set_read_timeout(Some(Duration::from_millis(4)))?;
        Ok(Self {
            c,
            id: None,
            pos: None,
            health: 0.,
            sword: None,
            shield: None,
            offhand: false,
            columns: 0,
            last_tick: Instant::now(),
        })
    }
    fn tick(&mut self, ids: [i32; 2], mut observe: impl FnMut(&C)) -> Result<()> {
        if self.pos.is_some() && self.last_tick.elapsed() >= Duration::from_millis(50) {
            self.last_tick = Instant::now();
            send(
                &mut self.c,
                S::MovePlayerStatus(play::MovePlayerStatus { flags: 1 }),
            )?;
            send(&mut self.c, S::ClientTickEnd(Empty))?;
        }
        for _ in 0..96 {
            let (id, bytes) = match self.c.recv() {
                Ok(pair) => pair,
                Err(e) if e.is_timed_out() => break,
                Err(e) => return Err(e.into()),
            };
            let packet = C::decode(id, &bytes)?;
            observe(&packet);
            match packet {
                C::Login(a) => {
                    self.id = Some(a.player_id);
                    send(&mut self.c, S::PlayerLoaded(Empty))?;
                }
                C::PlayerPosition(a) => {
                    let [x, y, z] = std::array::from_fn(|i| {
                        if a.relatives & (1 << i) != 0 {
                            self.pos.unwrap_or_default()[i] + a.position[i]
                        } else {
                            a.position[i]
                        }
                    });
                    self.pos = Some([x, y, z]);
                    send(
                        &mut self.c,
                        S::AcceptTeleportation(play::AcceptTeleportation {
                            id: a.teleport,
                            x,
                            y,
                            z,
                            yaw: a.yaw,
                            pitch: a.pitch,
                        }),
                    )?;
                }
                C::KeepAlive(k) => send(&mut self.c, S::KeepAlive(k))?,
                C::Ping(a) => send(&mut self.c, S::Pong(a))?,
                C::ChunkBatchFinished(_) => send(
                    &mut self.c,
                    S::ChunkBatchReceived(play::ChunkBatchReceived {
                        chunks_per_tick: 32.0,
                    }),
                )?,
                C::LevelChunkWithLight(_) => self.columns += 1,
                C::ContainerSetSlot(a) if a.container == 0 => {
                    self.observe_slot(a.slot, a.item.map(|s| s.item), ids)
                }
                C::SetPlayerInventory(a) => {
                    let slot = match a.slot {
                        0..=8 => a.slot as i16 + 36,
                        40 => 45,
                        _ => -1,
                    };
                    self.observe_slot(slot, a.item.map(|s| s.item), ids);
                }
                C::ContainerSetContent(a) if a.container == 0 => {
                    for (i, item) in a.items.into_iter().enumerate() {
                        self.observe_slot(i as i16, item.map(|s| s.item), ids);
                    }
                }
                C::SetHealth(a) => {
                    self.health = a.health;
                    println!("health {:?} {}", self.id, a.health);
                }
                C::Disconnect(_) => {
                    return Err("fixture disconnected a combat test participant".into());
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn aim(&mut self, yaw: f32) -> Result<()> {
        send(
            &mut self.c,
            S::MovePlayerRot(play::MovePlayerRot {
                yaw,
                pitch: 0.0,
                flags: 1,
            }),
        )
    }
    fn action(&mut self, action: i32) -> Result<()> {
        send(
            &mut self.c,
            S::PlayerAction(play::PlayerAction {
                action,
                pos: [0; 3],
                direction: 0,
                sequence: 0,
            }),
        )
    }
    fn defend(&mut self, hand: i32) -> Result<()> {
        self.aim(0.)?;
        send(
            &mut self.c,
            S::UseItem(play::UseItem {
                hand,
                sequence: hand + 1,
                yaw: 0.,
                pitch: 0.,
            }),
        )
    }
}

fn combat(port: u16, p: i32, builtin: &Builtin) -> Result<()> {
    let items = builtin.get("minecraft:item").ok_or("no item registry")?;
    let ids = [
        items.id("minecraft:wooden_sword").ok_or("no sword")?,
        items.id("minecraft:shield").ok_or("no shield")?,
    ];
    let classic = horizon_protocol::adapter::pre_config::CombatMode::for_protocol(p).swing_first();
    let mut players = Vec::new();
    for name in [NAME, "NclrTarget", "NclrGuard"] {
        players.push(Participant::enter(port, p, name)?);
    }
    let mut stage = 0;
    let begin = Instant::now();
    let mut target = 0;
    let mut next = 0;
    let mut full = 0.0;
    let mut rapid = 0.0;
    let mut guarded = 0.0;
    let mut recovered = 0.0;
    let mut baseline = 0.0;
    let mut shielded = None;
    let mut first_hit = 0;
    let mut separation = 0;
    while begin.elapsed() < Duration::from_secs(36) {
        for f in &mut players {
            f.tick(ids, |_| {})?;
        }
        let ms = begin.elapsed().as_millis();
        if ms < next {
            continue;
        }
        let [a, b, c] = players.as_mut_slice() else {
            unreachable!()
        };
        match stage {
            0 => {
                if [a.id, b.id, c.id].iter().any(Option::is_none)
                    || a.columns == 0
                    || b.columns == 0
                    || c.columns == 0
                {
                    continue;
                }
                let Some([x, y, z]) = a.pos else { continue };
                target = y.round() as i32 + 4;
                announce(&format!(
                    "arena {} {target} {}",
                    x.floor() as i32,
                    z.floor() as i32
                ));
                next = ms + 1300;
            }
            1 => {
                if [a.pos, b.pos, c.pos]
                    .iter()
                    .any(|v| v.is_none_or(|v| (v[1] - f64::from(target)).abs() > 0.02))
                {
                    continue;
                }
                let (Some(sword), Some(defender)) = (a.sword, c.sword) else {
                    continue;
                };
                send(
                    &mut a.c,
                    S::SetCarriedItem(play::SetCarriedItem { slot: sword }),
                )?;
                send(
                    &mut c.c,
                    S::SetCarriedItem(play::SetCarriedItem { slot: defender }),
                )?;
                a.aim(0.)?;
                next = ms + 3000;
            }
            2 => {
                if b.health != 20. || c.health != 20. {
                    return Err("fixture started injured".into());
                }
                attack(&mut a.c, p, b.id.unwrap())?;
                first_hit = ms;
                next = ms + 85;
            }
            3 => {
                separation = ms - first_hit;
                a.aim(180.)?;
                attack(&mut a.c, p, c.id.unwrap())?;
                next = ms + 1150;
            }
            4 => {
                full = 20. - b.health;
                rapid = 20. - c.health;
                baseline = c.health;
                c.defend(0)?;
                next = ms + 510;
            }
            5 => {
                attack(&mut a.c, p, c.id.unwrap())?;
                next = ms + 390;
            }
            6 => {
                guarded = baseline - c.health;
                c.action(6)?;
                baseline = c.health;
                next = ms + 800;
            }
            7 => {
                attack(&mut a.c, p, c.id.unwrap())?;
                next = ms + 500;
            }
            8 => {
                recovered = baseline - c.health;
                if classic {
                    break;
                }
                announce("shield");
                next = ms + 510;
            }
            9 => {
                let Some(slot) = c.shield else {
                    continue;
                };
                send(&mut c.c, S::SetCarriedItem(play::SetCarriedItem { slot }))?;
                c.action(7)?;
                next = ms + 310;
            }
            10 => {
                if !c.offhand {
                    continue;
                }
                c.defend(1)?;
                baseline = c.health;
                next = ms + 520;
            }
            11 => {
                attack(&mut a.c, p, c.id.unwrap())?;
                next = ms + 510;
            }
            12 => {
                shielded = Some(baseline - c.health);
                c.action(6)?;
                break;
            }
            _ => unreachable!(),
        }
        stage += 1;
        println!("combat stage {stage} {ms}ms");
    }
    println!(
        "COMBAT {p} stage={stage} separation_ms={separation} full={full} rapid={rapid} sword_guard={guarded} released={recovered} shield={shielded:?}"
    );
    let equal = |x: f32, y: f32| (x - y).abs() < 0.05;
    // A raised shield still lets 33% of the melee damage through in
    // 1.9–1.10. The 1.11 server changed this to full protection.
    let shield_damage = if p < 315 { full * 0.33 } else { 0.0 };
    if !equal(full, if classic { 5.0 } else { 4.0 })
        || rapid <= 0.
        || !equal(recovered, full)
        || separation > 250
        || (classic && (!equal(full, rapid) || !equal(guarded, 3.0)))
        || (!classic
            && (rapid >= full
                || !equal(guarded, full)
                || shielded.is_none_or(|d| !equal(d, shield_damage))))
    {
        return Err("server did not confirm expected combat mechanics".into());
    }
    Ok(())
}

// Sign a writable book and wait for the server's replacement item, then
// interact with a real villager and check its window and nonempty offers.
fn menus(port: u16, p: i32, builtin: &Builtin) -> Result<()> {
    let items = builtin.get("minecraft:item").ok_or("no items")?;
    let blank = items
        .id("minecraft:writable_book")
        .ok_or("no writable book")?;
    let signed = items
        .id("minecraft:written_book")
        .ok_or("no written book")?;
    let trader = builtin
        .get("minecraft:entity_type")
        .and_then(|m| m.id("minecraft:villager"))
        .ok_or("no villager")?;
    let mut a = Participant::enter(port, p, NAME)?;
    let mut stage = 0;
    let begin = Instant::now();
    let mut wait = 0;
    let mut entity = None;
    let mut menu = None;
    let mut offers = None;
    let mut slot = None;
    let mut written = false;
    while begin.elapsed() < Duration::from_secs(32) {
        a.tick([-1, -1], |packet| {
            let mut observe = |i: i16, id: i32| {
                if (36..45).contains(&i) {
                    if id == blank {
                        slot = Some(i - 36);
                    }
                    if id == signed {
                        written = true;
                    }
                }
            };
            match packet {
                C::AddEntity(v) if v.kind == trader && stage >= 3 => {
                    println!("merchant id={} at {:?}", v.id, v.position);
                    entity = Some(v.id);
                }
                C::OpenScreen(v) => menu = Some(v.container),
                C::MerchantOffers(v) => offers = Some((v.container, v.offers.len())),
                C::SetPlayerInventory(v) if let Some(s) = &v.item => {
                    observe(v.slot as i16 + 36, s.item)
                }
                C::ContainerSetSlot(v)
                    if v.container == 0
                        && let Some(s) = &v.item =>
                {
                    observe(v.slot, s.item)
                }
                C::ContainerSetContent(v) if v.container == 0 => {
                    for (i, s) in v.items.iter().enumerate() {
                        if let Some(stack) = s {
                            observe(i as i16, stack.item);
                        }
                    }
                }
                _ => {}
            }
        })?;
        let ms = begin.elapsed().as_millis();
        if ms < wait {
            continue;
        }
        match stage {
            0 if a.columns > 0 && a.pos.is_some() => {
                let [x, y, z] = a.pos.unwrap();
                announce(&format!(
                    "book {} {} {}",
                    x.floor() as i32,
                    y.round() as i32 + 4,
                    z.floor() as i32
                ));
                stage = 1;
                wait = ms + 700;
            }
            1 if let Some(slot) = slot => {
                send(&mut a.c, S::SetCarriedItem(play::SetCarriedItem { slot }))?;
                send(
                    &mut a.c,
                    S::EditBook(play::EditBook {
                        slot: i32::from(slot),
                        pages: vec!["NCLR".into(), "第二页".into()],
                        title: Some("Local".into()),
                    }),
                )?;
                stage = 2;
            }
            2 if written => {
                let [x, y, z] = a.pos.unwrap();
                send(
                    &mut a.c,
                    S::MovePlayerPos(play::MovePlayerPos { x, y, z, flags: 1 }),
                )?;
                announce("merchant");
                stage = 3;
                wait = ms + 180;
            }
            3 if let Some(id) = entity => {
                println!("interact id={id} from {:?}", a.pos);
                send(
                    &mut a.c,
                    S::Interact(play::Interact {
                        id,
                        hand: 0,
                        location: [0., 1., 0.],
                        secondary: false,
                    }),
                )?;
                wait = ms + 350;
                stage = 4;
            }
            4 if let Some((window, count)) = offers => {
                if menu != Some(window) || count == 0 {
                    return Err("missing merchant menu or offers".into());
                }
                send(&mut a.c, S::SelectTrade(play::SelectTrade { item: 0 }))?;
                wait = ms + 400;
                stage = 5;
            }
            5 => {
                send(
                    &mut a.c,
                    S::ContainerClose(play::ContainerClose {
                        container: menu.unwrap(),
                    }),
                )?;
                println!(
                    "MENUS protocol={p} book={written} offers={}",
                    offers.unwrap().1
                );
                return Ok(());
            }
            _ => {}
        }
    }
    Err(format!("timeout stage={stage} book_slot={slot:?} written={written} villager={entity:?} window={menu:?} offers={offers:?}").into())
}

/// Use an actual empty map, require a color update, and ask the server for
/// statistics. Receiving an item stack alone cannot satisfy either condition.
fn records(port: u16, p: i32, builtin: &Builtin) -> Result<()> {
    let items = builtin.get("minecraft:item").ok_or("no item registry")?;
    let blank = items.id("minecraft:map").ok_or("no empty map")?;
    let filled = items.id("minecraft:filled_map").ok_or("no filled map")?;
    let mut a = Participant::enter(port, p, NAME)?;
    let start = Instant::now();
    let mut stage = 0;
    let mut slot = None;
    let mut item = false;
    let mut colors = 0;
    let mut stats = None;
    let mut markers = false;
    let mut next = 0;
    while start.elapsed() < Duration::from_secs(25) {
        a.tick([-1, -1], |packet| {
            let mut observe = |i: i16, id: i32| {
                if (36..45).contains(&i) {
                    if id == blank {
                        slot = Some(i - 36);
                    }
                    if id == filled {
                        item = true;
                    }
                }
            };
            match packet {
                C::AwardStats(v) => stats = Some(v.stats.len()),
                C::MapItemData(v) => {
                    if let Some(patch) = &v.patch {
                        assert_eq!(patch.colors.len(), (patch.width * patch.height) as usize);
                        colors += patch.colors.len();
                    }
                    markers |= v.decorations.as_ref().is_some_and(|m| !m.is_empty());
                }
                C::SetPlayerInventory(v) if let Some(s) = &v.item => {
                    observe(v.slot as i16 + 36, s.item)
                }
                C::ContainerSetSlot(v)
                    if v.container == 0
                        && let Some(s) = &v.item =>
                {
                    observe(v.slot, s.item)
                }
                C::ContainerSetContent(v) if v.container == 0 => {
                    for (i, s) in v.items.iter().enumerate() {
                        if let Some(stack) = s {
                            observe(i as i16, stack.item);
                        }
                    }
                }
                _ => {}
            }
        })?;
        let ms = start.elapsed().as_millis();
        if ms < next {
            continue;
        }
        match stage {
            0 if a.columns > 0 && a.pos.is_some() => {
                announce("map");
                stage = 1;
                next = ms + 350;
            }
            1 if let Some(slot) = slot => {
                send(&mut a.c, S::SetCarriedItem(play::SetCarriedItem { slot }))?;
                send(
                    &mut a.c,
                    S::UseItem(play::UseItem {
                        hand: 0,
                        sequence: 1,
                        yaw: 0.,
                        pitch: 0.,
                    }),
                )?;
                stage = 2;
                next = ms + 1000;
            }
            2 => {
                send(
                    &mut a.c,
                    S::ClientCommand(play::ClientCommand { action: 1 }),
                )?;
                stage = 3;
            }
            3 if colors > 0 && item && stats.is_some() => {
                println!(
                    "RECORDS protocol={p} filled_map={item} colors={colors} markers={markers} stats={}",
                    stats.unwrap()
                );
                return Ok(());
            }
            _ => {}
        }
    }
    Err(format!("records stage={stage} slot={slot:?} item={item} colors={colors} markers={markers} stats={stats:?}").into())
}

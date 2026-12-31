use super::*;
use crate::{
    adapter::{
        Session,
        pre_config::terrain::{PendingTerrain, in_storage_range},
    },
    ids::configuration::clientbound as cfg,
    packets::play::{self, Clientbound as C},
};
use std::{collections::BTreeSet, time::Instant};

const DEST: (i32, i32) = (40, -20);

fn ring() -> Vec<(i32, i32)> {
    (39..=41)
        .flat_map(|x| (-21..=-19).map(move |z| (x, z)))
        .filter(|&column| column != DEST)
        .collect()
}

// The session and the production holding area are real. This small cache only
// models where the engine would put the packets the holder returns.
struct Cache {
    s: Session,
    center: (i32, i32),
    radius: i32,
    cols: BTreeSet<(i32, i32)>,
    pending: PendingTerrain,
    now: Instant,
    player: (f64, f64),
    teleport: i32,
    materialized: usize,
    early: usize,
    rejected: Vec<(i32, i32)>,
    queued: usize,
    applied: Vec<&'static str>,
    section_changes: usize,
    light_updates: usize,
}

impl Cache {
    fn join(p: i32) -> Self {
        let s = configuring(p);
        let id = number(profile(p).unwrap().incoming, "login").unwrap();
        let packets = receive(&s, id, join_game(p, 384, 0));
        let radius = packets
            .iter()
            .find_map(|(id, data)| {
                if *id != crate::ids::play::clientbound::LOGIN {
                    return None;
                }
                match C::decode(*id, data).ok()? {
                    C::Login(login) => Some(login.chunk_radius),
                    _ => None,
                }
            })
            .unwrap();
        finish_join(&s, packets);
        assert_eq!(radius, 10);
        Self {
            s,
            center: (0, 0),
            radius,
            cols: BTreeSet::new(),
            pending: PendingTerrain::default(),
            now: Instant::now(),
            player: (0.5, 0.5),
            teleport: 1,
            materialized: 0,
            early: 0,
            rejected: Vec::new(),
            queued: 0,
            applied: Vec::new(),
            section_changes: 0,
            light_updates: 0,
        }
    }

    fn process(&mut self, packet: C) {
        match packet {
            C::SetChunkCacheCenter(center) => self.recenter((center.x, center.z)),
            C::PlayerPosition(position) => {
                use play::relative;
                let pick = |flag: i32, base: f64, value: f64| {
                    if position.relatives & flag != 0 {
                        base + value
                    } else {
                        value
                    }
                };
                let x = pick(relative::X, self.player.0, position.position[0]);
                let z = pick(relative::Z, self.player.1, position.position[2]);
                self.player = (x, z);
                self.recenter(((x.floor() as i32) >> 4, (z.floor() as i32) >> 4));
            }
            C::LevelChunkWithLight(chunk) => {
                let sections = chunk.chunk.sections(16, 16, 7).unwrap();
                let floor = &sections[3];
                assert_eq!(floor.non_empty, 256);
                assert!((3840..4096).all(|i| floor.states.get(i) != 0));
                assert_eq!(floor.states.get(0), 0);
                let pos = (chunk.x, chunk.z);
                if in_storage_range(self.radius, self.center, pos.0, pos.1) {
                    self.pending.forget(pos);
                    self.install(pos);
                } else if self.s.wire_protocol() < 477 {
                    self.pending.defer(&chunk, self.now);
                    self.early += 1;
                } else {
                    self.rejected.push(pos);
                }
            }
            C::ForgetLevelChunk(chunk) => {
                let pos = (chunk.pos[0], chunk.pos[1]);
                self.pending.forget(pos);
                self.cols.remove(&pos);
            }
            C::Respawn(_) => {
                self.pending = Default::default();
                self.cols.clear();
                self.center = (0, 0);
                self.player = (0.5, 0.5);
            }
            C::ChangeDifficulty(_) => {}
            edit @ (C::BlockUpdate(_)
            | C::SectionBlocksUpdate(_)
            | C::LightUpdate(_)
            | C::BlockEntityData(_)) => {
                if self.s.wire_protocol() < 477 && self.pending.defer_update(&edit, self.now) {
                    self.queued += 1;
                } else {
                    self.apply_edit(edit);
                }
            }
            other => panic!("unexpected packet {other:?}"),
        }
    }

    fn install(&mut self, pos: (i32, i32)) {
        self.cols.insert(pos);
        self.materialized += 1;
    }

    fn apply_edit(&mut self, edit: C) {
        let kind = match edit {
            C::BlockUpdate(_) => "block_update",
            C::SectionBlocksUpdate(update) => {
                self.section_changes += update.changes.len();
                "section_update"
            }
            C::LightUpdate(_) => {
                self.light_updates += 1;
                "light_update"
            }
            C::BlockEntityData(_) => "block_entity",
            _ => unreachable!(),
        };
        self.applied.push(kind);
    }

    fn recenter(&mut self, center: (i32, i32)) {
        self.center = center;
        self.cols
            .retain(|&(x, z)| in_storage_range(self.radius, center, x, z));
        self.restore();
    }

    fn restore(&mut self) {
        // The engine limits a burst to nine columns per tick.
        for _ in 0..9 {
            let Some((full, edits)) = self.pending.take_ready(self.center, self.radius, self.now)
            else {
                break;
            };
            let pos = (full.x, full.z);
            if in_storage_range(self.radius, self.center, pos.0, pos.1) {
                self.install(pos);
                for edit in edits {
                    self.apply_edit(edit);
                }
            }
        }
    }

    fn emit(&mut self, name: &str, w: Writer) {
        let p = self.s.wire_protocol();
        let id = number(profile(p).unwrap().incoming, name)
            .unwrap_or_else(|| panic!("{name} is not an incoming packet of protocol {p}"));
        for (id, data) in receive(&self.s, id, w.data) {
            self.process(C::decode(id, &data).unwrap());
        }
    }

    fn position(&mut self, x: f64, y: f64, z: f64, flags: u8) {
        let p = self.s.wire_protocol();
        let mut w = Writer::new();
        w.f64(x);
        w.f64(y);
        w.f64(z);
        w.f32(0.0);
        w.f32(0.0);
        w.u8(flags);
        if p >= 107 {
            w.varint(self.teleport);
            self.teleport += 1;
        }
        self.emit("position", w);
    }

    fn teleport(&mut self, (x, z): (i32, i32)) {
        self.position(x as f64 * 16.0 + 0.5, 64.0, z as f64 * 16.0 + 0.5, 0);
        assert_eq!(self.center, (x, z));
    }

    fn teleport_relative(&mut self, (dx, dz): (i32, i32)) {
        use play::relative;
        self.position(
            dx as f64 * 16.0,
            64.0,
            dz as f64 * 16.0,
            (relative::X | relative::Z) as u8,
        );
        assert_eq!(
            self.center,
            (
                self.player.0.floor() as i32 >> 4,
                self.player.1.floor() as i32 >> 4,
            )
        );
    }

    fn terrain(&mut self, columns: &[(i32, i32)], bulk: bool) {
        if bulk {
            self.ground_bulk_47(columns);
        } else {
            for &(x, z) in columns {
                self.old_terrain(x, z);
            }
        }
    }

    fn ground_data_47() -> Vec<u8> {
        let mut data = vec![0u8; 8192];
        for i in 3840..4096 {
            data[2 * i] = 16;
        }
        data.extend([0; 2048]);
        data.extend([255; 2048]);
        data.extend([1; 256]);
        data
    }

    fn ground_bulk_47(&mut self, columns: &[(i32, i32)]) {
        assert_eq!(self.s.wire_protocol(), 47);
        let data = Self::ground_data_47();
        let mut w = Writer::new();
        w.bool(true);
        w.varint(columns.len() as i32);
        for &(x, z) in columns {
            w.i32(x);
            w.i32(z);
            w.u16(8);
        }
        for _ in columns {
            w.bytes(&data);
        }
        self.emit("map_chunk_bulk", w);
    }

    fn old_terrain(&mut self, x: i32, z: i32) {
        use std::io::Write;
        let p = self.s.wire_protocol();
        if p == 47 {
            let data = Self::ground_data_47();
            let mut w = Writer::new();
            w.i32(x);
            w.i32(z);
            w.bool(true);
            w.u16(8);
            w.byte_array(&data);
            self.emit("map_chunk", w);
            return;
        }
        let mut w = Writer::new();
        w.i32(x);
        w.i32(z);
        w.bool(true);
        let mut data = Writer::new();
        if p < 47 {
            w.u16(8);
            w.u16(0);
            data.bytes(&[0; 3840]);
            data.bytes(&[1; 256]);
            data.bytes(&[0; 2048]);
        } else {
            w.varint(8);
            data.u8(4);
            data.varint(2);
            data.varint(0);
            data.varint(if p < 393 { 16 } else { 1 });
            let mut bits = [0i64; 256];
            bits[240..].fill(0x1111111111111111);
            data.long_array(&bits);
        }
        data.bytes(&[0; 2048]);
        data.bytes(&[255; 2048]);
        for _ in 0..256 {
            if p < 393 {
                data.u8(1);
            } else {
                data.i32(1);
            }
        }
        if p < 47 {
            let mut def =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            def.write_all(&data.data).unwrap();
            let zip = def.finish().unwrap();
            w.i32(zip.len() as i32);
            w.bytes(&zip);
        } else {
            w.byte_array(&data.data);
        }
        if p >= 110 {
            w.varint(0);
        }
        self.emit("map_chunk", w);
    }

    fn partial_47(&mut self, (x, z): (i32, i32)) {
        assert_eq!(self.s.wire_protocol(), 47);
        let data = Self::ground_data_47();
        let mut w = Writer::new();
        w.i32(x);
        w.i32(z);
        w.bool(false);
        w.u16(8);
        w.byte_array(&data);
        self.emit("map_chunk", w);
    }

    fn unload(&mut self, (x, z): (i32, i32)) {
        let mut w = Writer::new();
        w.i32(x);
        w.i32(z);
        self.emit("unload_chunk", w);
    }

    fn respawn_47(&mut self) {
        assert_eq!(self.s.wire_protocol(), 47);
        let mut w = Writer::new();
        w.i32(0);
        w.u8(1);
        w.u8(0);
        w.string("default");
        self.emit("respawn", w);
    }
}

#[test]
fn legacy_protocols_recover_early_terrain_in_absolute_arrival_orders() {
    let releases: Vec<_> = versions().filter(|(p, _)| *p < 477).collect();
    assert_eq!(releases.len(), 16);
    for (p, name) in releases {
        let modes = [
            "centre_early",
            "all_early",
            "position_first",
            "first_login_far",
        ];
        let bulk_modes: &[bool] = if p == 47 { &[false, true] } else { &[false] };
        for mode in modes {
            for &bulk in bulk_modes {
                let mut cache = Cache::join(p);
                if mode == "first_login_far" {
                    cache.terrain(&[DEST], bulk);
                    cache.terrain(&ring(), bulk);
                    cache.teleport(DEST);
                } else {
                    cache.teleport((0, 0));
                    if mode == "position_first" {
                        cache.teleport(DEST);
                        cache.terrain(&[DEST], bulk);
                        cache.terrain(&ring(), bulk);
                    } else if mode == "all_early" {
                        cache.terrain(&[DEST], bulk);
                        cache.terrain(&ring(), bulk);
                        cache.teleport(DEST);
                    } else {
                        cache.terrain(&[DEST], bulk);
                        assert!(cache.cols.is_empty());
                        assert_eq!(cache.early, 1);
                        cache.teleport(DEST);
                        assert!(cache.cols.contains(&DEST));
                        cache.terrain(&ring(), bulk);
                    }
                }
                assert_eq!(cache.cols.len(), 9, "{name} p={p} {mode} bulk={bulk}");
                assert!(cache.cols.contains(&DEST));
                assert_eq!(cache.materialized, 9, "{name} p={p} {mode} bulk={bulk}");
                assert!(cache.pending.is_empty());
            }
        }
    }
}

#[test]
fn relative_teleports_recentre_before_restoring_early_terrain() {
    for (p, name) in versions().filter(|(p, _)| (107..477).contains(p)) {
        for all_early in [false, true] {
            let mut cache = Cache::join(p);
            cache.teleport((0, 0));
            cache.terrain(&[DEST], false);
            if all_early {
                cache.terrain(&ring(), false);
                assert!(cache.cols.is_empty());
            }
            cache.teleport_relative(DEST);
            assert_eq!(cache.center, DEST, "{name} p={p}");
            if !all_early {
                cache.terrain(&ring(), false);
            }
            assert_eq!(cache.cols.len(), 9, "{name} p={p} all_early={all_early}");
            assert!(cache.cols.contains(&DEST));
            assert_eq!(cache.materialized, 9);
            assert!(cache.pending.is_empty());
        }
    }
}

#[test]
fn partial_1_8_updates_replay_after_the_held_full_column() {
    let mut cache = Cache::join(47);
    cache.teleport((0, 0));
    cache.partial_47(DEST);
    assert!(cache.cols.is_empty());
    assert!(cache.pending.is_empty());
    cache.applied.clear();
    cache.section_changes = 0;
    cache.light_updates = 0;

    cache.terrain(&[DEST], false);
    assert!(!cache.cols.contains(&DEST));
    assert!(!cache.pending.is_empty());
    cache.partial_47(DEST);
    assert_eq!(cache.queued, 2);
    assert!(cache.applied.is_empty());
    assert_eq!(cache.section_changes, 0);
    assert_eq!(cache.light_updates, 0);

    cache.teleport(DEST);
    assert!(cache.cols.contains(&DEST));
    assert_eq!(cache.applied, ["section_update", "light_update"]);
    assert_eq!(cache.section_changes, 4096);
    assert_eq!(cache.light_updates, 1);
    assert!(cache.pending.is_empty());
}

#[test]
fn explicit_unload_and_respawn_discard_held_terrain() {
    // 1.8 has no single-column unload packet; 1.9 adds it.
    let mut unloaded = Cache::join(107);
    unloaded.teleport((0, 0));
    unloaded.terrain(&[DEST], false);
    assert!(!unloaded.pending.is_empty());
    unloaded.unload(DEST);
    assert!(unloaded.pending.is_empty());
    unloaded.teleport(DEST);
    assert!(unloaded.cols.is_empty());
    unloaded.terrain(&[DEST], false);
    assert!(unloaded.cols.contains(&DEST));

    let mut respawned = Cache::join(47);
    respawned.teleport((0, 0));
    respawned.terrain(&[DEST], false);
    assert!(!respawned.pending.is_empty());
    respawned.respawn_47();
    assert!(respawned.pending.is_empty());
    respawned.teleport(DEST);
    assert!(respawned.cols.is_empty());
    respawned.terrain(&[DEST], false);
    assert!(respawned.cols.contains(&DEST));
}

fn terrain_114_plus(p: i32, (x, z): (i32, i32)) -> Writer {
    let (n, sy) = if p >= 755 { (24, 7) } else { (16, 3) };
    let mut w = Writer::new();
    w.i32(x);
    w.i32(z);
    if p < 755 {
        w.bool(true);
    }
    if (735..751).contains(&p) {
        w.bool(false);
    }
    if p < 755 {
        w.varint(1 << sy);
    } else if p < 757 {
        w.long_array(&[1 << sy]);
    }
    let height = Tag::Compound(Default::default());
    if p < 764 {
        named(&mut w, height);
    } else if p < 770 {
        w.nbt(&height);
    } else {
        w.varint(0);
    }
    if (573..757).contains(&p) {
        if p >= 751 {
            w.varint(n * 64);
        }
        for _ in 0..n * 64 {
            if p >= 751 {
                w.varint(0);
            } else {
                w.i32(1);
            }
        }
    }
    let mut d = Writer::new();
    for k in 0..n {
        if k != sy && p < 757 {
            continue;
        }
        d.i16(if k == sy { 256 } else { 0 });
        if p >= 775 {
            d.i16(0);
        }
        if k == sy {
            d.u8(4);
            d.varint(2);
            d.varint(0);
            d.varint(1);
            if p < 770 {
                d.varint(256);
            }
            for i in 0..256 {
                d.i64(if i < 240 { 0 } else { 0x1111111111111111 });
            }
        } else {
            d.u8(0);
            d.varint(0);
            if p < 770 {
                d.varint(0);
            }
        }
        if p >= 757 {
            d.u8(0);
            d.varint(0);
            if p < 770 {
                d.varint(0);
            }
        }
    }
    if p < 573 {
        for _ in 0..256 {
            d.i32(1);
        }
    }
    w.byte_array(&d.data);
    w.varint(0);
    if (757..763).contains(&p) {
        w.bool(true);
    }
    if p >= 757 {
        w.bytes(&[0; 6]);
    }
    w
}

#[test]
fn modern_protocols_keep_their_explicit_center_and_ground() {
    use crate::ids::play::clientbound as cb;
    let mut checked = 0;
    for (p, name) in versions().filter(|(p, _)| *p >= 477) {
        checked += 1;
        let s = if p < 764 {
            let s = configuring(p);
            let id = number(profile(p).unwrap().incoming, "login").unwrap();
            let packets = receive(&s, id, join_game(p, 384, 0));
            finish_join(&s, packets);
            s
        } else {
            let s = session(p);
            let mut ok = Writer::new();
            ok.uuid(42);
            ok.string("Fixture");
            ok.varint(0);
            if (766..768).contains(&p) {
                ok.bool(false);
            }
            let _login = receive(&s, 2, ok.data);
            let fin = (0..256)
                .find(|&i| {
                    s.version.clientbound_id(State::Configuration, i)
                        == Some(cfg::FINISH_CONFIGURATION)
                })
                .unwrap();
            let _configuration = receive(&s, fin, vec![]);
            if p == 770 {
                s.chunk_shape.lock().unwrap().active = 24;
            }
            s
        };
        assert_eq!(s.reading(), State::Play);
        let id = |title: &str, pinned| {
            if p < 764 {
                number(profile(p).unwrap().incoming, title).unwrap()
            } else {
                (0..256)
                    .find(|&i| s.version.clientbound_id(State::Play, i) == Some(pinned))
                    .unwrap()
            }
        };
        let mut w = Writer::new();
        w.varint(DEST.0);
        w.varint(DEST.1);
        let mut events = receive(
            &s,
            id("update_view_position", cb::SET_CHUNK_CACHE_CENTER),
            w.data,
        );
        let (kind, bytes) = events.pop().unwrap();
        let C::SetChunkCacheCenter(center) = C::decode(kind, &bytes).unwrap() else {
            panic!("center {name} {p}");
        };
        assert_eq!((center.x, center.z), DEST);
        let mut events = receive(
            &s,
            id("map_chunk", cb::LEVEL_CHUNK_WITH_LIGHT),
            terrain_114_plus(p, DEST).data,
        );
        let (kind, bytes) = events.pop().unwrap();
        let C::LevelChunkWithLight(chunk) = C::decode(kind, &bytes).unwrap() else {
            panic!("terrain {name} {p}");
        };
        assert_eq!((chunk.x, chunk.z), DEST);
        assert!(in_storage_range(8, (center.x, center.z), chunk.x, chunk.z));
        let (n, sy) = if p >= 755 { (24, 7) } else { (16, 3) };
        let sections = chunk.chunk.sections(n, 16, 7).unwrap();
        assert_eq!(sections[sy].non_empty, 256);
        assert!((3840..4096).all(|i| sections[sy].states.get(i) != 0));
    }
    assert_eq!(checked, 36);
}

fn joined_release(p: i32) -> Session {
    let s = configuring(p);
    let table = profile(p).unwrap().incoming;
    let packets = receive(&s, number(table, "login").unwrap(), join_game(p, 384, 0));
    finish_join(&s, packets);
    s
}

fn send_wire(s: &Session, name: &str, w: Writer) -> Vec<C> {
    let p = s.wire_protocol();
    let id = number(profile(p).unwrap().incoming, name).unwrap();
    receive(s, id, w.data)
        .into_iter()
        .map(|(id, bytes)| C::decode(id, &bytes).unwrap())
        .collect()
}

fn send_riders(s: &Session, vehicle: i32, riders: &[i32]) {
    let mut w = Writer::new();
    w.varint(vehicle);
    w.varint(riders.len() as i32);
    for &rider in riders {
        w.varint(rider);
    }
    let events = send_wire(s, "set_passengers", w);
    assert!(
        matches!(events.as_slice(), [C::SetPassengers(list)] if list.vehicle == vehicle && list.passengers == riders)
    );
}

fn send_destroy(s: &Session, ids: &[i32]) {
    let p = s.wire_protocol();
    let mut w = Writer::new();
    if p == 755 {
        assert_eq!(ids.len(), 1);
    } else {
        w.varint(ids.len() as i32);
    }
    for &id in ids {
        w.varint(id);
    }
    let name = if p == 755 {
        "destroy_entity"
    } else {
        "entity_destroy"
    };
    let events = send_wire(s, name, w);
    assert!(matches!(events.as_slice(), [C::RemoveEntities(_)]));
}

fn position_event(s: &Session, dismount: bool) -> Vec<C> {
    let p = s.wire_protocol();
    let mut w = Writer::new();
    w.f64(2.5);
    w.f64(64.0);
    w.f64(-23.5);
    w.f32(0.0);
    w.f32(0.0);
    w.u8(0);
    w.varint(25);
    if (755..=761).contains(&p) {
        w.bool(dismount);
    }
    send_wire(s, "position", w)
}

fn assert_uncoupled(s: &Session, dismount: bool) {
    let events = position_event(s, dismount);
    assert!(matches!(events.as_slice(), [C::PlayerPosition(position)] if position.teleport == 25));
}

#[test]
fn dismount_before_teleport_preserves_every_other_vehicle_passenger() {
    const SELF_ID: i32 = 12;
    for p in 755..=761 {
        let mut s = joined_release(p);
        assert_uncoupled(&s, false);
        assert_uncoupled(&s, true);

        s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13, 14]);
        send_riders(&s, 200, &[9]);
        let events = position_event(&s, true);
        assert_eq!(events.len(), 2, "p={p}");
        assert!(
            matches!(&events[0], C::SetPassengers(list) if list.vehicle == 100 && list.passengers == [13, 14]),
            "p={p}"
        );
        assert!(matches!(&events[1], C::PlayerPosition(position) if position.teleport == 25));
        assert_uncoupled(&s, true);

        let s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13, 14]);
        send_riders(&s, 100, &[13, 14]);
        assert_uncoupled(&s, true);

        let s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13, 14]);
        send_riders(&s, 100, &[14, SELF_ID, 13]);
        let events = position_event(&s, true);
        assert!(matches!(
            events.as_slice(),
            [C::SetPassengers(list), C::PlayerPosition(_)]
                if list.vehicle == 100 && list.passengers == [14, 13]
        ));

        let s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13, 14]);
        send_destroy(&s, &[100]);
        assert_uncoupled(&s, true);

        let s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13, 14]);
        send_destroy(&s, &[13]);
        let events = position_event(&s, true);
        assert!(matches!(
            events.as_slice(),
            [C::SetPassengers(list), C::PlayerPosition(_)]
                if list.vehicle == 100 && list.passengers == [14]
        ));

        let s = joined_release(p);
        send_riders(&s, 100, &[SELF_ID, 13]);
        send_riders(&s, 200, &[SELF_ID, 15]);
        send_destroy(&s, &[100]);
        let events = position_event(&s, true);
        assert!(matches!(
            events.as_slice(),
            [C::SetPassengers(list), C::PlayerPosition(_)]
                if list.vehicle == 200 && list.passengers == [15]
        ));
    }
}

#[test]
fn releases_without_the_dismount_field_still_accept_position() {
    for p in [754, 762, 763] {
        let s = joined_release(p);
        assert_uncoupled(&s, false);
    }
}

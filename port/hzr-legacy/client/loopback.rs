//! Local tests of the real client connection, queue and registry path.
use crate::net::{Event, Session};
use horizon_protocol::{
    packets::{
        Empty, configuration,
        play::{self, Clientbound as C, Serverbound as S},
    },
    registry::{Dynamic, ceil_log2},
};
use horizon_world::{item_defaults::ItemData, native_load_context::DataLoadOrigin};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[test]
fn transfer_handshake_uses_the_choice_even_when_target_reports_another_version() {
    verify_transfer_handshake(None);
}

pub(super) fn verify_transfer_handshake(profile_wire: Option<i32>) {
    use horizon_protocol::{PROTOCOL_VERSION, connection::Connection, packets::handshake};
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("items.json"), "{}").unwrap();
    let data = crate::test_resources::item_data(root.path(), DataLoadOrigin::ClientPreload).unwrap();
    let cookies = crate::net::Cookies::default();
    for (choice, reported, expected) in [
        (Some(767), 768, 767),
        (Some(767), 777, 767),
        (Some(777), 767, 777),
        (None, 766, 766),
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        super::report(&address, super::begin(&address), reported);
        let mut session = Session::connect_transferred_protocol(
            &address,
            "HorizonProbe",
            None,
            configuration::ClientInformation::new(4),
            Arc::default(),
            cookies.clone(),
            data.clone(),
            choice,
        );
        assert!(Arc::ptr_eq(&session.cookies, &cookies));
        let deadline = Instant::now() + Duration::from_secs(5);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("no transfer connection for {choice:?}: {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut server = Connection::from_stream(stream).unwrap();
        let (id, body) = server.recv().unwrap();
        let handshake::Serverbound::Intention(packet) =
            handshake::Serverbound::decode(id, &body).unwrap()
        else {
            panic!("missing transfer handshake")
        };
        assert_eq!(packet.intent, handshake::TRANSFER);
        let wire = if let Some(fixed) = profile_wire {
            fixed
        } else if crate::net::older_servers_enabled() {
            expected
        } else {
            PROTOCOL_VERSION
        };
        assert_eq!(packet.protocol, wire);
        session.disconnect();
    }
}

#[derive(Default)]
struct Progress {
    registries: Option<Arc<Dynamic>>,
    player: Option<i32>,
    position: bool,
    chunks: usize,
    solid: bool,
    spawn: bool,
}
impl Progress {
    fn observe(&mut self, event: Event, session: &Session) {
        match event {
            Event::Joined { registries, .. } => self.registries = Some(registries),
            Event::Bundle(events) => {
                for event in events.into_vec() {
                    self.observe(event, session);
                }
            }
            Event::Packet(packet) => match *packet {
                C::Login(data) => {
                    assert!(self.registries.is_some());
                    self.player = Some(data.spawn.dimension_type);
                    session.send(S::PlayerLoaded(Empty));
                }
                C::SetDefaultSpawnPosition(_) => self.spawn = true,
                C::PlayerPosition(a) => {
                    self.position = true;
                    let [x, y, z] = a.position;
                    session.send(S::AcceptTeleportation(play::AcceptTeleportation {
                        id: a.teleport,
                        x,
                        y,
                        z,
                        yaw: a.yaw,
                        pitch: a.pitch,
                    }));
                    session.send(S::ClientTickEnd(Empty));
                }
                C::LevelChunkWithLight(data) => {
                    let reg = self.registries.as_ref().unwrap();
                    let dim = reg.dimension(self.player.unwrap());
                    let sections = data
                        .chunk
                        .sections(
                            dim.sections(),
                            16,
                            ceil_log2(reg.len("minecraft:worldgen/biome")),
                        )
                        .unwrap();
                    self.solid |= sections.iter().any(|s| s.states.get(0) != 0);
                    self.chunks += 1;
                }
                C::Ping(p) => session.send(S::Pong(p)),
                C::ChunkBatchFinished(_) => {
                    session.send(S::ChunkBatchReceived(play::ChunkBatchReceived {
                        chunks_per_tick: 32.0,
                    }))
                }
                _ => {}
            },
            Event::DecodeError(_) => panic!("client skipped packet"),
            Event::Disconnected { key, .. } => panic!("fixture disconnected: {key:?}"),
            _ => {}
        }
    }
}

fn connect(port: u16, expect: i32, manual: Option<i32>, data: &Arc<ItemData>) {
    let address = format!("127.0.0.1:{port}");
    let mut session = Session::connect_protocol(
        &address,
        "HorizonProbe",
        None,
        configuration::ClientInformation::new(4),
        Arc::default(),
        data.clone(),
        manual,
    );
    let start = Instant::now();
    let mut progress = Progress::default();
    loop {
        for receipt in session.poll() {
            let (event, _credit) = receipt.into_parts();
            progress.observe(event, &session);
        }
        if progress.position && progress.spawn && progress.solid && progress.chunks >= 3 {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(25),
            "client failed to enter world"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(session.wire_protocol(), expect);
    if manual.is_none() && crate::net::older_servers_enabled() {
        assert_eq!(super::reported(&address), Some(expect));
    }
    println!(
        "CLIENT protocol={expect} manual={manual:?} chunks={} join_ms={}",
        progress.chunks,
        start.elapsed().as_millis()
    );
    session.disconnect();
    std::thread::sleep(Duration::from_millis(350));
}

// The switch fixture owns a 1.20.1 server. A forced native login must
// actually be refused, without silently probing and falling back to 763.
// The next job connects normally from this same process.
fn expect_refusal(port: u16, data: &Arc<ItemData>) {
    let address = format!("127.0.0.1:{port}");
    super::begin(&address);
    let mut session = Session::connect_protocol(
        &address,
        "HorizonProbe",
        None,
        configuration::ClientInformation::new(4),
        Arc::default(),
        data.clone(),
        Some(if crate::net::older_servers_enabled() {
            777
        } else {
            763
        }),
    );
    let start = Instant::now();
    loop {
        for receipt in session.poll() {
            match receipt.into_parts().0 {
                Event::Disconnected { from_server, .. } => {
                    assert!(
                        from_server,
                        "expected a version rejection from the vanilla fixture"
                    );
                    assert_eq!(
                        super::reported(&address),
                        None,
                        "unexpected probe on a forced version"
                    );
                    session.disconnect();
                    println!("REFUSED protocol=777 target=763");
                    return;
                }
                Event::Joined { .. } | Event::DecodeError(_) => panic!("invalid refusal path"),
                _ => {}
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no version refusal"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires opt-in localhost vanilla fixtures"]
fn join_disconnect_reconnect() {
    let root = PathBuf::from(std::env::var_os("NCLR_TEST_ASSETS").unwrap());
    let data = crate::test_resources::item_data(&root, DataLoadOrigin::ClientPreload).unwrap();
    let jobs = std::env::var("NCLR_TEST_LOOPBACK").unwrap();
    if let Ok(port) = std::env::var("NCLR_TEST_REFUSAL_PORT") {
        expect_refusal(port.parse::<u16>().unwrap(), &data);
    }
    for job in jobs.split(',') {
        let (port, protocol) = job.split_once('/').unwrap();
        let (port, protocol) = (
            port.parse::<u16>().unwrap(),
            protocol.parse::<i32>().unwrap(),
        );
        assert!(super::supported(protocol));
        if !crate::net::older_servers_enabled() {
            assert_eq!(protocol, horizon_protocol::PROTOCOL_VERSION);
            connect(port, protocol, Some(4), &data);
        } else {
            connect(port, protocol, None, &data);
            super::begin(&format!("127.0.0.1:{port}"));
            connect(port, protocol, Some(protocol), &data);
            assert_eq!(
                super::reported(&format!("127.0.0.1:{port}")),
                None,
                "forced login probed again"
            );
        }
    }
}

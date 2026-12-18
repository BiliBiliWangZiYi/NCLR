use super::*;
use tokio::{
    io::AsyncWriteExt,
    time::{Instant, sleep},
};
fn version() -> Version {
    Version {
        wire: 1,
        game: "26.3".into(),
        protocol: 1,
        required: vec![],
    }
}
#[test]
fn reject_relay_and_invalid_codes() {
    assert!(is_code("000009"));
    for s in ["11111", "12345x", "1234567", "１２３４５６"] {
        assert!(!is_code(s))
    }
    assert!(
        serde_json::from_str::<wire::Path>(
            r#"{"ip":"192.0.2.3","port":5555,"priority":1,"reflexive":false,"typ":"relay"}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<Request>(r#"{"t":"Admit","id":1,"address":"localhost"}"#).is_err()
    );
    assert!(serde_json::from_str::<Request>(r#"{"t":"Payload","data":[1]}"#).is_err());
}
#[test]
#[ignore = "needs the companion service, started by scripts/test-direct.sh"]
fn tunnel() {
    if std::env::var_os("DIRECT_PUBLIC").is_some() {
        exercise(SERVER, SERVER, true);
        return;
    }
    let new = Server {
        url: "ws://127.0.0.1:18674/direct/v1",
        stun: "stun:127.0.0.1:3478",
        secondary: None,
        max_wire: 3,
        force: None,
    };
    let old = Server { max_wire: 1, ..new };
    let quic = Server {
        force: Some("quic"),
        ..new
    };
    // Hold a silent UDP port open. A missing secondary STUN reply must not
    // serialize the two gatherers or disable the normal ICE path.
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    static SECONDARY: OnceLock<String> = OnceLock::new();
    let delayed = Server {
        secondary: Some(SECONDARY.get_or_init(|| format!("stun:{}", silent.local_addr().unwrap()))),
        ..new
    };
    let tcp = Server {
        force: Some("tcp"),
        ..new
    };
    let race = Server {
        force: Some("race"),
        ..new
    };
    let v2 = Server { max_wire: 2, ..new };
    for (index, (host, guest)) in [
        (tcp, tcp),
        (race, race),
        (new, v2),
        (v2, new),
        (delayed, delayed),
        (quic, quic),
        (new, old),
        (old, new),
        (old, old),
    ]
    .into_iter()
    .enumerate()
    {
        eprintln!(
            "wire host={} guest={} forced={:?} silent STUN={}",
            host.max_wire,
            guest.max_wire,
            host.force,
            host.secondary.is_some()
        );
        exercise(host, guest, index == 0);
    }
}
fn exercise(server: Server, guest_server: Server, check_denial: bool) {
    runtime().block_on(async {
        timeout(SEC * 65, async {
            let game = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let room = Room::start(game.local_addr().unwrap().port(), version(), server);
            let code = loop {
                let s = room.status();
                assert!(!s.closed, "{}", s.notice);
                if let Some(c) = s.code {
                    break c;
                }
                sleep(Duration::from_millis(20)).await;
            };
            for approve in [false, true] {
                if !approve && !check_denial {
                    continue;
                }
                let start = Instant::now();
                let c = code.clone();
                let joining = tokio::spawn(async move {
                    guest(&c, "Guest", version(), guest_server, &watch::channel("").0).await
                });
                let id = loop {
                    if let Some(id) = room.status().members.keys().next() {
                        break *id;
                    }
                    assert!(!joining.is_finished());
                    sleep(Duration::from_millis(10)).await;
                };
                assert!(
                    timeout(Duration::from_millis(10), game.accept())
                        .await
                        .is_err()
                );
                if !approve {
                    assert!(room.remove(id));
                    assert_eq!(joining.await.unwrap().err(), Some(reason(Failure::Denied)));
                    continue;
                }
                assert!(room.approve(id));
                let result = joining.await.unwrap();
                eprintln!(
                    "guest={:?}, host={}, setup={:?}",
                    result.as_ref().err(),
                    room.status().notice,
                    start.elapsed()
                );
                let tunnel = result.unwrap();
                let mut client = TcpStream::connect(("127.0.0.1", tunnel.port))
                    .await
                    .unwrap();
                client.write_all(&tunnel.token).await.unwrap();
                let (mut host, _) = game.accept().await.unwrap();
                let state = timeout(SEC * 2, async {
                    loop {
                        if let Some(player) = room.status().members.get(&id)
                            && player.connected
                        {
                            return player.state;
                        }
                        sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .expect("host did not confirm path");
                eprintln!("selected {state}");
                if server.force == Some("tcp") {
                    assert_eq!(state, "TCP 直连");
                } else if server.force == Some("quic") {
                    assert_eq!(state, "QUIC 直连");
                } else if server.url.starts_with("ws:") && server.force.is_none() {
                    assert_ne!(state, "QUIC 直连");
                }
                assert!(
                    timeout(Duration::from_millis(50), game.accept())
                        .await
                        .is_err()
                );
                let start = Instant::now();
                client.write_all(b"ping").await.unwrap();
                let mut word = [0; 4];
                host.read_exact(&mut word).await.unwrap();
                host.write_all(&word).await.unwrap();
                client.read_exact(&mut word).await.unwrap();
                assert_eq!(&word, b"ping");
                eprintln!("application RTT {:?}", start.elapsed());
                let start = Instant::now();
                let bytes: Vec<_> = (0..2_097_197).map(|i| (i % 251) as u8).collect();
                for reverse in [false, true] {
                    let (rd, wr) = if reverse {
                        (&mut host, &mut client)
                    } else {
                        (&mut client, &mut host)
                    };
                    let mut got = vec![0; bytes.len()];
                    let (a, b) = tokio::join!(wr.write_all(&bytes), rd.read_exact(&mut got));
                    a.unwrap();
                    b.unwrap();
                    assert!(got == bytes);
                }
                eprintln!("{} bytes in {:?}", bytes.len() * 2, start.elapsed());
                assert!(room.remove(id));
                assert_eq!(
                    timeout(SEC * 8, host.read(&mut word))
                        .await
                        .unwrap()
                        .unwrap(),
                    0
                );
            }
        })
        .await
        .unwrap()
    })
}

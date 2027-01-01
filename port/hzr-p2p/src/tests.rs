use super::*;
use crate::wire::{MAX_MOD_TEXT, MAX_REQUIRED, MAX_REQUIRED_ENTRY};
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
fn hmod_diagnostics_are_typed_bounded_and_unique() {
    let required: Vec<_> = (0..MAX_REQUIRED)
        .map(|i| {
            let id = format!("mod{i:04}_{}", "a".repeat(MAX_MOD_TEXT));
            let id = &id[..MAX_MOD_TEXT];
            format!("{id}:{}", "1".repeat(MAX_MOD_TEXT))
        })
        .collect();
    assert!(required.iter().all(|x| x.len() == MAX_REQUIRED_ENTRY));
    let detail = Mismatch::Hmods { required };
    assert!(detail.valid());
    let json = serde_json::to_string(&Event::Incompatible { detail }).unwrap();
    assert!(json.len() > 128 * 1024);
    assert!(json.len() < MAX);
    let Event::Incompatible { detail } = serde_json::from_str(&json).unwrap() else {
        panic!()
    };
    assert!(detail.valid());
    for required in [
        vec![],
        vec!["x".into()],
        vec![":1".into()],
        vec!["x:".into()],
        vec!["x:1".into(), "x:2".into()],
        vec!["x:1\nbad".into()],
        vec![format!("{}:1", "x".repeat(65))],
        vec![format!("x:{}", "1".repeat(65))],
        vec![format!("{}:{}", "x".repeat(65), "1".repeat(64))],
        (0..=MAX_REQUIRED).map(|i| format!("m{i}:1")).collect(),
    ] {
        assert!(!Mismatch::Hmods { required }.valid());
    }
    let valid_long = format!("{}:{}", "x".repeat(MAX_MOD_TEXT), "1".repeat(MAX_MOD_TEXT));
    assert!(Mismatch::Hmods {
        required: vec![valid_long.clone()]
    }
    .valid());
    let mut version = version();
    version.required = vec![valid_long];
    assert!(version.valid());
    assert!(
        !Mismatch::Game {
            game: "26.3".into(),
            protocol: 0
        }
        .valid()
    );
    assert!(
        !Mismatch::Game {
            game: "bad\nline".into(),
            protocol: 1
        }
        .valid()
    );
    assert!(
        serde_json::from_str::<Event>(
            r#"{"t":"Incompatible","detail":{"Hmods":{"required":["x:1"],"message":"untrusted"}}}"#
        )
        .is_err()
    );
}

#[test]
fn lobby_timeout_explains_host_verification_only_for_community_guests() {
    runtime().block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Server {
            url: Box::leak(format!("ws://{}/direct/v1", listener.local_addr().unwrap()).into_boxed_str()),
            max_wire: 1,
            ..SERVER
        };
        for lobby in [true, false] {
            let service = async {
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(socket).await.unwrap();
                ws.next().await.unwrap().unwrap();
                for event in [Event::Waiting {}, Event::End { reason: Failure::Timeout }] {
                    ws.send(Message::Text(serde_json::to_string(&event).unwrap().into()))
                        .await
                        .unwrap();
                }
            };
            let (status, rx) = watch::channel("");
            let ticket = lobby.then(|| "T".repeat(43));
            let join = guest_with_ticket("123456", "Guest", version(), server, &status, ticket.as_deref());
            let (_, result) = timeout(SEC * 5, async { tokio::join!(service, join) })
                .await
                .unwrap();
            let expected = if lobby { LOBBY_TIMEOUT } else { reason(Failure::Timeout) };
            assert_eq!(result.err(), Some(JoinError::Message(expected)));
            assert_eq!(rx.borrow().contains("社区"), lobby);
        }
    });
}

#[test]
fn hmod_legacy_server_and_invalid_details_use_the_safe_fallback() {
    runtime().block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/direct/v1", listener.local_addr().unwrap());
        let server = Server {
            url: Box::leak(url.into_boxed_str()),
            max_wire: 1,
            ..SERVER
        };
        for event in [
            Event::End {
                reason: Failure::Version,
            },
            Event::Incompatible {
                detail: Mismatch::Hmods {
                    required: vec!["bad\ntext:1".into()],
                },
            },
        ] {
            let service = async {
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(socket).await.unwrap();
                let msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
                assert!(matches!(
                    serde_json::from_str::<Request>(&msg).unwrap(),
                    Request::Join { .. }
                ));
                ws.send(Message::Text(serde_json::to_string(&event).unwrap().into()))
                    .await
                    .unwrap();
            };
            let status = watch::channel("").0;
            let join = guest("123456", "Guest", version(), server, &status);
            let (_, result) = timeout(SEC * 5, async { tokio::join!(service, join) })
                .await
                .unwrap();
            assert_eq!(result.err(), Some(JoinError::Incompatible(None)));
        }
    });
}

#[test]
#[ignore = "uses the loopback companion service from scripts/test-direct.sh"]
fn hmod_admission() {
    let server = Server {
        url: "ws://127.0.0.1:18674/direct/v1",
        stun: "stun:127.0.0.1:3478",
        secondary: None,
        max_wire: 3,
        force: None,
    };
    runtime().block_on(async {
        timeout(SEC * 15, async {
            let mut host = open(server.url).await.unwrap();
            let mut v = version();
            v.required = vec!["ok:1".into(), "ruby:2".into(), "missing:1.0+build.2".into()];
            send(&mut host, Request::Host { version: v }).await.unwrap();
            let Event::Created { code } = next(&mut host).await.unwrap() else {
                panic!()
            };
            let mut v = version();
            v.required = vec!["ok:1".into(), "ruby:1".into()];
            let mut legacy = open(server.url).await.unwrap();
            send(
                &mut legacy,
                Request::Join {
                    code: code.clone(),
                    name: "Old".into(),
                    version: v.clone(),
                },
            )
            .await
            .unwrap();
            assert!(matches!(
                next(&mut legacy).await.unwrap(),
                Event::End {
                    reason: Failure::Version
                }
            ));
            let status = watch::channel("").0;
            for max_wire in 1..=3 {
                let result = guest(
                    &code,
                    "Guest",
                    v.clone(),
                    Server { max_wire, ..server },
                    &status,
                )
                .await;
                assert_eq!(
                    result.err(),
                    Some(JoinError::Incompatible(Some(Mismatch::Hmods {
                        required: vec!["ruby:2".into(), "missing:1.0+build.2".into()],
                    })))
                );
            }
            v.protocol += 1;
            let result = guest(&code, "Guest", v, server, &status).await;
            assert_eq!(
                result.err(),
                Some(JoinError::Incompatible(Some(Mismatch::Game {
                    game: "26.3".into(),
                    protocol: 1,
                })))
            );
            // No rejected guest reached the pending queue.
            send(&mut host, Request::Beat {}).await.unwrap();
            assert!(matches!(next(&mut host).await.unwrap(), Event::Beat {}));
        })
        .await
        .unwrap()
    });
}

#[test]
#[ignore = "needs the companion service, started by scripts/test-direct.sh"]
fn tunnel() {
    if std::env::var_os("DIRECT_PUBLIC").is_some() {
        exercise(SERVER, SERVER, true, false);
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
        exercise(host, guest, index == 0, false);
    }
}
#[test]
#[ignore = "uses the loopback companion service from scripts/test-direct.sh"]
fn lobby_tunnel() {
    let server = Server {
        url: "ws://127.0.0.1:18674/direct/v1",
        stun: "stun:127.0.0.1:3478",
        ..SERVER
    };
    exercise(server, server, true, true);
}
#[test]
fn lobby_marker_is_bound_to_one_live_connection() {
    runtime().block_on(async {
        let game = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = game.local_addr().unwrap().port();
        let (_tcp, guard) = connect_game(port, true).await.unwrap();
        let approved = game.accept().await.unwrap().0.into_std().unwrap();
        let (_other, _) = connect_game(port, false).await.unwrap();
        let ordinary = game.accept().await.unwrap().0.into_std().unwrap();
        assert!(!claim_lobby_stream(&ordinary));
        assert!(claim_lobby_stream(&approved));
        assert!(!claim_lobby_stream(&approved));
        drop(guard);
        let (_cancelled, guard) = connect_game(port, true).await.unwrap();
        let cancelled = game.accept().await.unwrap().0.into_std().unwrap();
        drop(guard);
        assert!(!claim_lobby_stream(&cancelled));
    });
}

fn exercise(server: Server, guest_server: Server, check_denial: bool, lobby: bool) {
    runtime().block_on(async {
        timeout(SEC * 65, async {
            let game = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let room = Room::start(game.local_addr().unwrap().port(), version(), server, lobby);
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
                    let ticket = lobby.then(|| "T".repeat(43));
                    guest_with_ticket(
                        &c,
                        "Guest",
                        version(),
                        guest_server,
                        &watch::channel("").0,
                        ticket.as_deref(),
                    )
                    .await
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
                if lobby {
                    let player = room.status().members[&id].clone();
                    assert_eq!(player.ticket_hash, Some(ticket_hash(&"T".repeat(43))));
                    assert_eq!(player.state, "验证成员");
                }
                if !approve {
                    assert!(room.remove(id));
                    assert_eq!(
                        joining.await.unwrap().err(),
                        Some(JoinError::Message(reason(Failure::Denied)))
                    );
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
                let socket = host.into_std().unwrap();
                assert_eq!(claim_lobby_stream(&socket), lobby);
                assert!(!claim_lobby_stream(&socket));
                let mut host = TcpStream::from_std(socket).unwrap();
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

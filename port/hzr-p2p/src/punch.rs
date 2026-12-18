//! Optional, consent-bound IPv4 path. The observer never receives application bytes.
//! Keep the exact same socket from address discovery through QUIC handoff.
use super::{wire::*, *};
use quinn::{
    Endpoint,
    rustls::{RootCertStore, pki_types::PrivatePkcs8KeyDer},
};
use ring::hmac;
use std::net::{SocketAddr, SocketAddrV4};
use tokio::{
    net::UdpSocket,
    time::{Instant, sleep},
};

pub(super) const NAME: &str = "direct.nclr.invalid";
pub(super) type Attempt<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(super) async fn ipv4(url: &str) -> Attempt<SocketAddrV4> {
    let host = url.strip_prefix("stun:").ok_or(DIRECT)?;
    tokio::net::lookup_host(host)
        .await?
        .find_map(|a| match a {
            SocketAddr::V4(v) => Some(v),
            _ => None,
        })
        .ok_or(DIRECT.into())
}

pub(super) fn query(nonce: Key) -> [u8; 42] {
    let mut q = [0; 42];
    q[..4].copy_from_slice(b"NCL2");
    q[4..36].copy_from_slice(&nonce);
    q
}

pub(super) fn parse(buf: &[u8]) -> Option<Observed> {
    if buf.len() != 42 || &buf[..4] != b"NCR2" {
        return None;
    }
    let addr = SocketAddrV4::new(
        [buf[4], buf[5], buf[6], buf[7]].into(),
        u16::from_be_bytes([buf[8], buf[9]]),
    );
    Some(Observed {
        addr,
        proof: buf[10..].try_into().ok()?,
        cert: vec![],
        variable: false,
        samples: None,
    })
}

async fn observe(socket: &UdpSocket, server: SocketAddrV4, nonce: Key) -> Attempt<Observed> {
    let query = query(nonce);
    let mut buf = [0; 128];
    for _ in 0..3 {
        socket.send_to(&query, server).await?;
        let receive = async {
            loop {
                let (n, from) = socket.recv_from(&mut buf).await?;
                if from == SocketAddr::V4(server)
                    && let Some(sample) = parse(&buf[..n])
                {
                    return Ok::<_, std::io::Error>(sample);
                }
            }
        };
        if let Ok(result) = timeout(Duration::from_millis(500), receive).await {
            return Ok(result?);
        }
    }
    Err(DIRECT.into())
}

// The optional second STUN node is only a mapping hint. Never send peer
// traffic to an address learned from this unsigned response.
async fn mapping(socket: &UdpSocket, server: SocketAddrV4) -> Attempt<SocketAddrV4> {
    let mut q = [0; 20];
    q[..8].copy_from_slice(&[0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42]);
    getrandom::fill(&mut q[8..]).map_err(|_| DIRECT)?;
    socket.send_to(&q, server).await?;
    let mut buf = [0; 512];
    loop {
        let (n, from) = socket.recv_from(&mut buf).await?;
        if from != SocketAddr::V4(server)
            || n < 32
            || buf[..2] != [1, 1]
            || buf[4..20] != q[4..]
            || buf[20..26] != [0, 32, 0, 8, 0, 1]
        {
            continue;
        }
        let ip = std::net::Ipv4Addr::from(u32::from_be_bytes(buf[28..32].try_into()?) ^ 0x2112a442);
        return Ok(SocketAddrV4::new(
            ip,
            u16::from_be_bytes(buf[26..28].try_into()?) ^ 0x2112,
        ));
    }
}

// Three signed observations from different server ports, in order. A single
// extrapolation is useful only for small, consistent, non-wrapping strides.
fn prediction(peer: &Observed) -> Option<SocketAddrV4> {
    let [b, c] = peer.samples.as_ref()?;
    let a = peer.addr;
    if a.ip() != b.addr.ip() || a.ip() != c.addr.ip() {
        return None;
    }
    let stride = i32::from(b.addr.port()) - i32::from(a.port());
    if !(1..=8).contains(&stride.abs())
        || i32::from(c.addr.port()) - i32::from(b.addr.port()) != stride
    {
        return None;
    }
    let port = u16::try_from(i32::from(c.addr.port()) + stride).ok()?;
    (port >= 1024).then(|| SocketAddrV4::new(*a.ip(), port))
}

async fn sequence(
    socket: &UdpSocket,
    primary: SocketAddrV4,
    challenge: Key,
) -> Attempt<[Sample; 2]> {
    let next = async |offset: u16| -> Attempt<Sample> {
        let port = primary.port().checked_add(offset).ok_or(DIRECT)?;
        let result = observe(socket, SocketAddrV4::new(*primary.ip(), port), challenge).await?;
        Ok(Sample {
            addr: result.addr,
            proof: result.proof,
        })
    };
    Ok([next(1).await?, next(2).await?])
}

fn probe(key: Key, host: bool) -> [u8; 32] {
    let mac = hmac::Key::new(hmac::HMAC_SHA256, &key);
    let tag = hmac::sign(&mac, if host { b"nclr-host" } else { b"nclr-guest" });
    tag.as_ref().try_into().unwrap()
}

async fn rendezvous(
    socket: &UdpSocket,
    peer: &Observed,
    host: bool,
    key: Key,
    variable: bool,
) -> Attempt<SocketAddrV4> {
    let packet = probe(key, host);
    let expected = probe(key, !host);
    let mut buf = [0; 64];
    // Let a peer with a destination-dependent mapping open its path first.
    if peer.variable && !variable {
        sleep(Duration::from_millis(90)).await
    }
    // First transmission must use the prediction on both sides. Sending to
    // the old mapping first would consume the very port we predicted.
    let predicted = prediction(peer);
    for round in 0..24 {
        let target = if round < 3 {
            predicted.unwrap_or(peer.addr)
        } else {
            peer.addr
        };
        socket.send_to(&packet, target).await?;
        let until = Instant::now() + Duration::from_millis(180);
        while let Ok(result) = tokio::time::timeout_at(until, socket.recv_from(&mut buf)).await {
            let (n, from) = result?;
            let SocketAddr::V4(actual) = from else {
                continue;
            };
            if actual.ip() != peer.addr.ip() || actual.port() < 1024 || buf[..n] != expected {
                continue;
            }
            // A symmetric peer's authenticated source port can differ from its observation.
            for _ in 0..3 {
                socket.send_to(&packet, actual).await?;
            }
            return Ok(actual);
        }
    }
    Err(DIRECT.into())
}

pub(super) fn validate(primary: SocketAddrV4, addr: SocketAddrV4) -> Attempt<()> {
    if addr.port() < 1024
        || addr.ip().is_unspecified()
        || addr.ip().is_multicast()
        || addr.ip().is_broadcast()
        || (!(cfg!(test) && primary.ip().is_loopback())
            && (addr.ip().is_loopback() || addr.ip().is_private() || addr.ip().is_link_local()))
    {
        return Err(DIRECT.into());
    }
    Ok(())
}

pub struct Stream {
    _endpoint: Endpoint,
    _connection: quinn::Connection,
    pub send: quinn::SendStream,
    pub recv: quinn::RecvStream,
}
impl Stream {
    pub async fn bridge(mut self, mut tcp: TcpStream) -> Result<()> {
        let _ = tcp.set_nodelay(true);
        let (mut rd, mut wr) = tcp.split();
        let outbound = async {
            tokio::io::copy(&mut rd, &mut self.send)
                .await
                .map_err(|_| DIRECT)?;
            self.send.finish().map_err(|_| DIRECT)?;
            Ok::<_, &str>(())
        };
        let inbound = async {
            use tokio::io::AsyncWriteExt;
            tokio::io::copy(&mut self.recv, &mut wr)
                .await
                .map_err(|_| DIRECT)?;
            wr.shutdown().await.map_err(|_| GAME)
        };
        tokio::pin!(outbound, inbound);
        tokio::select! {
            r=&mut outbound=>{r?;let _=timeout(SEC*5,inbound).await;}
            r=&mut inbound=>{r?;let _=timeout(SEC*5,outbound).await;}
        }
        Ok(())
    }
}

pub async fn connect(
    session: direct::Session,
    challenge: Key,
    tx: &mpsc::Sender<Request>,
    mut remote: mpsc::Receiver<Observed>,
) -> Attempt<Stream> {
    let direct::Session {
        server,
        host,
        id,
        key,
        extensions,
        ..
    } = session;
    let primary = ipv4(server.stun).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    // Do not consume an intervening mapping between the three signed samples.
    let other = if let Some(url) = server.secondary {
        let classify = async {
            let second = ipv4(url).await.ok()?;
            if primary.ip() == second.ip() {
                return None;
            }
            mapping(&socket, second).await.ok()
        };
        timeout(Duration::from_millis(600), classify)
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let mut local = observe(&socket, primary, challenge).await?;
    local.variable = other.is_some_and(|addr| addr != local.addr);
    if extensions.predict
        && let Ok(Ok(samples)) = timeout(
            Duration::from_millis(850),
            sequence(&socket, primary, challenge),
        )
        .await
        && samples.iter().all(|s| s.addr.ip() == local.addr.ip())
    {
        local.variable |= samples.iter().any(|s| s.addr != local.addr);
        local.samples = Some(samples);
    }
    let mut transport = quinn::TransportConfig::default();
    transport
        .max_concurrent_uni_streams(0u32.into())
        .max_concurrent_bidi_streams(1u32.into())
        .keep_alive_interval(Some(SEC * 5))
        .datagram_receive_buffer_size(None);
    let transport = Arc::new(transport);
    let config = if host {
        let cert = rcgen::generate_simple_self_signed(vec![NAME.into()])?;
        local.cert = cert.cert.der().to_vec();
        let mut cfg = quinn::ServerConfig::with_single_cert(
            vec![cert.cert.der().clone()],
            PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into(),
        )?;
        cfg.transport_config(transport.clone()).migration(false);
        Some(cfg)
    } else {
        None
    };
    let variable = local.variable;
    tx.send(Request::Extra {
        id,
        extra: Extra::Endpoint(local),
    })
    .await
    .map_err(|_| SIGNAL)?;
    let mut peer = remote.recv().await.ok_or(SIGNAL)?;
    if !extensions.predict {
        peer.samples = None;
    }
    validate(primary, peer.addr)?;
    let addr = SocketAddr::V4(rendezvous(&socket, &peer, host, key, variable).await?);
    let endpoint = Endpoint::new(
        Default::default(),
        config,
        socket.into_std()?,
        Arc::new(quinn::TokioRuntime),
    )?;
    let conn = if host {
        loop {
            let incoming = endpoint.accept().await.ok_or(DIRECT)?;
            if incoming.remote_address() == addr {
                break incoming.await?;
            }
            incoming.ignore();
        }
    } else {
        let mut roots = RootCertStore::empty();
        roots.add(peer.cert.into())?;
        let mut cfg = quinn::ClientConfig::with_root_certificates(Arc::new(roots))?;
        cfg.transport_config(transport);
        endpoint.connect_with(cfg, addr, NAME)?.await?
    };
    let (mut send, mut recv) = if host {
        conn.accept_bi().await?
    } else {
        conn.open_bi().await?
    };
    // The client authenticates the server's one-use certificate first.
    if host {
        let mut token = [0; 32];
        recv.read_exact(&mut token).await?;
        if token != key {
            return Err(DIRECT.into());
        }
    } else {
        send.write_all(&key).await?
    }
    Ok(Stream {
        _endpoint: endpoint,
        _connection: conn,
        send,
        recv,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local UDP sockets, scripts/test-direct.sh"]
    fn tunnel_authenticated_port_change() {
        runtime().block_on(async {
            let local = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let observed = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let actual = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let SocketAddr::V4(addr) = observed.local_addr().unwrap() else {
                unreachable!()
            };
            let peer = Observed {
                addr,
                proof: [0; 32],
                cert: vec![],
                variable: true,
                samples: None,
            };
            let key = [9; 32];
            let sender = async {
                let mut buf = [0; 64];
                let (_, to) = observed.recv_from(&mut buf).await.unwrap();
                observed.send_to(&probe(key, true), to).await.unwrap();
                observed.send_to(&probe([8; 32], false), to).await.unwrap();
                sleep(Duration::from_millis(20)).await;
                actual.send_to(&probe(key, false), to).await.unwrap();
            };
            let (found, ()) = timeout(SEC * 2, async {
                tokio::join!(rendezvous(&local, &peer, true, key, false), sender)
            })
            .await
            .unwrap();
            assert_eq!(SocketAddr::V4(found.unwrap()), actual.local_addr().unwrap());
            // A silent destination cannot be selected using its WSS address alone.
            assert!(
                timeout(SEC * 6, rendezvous(&local, &peer, true, key, false))
                    .await
                    .unwrap()
                    .is_err()
            );
        })
    }

    fn series(ports: [u16; 3]) -> Observed {
        let addr = |port| SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, port);
        Observed {
            addr: addr(ports[0]),
            proof: [1; 32],
            cert: vec![],
            variable: true,
            samples: Some([ports[1], ports[2]].map(|p| Sample {
                addr: addr(p),
                proof: [0; 32],
            })),
        }
    }
    #[test]
    fn only_consistent_bounded_strides() {
        assert_eq!(
            prediction(&series([41000, 41001, 41002])).unwrap().port(),
            41003
        );
        assert_eq!(
            prediction(&series([41000, 40998, 40996])).unwrap().port(),
            40994
        );
        for ports in [
            [4000, 4000, 4000],
            [4000, 4002, 4003],
            [4000, 4010, 4020],
            [65533, 65534, 65535],
            [1026, 1025, 1024],
        ] {
            assert!(prediction(&series(ports)).is_none());
        }
        let mut other = series([2000, 2001, 2002]);
        other.samples.as_mut().unwrap()[1]
            .addr
            .set_ip([127, 0, 0, 2].into());
        assert!(prediction(&other).is_none());
    }

    // Keep both the observed and extrapolated ports owned by the test.
    async fn pair() -> (UdpSocket, UdpSocket, Observed) {
        loop {
            let first = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let p = first.local_addr().unwrap().port();
            if p > 65532 {
                continue;
            }
            if let Ok(last) = UdpSocket::bind(("127.0.0.1", p + 3)).await {
                return (first, last, series([p, p + 1, p + 2]));
            }
        }
    }
    #[test]
    #[ignore = "local UDP sockets, scripts/test-direct.sh"]
    fn tunnel_dual_prediction_and_fallback() {
        runtime().block_on(async {
            let key = [44; 32];
            let (_old_a, a, info_a) = pair().await;
            let (b, _old_b, mut info_b) = pair().await;
            // B's allocator decrements. Neither advertised endpoint receives.
            let p = info_b.addr.port();
            info_b = series([p + 3, p + 2, p + 1]);
            let (left, right) = timeout(SEC, async {
                tokio::join!(
                    rendezvous(&a, &info_b, true, key, true),
                    rendezvous(&b, &info_a, false, key, true)
                )
            })
            .await
            .unwrap();
            assert_eq!(SocketAddr::V4(left.unwrap()), b.local_addr().unwrap());
            assert_eq!(SocketAddr::V4(right.unwrap()), a.local_addr().unwrap());

            let (a, _miss_a, info_a) = pair().await;
            let (b, _miss_b, info_b) = pair().await;
            let (left, right) = timeout(SEC * 2, async {
                tokio::join!(
                    rendezvous(&a, &info_b, true, key, true),
                    rendezvous(&b, &info_a, false, key, true)
                )
            })
            .await
            .unwrap();
            assert_eq!(left.unwrap(), info_b.addr);
            assert_eq!(right.unwrap(), info_a.addr);
        })
    }
}

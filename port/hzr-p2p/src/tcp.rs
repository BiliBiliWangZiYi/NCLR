//! TCP simultaneous open and passive acceptance on the observed local port.
//! Only the observer sees the challenge. Only an authenticated TLS stream can
//! compete for the single game bridge.
use super::{
    punch::{Attempt, NAME},
    wire::*,
    *,
};
use ring::hmac;
use std::net::{SocketAddr, SocketAddrV4};
use tokio::{io::AsyncWriteExt, net::TcpSocket, time::sleep};
use tokio_rustls::{
    TlsAcceptor, TlsConnector,
    rustls::{self, RootCertStore, pki_types::PrivatePkcs8KeyDer},
};

pub type Stream = tokio_rustls::TlsStream<TcpStream>;

fn bound(addr: SocketAddr) -> std::io::Result<TcpSocket> {
    let socket = TcpSocket::new_v4()?;
    socket.set_reuseaddr(true)?;
    #[cfg(unix)]
    socket.set_reuseport(true)?;
    socket.bind(addr)?;
    Ok(socket)
}

enum Tls {
    Host(TlsAcceptor),
    Guest(TlsConnector),
}

impl Tls {
    fn host(local: &mut Observed) -> Attempt<Self> {
        let cert = rcgen::generate_simple_self_signed(vec![NAME.into()])?;
        local.cert = cert.cert.der().to_vec();
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.cert.der().clone()],
            PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into(),
        )?;
        Ok(Self::Host(TlsAcceptor::from(Arc::new(config))))
    }

    fn guest(cert: Vec<u8>) -> Attempt<Self> {
        let mut roots = RootCertStore::empty();
        roots.add(cert.into())?;
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_root_certificates(roots)
        .with_no_client_auth();
        Ok(Self::Guest(TlsConnector::from(Arc::new(config))))
    }

    async fn authenticate(&self, raw: TcpStream, key: Key) -> Attempt<Stream> {
        raw.set_nodelay(true)?;
        let mut stream = match self {
            Self::Host(a) => Stream::Server(a.accept(raw).await?),
            Self::Guest(c) => Stream::Client(c.connect(NAME.try_into()?, raw).await?),
        };
        // An authentication message from another simultaneous connection
        // cannot be replayed on this connection.
        let label = b"EXPORTER-NCLR-Direct-v3";
        let binding = match &stream {
            Stream::Server(s) => s.get_ref().1.export_keying_material([0; 32], label, None)?,
            Stream::Client(s) => s.get_ref().1.export_keying_material([0; 32], label, None)?,
        };
        let mac = hmac::Key::new(hmac::HMAC_SHA256, &key);
        match self {
            Self::Host(_) => {
                let mut proof = [0; 32];
                stream.read_exact(&mut proof).await?;
                hmac::verify(&mac, &binding, &proof).map_err(|_| DIRECT)?;
            }
            Self::Guest(_) => {
                stream
                    .write_all(hmac::sign(&mac, &binding).as_ref())
                    .await?;
                stream.flush().await?;
                // Both TCP directions may succeed. Only the host decides
                // which authenticated socket to keep.
                if stream.read_u8().await? != 3 {
                    return Err(DIRECT.into());
                }
            }
        }
        Ok(stream)
    }
}

async fn dial(local: SocketAddr, peer: SocketAddrV4, tls: &Tls, key: Key) -> Attempt<Stream> {
    for delay in [0, 180, 450, 950] {
        sleep(Duration::from_millis(delay)).await;
        let attempt = async {
            let raw = bound(local)?.connect(peer.into()).await?;
            tls.authenticate(raw, key).await
        };
        if let Ok(Ok(s)) = timeout(SEC * 3, attempt).await {
            return Ok(s);
        }
    }
    Err(DIRECT.into())
}

async fn accept(listener: TcpListener, peer: SocketAddrV4, tls: &Tls, key: Key) -> Attempt<Stream> {
    loop {
        let (raw, from) = listener.accept().await?;
        if from.ip() != *peer.ip() || from.port() < 1024 {
            continue;
        }
        if let Ok(Ok(s)) = timeout(SEC * 3, tls.authenticate(raw, key)).await {
            return Ok(s);
        }
    }
}

pub async fn connect(
    session: direct::Session,
    nonce: Key,
    tx: &mpsc::Sender<Request>,
    mut remote: mpsc::Receiver<Observed>,
) -> Attempt<Stream> {
    let observer = punch::ipv4(session.server.stun).await?;
    let mut control = bound("0.0.0.0:0".parse()?)?
        .connect(observer.into())
        .await?;
    let local = control.local_addr()?;
    control.write_all(&punch::query(nonce)).await?;
    let mut reply = [0; 42];
    control.read_exact(&mut reply).await?;
    let mut observation = punch::parse(&reply).ok_or(DIRECT)?;
    let tls = if session.host {
        Some(Tls::host(&mut observation)?)
    } else {
        None
    };
    // Some platforms support active reuse but reject a second listener.
    let listener = bound(local).and_then(|s| s.listen(4)).ok();
    tx.send(Request::Extra {
        id: session.id,
        extra: Extra::Tcp(observation),
    })
    .await
    .map_err(|_| SIGNAL)?;
    let peer = remote.recv().await.ok_or(SIGNAL)?;
    punch::validate(observer, peer.addr)?;
    if peer.addr == observer || SocketAddr::V4(peer.addr) == local {
        return Err(DIRECT.into());
    }
    let tls = match tls {
        Some(t) => t,
        None => Tls::guest(peer.cert)?,
    };
    let outgoing = dial(local, peer.addr, &tls, session.key);
    let mut stream = if let Some(listener) = listener {
        let incoming = accept(listener, peer.addr, &tls, session.key);
        tokio::pin!(incoming, outgoing);
        tokio::select! {
            Ok(s)=&mut incoming=>s,
            Ok(s)=&mut outgoing=>s,
            else=>return Err(DIRECT.into()),
        }
    } else {
        outgoing.await?
    };
    drop(control);
    if session.host {
        stream.write_all(&[3]).await?;
        stream.flush().await?;
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "local TCP sockets, scripts/test-direct.sh"]
    fn tunnel_rejects_wrong_credential_and_pin() {
        runtime().block_on(async {
            for wrong_pin in [false, true] {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let mut obs = Observed {
                    addr: "127.0.0.1:5555".parse().unwrap(),
                    cert: vec![],
                    proof: [0; 32],
                    variable: false,
                    samples: None,
                };
                let host = Tls::host(&mut obs).unwrap();
                if wrong_pin {
                    let _ = Tls::host(&mut obs).unwrap();
                }
                let guest = Tls::guest(obs.cert).unwrap();
                let peer = listener.local_addr().unwrap();
                let (a, b) = timeout(SEC * 2, async {
                    tokio::join!(
                        async {
                            host.authenticate(listener.accept().await.unwrap().0, [1; 32])
                                .await
                        },
                        async {
                            guest
                                .authenticate(TcpStream::connect(peer).await.unwrap(), [2; 32])
                                .await
                        }
                    )
                })
                .await
                .unwrap();
                assert!(a.is_err() && b.is_err());
            }
        })
    }

    #[test]
    #[ignore = "local TCP sockets, scripts/test-direct.sh"]
    fn tunnel_tcp_unavailable_is_bounded() {
        runtime().block_on(async {
            // The TCP handshake succeeds but TLS never replies. Exercise the
            // full retry schedule rather than assuming an immediate RST.
            let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let SocketAddr::V4(addr) = silent.local_addr().unwrap() else {
                unreachable!()
            };
            let mut obs = Observed {
                addr,
                cert: vec![],
                proof: [0; 32],
                variable: false,
                samples: None,
            };
            let tls = Tls::host(&mut obs).unwrap();
            let local = bound("127.0.0.1:0".parse().unwrap()).unwrap();
            let attempt = dial(local.local_addr().unwrap(), addr, &tls, [8; 32]);
            let (result, held) =
                timeout(SEC * 15, async { tokio::join!(attempt, silent.accept()) })
                    .await
                    .expect("TCP attempts exceeded the production budget");
            assert!(held.is_ok());
            assert!(result.is_err());
        })
    }
}

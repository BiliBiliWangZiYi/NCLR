//! One v2/v3 negotiation per admitted member. The host commits exactly one
//! authenticated path before either side exposes the local game socket.
use super::{wire::*, *};
use bytes::Bytes;
use tokio::io::AsyncWriteExt;
use webrtc::data::data_channel::DataChannel;

pub enum Link {
    Ice(peer::Peer, Arc<DataChannel>, u32, &'static str),
    Quic(Box<punch::Stream>),
    Tcp(Box<tcp::Stream>),
}
impl Link {
    fn label(&self) -> &'static str {
        match self {
            Self::Ice(_, _, _, path) => path,
            Self::Quic(_) => "QUIC 直连",
            Self::Tcp(_) => "TCP 直连",
        }
    }
    pub async fn bridge(self, tcp: TcpStream) -> Result<()> {
        match self {
            Self::Ice(peer, dc, max, _) => peer.bridge(dc, tcp, max).await,
            Self::Quic(stream) => stream.bridge(tcp).await,
            Self::Tcp(mut stream) => {
                let mut tcp = tcp;
                let _ = tcp.set_nodelay(true);
                tokio::io::copy_bidirectional(&mut tcp, &mut *stream)
                    .await
                    .map_err(|_| DIRECT)?;
                Ok(())
            }
        }
    }
    async fn marker(&mut self, write: bool, byte: u8) -> Result<()> {
        let mut buf = [0; 1];
        match self {
            Self::Ice(_, dc, _, _) if write => {
                dc.write(&Bytes::from(vec![byte]))
                    .await
                    .map_err(|_| DIRECT)?;
            }
            Self::Ice(_, dc, _, _) => {
                if dc.read_data_channel(&mut buf).await.map_err(|_| DIRECT)? != (1, false) {
                    return Err(DIRECT);
                }
            }
            Self::Tcp(s) if write => {
                s.write_all(&[byte]).await.map_err(|_| DIRECT)?;
                s.flush().await.map_err(|_| DIRECT)?;
            }
            Self::Tcp(s) => {
                s.read_exact(&mut buf).await.map_err(|_| DIRECT)?;
            }
            Self::Quic(stream) if write => {
                stream.send.write_all(&[byte]).await.map_err(|_| DIRECT)?
            }
            Self::Quic(stream) => {
                stream.recv.read_exact(&mut buf).await.map_err(|_| DIRECT)?;
            }
        }
        if !write && buf[0] != byte {
            return Err(DIRECT);
        }
        Ok(())
    }
    async fn select(mut self, host: bool) -> Result<Self> {
        self.marker(host, 1).await?;
        self.marker(!host, 2).await?;
        Ok(self)
    }
}

#[derive(Clone, Copy)]
pub struct Session {
    pub server: Server,
    pub id: Id,
    pub key: Key,
    pub challenge: Option<Key>,
    pub extensions: Extensions,
    pub host: bool,
}

impl Session {
    async fn stagger(&self, millis: u64) {
        #[cfg(test)]
        if self.server.force == Some("race") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(millis)).await;
    }
    async fn ice(self, tx: &mpsc::Sender<Request>, mut rx: mpsc::Receiver<Event>) -> Result<Link> {
        let Self {
            host,
            id,
            key,
            server,
            ..
        } = self;
        let offer = if host {
            match rx.recv().await {
                Some(Event::Offer { id: i, key: k, ice }) if i == id && k == key => Some(ice),
                _ => return Err(SIGNAL),
            }
        } else {
            None
        };
        let (peer, local) = timeout(SEC * 12, peer::Peer::start(offer.as_ref(), server, true))
            .await
            .map_err(|_| DIRECT)??;
        let sent = local.paths.clone();
        let req = if host {
            Request::Answer {
                id,
                key,
                ice: local,
            }
        } else {
            Request::Offer { key, ice: local }
        };
        tx.send(req).await.map_err(|_| SIGNAL)?;
        let (dc, path, max) = {
            let establish = async {
                let remote = if let Some(ice) = offer {
                    ice
                } else {
                    let Some(Event::Answer { key: k, ice }) = rx.recv().await else {
                        return Err(SIGNAL);
                    };
                    if k != key {
                        return Err(SIGNAL);
                    }
                    peer.answer(&ice).await?;
                    ice
                };
                let connection = peer.connect(None, key, true);
                tokio::pin!(connection);
                loop {
                    tokio::select! {
                        r=&mut connection=>{let(dc,path)=r?;return Ok((dc,path,remote.max))}
                        event=rx.recv()=>match event {
                            Some(Event::Extra{id:i,extra:Extra::Candidates{paths,done}}) if i==id=>peer.add(paths,done).await?,
                            _=>return Err(SIGNAL),
                        }
                    }
                }
            };
            tokio::pin!(establish);
            tokio::select! {
                r=&mut establish=>r?,
                r=peer.gather(sent,id,tx)=>{r?;establish.await?}
            }
        };
        Ok(Link::Ice(peer, dc, max, path))
    }

    pub async fn negotiate(
        self,
        tx: mpsc::Sender<Request>,
        mut incoming: mpsc::Receiver<Event>,
    ) -> Result<Link> {
        let (ice_tx, ice_rx) = mpsc::channel(12);
        let (udp_tx, udp_rx) = mpsc::channel(1);
        let ice = async {
            #[cfg(test)]
            if matches!(self.server.force, Some("tcp" | "quic")) {
                return Err(DIRECT);
            }
            let link = self.ice(&tx, ice_rx).await?;
            if self.host {
                Ok(link)
            } else {
                link.select(false).await
            }
        };
        let (tcp_tx, tcp_rx) = mpsc::channel(1);
        let tcp = async {
            #[cfg(test)]
            if self.server.force == Some("quic") {
                return Err(DIRECT);
            }
            let nonce = self.extensions.tcp.ok_or(DIRECT)?;
            self.stagger(2100).await;
            let stream = timeout(SEC * 15, tcp::connect(self, nonce, &tx, tcp_rx))
                .await
                .map_err(|_| DIRECT)?
                .map_err(|_| DIRECT)?;
            let link = Link::Tcp(Box::new(stream));
            if self.host {
                Ok(link)
            } else {
                link.select(false).await
            }
        };
        let quic = async {
            #[cfg(test)]
            if self.server.force == Some("tcp") {
                return Err(DIRECT);
            }
            let challenge = self.challenge.ok_or(DIRECT)?;
            // Keep healthy LAN connections on ICE without opening extra sockets.
            self.stagger(1400).await;
            let stream = timeout(SEC * 18, punch::connect(self, challenge, &tx, udp_rx))
                .await
                .map_err(|_| DIRECT)?
                .map_err(|_| DIRECT)?;
            let link = Link::Quic(Box::new(stream));
            if self.host {
                Ok(link)
            } else {
                link.select(false).await
            }
        };
        let choose = async {
            tokio::pin!(ice, quic, tcp);
            let (mut ice_failed, mut quic_failed, mut tcp_failed) = (false, false, false);
            loop {
                if ice_failed && quic_failed && tcp_failed {
                    return Err(DIRECT);
                }
                tokio::select! {
                    result=&mut ice,if !ice_failed=>match result {
                        Ok(l)=>break Ok(l), Err(_)=>ice_failed=true,
                    },
                    result=&mut quic,if !quic_failed=>match result {
                        Ok(l)=>break Ok(l), Err(_)=>quic_failed=true,
                    },
                    result=&mut tcp,if !tcp_failed=>match result {
                        Ok(l)=>break Ok(l), Err(_)=>tcp_failed=true,
                    },
                    msg=incoming.recv()=>match msg.ok_or(SIGNAL)? {
                        Event::Extra{id,extra:Extra::Tcp(o)} if id==self.id=>{
                            if !tcp_failed {let _=tcp_tx.try_send(o);}
                        }
                        Event::Extra{id,extra:Extra::Endpoint(o)} if id==self.id=>{
                            if !quic_failed {let _=udp_tx.try_send(o);}
                        }
                        event=>{if !ice_failed {let _=ice_tx.try_send(event);}}
                    }
                }
            }
        };
        let link = timeout(SEC * 40, choose).await.map_err(|_| DIRECT)??;
        if self.host {
            timeout(SEC * 5, link.select(true))
                .await
                .map_err(|_| DIRECT)?
        } else {
            Ok(link)
        }
    }
    pub async fn accept(
        self,
        port: u16,
        updates: mpsc::Sender<Update>,
        incoming: mpsc::Receiver<Event>,
    ) -> Result<()> {
        let (tx, mut rx) = mpsc::channel(12);
        let job = self.negotiate(tx, incoming);
        tokio::pin!(job);
        let link = loop {
            tokio::select! {
                r=&mut job=>break r?,
                Some(req)=rx.recv()=>updates.send(Update::Signal(self.id,req)).await.map_err(|_|SIGNAL)?
            }
        };
        let tcp = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|_| GAME)?;
        updates
            .send(Update::Connected(self.id, link.label()))
            .await
            .map_err(|_| SIGNAL)?;
        link.bridge(tcp).await
    }
    pub async fn guest(self, ws: &mut Ws, beat: &mut tokio::time::Interval) -> Result<Link> {
        let (tx, mut rx) = mpsc::channel(12);
        let (input, incoming) = mpsc::channel(16);
        let job = self.negotiate(tx, incoming);
        tokio::pin!(job);
        loop {
            tokio::select! {
                result=&mut job=>return result,
                Some(req)=rx.recv()=>send(ws,req).await?,
                _=beat.tick()=>send(ws,Request::Beat{}).await?,
                msg=next(ws)=>match msg?{
                    Event::Beat{}=>(),
                    Event::End{reason:f}=>return Err(reason(f)),
                    e @ (Event::Extra{..}|Event::Answer{..})=>input.try_send(e).map_err(|_|SIGNAL)?,
                    _=>return Err(SIGNAL)
                }
            }
        }
    }
}

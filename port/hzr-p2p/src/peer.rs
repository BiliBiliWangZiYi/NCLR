use super::{wire::*, *};
use bytes::Bytes;
use std::fmt::Write;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::sleep,
};
use webrtc::{
    api::{APIBuilder, setting_engine::SettingEngine},
    data::data_channel::DataChannel,
    data_channel::{
        RTCDataChannel, data_channel_init::RTCDataChannelInit,
        data_channel_state::RTCDataChannelState,
    },
    ice::network_type::NetworkType,
    ice_transport::{ice_candidate_type::RTCIceCandidateType as Kind, ice_server::RTCIceServer},
    peer_connection::{
        RTCPeerConnection, configuration::RTCConfiguration,
        peer_connection_state::RTCPeerConnectionState as State,
        sdp::session_description::RTCSessionDescription,
    },
};
const CHUNK: usize = 16384;
const INVALID: &str = "连接认证信息无效";
pub struct Peer {
    pc: Arc<RTCPeerConnection>,
    channel: Arc<RTCDataChannel>,
    trickle: bool,
}
impl Drop for Peer {
    fn drop(&mut self) {
        let pc = self.pc.clone();
        tokio::spawn(async move {
            let _ = pc.close().await;
        });
    }
}

impl Ice {
    fn collect(sdp: &str, trickle: bool) -> Result<Self> {
        let attr = |key: &str| sdp.lines().find_map(|s| s.strip_prefix(key)).ok_or(INVALID);
        let mut sha256 = [0; 32];
        let digest = attr("a=fingerprint:sha-256 ")?
            .split(':')
            .collect::<Vec<_>>();
        if digest.len() != 32 {
            return Err(INVALID);
        }
        for (out, hex) in sha256.iter_mut().zip(digest) {
            *out = u8::from_str_radix(hex, 16).map_err(|_| INVALID)?;
        }
        let mut paths = Vec::new();
        for line in sdp.lines().filter_map(|s| s.strip_prefix("a=candidate:")) {
            let c = line.split_ascii_whitespace().collect::<Vec<_>>();
            if c.len() < 8 || c[6] != "typ" || !matches!(c[7], "srflx" | "host") {
                return Err(INVALID);
            }
            if c[1] != "1" || !c[2].eq_ignore_ascii_case("udp") {
                continue;
            }
            let Ok(ip) = c[4].parse::<std::net::IpAddr>() else {
                continue;
            };
            if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
                continue;
            }
            let path = Path {
                ip,
                port: c[5].parse().map_err(|_| INVALID)?,
                priority: c[3].parse().map_err(|_| INVALID)?,
                reflexive: c[7] == "srflx",
            };
            if path.valid()
                && !paths
                    .iter()
                    .any(|q: &Path| q.ip == path.ip && q.port == path.port)
            {
                paths.push(path)
            }
        }
        paths.sort_by_key(|p| std::cmp::Reverse((p.reflexive, p.priority)));
        paths.truncate(32);
        if paths.is_empty() && !trickle {
            return Err("没有可用网络地址，请检查网络和本地网络权限");
        }
        let ice = Self {
            paths,
            user: attr("a=ice-ufrag:")?.into(),
            password: attr("a=ice-pwd:")?.into(),
            sha256,
            max: attr("a=max-message-size:")?.parse().map_err(|_| INVALID)?,
        };
        if !ice.valid(trickle) {
            return Err(INVALID);
        }
        Ok(ice)
    }
    fn description(&self, offer: bool, trickle: bool) -> Result<RTCSessionDescription> {
        if !self.valid(trickle) {
            return Err(INVALID);
        }
        let fp = self
            .sha256
            .iter()
            .map(|x| format!("{x:02X}"))
            .collect::<Vec<_>>()
            .join(":");
        let role = if offer { "actpass" } else { "active" };
        let mut s = format!(
            "v=0\r\no=- 1 1 IN IP4 0.0.0.0\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0\r\na=fingerprint:sha-256 {fp}\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 0.0.0.0\r\na=setup:{role}\r\na=mid:0\r\na=sendrecv\r\na=sctp-port:5000\r\na=max-message-size:{}\r\na=ice-ufrag:{}\r\na=ice-pwd:{}\r\n",
            self.max, self.user, self.password
        );
        for (i, p) in self.paths.iter().enumerate() {
            let kind = if p.reflexive { "srflx" } else { "host" };
            let _ = write!(
                s,
                "a=candidate:{i} 1 udp {} {} {} typ {kind}\r\n",
                p.priority, p.ip, p.port
            );
        }
        if !trickle {
            s.push_str("a=end-of-candidates\r\n");
        }
        if offer {
            RTCSessionDescription::offer(s)
        } else {
            RTCSessionDescription::answer(s)
        }
        .map_err(|_| INVALID)
    }
}

impl Peer {
    pub async fn start(offer: Option<&Ice>, server: Server, trickle: bool) -> Result<(Self, Ice)> {
        let urls: Vec<String> = std::iter::once(server.stun)
            .chain(server.secondary)
            .map(str::to_owned)
            .collect();
        if urls
            .iter()
            .any(|stun| !stun.starts_with("stun:") || stun.contains(['@', '?', '/']))
        {
            return Err(INVALID);
        }
        let mut settings = SettingEngine::default();
        settings.detach_data_channels();
        settings.set_network_types(vec![NetworkType::Udp4, NetworkType::Udp6]);
        settings.set_sctp_max_message_size_can_receive(CHUNK as u32);
        settings.set_ice_timeouts(Some(SEC * 5), Some(SEC * 12), Some(SEC * 2));
        let api = APIBuilder::new().with_setting_engine(settings).build();
        let config = RTCConfiguration {
            ice_servers: vec![RTCIceServer {
                urls,
                ..Default::default()
            }],
            ..Default::default()
        };
        let pc = Arc::new(api.new_peer_connection(config).await.map_err(|_| DIRECT)?);
        pc.on_data_channel(Box::new(|dc| {
            Box::pin(async move {
                let _ = dc.close().await;
            })
        }));
        let channel = pc
            .create_data_channel(
                "nclr",
                Some(RTCDataChannelInit {
                    negotiated: Some(0),
                    ordered: Some(true),
                    ..Default::default()
                }),
            )
            .await
            .map_err(|_| DIRECT)?;
        let peer = Self {
            pc,
            channel,
            trickle,
        };
        let pc = &peer.pc;
        let desc = if let Some(remote) = offer {
            pc.set_remote_description(remote.description(true, trickle)?)
                .await
                .map_err(|_| INVALID)?;
            pc.create_answer(None).await
        } else {
            pc.create_offer(None).await
        }
        .map_err(|_| DIRECT)?;
        let mut done = pc.gathering_complete_promise().await;
        pc.set_local_description(desc).await.map_err(|_| DIRECT)?;
        // Coalesce fast LAN candidates before the first ICE checklist tick.
        // A slow STUN transaction must not block the other side's gatherer.
        let grace = if trickle {
            Duration::from_millis(35)
        } else {
            SEC * 7
        };
        let _ = timeout(grace, done.recv()).await;
        let local = Ice::collect(&pc.local_description().await.ok_or(DIRECT)?.sdp, trickle)?;
        Ok((peer, local))
    }
    pub async fn add(&self, paths: Vec<Path>, done: bool) -> Result<()> {
        use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
        for p in paths {
            if !p.valid() {
                return Err(INVALID);
            }
            let kind = if p.reflexive { "srflx" } else { "host" };
            let candidate = format!(
                "candidate:{} 1 udp {} {} {} typ {}",
                p.port, p.priority, p.ip, p.port, kind
            );
            self.pc
                .add_ice_candidate(RTCIceCandidateInit {
                    candidate,
                    ..Default::default()
                })
                .await
                .map_err(|_| INVALID)?;
        }
        if done {
            self.pc
                .add_ice_candidate(Default::default())
                .await
                .map_err(|_| INVALID)?;
        }
        Ok(())
    }
    pub async fn gather(
        &self,
        mut sent: Vec<Path>,
        id: Id,
        tx: &mpsc::Sender<Request>,
    ) -> Result<()> {
        use webrtc::ice_transport::ice_gathering_state::RTCIceGatheringState;
        let start = tokio::time::Instant::now();
        let mut batches = 0;
        loop {
            sleep(Duration::from_millis(if sent.is_empty() {
                40
            } else {
                150
            }))
            .await;
            let complete = self.pc.ice_gathering_state() == RTCIceGatheringState::Complete;
            let local = Ice::collect(&self.pc.local_description().await.ok_or(DIRECT)?.sdp, true)?;
            let mut paths = Vec::new();
            for p in local.paths {
                if sent.len() < 32 && !sent.iter().any(|q| q.ip == p.ip && q.port == p.port) {
                    sent.push(p.clone());
                    paths.push(p);
                }
            }
            let done = complete || sent.len() == 32 || batches == 7 || start.elapsed() >= SEC * 8;
            if !paths.is_empty() || done {
                tx.send(Request::Extra {
                    id,
                    extra: Extra::Candidates { paths, done },
                })
                .await
                .map_err(|_| SIGNAL)?;
                batches += 1;
            }
            if done {
                return Ok(());
            }
        }
    }
    pub async fn answer(&self, remote: &Ice) -> Result<()> {
        self.pc
            .set_remote_description(remote.description(false, self.trickle)?)
            .await
            .map_err(|_| INVALID)
    }
    pub async fn connect(
        &self,
        answer: Option<&Ice>,
        key: Key,
        has_stun: bool,
    ) -> Result<(Arc<DataChannel>, &'static str)> {
        if let Some(remote) = answer {
            self.answer(remote).await?;
        }
        let failed = if has_stun {
            DIRECT
        } else {
            "未取得 STUN 地址且直连失败，请检查网络或更换房主"
        };
        timeout(SEC * 20, async {
            while self.channel.ready_state() != RTCDataChannelState::Open {
                if self.failed() {
                    return Err(failed);
                }
                sleep(Duration::from_millis(20)).await;
            }
            let pair = self
                .pc
                .dtls_transport()
                .ice_transport()
                .get_selected_candidate_pair()
                .await
                .ok_or(failed)?;
            for c in [&pair.local, &pair.remote] {
                if !matches!(c.typ, Kind::Host | Kind::Srflx | Kind::Prflx) {
                    return Err(INVALID);
                }
            }
            let path = if pair.remote.address.contains(':') {
                "IPv6 直连"
            } else if pair.remote.typ == Kind::Host && pair.local.typ == Kind::Host {
                "IPv4 直连"
            } else {
                "IPv4 打洞"
            };
            let dc = self.channel.detach().await.map_err(|_| DIRECT)?;
            // Bind the sole negotiated stream to the approved WSS exchange before opening TCP.
            let mut token = [0; 32];
            dc.write(&Bytes::copy_from_slice(&key))
                .await
                .map_err(|_| DIRECT)?;
            if dc
                .read_data_channel(&mut token)
                .await
                .map_err(|_| INVALID)?
                != (32, false)
                || token != key
            {
                return Err(INVALID);
            }
            Ok((dc, path))
        })
        .await
        .map_err(|_| failed)?
    }
    fn failed(&self) -> bool {
        matches!(self.pc.connection_state(), State::Failed | State::Closed)
    }
    pub async fn bridge(&self, dc: Arc<DataChannel>, mut tcp: TcpStream, max: u32) -> Result<()> {
        let _ = tcp.set_nodelay(true);
        let (mut rd, mut wr) = tcp.split();
        let send = async {
            let mut buf = vec![0; CHUNK.min(max as usize)];
            loop {
                while dc.buffered_amount() > 256 * 1024 - buf.len() {
                    sleep(Duration::from_millis(4)).await;
                }
                let n = rd.read(&mut buf).await.map_err(|_| GAME)?;
                dc.write(&Bytes::copy_from_slice(&buf[..n]))
                    .await
                    .map_err(|_| DIRECT)?;
                if n == 0 {
                    return Ok::<(), &str>(());
                }
            }
        };
        let recv = async {
            let mut buf = vec![0; CHUNK];
            loop {
                let (n, text) = dc.read_data_channel(&mut buf).await.map_err(|_| DIRECT)?;
                if text {
                    return Err(INVALID);
                }
                if n == 0 {
                    wr.shutdown().await.map_err(|_| GAME)?;
                    return Ok::<(), &str>(());
                }
                wr.write_all(&buf[..n]).await.map_err(|_| GAME)?;
            }
        };
        tokio::pin!(send, recv);
        tokio::select! {
        r=&mut send=>{r?;let _=timeout(SEC*5,recv).await;}
        r=&mut recv=>{r?;let _=timeout(SEC*5,send).await;}
        _=async{while !self.failed(){sleep(SEC).await}}=>return Err(DIRECT)
        }
        let _ = timeout(SEC * 2, async {
            while dc.buffered_amount() > 0 {
                sleep(Duration::from_millis(10)).await
            }
        })
        .await;
        Ok(())
    }
}

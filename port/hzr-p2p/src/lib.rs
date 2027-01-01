//! The game owns a Room; dropping it tears down all approved peers. Joining
//! blocks only Horizon's existing network thread, never the menu or game tick.
mod direct;
mod peer;
mod punch;
mod tcp;
mod wire;
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    net::{TcpListener, TcpStream},
    runtime::Runtime,
    sync::{mpsc, watch},
    task::JoinSet,
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, protocol::WebSocketConfig},
};
use wire::{Event, Failure, Ice, Id, Key, MAX, Request};
pub use wire::{Mismatch, Version};
type Result<T> = std::result::Result<T, &'static str>;
const SEC: Duration = Duration::from_secs(1);
const SIGNAL: &str = "信令服务不可用";
const DIRECT: &str = "无法 P2P 直连，请切换网络或尝试更换房主";
const LOBBY_TIMEOUT: &str = "房间成员验证超时。请确认房主已更新启动器、保持游戏在前台且能连接社区，再重新加入。";
const GAME: &str = "游戏服务端连接失败";
fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("nclr-direct")
            .enable_all()
            .build()
            .unwrap()
    })
}
#[derive(Clone, Copy)]
struct Server {
    url: &'static str,
    stun: &'static str,
    secondary: Option<&'static str>,
    max_wire: u8,
    #[cfg(test)]
    force: Option<&'static str>,
}
const SERVER: Server = Server {
    url: "wss://nclauncher.top/direct/v1",
    stun: "stun:nclauncher.top:3478",
    secondary: option_env!("NCLR_DIRECT_STUN2"),
    max_wire: 3,
    #[cfg(test)]
    force: None,
};
type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;
async fn dial(server: Server, version: &mut Version, diagnostics: bool) -> Result<Ws> {
    // Opt in on the upgrade, keeping strict legacy Host/Join bodies unchanged.
    let query = if diagnostics { "?hmod=1" } else { "" };
    // Downgrade only before sending any room operation. Never retry Join.
    if let Some(base) = server.url.strip_suffix("/v1") {
        for wire in (2..=server.max_wire).rev() {
            if let Ok(Ok(socket)) = timeout(SEC * 5, open(&format!("{base}/v{wire}{query}"))).await
            {
                version.wire = wire;
                return Ok(socket);
            }
        }
    }
    version.wire = 1;
    open(&format!("{}{query}", server.url)).await
}
async fn open(url: &str) -> Result<Ws> {
    let config = WebSocketConfig::default()
        .max_frame_size(Some(MAX))
        .max_message_size(Some(MAX));
    let (ws, _) = timeout(
        SEC * 10,
        tokio_tungstenite::connect_async_with_config(url, Some(config), true),
    )
    .await
    .map_err(|_| SIGNAL)?
    .map_err(|_| SIGNAL)?;
    Ok(ws)
}
async fn send(ws: &mut Ws, req: Request) -> Result<()> {
    let s = serde_json::to_string(&req).map_err(|_| SIGNAL)?;
    timeout(SEC * 4, ws.send(Message::Text(s.into())))
        .await
        .map_err(|_| SIGNAL)?
        .map_err(|_| SIGNAL)
}
async fn next(ws: &mut Ws) -> Result<Event> {
    let Some(Ok(Message::Text(s))) = ws.next().await else {
        return Err(SIGNAL);
    };
    serde_json::from_str(&s).map_err(|_| SIGNAL)
}
fn reason(f: Failure) -> &'static str {
    match f {
        Failure::Missing => "房间不存在或已过期",
        Failure::Denied => "房主拒绝加入",
        Failure::Closed => "房主已离开或房间已关闭",
        Failure::Full => "房间已满",
        Failure::Version => {
            "房间未提供差异详情。请与房主核对游戏版本和双方必需的 .hmod 版本，调整后重启游戏再加入。"
        }
        Failure::Kicked => "已被移出房间",
        Failure::Timeout => "等待确认超时",
        Failure::Busy => "信令服务繁忙",
        Failure::Invalid => "无效的联机请求",
    }
}
#[derive(Clone)]
pub struct Player {
    /// A room-scoped fingerprint, never the raw credential or a player nickname.
    pub ticket_hash: Option<String>,
    pub name: String,
    pub state: &'static str,
    pub connected: bool,
}
#[derive(Clone, Default)]
pub struct Status {
    pub code: Option<String>,
    pub members: BTreeMap<Id, Player>,
    pub notice: &'static str,
    pub closed: bool,
}
pub struct Room {
    commands: mpsc::Sender<Request>,
    status: watch::Receiver<Status>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Room {
    fn drop(&mut self) {
        self.task.abort()
    }
}
impl Room {
    pub fn create(game_port: u16, version: Version) -> Self {
        Self::start(game_port, version, SERVER, false)
    }
    pub fn create_lobby(game_port: u16, version: Version) -> Self {
        Self::start(game_port, version, SERVER, true)
    }
    fn start(port: u16, version: Version, server: Server, lobby: bool) -> Self {
        let (commands, rx) = mpsc::channel(16);
        let (tx, status) = watch::channel(Status {
            notice: "正在创建房间",
            ..Default::default()
        });
        let mut stop = lifetime().subscribe();
        let task = runtime().spawn(async move {
            let err = tokio::select! {
                _ = stop.changed() => "应用已进入后台，请重新创建房间",
                result = host(port, version, server, rx, &tx, lobby) => result.err().unwrap_or(SIGNAL),
            };
            tx.send_modify(|s| {
                s.code = None;
                s.notice = err;
                s.closed = true;
                s.members.clear()
            });
        });
        Self {
            commands,
            status,
            task,
        }
    }
    pub fn status(&self) -> Status {
        self.status.borrow().clone()
    }
    pub fn approve(&self, id: Id) -> bool {
        self.commands.try_send(Request::Admit { id }).is_ok()
    }
    pub fn remove(&self, id: Id) -> bool {
        self.commands.try_send(Request::Remove { id }).is_ok()
    }
}
fn ticket_hash(ticket: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, ticket.as_bytes());
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
enum Update {
    Signal(Id, Request),
    Answer(Id, Key, Ice),
    Connected(Id, &'static str),
}
async fn host(
    port: u16,
    version: Version,
    server: Server,
    mut commands: mpsc::Receiver<Request>,
    tx: &watch::Sender<Status>,
    lobby: bool,
) -> Result<()> {
    if port == 0 {
        return Err(GAME);
    }
    let mut version = version;
    let mut ws = dial(server, &mut version, false).await?;
    let request = if lobby {
        Request::LobbyHost { version }
    } else {
        Request::Host { version }
    };
    send(&mut ws, request).await?;
    let mut heartbeat = tokio::time::interval(SEC * 12);
    let mut online = true;
    let mut last = tokio::time::Instant::now();
    let (updates, mut events) = mpsc::channel(16);
    let mut tasks = JoinSet::new();
    let mut inputs = BTreeMap::<Id, mpsc::Sender<Event>>::new();
    let mut active = BTreeMap::<Id, tokio::task::AbortHandle>::new();
    loop {
        let mut out = None;
        let mut remove = None;
        tokio::select! {
        item=next(&mut ws),if online=>{
        last=tokio::time::Instant::now();
        match item{
        Ok(Event::Created{code})=>tx.send_modify(|s|{s.code=Some(code);s.notice=""}),
        Ok(Event::Pending{id,name}) if !lobby => {
            if tx.borrow().members.len() >= 7 {out=Some(Request::Remove{id})}
            else {tx.send_modify(|s|{s.members.insert(id,Player{name,state:"申请加入",connected:false,ticket_hash:None});});}
        }
        Ok(Event::LobbyPending{id,name,ticket}) if lobby => {
            let hash = ticket_hash(&ticket);
            let duplicate = tx.borrow().members.values().any(|m|m.ticket_hash.as_ref()==Some(&hash));
            if duplicate || ticket.len()!=43 || tx.borrow().members.len()>=7 {
                out=Some(Request::Remove{id});
            } else {
                tx.send_modify(|s|{s.members.insert(id,Player{name,state:"验证成员",connected:false,ticket_hash:Some(hash)});});
            }
        }
        Ok(Event::Begin{id,key,challenge,extensions})=>{
            if !tx.borrow().members.get(&id).is_some_and(|p|p.state=="连接中") || active.contains_key(&id){continue}
            let (input,incoming)=mpsc::channel(16);
            inputs.insert(id,input);
            let updates=updates.clone();
            let session=direct::Session{server,id,key,challenge,extensions:extensions.unwrap_or_default(),host:true};
            let task=tasks.spawn(async move{(id,session.accept(port,updates,incoming,lobby).await)});
            active.insert(id,task);
        }
        Ok(e @ Event::Extra{id,..})=>{if let Some(input)=inputs.get(&id){let _=input.try_send(e);}}
        Ok(e @ Event::Offer{id,..}) if inputs.contains_key(&id)=>{let _=inputs[&id].try_send(e);}
        Ok(Event::Offer{id,key,ice})=>{
        if !tx.borrow().members.contains_key(&id){continue}
        if !tx.borrow().members.get(&id).is_some_and(|p|p.state=="连接中")||active.contains_key(&id){return Err(SIGNAL)}
        let updates=updates.clone();
        let task=tasks.spawn(async move{(id,accept(port,ice,key,server,id,updates,lobby).await)});
        active.insert(id,task);
        }
        Ok(Event::Left{id})=>{
        // A lost signaling connection must not tear down a live data channel.
        if !tx.borrow().members.get(&id).is_some_and(|p|p.connected){remove=Some(id)}
        }
        Ok(Event::Beat{})=>(),
        Ok(Event::End{reason:f})=>return Err(reason(f)),
        _=>online=false
        }
        }
        Some(command)=commands.recv()=>match command{
        Request::Admit{id} if online && tx.borrow().members.get(&id).is_some_and(|p|matches!(p.state,"申请加入"|"验证成员"))=>{
        tx.send_modify(|s|s.members.get_mut(&id).unwrap().state="连接中");
        out=Some(Request::Admit{id});
        }
        Request::Remove{id}=>{remove=Some(id);out=Some(Request::Remove{id})}
        _=>()
        },
        Some(update)=events.recv()=>match update{
        Update::Signal(id,req) if active.contains_key(&id)=>out=Some(req),
        Update::Answer(id,key,ice) if active.contains_key(&id)=>out=Some(Request::Answer{id,key,ice}),
        Update::Connected(id,path)=>tx.send_modify(|s|if let Some(p)=s.members.get_mut(&id){p.state=path;p.connected=true}),
        _=>()
        },
        Some(Ok((id,result)))=tasks.join_next()=>{
        if let Err(err)=result{tx.send_modify(|s|s.notice=err)}
        remove=Some(id);out=Some(Request::Remove{id})
        },
        _=heartbeat.tick(),if online=>{
        if last.elapsed()>SEC*40{online=false}else{out=Some(Request::Beat{})}
        }
        }
        if let Some(id) = remove {
            inputs.remove(&id);
            if let Some(task) = active.remove(&id) {
                task.abort()
            }
            tx.send_modify(|s| {
                s.members.remove(&id);
            });
        }
        if online && let Some(req) = out {
            online = send(&mut ws, req).await.is_ok()
        }
        if !online {
            if active.is_empty() {
                return Err(SIGNAL);
            }
            tx.send_modify(|s| {
                s.notice = "信令中断，仅保留现有直连";
                s.code = None;
                s.members.retain(|id, _| active.contains_key(id));
            });
        }
    }
}
// Only host bridges that passed lobby admission and transport negotiation register.
// The game consumes this exact socket pair once, after the bridge writes its first
// byte. A loopback address, a claimed player name or a handshake field is not proof.
type Endpoints = (SocketAddr, SocketAddr);
static LOBBY_BRIDGES: Mutex<BTreeMap<Endpoints, Arc<()>>> = Mutex::new(BTreeMap::new());

struct LobbyBridge(Endpoints, Arc<()>);

impl Drop for LobbyBridge {
    fn drop(&mut self) {
        let mut bridges = LOBBY_BRIDGES.lock().unwrap_or_else(|e| e.into_inner());
        if bridges
            .get(&self.0)
            .is_some_and(|id| Arc::ptr_eq(id, &self.1))
        {
            bridges.remove(&self.0);
        }
    }
}

async fn connect_game(port: u16, lobby: bool) -> Result<(TcpStream, Option<LobbyBridge>)> {
    let tcp = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|_| GAME)?;
    let guard = if lobby {
        let pair = (
            tcp.local_addr().map_err(|_| GAME)?,
            tcp.peer_addr().map_err(|_| GAME)?,
        );
        let id = Arc::new(());
        LOBBY_BRIDGES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(pair, id.clone());
        Some(LobbyBridge(pair, id))
    } else {
        None
    };
    Ok((tcp, guard))
}

/// Called on the integrated server's accepted side of a local bridge.
pub fn claim_lobby_stream(stream: &std::net::TcpStream) -> bool {
    let (Ok(peer), Ok(local)) = (stream.peer_addr(), stream.local_addr()) else {
        return false;
    };
    peer.ip().is_loopback()
        && local.ip().is_loopback()
        && LOBBY_BRIDGES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(peer, local))
            .is_some()
}

async fn accept(
    port: u16,
    ice: Ice,
    key: Key,
    server: Server,
    id: Id,
    tx: mpsc::Sender<Update>,
    lobby: bool,
) -> Result<()> {
    let (peer, answer) = timeout(SEC * 12, peer::Peer::start(Some(&ice), server, false))
        .await
        .map_err(|_| DIRECT)??;
    let stun = answer.paths.iter().any(|p| p.reflexive);
    tx.send(Update::Answer(id, key, answer))
        .await
        .map_err(|_| SIGNAL)?;
    let (dc, path) = peer.connect(None, key, stun).await?;
    let (tcp, _bridge) = connect_game(port, lobby).await?;
    tx.send(Update::Connected(id, path))
        .await
        .map_err(|_| SIGNAL)?;
    peer.bridge(dc, tcp, ice.max).await
}

pub struct Tunnel {
    pub port: u16,
    pub token: Vec<u8>,
}
pub fn is_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
}
#[derive(Debug, PartialEq, Eq)]
pub enum JoinError {
    Message(&'static str),
    /// None when the service only supports the original Version refusal.
    Incompatible(Option<Mismatch>),
}

impl From<&'static str> for JoinError {
    fn from(message: &'static str) -> Self {
        Self::Message(message)
    }
}

impl JoinError {
    pub fn summary(&self) -> &'static str {
        match self {
            Self::Message(message) => message,
            Self::Incompatible(_) => reason(Failure::Version),
        }
    }
}

pub fn join(
    code: &str,
    name: &str,
    version: Version,
    progress: impl FnMut(&str) -> bool,
) -> Result<Tunnel> {
    join_detailed(code, name, version, progress).map_err(|error| error.summary())
}

pub fn join_detailed(
    code: &str,
    name: &str,
    version: Version,
    progress: impl FnMut(&str) -> bool,
) -> std::result::Result<Tunnel, JoinError> {
    join_with_ticket(code, name, version, None, progress)
}

pub fn join_with_ticket(
    code: &str,
    name: &str,
    version: Version,
    ticket: Option<&str>,
    mut progress: impl FnMut(&str) -> bool,
) -> std::result::Result<Tunnel, JoinError> {
    if !is_code(code) {
        return Err("请输入六位邀请码".into());
    }
    let (status, mut rx) = watch::channel("正在查找房间");
    runtime().block_on(async {
        let job = guest_with_ticket(code, name, version, SERVER, &status, ticket);
        tokio::pin!(job);
        let mut tick = tokio::time::interval(Duration::from_millis(300));
        loop {
            tokio::select! {
            r=&mut job=>return r,
            _=tick.tick()=>if !progress(&rx.borrow_and_update()){return Err("已取消".into())}
            }
        }
    })
}
#[cfg(test)]
async fn guest(
    code: &str,
    name: &str,
    version: Version,
    server: Server,
    status: &watch::Sender<&'static str>,
) -> std::result::Result<Tunnel, JoinError> {
    guest_with_ticket(code, name, version, server, status, None).await
}
async fn guest_with_ticket(
    code: &str,
    name: &str,
    version: Version,
    server: Server,
    status: &watch::Sender<&'static str>,
    ticket: Option<&str>,
) -> std::result::Result<Tunnel, JoinError> {
    let mut stop = lifetime().subscribe();
    let mut version = version;
    let mut ws = dial(server, &mut version, true).await?;
    let request = match ticket {
        None => Request::Join {
            version,
            code: code.into(),
            name: name.into(),
        },
        Some(ticket) => Request::LobbyJoin {
            version,
            code: code.into(),
            name: name.into(),
            ticket: ticket.into(),
        },
    };
    send(&mut ws, request).await?;
    let mut beat = tokio::time::interval(SEC * 12);
    let deadline = tokio::time::sleep(SEC * 100);
    tokio::pin!(deadline);
    let mut pending = None;
    let mut waiting_for_lobby = false;
    let link = loop {
        tokio::select! {
        _=stop.changed()=>return Err("应用进入后台".into()),
        _=&mut deadline=>return Err(if waiting_for_lobby {LOBBY_TIMEOUT} else {"等待房主确认超时"}.into()),
        _=beat.tick()=>send(&mut ws,Request::Beat{}).await?,
        event=next(&mut ws)=>match event?{
        Event::Waiting{}=>{
            waiting_for_lobby=ticket.is_some();
            status.send_replace(if waiting_for_lobby {"正在等待房主验证社区房间成员资格"} else {"等待房主确认"});
        }
        Event::End{reason:Failure::Timeout} if waiting_for_lobby=>return Err(LOBBY_TIMEOUT.into()),
        Event::Begin{id,key,challenge,extensions} if pending.is_none()=>{
            status.send_replace("正在协商直连路径");
            let session=direct::Session{server,id,key,challenge,extensions:extensions.unwrap_or_default(),host:false};
            tokio::select!{
                _=stop.changed()=>return Err("应用进入后台".into()),
                result=session.guest(&mut ws,&mut beat)=>break result?
            }
        }
        Event::Go{key,..} if pending.is_none()=>{
        waiting_for_lobby=false;
        status.send_replace("正在建立点对点连接");
        let (peer,ice)=timeout(SEC*12,peer::Peer::start(None,server,false)).await.map_err(|_|DIRECT)??;
        let stun=ice.paths.iter().any(|p|p.reflexive);
        send(&mut ws,Request::Offer{key,ice}).await?;
        pending=Some((peer,key,stun));
        }
        Event::Answer{key,ice}=>{
        let (peer,expected,stun)=pending.take().ok_or(SIGNAL)?;
        if key!=expected{return Err(SIGNAL.into())}
        let (dc,path)=peer.connect(Some(&ice),key,stun).await?;
        break direct::Link::Ice(peer,dc,ice.max,path)
        }
        Event::Incompatible{detail} if pending.is_none()=>{
            return Err(JoinError::Incompatible(detail.valid().then_some(detail)));
        }
        Event::End{reason:Failure::Version}=>return Err(JoinError::Incompatible(None)),
        Event::End{reason:f}=>return Err(reason(f).into()),
        Event::Beat{}=>(),
        _=>return Err(SIGNAL.into())
        }
        }
    };

    status.send_replace("正在加入世界");
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| GAME)?;
    let port = listener.local_addr().map_err(|_| GAME)?.port();
    let mut token = [0; 32];
    getrandom::fill(&mut token).map_err(|_| GAME)?;
    let _ = send(&mut ws, Request::Ready {}).await;
    tokio::spawn(async move {
        let local = async {
            loop {
                let (mut tcp, _) = listener.accept().await.ok()?;
                let mut proof = [0; 32];
                if matches!(timeout(SEC, tcp.read_exact(&mut proof)).await, Ok(Ok(_)))
                    && proof == token
                {
                    return Some(tcp);
                }
            }
        };
        let Ok(Some(tcp)) = timeout(SEC * 10, local).await else {
            return;
        };
        drop(listener);
        let data = link.bridge(tcp);
        tokio::pin!(data);
        let mut online = true;
        loop {
            tokio::select! {
            _=stop.changed()=>break,
            _=&mut data=>break,
            _=beat.tick(),if online=>online=send(&mut ws,Request::Beat{}).await.is_ok(),
            event=next(&mut ws),if online=>match event{
            Ok(Event::End{reason:Failure::Kicked})=>break,Ok(Event::End{..})|Err(_)=>online=false,_=>()
            }
            }
        }
    });
    Ok(Tunnel {
        port,
        token: token.to_vec(),
    })
}

#[cfg(test)]
mod tests;

// The iOS shell owns UIKit. Pass only the six-digit value, never room credentials.
type InviteAction = extern "C" fn(u32, bool);
static INVITE: OnceLock<InviteAction> = OnceLock::new();
#[unsafe(no_mangle)]
pub extern "C" fn nclr_direct_install(callback: InviteAction) {
    let _ = INVITE.set(callback);
}
pub fn invite_action(code: &str, share: bool) {
    if is_code(code)
        && let Some(callback) = INVITE.get()
    {
        callback(code.parse().unwrap(), share);
    }
}
fn lifetime() -> &'static watch::Sender<()> {
    static STOP: OnceLock<watch::Sender<()>> = OnceLock::new();
    STOP.get_or_init(|| watch::channel(()).0)
}
#[unsafe(no_mangle)]
pub extern "C" fn nclr_direct_background() {
    lifetime().send_replace(());
}

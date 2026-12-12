//! The game owns a Room; dropping it tears down all approved peers. Joining
//! blocks only Horizon's existing network thread, never the menu or game tick.
mod peer;
mod wire;
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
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
pub use wire::Version;
use wire::{Event, Failure, Ice, Id, Key, MAX, Request};
type Result<T> = std::result::Result<T, &'static str>;
const SEC: Duration = Duration::from_secs(1);
const SIGNAL: &str = "信令服务不可用";
const DIRECT: &str = "无法 P2P 直连，请切换网络或尝试更换房主";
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
}
const SERVER: Server = Server {
    url: "wss://nclauncher.top/direct/v1",
    stun: "stun:nclauncher.top:3478",
};
type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;
async fn dial(server: Server) -> Result<Ws> {
    let config = WebSocketConfig::default()
        .max_frame_size(Some(MAX))
        .max_message_size(Some(MAX));
    let (ws, _) = timeout(
        SEC * 10,
        tokio_tungstenite::connect_async_with_config(server.url, Some(config), true),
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
        Failure::Version => "游戏版本或必需模组不兼容",
        Failure::Kicked => "已被移出房间",
        Failure::Timeout => "等待确认超时",
        Failure::Busy => "信令服务繁忙",
        Failure::Invalid => "无效的联机请求",
    }
}
#[derive(Clone)]
pub struct Player {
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
        Self::start(game_port, version, SERVER)
    }
    fn start(port: u16, version: Version, server: Server) -> Self {
        let (commands, rx) = mpsc::channel(16);
        let (tx, status) = watch::channel(Status {
            notice: "正在创建房间",
            ..Default::default()
        });
        let mut stop = lifetime().subscribe();
        let task = runtime().spawn(async move {
            let err = tokio::select! {
                _ = stop.changed() => "应用已进入后台，请重新创建房间",
                result = host(port, version, server, rx, &tx) => result.err().unwrap_or(SIGNAL),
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
enum Update {
    Answer(Id, Key, Ice),
    Connected(Id, &'static str),
}
async fn host(
    port: u16,
    version: Version,
    server: Server,
    mut commands: mpsc::Receiver<Request>,
    tx: &watch::Sender<Status>,
) -> Result<()> {
    if port == 0 {
        return Err(GAME);
    }
    let mut ws = dial(server).await?;
    send(&mut ws, Request::Host { version }).await?;
    let mut heartbeat = tokio::time::interval(SEC * 12);
    let mut online = true;
    let mut last = tokio::time::Instant::now();
    let (updates, mut events) = mpsc::channel(16);
    let mut tasks = JoinSet::new();
    let mut active = BTreeMap::<Id, tokio::task::AbortHandle>::new();
    loop {
        let mut out = None;
        let mut remove = None;
        tokio::select! {
        item=next(&mut ws),if online=>{
        last=tokio::time::Instant::now();
        match item{
        Ok(Event::Created{code})=>tx.send_modify(|s|{s.code=Some(code);s.notice=""}),
        Ok(Event::Pending{id,name})=>{
        if tx.borrow().members.len()>=7{out=Some(Request::Remove{id})}
        else{tx.send_modify(|s|{s.members.insert(id,Player{name,state:"申请加入",connected:false});})}
        }
        Ok(Event::Offer{id,key,ice})=>{
        if !tx.borrow().members.get(&id).is_some_and(|p|p.state=="连接中")||active.contains_key(&id){return Err(SIGNAL)}
        let updates=updates.clone();
        let task=tasks.spawn(async move{(id,accept(port,ice,key,server,id,updates).await)});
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
        Request::Admit{id} if online && tx.borrow().members.get(&id).is_some_and(|p|p.state=="申请加入")=>{
        tx.send_modify(|s|s.members.get_mut(&id).unwrap().state="连接中");
        out=Some(Request::Admit{id});
        }
        Request::Remove{id}=>{remove=Some(id);out=Some(Request::Remove{id})}
        _=>()
        },
        Some(update)=events.recv()=>match update{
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
async fn accept(
    port: u16,
    ice: Ice,
    key: Key,
    server: Server,
    id: Id,
    tx: mpsc::Sender<Update>,
) -> Result<()> {
    let (peer, answer) = timeout(SEC * 12, peer::Peer::start(Some(&ice), server.stun))
        .await
        .map_err(|_| DIRECT)??;
    let stun = answer.paths.iter().any(|p| p.reflexive);
    tx.send(Update::Answer(id, key, answer))
        .await
        .map_err(|_| SIGNAL)?;
    let (dc, path) = peer.connect(None, key, stun).await?;
    let tcp = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|_| GAME)?;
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
pub fn join(
    code: &str,
    name: &str,
    version: Version,
    mut progress: impl FnMut(&str) -> bool,
) -> Result<Tunnel> {
    if !is_code(code) {
        return Err("请输入六位邀请码");
    }
    let (status, mut rx) = watch::channel("正在查找房间");
    runtime().block_on(async {
        let job = guest(code, name, version, SERVER, &status);
        tokio::pin!(job);
        let mut tick = tokio::time::interval(Duration::from_millis(300));
        loop {
            tokio::select! {
            r=&mut job=>return r,
            _=tick.tick()=>if !progress(&rx.borrow_and_update()){return Err("已取消")}
            }
        }
    })
}
async fn guest(
    code: &str,
    name: &str,
    version: Version,
    server: Server,
    status: &watch::Sender<&'static str>,
) -> Result<Tunnel> {
    let mut stop = lifetime().subscribe();
    let mut ws = dial(server).await?;
    send(
        &mut ws,
        Request::Join {
            version,
            code: code.into(),
            name: name.into(),
        },
    )
    .await?;
    let mut beat = tokio::time::interval(SEC * 12);
    let deadline = tokio::time::sleep(SEC * 100);
    tokio::pin!(deadline);
    let mut pending = None;
    let (peer, key, ice, stun) = loop {
        tokio::select! {
        _=stop.changed()=>return Err("应用进入后台"),
        _=&mut deadline=>return Err("等待房主确认超时"),
        _=beat.tick()=>send(&mut ws,Request::Beat{}).await?,
        event=next(&mut ws)=>match event?{
        Event::Waiting{}=>{status.send_replace("等待房主确认");}
        Event::Go{key,..} if pending.is_none()=>{
        status.send_replace("正在建立点对点连接");
        let (peer,ice)=timeout(SEC*12,peer::Peer::start(None,server.stun)).await.map_err(|_|DIRECT)??;
        let stun=ice.paths.iter().any(|p|p.reflexive);
        send(&mut ws,Request::Offer{key,ice}).await?;
        pending=Some((peer,key,stun));
        }
        Event::Answer{key,ice}=>{
        let (peer,expected,stun)=pending.take().ok_or(SIGNAL)?;
        if key!=expected{return Err(SIGNAL)}
        break (peer,key,ice,stun)
        }
        Event::End{reason:f}=>return Err(reason(f)),
        Event::Beat{}=>(),
        _=>return Err(SIGNAL)
        }
        }
    };
    let (dc, _) = peer.connect(Some(&ice), key, stun).await?;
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
        let data = peer.bridge(dc, tcp, ice.max);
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

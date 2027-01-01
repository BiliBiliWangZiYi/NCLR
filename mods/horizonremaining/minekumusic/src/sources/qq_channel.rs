//! QQ 音乐 App 扫码登录 MQTT5 over WebSocket 安全通道（对应上游 `QqAppChannel.kt` 与 `ProviderQrLogin.kt` 的 `QqQrLogin`）。
//!
//! 安全约束与上游完全一致：
//! - 只连接固定 TLS 主机 `mu.y.qq.com:443`，路由后缀 `0x9c/0x9d` 仅允许 `[A-Za-z0-9_.:-]{1,128}` 拼到同主机路径 `/ws/handshake/{server}`，绝不换主机；
//! - WebSocket 校验 `101`、`Sec-WebSocket-Accept`（SHA-1 + GUID）、`Sec-WebSocket-Protocol: mqtt`、`Upgrade: websocket`；
//! - 客户端帧全部掩码；服务端帧禁止掩码、禁止 RSV 位，帧/聚合消息上限 1 MiB，头部握手上限 16 KiB；
//! - 任何错误日志/返回均不携带 Cookie、ticket、musickey 或二维码密钥。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::music::model::MusicSource;

use super::accounts::NativeAccount;
use super::cookie::{CookieJar, now_epoch_ms};
use super::crypto::{random_bytes, sha1_base64};
use super::http::AuthHttp;
use super::qq::QqAppSession;
use super::{gson_i64, gson_str, obj};

const HOST: &str = "mu.y.qq.com";
const MAX_WS: usize = 1024 * 1024;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub trait QrObserver {
    fn active(&self) -> bool;
    fn image(&self, png: &[u8]);
    fn state(&self, state: &str);
}

fn channel_err(msg: &str) -> Error {
    Error::source_access(msg)
}

fn valid_qr_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_route_suffix(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

struct TlsWs {
    stream: StreamOwned<ClientConnection, TcpStream>,
    closed: bool,
    fragment: Option<Vec<u8>>,
}

impl TlsWs {
    fn open(path: &str) -> Result<Self> {
        #[allow(deprecated)] // ring 后端与游戏 ureq(tls) 已启用的一致，不引入 aws-lc-rs
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| channel_err("QQ Music TLS configuration failed"))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config
            .alpn_protocols
            .clear();

        let addr = (HOST, 443u16)
            .to_socket_addrs()
            .map_err(|_| channel_err("QR channel DNS resolution failed"))?
            .next()
            .ok_or_else(|| channel_err("QR channel DNS resolution failed"))?;
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_millis(8000))
            .map_err(|_| channel_err("QR channel network connection failed"))?;
        tcp.set_nodelay(true).ok();
        tcp.set_read_timeout(Some(Duration::from_millis(8000))).ok();
        tcp.set_write_timeout(Some(Duration::from_millis(8000))).ok();

        let server_name = ServerName::try_from(HOST.to_owned()).map_err(|_| channel_err("Invalid TLS server name"))?;
        let conn = ClientConnection::new(Arc::new(config), server_name)
            .map_err(|_| channel_err("QQ Music TLS initialization failed"))?;
        let mut tls = StreamOwned::new(conn, tcp);
        while tls.conn.is_handshaking() {
            tls.conn.complete_io(&mut tls.sock).map_err(|_| channel_err("QQ Music TLS handshake failed"))?;
        }

        let mut key_raw = [0u8; 16];
        key_raw.copy_from_slice(&random_bytes(16)?);
        let key = BASE64.encode(key_raw);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {HOST}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: mqtt\r\nOrigin: https://y.qq.com\r\nReferer: https://y.qq.com/\r\nUser-Agent: Mozilla/5.0\r\n\r\n"
        );
        tls.write_all(req.as_bytes()).map_err(|_| channel_err("QR WebSocket handshake failed"))?;
        tls.flush().map_err(|_| channel_err("QR WebSocket flush failed"))?;

        let mut header: Vec<u8> = Vec::with_capacity(1024);
        let mut one = [0u8; 1];
        loop {
            if header.len() >= 16_384 {
                return Err(channel_err("Incomplete WebSocket handshake"));
            }
            let n = tls.read(&mut one).map_err(|_| channel_err("WebSocket handshake read failed"))?;
            if n == 0 {
                return Err(channel_err("Incomplete WebSocket handshake"));
            }
            header.push(one[0]);
            if header.len() >= 4 && header[header.len() - 4..] == [13, 10, 13, 10] {
                break;
            }
        }
        let text = String::from_utf8(header).map_err(|_| channel_err("Invalid WebSocket response"))?;
        let mut lines = text.split("\r\n");
        let status_ok = lines.next().and_then(|l| l.split(' ').nth(1)).map(|c| c == "101").unwrap_or(false);
        if !status_ok {
            return Err(channel_err("WebSocket upgrade rejected"));
        }
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        let expected = sha1_base64(format!("{key}{WS_GUID}").as_bytes());
        if headers.get("sec-websocket-accept").map(|s| s.as_str()) != Some(expected.as_str())
            || headers.get("sec-websocket-protocol").map(|s| s.as_str()) != Some("mqtt")
            || !headers.get("upgrade").map(|s| s.eq_ignore_ascii_case("websocket")).unwrap_or(false)
        {
            return Err(channel_err("Invalid WebSocket handshake"));
        }
        tls.sock.set_read_timeout(Some(Duration::from_millis(1000))).ok();
        Ok(Self { stream: tls, closed: false, fragment: None })
    }

    fn close(&mut self) {
        self.closed = true;
        self.stream.sock.shutdown(std::net::Shutdown::Both).ok();
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<()> {
        if self.closed {
            return Err(channel_err("QR channel closed"));
        }
        if payload.len() > MAX_WS {
            return Err(channel_err("QR channel frame too large"));
        }
        let mask = random_bytes(4)?;
        let mut out = Vec::with_capacity(payload.len() + 10);
        out.push(0x80 | (opcode & 0x0f));
        if payload.len() < 126 {
            out.push(0x80 | payload.len() as u8);
        } else {
            if payload.len() > 65_535 {
                return Err(channel_err("QR channel frame too large"));
            }
            out.push(0x80 | 126);
            out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        out.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            out.push(b ^ mask[i % 4]);
        }
        self.stream.write_all(&out).map_err(|_| channel_err("QR WebSocket write failed"))?;
        self.stream.flush().map_err(|_| channel_err("QR WebSocket flush failed"))?;
        Ok(())
    }

    fn read_exact_into(&mut self, buf: &mut [u8]) -> Result<()> {
        let mut off = 0;
        while off < buf.len() {
            match self.stream.read(&mut buf[off..]) {
                Ok(0) => return Err(channel_err("QR WebSocket closed unexpectedly")),
                Ok(n) => off += n,
                Err(_e) => return Err(channel_err("QR WebSocket read interrupted")),
            }
        }
        Ok(())
    }

    fn read_message(&mut self) -> Result<Option<Vec<u8>>> {
        if self.closed {
            return Ok(None);
        }
        // 首字节短超时（1000ms），与上游一致：超时返回 None 让外层检查 keepalive/deadline
        self.stream.sock.set_read_timeout(Some(Duration::from_millis(1000))).ok();
        let mut first_buf = [0u8; 1];
        loop {
            match self.stream.read(&mut first_buf) {
                Ok(0) => return Err(channel_err("QR WebSocket closed unexpectedly")),
                Ok(_) => break,
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => return Ok(None),
                Err(_) => return Err(channel_err("QR WebSocket read failed")),
            }
        }
        let first = first_buf[0];
        self.stream.sock.set_read_timeout(Some(Duration::from_millis(8000))).ok();
        let result = (|| -> Result<Option<Vec<u8>>> {
            let mut second_buf = [0u8; 1];
            self.read_exact_into(&mut second_buf)?;
            let second = second_buf[0];
            if first & 0x70 != 0 || second & 0x80 != 0 {
                return Err(channel_err("Invalid server WebSocket frame"));
            }
            let len_marker = (second & 0x7f) as u64;
            let length: u64 = if len_marker == 126 {
                let mut b = [0u8; 2];
                self.read_exact_into(&mut b)?;
                u16::from_be_bytes(b) as u64
            } else if len_marker == 127 {
                let mut b = [0u8; 8];
                self.read_exact_into(&mut b)?;
                u64::from_be_bytes(b)
            } else {
                len_marker
            };
            if length > MAX_WS as u64 {
                return Err(channel_err("WebSocket frame exceeds size limit"));
            }
            let opcode = first & 15;
            let fin = first & 128 != 0;
            if opcode >= 8 && (!fin || length > 125) {
                return Err(channel_err("Invalid WebSocket control frame"));
            }
            let mut payload = vec![0u8; length as usize];
            self.read_exact_into(&mut payload)?;
            match opcode {
                8 => Err(channel_err("QR WebSocket closed")),
                9 => {
                    self.write_frame(10, &payload)?;
                    Ok(None)
                }
                10 => Ok(None),
                2 => {
                    if self.fragment.is_some() {
                        return Err(channel_err("Interleaved WebSocket fragments"));
                    }
                    if fin {
                        Ok(Some(payload))
                    } else {
                        self.fragment = Some(payload);
                        Ok(None)
                    }
                }
                0 => {
                    let Some(mut partial) = self.fragment.take() else {
                        return Err(channel_err("Unexpected continuation frame"));
                    };
                    if partial.len() + payload.len() > MAX_WS {
                        return Err(channel_err("WebSocket message exceeds size limit"));
                    }
                    partial.extend_from_slice(&payload);
                    if fin {
                        Ok(Some(partial))
                    } else {
                        self.fragment = Some(partial);
                        Ok(None)
                    }
                }
                _ => Err(channel_err("Unexpected WebSocket frame opcode")),
            }
        })();
        self.stream.sock.set_read_timeout(Some(Duration::from_millis(1000))).ok();
        result
    }
}

struct MqttPacket {
    header: u8,
    body: Vec<u8>,
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}
fn put_utf8(out: &mut Vec<u8>, value: &str) -> Result<()> {
    if value.len() > 65_535 {
        return Err(channel_err("MQTT string too long"));
    }
    put_u16(out, value.len() as u16);
    out.extend_from_slice(value.as_bytes());
    Ok(())
}
fn put_user(out: &mut Vec<u8>, name: &str, value: &str) -> Result<()> {
    out.push(0x26);
    put_utf8(out, name)?;
    put_utf8(out, value)
}
fn put_varint(out: &mut Vec<u8>, mut value: usize) -> Result<()> {
    if value > 268_435_455 {
        return Err(channel_err("Invalid MQTT length"));
    }
    loop {
        let mut digit = (value % 128) as u8;
        value /= 128;
        if value > 0 {
            digit |= 128;
        }
        out.push(digit);
        if value == 0 {
            return Ok(());
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self { Self { bytes, pos: 0 } }
    fn byte(&mut self) -> Result<u8> {
        let b = *self.bytes.get(self.pos).ok_or_else(|| channel_err("Truncated MQTT packet"))?;
        self.pos += 1;
        Ok(b)
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(((self.byte()? as u16) << 8) | self.byte()? as u16)
    }
    fn varint(&mut self) -> Result<usize> {
        let mut result = 0usize;
        let mut multiplier = 1usize;
        for _ in 0..4 {
            let digit = self.byte()?;
            result += ((digit & 127) as usize) * multiplier;
            if digit & 128 == 0 {
                return Ok(result);
            }
            multiplier *= 128;
        }
        Err(channel_err("Invalid MQTT variable length"))
    }
    fn string(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        if self.pos + len > self.bytes.len() {
            return Err(channel_err("Truncated MQTT string"));
        }
        let s = String::from_utf8(self.bytes[self.pos..self.pos + len].to_vec()).map_err(|_| channel_err("Invalid MQTT UTF-8"))?;
        self.pos += len;
        Ok(s)
    }
    fn rest(&self) -> Vec<u8> { self.bytes[self.pos..].to_vec() }
    fn properties(&mut self) -> Result<HashMap<String, String>> {
        let size = self.varint()?;
        let end = self.pos.checked_add(size).filter(|e| *e <= self.bytes.len()).ok_or_else(|| channel_err("Invalid MQTT property length"))?;
        let mut map = HashMap::new();
        while self.pos < end {
            match self.byte()? {
                0x26 => {
                    let k = self.string()?;
                    let v = self.string()?;
                    map.insert(k, v);
                }
                0x1c => {
                    map.insert("server".to_owned(), self.string()?);
                }
                0x13 => {
                    map.insert("keepalive".to_owned(), self.u16()?.to_string());
                }
                0x01 | 0x17 | 0x19 | 0x24 | 0x25 | 0x28 | 0x29 | 0x2a => { self.byte()?; }
                0x21 | 0x22 | 0x23 => { self.u16()?; }
                0x02 | 0x11 | 0x18 | 0x27 => { for _ in 0..4 { self.byte()?; } }
                0x0b => { self.varint()?; }
                0x03 | 0x08 | 0x12 | 0x15 | 0x1a | 0x1f => { self.string()?; }
                0x09 | 0x16 => {
                    let len = self.u16()? as usize;
                    for _ in 0..len { self.byte()?; }
                }
                _ => return Err(channel_err("Unknown MQTT property")),
            }
        }
        if self.pos != end {
            return Err(channel_err("MQTT property length mismatch"));
        }
        Ok(map)
    }
}

pub struct QqAppChannel {
    ws: Option<TlsWs>,
    pending: Vec<u8>,
    topic: String,
    last_ping_ms: i64,
    ping_interval_ms: i64,
    closed: bool,
}

impl Default for QqAppChannel {
    fn default() -> Self {
        Self {
            ws: None,
            pending: Vec::new(),
            topic: String::new(),
            last_ping_ms: 0,
            ping_interval_ms: 20_000,
            closed: false,
        }
    }
}

impl QqAppChannel {
    pub fn close(&mut self) {
        self.closed = true;
        if let Some(ws) = self.ws.as_mut() {
            ws.close();
        }
        self.ws = None;
        self.pending.clear();
    }

    pub fn connect(&mut self, qr_id: &str) -> Result<()> {
        if !valid_qr_id(qr_id) {
            return Err(crate::error::Error::InvalidArgument("Invalid QQ QR identifier".to_owned()));
        }
        self.topic = format!("management.qrcode_login/{qr_id}");
        let mut path = "/ws/handshake".to_owned();
        let deadline = now_epoch_ms() + 30_000;
        for attempt in 0..4 {
            self.ws = Some(TlsWs::open(&path)?);
            self.pending.clear();
            let mut props = Vec::new();
            put_user(&mut props, "tmeAppID", "qqmusic")?;
            put_user(&mut props, "business", "management")?;
            put_user(&mut props, "hashTag", qr_id)?;
            put_user(&mut props, "clientTag", "management.user")?;
            put_user(&mut props, "userID", qr_id)?;

            let mut connect_body = Vec::new();
            put_utf8(&mut connect_body, "MQTT")?;
            connect_body.push(5);
            connect_body.push(2);
            put_u16(&mut connect_body, 45);
            put_varint(&mut connect_body, props.len())?;
            connect_body.extend_from_slice(&props);
            let sb = random_bytes(2)?;
            let suffix = 1000 + (sb[0] as u32 * 256 + sb[1] as u32) % 9000;
            put_utf8(&mut connect_body, &format!("{}{}", now_epoch_ms(), suffix))?;
            self.send_packet(0x10, &connect_body)?;

            let Some(ack) = self.next_packet(deadline)? else {
                return Err(channel_err("QR channel connect timeout"));
            };
            if ack.header >> 4 != 2 {
                return Err(channel_err("Expected MQTT connection acknowledgement"));
            }
            let mut cursor = Cursor::new(&ack.body);
            cursor.byte()?;
            let reason = cursor.byte()?;
            let server = cursor.properties()?;
            if reason == 0x9c || reason == 0x9d {
                let reference = server.get("server").cloned().ok_or_else(|| channel_err("Missing QR channel route"))?;
                if !valid_route_suffix(&reference) || attempt == 3 {
                    return Err(channel_err("Too many or invalid QR channel routes"));
                }
                path = format!("/ws/handshake/{reference}");
                if let Some(ws) = self.ws.as_mut() {
                    ws.close();
                }
                self.ws = None;
                self.pending.clear();
                continue;
            }
            if reason != 0 {
                return Err(channel_err("QR channel connection rejected"));
            }
            if let Some(ka) = server.get("keepalive").and_then(|v| v.parse::<i64>().ok()) {
                self.ping_interval_ms = (ka * 500).clamp(1000, 20_000);
            }
            let mut sub_props = Vec::new();
            put_user(&mut sub_props, "authorization", "tmelogin")?;
            put_user(&mut sub_props, "pubsub", "unicast")?;
            let mut sub_body = Vec::new();
            put_u16(&mut sub_body, 1);
            put_varint(&mut sub_body, sub_props.len())?;
            sub_body.extend_from_slice(&sub_props);
            put_utf8(&mut sub_body, &self.topic)?;
            sub_body.push(0);
            self.send_packet(0x82, &sub_body)?;

            let Some(sub) = self.next_packet(deadline)? else {
                return Err(channel_err("QR channel subscription timeout"));
            };
            if sub.header >> 4 != 9 {
                return Err(channel_err("Expected MQTT subscription acknowledgement"));
            }
            let mut sc = Cursor::new(&sub.body);
            if sc.u16()? != 1 {
                return Err(channel_err("MQTT subscription id mismatch"));
            }
            sc.properties()?;
            if sc.byte()? >= 128 {
                return Err(channel_err("QR channel subscription rejected"));
            }
            self.last_ping_ms = now_epoch_ms();
            return Ok(());
        }
        Err(channel_err("Too many QR channel routes"))
    }

    fn send_packet(&mut self, header: u8, body: &[u8]) -> Result<()> {
        let mut buf = Vec::with_capacity(body.len() + 5);
        buf.push(header);
        put_varint(&mut buf, body.len())?;
        buf.extend_from_slice(body);
        let ws = self.ws.as_mut().ok_or_else(|| channel_err("QR channel not connected"))?;
        ws.write_frame(2, &buf)
    }

    fn next_packet(&mut self, deadline_ms: i64) -> Result<Option<MqttPacket>> {
        while !self.closed && now_epoch_ms() < deadline_ms {
            if self.pending.len() >= 2 {
                let mut length = 0usize;
                let mut multiplier = 1usize;
                let mut end = 1usize;
                while end < self.pending.len() && end <= 4 {
                    let value = self.pending[end] as usize;
                    end += 1;
                    length += (value & 127) * multiplier;
                    if length > MAX_WS {
                        return Err(channel_err("MQTT packet too large"));
                    }
                    if value & 128 == 0 {
                        if self.pending.len() >= end + length {
                            let packet = MqttPacket { header: self.pending[0], body: self.pending[end..end + length].to_vec() };
                            self.pending.drain(..end + length);
                            return Ok(Some(packet));
                        }
                        break;
                    }
                    multiplier *= 128;
                    if end > 4 {
                        return Err(channel_err("Invalid MQTT length"));
                    }
                }
            }
            let Some(data) = self.read_ws_message()? else { continue };
            if self.pending.len() + data.len() > MAX_WS {
                return Err(channel_err("MQTT buffer limit exceeded"));
            }
            self.pending.extend_from_slice(&data);
        }
        Ok(None)
    }

    fn read_ws_message(&mut self) -> Result<Option<Vec<u8>>> {
        let ws = self.ws.as_mut().ok_or_else(|| channel_err("QR channel not connected"))?;
        ws.read_message()
    }

    pub fn next(&mut self, deadline_ms: i64) -> Result<Option<(String, Vec<u8>)>> {
        while !self.closed && now_epoch_ms() < deadline_ms {
            if now_epoch_ms() - self.last_ping_ms >= self.ping_interval_ms {
                self.send_packet(0xc0, &[])?;
                self.last_ping_ms = now_epoch_ms();
            }
            let packet = self.next_packet(deadline_ms.min(now_epoch_ms() + 1000))?;
            let Some(packet) = packet else { continue };
            match packet.header >> 4 {
                3 => {
                    let mut cursor = Cursor::new(&packet.body);
                    let incoming_topic = cursor.string()?;
                    let qos = (packet.header >> 1) & 3;
                    if qos > 1 {
                        return Err(channel_err("Unsupported MQTT QoS"));
                    }
                    let id = if qos == 1 { cursor.u16()? } else { 0 };
                    let props = cursor.properties()?;
                    if qos == 1 {
                        self.send_packet(0x40, &[(id >> 8) as u8, (id & 0xff) as u8])?;
                    }
                    if incoming_topic == self.topic {
                        return Ok(Some((props.get("type").cloned().unwrap_or_default(), cursor.rest())));
                    }
                }
                13 => {}
                14 => return Err(channel_err("QR channel disconnected")),
                _ => return Err(channel_err("Unexpected QR channel packet")),
            }
        }
        Ok(None)
    }
}

pub struct QqQrLogin;

impl QqQrLogin {
    pub fn run(observer: &dyn QrObserver, mut channel: QqAppChannel) -> Result<NativeAccount> {
        let request = json!({
            "comm": {"ct": 23, "cv": 0},
            "req_0": {
                "module": "music.login.LoginServer",
                "method": "CreateQRCode",
                "param": {"tmeAppID": "qqmusic", "ct": 19, "cv": 2201},
            },
        });
        let result = (|| -> Result<NativeAccount> {
            let response = AuthHttp::json(
                MusicSource::Qq,
                "https://u.y.qq.com/cgi-bin/musicu.fcg",
                &Arc::new(std::sync::Mutex::new(CookieJar::new())),
                Some(request.to_string().into_bytes()),
                Some("application/json"),
                &[],
                &super::http::UreqTransport::new(),
            )?;
            let ok = response.get("code").is_some() && gson_i64(&response, "code") == 0
                && obj(&response, "req_0").map(|b| gson_i64(b, "code") == 0).unwrap_or(false);
            if !ok {
                return Err(channel_err("QQ Music QR creation failed. Please retry."));
            }
            let data = obj(&response, "req_0").and_then(|b| obj(b, "data")).ok_or_else(|| channel_err("Missing QR response"))?;
            let id = gson_str(data, "qrcodeID");
            let raw_qr = gson_str(data, "qrcode");
            if id.is_empty() || raw_qr.len() > 512 * 1024 {
                return Err(channel_err("Invalid QR response from QQ Music"));
            }
            let b64 = raw_qr.split_once(',').map(|(_, tail)| tail).unwrap_or(&raw_qr);
            let png = BASE64.decode(b64).map_err(|_| channel_err("Invalid QR image encoding"))?;

            let ensure = || if observer.active() { Ok(()) } else { Err(Error::cancelled()) };
            ensure()?;
            channel.connect(&id)?;
            ensure()?;
            observer.image(&png);
            let deadline = now_epoch_ms() + 180_000;
            while observer.active() && now_epoch_ms() < deadline {
                let Some((kind, payload)) = channel.next(deadline)? else { break };
                ensure()?;
                match kind.as_str() {
                    "scanned" => observer.state("scanned"),
                    "timeout" => break,
                    "canceled" | "loginFailed" => {
                        return Err(Error::source_access("QQ Music rejected the login. Please check your account and try again."));
                    }
                    "cookies" => {
                        observer.state("verifying");
                        let value: Value = serde_json::from_slice(&payload).map_err(|_| channel_err("Invalid login confirmation payload"))?;
                        return QqAppSession::new_default().complete(&value, &id, &|| observer.active());
                    }
                    _ => {}
                }
            }
            Err(Error::cancelled())
        })();
        channel.close();
        result
    }

    pub fn run_default(observer: &dyn QrObserver) -> Result<NativeAccount> {
        Self::run(observer, QqAppChannel::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mqtt_cursor_and_qr_validation_cover_redirect_and_property_types() {
        assert!(valid_qr_id("Abc_123-def"));
        assert!(!valid_qr_id(""));
        assert!(!valid_qr_id("has space"));
        assert!(valid_route_suffix("mqtt-route-1:1883"));
        assert!(!valid_route_suffix("evil.com/path"));
        assert!(!valid_route_suffix(""));

        // 构造 property：user(0x26) + server(0x1c) + keepalive(0x13)
        let mut p = Vec::new();
        put_user(&mut p, "type", "cookies").unwrap();
        p.push(0x1c);
        put_utf8(&mut p, "broker.example").unwrap();
        p.push(0x13);
        put_u16(&mut p, 30);
        let mut body = Vec::new();
        put_varint(&mut body, p.len()).unwrap();
        body.extend_from_slice(&p);
        let mut c = Cursor::new(&body);
        let props = c.properties().unwrap();
        assert_eq!(props.get("type").map(String::as_str), Some("cookies"));
        assert_eq!(props.get("server").map(String::as_str), Some("broker.example"));
        assert_eq!(props.get("keepalive").map(String::as_str), Some("30"));

        // 未知属性必须报错，不允许越界
        let bad = [2u8, 0xff, 0x00];
        assert!(Cursor::new(&bad).properties().is_err());
    }

}

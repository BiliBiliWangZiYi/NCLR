//! 音源 HTTP 层（对应上游 `SourceHttp.kt` 与 `AuthHttp.kt`）：
//! - 全部基于可注入的 `HttpTransport` trait：生产实现 `UreqTransport` 用已确认的 `ureq`（关闭自动重定向，由本模块手动处理并限制跳数/协议/尺寸）；
//!   单元测试注入内存假 transport，零外部网络依赖即可验证签名、重试、降级链、Cookie 与错误路径。
//! - 严禁在主线程调用任何 `send`/`SourceHttp`/`AuthHttp` 函数（由类型/调用约定约束，接入层只在 `WorkerPool` 中调用）。
//! - `AuthHttp` 严格遵守上游约束：只允许 HTTPS、白名单主机、443/默认端口、禁止 userinfo、Cookie 域名后缀约束、2 MiB 响应上限，
//!   网络失败统一返回不泄漏 URL/Token 的通用错误文本。

use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use url::Url;

use crate::error::{Error, Result};
use crate::music::model::MusicSource;

use super::cookie::{CookieJar, now_epoch_ms};

pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
pub const KUGOU_WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

/// 精确对应 Java `URLEncoder.encode(value, "UTF-8")`：
/// 保留 `A-Z a-z 0-9 - _ . *`，空格变 `+`，其余 UTF-8 字节大写 `%XX`（注意 `~` 也会被编码为 `%7E`）。
pub fn java_url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &b in value.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn form_encode(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", java_url_encode(k), java_url_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// 上游 `KugouWeb.cookiePart` 的 URL 解码规则：`replace("+", "%2B")` 后再 URLDecoder.decode（保留字面 `+`）。
pub fn decode_form_preserving_plus(raw: &str) -> String {
    let replaced = raw.replace('+', "%2B");
    percent_encoding::percent_decode_str(&replaced).decode_utf8_lossy().into_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
}

impl HttpRequest {
    pub fn get(url: &str) -> Self {
        Self {
            method: HttpMethod::Get,
            url: url.to_owned(),
            headers: Vec::new(),
            body: None,
            connect_timeout: Duration::from_secs(8),
            read_timeout: Duration::from_secs(15),
        }
    }

    pub fn post_bytes(url: &str, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            method: HttpMethod::Post,
            url: url.to_owned(),
            headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
            body: Some(body),
            connect_timeout: Duration::from_secs(8),
            read_timeout: Duration::from_secs(15),
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        if let Some(existing) = self.headers.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            existing.1 = value.to_owned();
        } else {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
        self
    }

    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header_values(&self, name: &str) -> Vec<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }

    pub fn is_redirect(&self) -> bool {
        matches!(self.status, 301 | 302 | 303 | 307 | 308)
    }
}

pub trait HttpTransport: Send + Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse>;
}

/// 生产环境 HTTP 传输层。原生构建使用 ureq；Horizon WASM 构建使用拒绝请求的同名实现。
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqTransport {
    agent: ureq::Agent,
}

#[cfg(target_arch = "wasm32")]
pub struct UreqTransport;

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "wasm32")]
impl Default for UreqTransport {
    fn default() -> Self {
        Self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl UreqTransport {
    pub fn new() -> Self {
        // redirects(0)：所有重定向由 SourceHttp/AuthHttp 手动校验 Location、更新 Cookie 后发起，避免隐式跨域跳转携带凭证。
        let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(std::time::Duration::from_secs(8)).timeout_read(std::time::Duration::from_secs(15)).build();
        Self { agent }
    }
}

#[cfg(target_arch = "wasm32")]
impl UreqTransport {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpTransport for UreqTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse> {
        let mut req = self.agent.request(request.method.method_str(), &request.url);
        for (k, v) in &request.headers {
            req = req.set(k, v);
        }
        let outcome = match (&request.method, &request.body) {
            (HttpMethod::Get, _) => req.call(),
            (HttpMethod::Post, Some(bytes)) => req.send_bytes(bytes),
            (HttpMethod::Post, None) => req.send_bytes(&[]),
        };
        match outcome {
            Ok(resp) => read_ureq_response(resp, 64 * 1024 * 1024),
            Err(ureq::Error::Status(_, resp)) => read_ureq_response(resp, 64 * 1024 * 1024),
            Err(ureq::Error::Transport(t)) => Err(Error::network(format!("transport error: {}", sanitize_transport_msg(&t.to_string())))),
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl HttpTransport for UreqTransport {
    fn send(&self, _request: &HttpRequest) -> Result<HttpResponse> {
        Err(Error::network(
            "HTTP networking is unavailable in Horizon WASM (no socket host API)",
        ))
    }
}

impl HttpMethod {
    fn method_str(&self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_ureq_response(resp: ureq::Response, max_read: u64) -> Result<HttpResponse> {
    let status = resp.status();
    let mut headers = Vec::new();
    for name in resp.headers_names() {
        for value in resp.all(&name) {
            headers.push((name.clone(), value.to_owned()));
        }
    }
    let mut reader = resp.into_reader().take(max_read);
    let mut body = Vec::new();
    reader.read_to_end(&mut body).map_err(|e| Error::network(format!("response body read failed: {e}")))?;
    Ok(HttpResponse { status, headers, body })
}

fn sanitize_transport_msg(msg: &str) -> String {
    // ureq 的 Transport Display 一般不含凭证，但若含 `https://` URL 则只保留主机名，避免日志带 query 中的密钥。
    msg.split_whitespace()
        .map(|part| {
            if part.starts_with("http://") || part.starts_with("https://") {
                Url::parse(part)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_else(|| "endpoint".to_owned())
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 上游 `SourceHttp.kt`：游客公开 JSON / 音频字节 GET（手动跟随最多 6 次 http/https 重定向，默认上限 64 MiB）。
pub struct SourceHttp<'a> {
    pub transport: &'a dyn HttpTransport,
}

impl<'a> SourceHttp<'a> {
    pub fn enc(value: &str) -> String {
        java_url_encode(value)
    }

    pub fn user_agent() -> &'static str {
        BROWSER_UA
    }

    pub fn bytes(&self, url: &str, referer: Option<&str>, max_bytes: u64) -> Result<Option<Vec<u8>>> {
        let mut current = match Url::parse(url) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => u,
            _ => return Ok(None),
        };
        for _hop in 0..6 {
            let mut req = HttpRequest::get(current.as_str());
            req.headers.push(("User-Agent".to_owned(), BROWSER_UA.to_owned()));
            req.headers.push(("Accept".to_owned(), "application/json, text/plain, */*".to_owned()));
            req.headers.push(("Accept-Encoding".to_owned(), "identity".to_owned()));
            if let Some(referer_str) = referer {
                req.headers.push(("Referer".to_owned(), referer_str.to_owned()));
            }
            let resp = self.transport.send(&req)?;
            if resp.is_redirect() {
                let Some(loc) = resp.header("Location") else { return Ok(None) };
                let Ok(next) = current.join(&loc) else { return Ok(None) };
                if !matches!(next.scheme(), "http" | "https") {
                    return Ok(None);
                }
                current = next;
                continue;
            }
            if !(200..300).contains(&resp.status) {
                return Ok(None);
            }
            if resp.body.len() as u64 > max_bytes {
                return Ok(None);
            }
            return Ok(Some(resp.body));
        }
        Ok(None)
    }

    pub fn text(&self, url: &str, referer: Option<&str>, max_bytes: u64) -> Result<Option<String>> {
        Ok(self.bytes(url, referer, max_bytes)?.and_then(|b| String::from_utf8(b).ok()))
    }

    pub fn json(&self, url: &str, referer: Option<&str>) -> Result<Option<serde_json::Value>> {
        let Some(text) = self.text(url, referer, 4 * 1024 * 1024)? else {
            return Ok(None);
        };
        let trimmed = text.trim();
        let json_text = if trimmed.starts_with('{') {
            trimmed.to_owned()
        } else {
            match (trimmed.find('('), trimmed.rfind(')')) {
                (Some(l), Some(r)) if r > l => trimmed[l + 1..r].trim().to_owned(),
                _ => return Ok(None),
            }
        };
        Ok(serde_json::from_str(&json_text).ok())
    }
}

/// 上游 `AuthHttp.kt`：账号态 HTTPS 请求与 Cookie 接收。
pub struct AuthHttp;

impl AuthHttp {
    pub fn allowed(source: MusicSource, host: &str) -> bool {
        let h = host.to_ascii_lowercase();
        match source {
            MusicSource::Netease => matches!(
                h.as_str(),
                "music.163.com" | "interface.music.163.com" | "interface3.music.163.com" | "api.music.163.com" | "c.m.163.com"
            ),
            MusicSource::Qq => matches!(
                h.as_str(),
                "y.qq.com" | "c.y.qq.com" | "u.y.qq.com" | "c6.y.qq.com" | "u6.y.qq.com"
                    | "stat.y.qq.com" | "musicu.y.qq.com" | "graph.qq.com" | "ssl.ptlogin2.qq.com" | "xui.ptlogin2.qq.com"
            ),
            MusicSource::Kugou => matches!(
                h.as_str(),
                "kugou.com" | "www.kugou.com" | "login-user.kugou.com" | "vip-user.kugou.com" | "user.kugou.com"
                    | "usercenter.kugou.com" | "account.kugou.com" | "cloudlist.service.kugou.com" | "mcloudservice.kugou.com"
                    | "m.kugou.com" | "www2.kugou.kugou.com" | "gateway.kugou.com" | "complexsearch.kugou.com"
                    | "lyrics.kugou.com" | "msearch.kugou.com"
            ),
        }
    }

    pub fn referer(source: MusicSource, host: &str) -> &'static str {
        match source {
            MusicSource::Netease => "https://music.163.com/",
            MusicSource::Qq => "https://y.qq.com/",
            MusicSource::Kugou => {
                if host.eq_ignore_ascii_case("msearch.kugou.com") {
                    "https://m.kugou.com/"
                } else {
                    "https://www.kugou.com/"
                }
            }
        }
    }

    pub fn user_agent(source: MusicSource) -> &'static str {
        match source {
            MusicSource::Netease => "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
            MusicSource::Qq => "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
            MusicSource::Kugou => "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
        }
    }

    fn base_domain(source: MusicSource) -> &'static str {
        match source {
            MusicSource::Netease => "music.163.com",
            MusicSource::Qq => "qq.com",
            MusicSource::Kugou => "kugou.com",
        }
    }

    pub fn accept_cookies(source: MusicSource, origin: &Url, jar: &mut CookieJar, set_cookie_headers: &[String]) {
        if origin.scheme() != "https" || !origin.host_str().map(|h| Self::allowed(source, h)).unwrap_or(false) {
            return;
        }
        let base = Self::base_domain(source);
        for header in set_cookie_headers {
            // 先用 jar 解析（其自带 domain 必须匹配 origin 且非公共后缀），再按上游 base_domain 规则二次把关。
            let before = jar.clone();
            if let Some(cookie) = jar.store_set_cookie(origin, header, now_epoch_ms()) {
                let dom = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
                if !(dom == base || dom.ends_with(&format!(".{base}"))) {
                    *jar = before;
                }
            }
        }
    }

    fn validate_url(source: MusicSource, url: &str) -> Result<Url> {
        let parsed = Url::parse(url).map_err(|_| Error::source_access("Authentication request failed"))?;
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let port_ok = parsed.port().map(|p| p == 443).unwrap_or(true);
        if parsed.scheme() != "https"
            || !port_ok
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || !Self::allowed(source, &host)
        {
            return Err(Error::source_access("Authentication request failed"));
        }
        Ok(parsed)
    }

    /// 上游 `request` 完整逻辑：Cookie 头注入、POST/GET、Set-Cookie 回写、2 MiB 上限、非 2xx 返回空 body 与状态码。
    /// 返回 `(status, body)`。失败时错误信息绝不带 URL / Cookie / Token。
    pub fn request(
        source: MusicSource,
        url: &str,
        jar: &Arc<Mutex<CookieJar>>,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
        extra_headers: &[(String, String)],
        transport: &dyn HttpTransport,
    ) -> Result<(u16, Vec<u8>)> {
        let parsed = Self::validate_url(source, url)?;
        let host = parsed.host_str().unwrap_or("");
        let cookie_header = {
            let guard = jar.lock().unwrap_or_else(PoisonError::into_inner);
            guard.header_for_url(&parsed, now_epoch_ms())
        };

        let mut req = match (&body, content_type) {
            (Some(b), Some(ct)) => HttpRequest::post_bytes(url, ct, b.clone()),
            (Some(b), None) => HttpRequest::post_bytes(url, "application/octet-stream", b.clone()),
            (None, _) => HttpRequest::get(url),
        };
        req.headers.push(("User-Agent".to_owned(), Self::user_agent(source).to_owned()));
        req.headers.push(("Referer".to_owned(), Self::referer(source, host).to_owned()));
        req.headers.push(("Accept-Encoding".to_owned(), "identity".to_owned()));
        for (k, v) in extra_headers {
            req = req.header(k, v);
        }
        if !cookie_header.is_empty() {
            req.headers.push(("Cookie".to_owned(), cookie_header));
        }

        let resp = transport.send(&req).map_err(|e| {
            if e.is_cancelled() {
                Error::cancelled()
            } else {
                Error::source_access("Authentication request failed")
            }
        })?;

        if !resp.headers.is_empty() {
            let set_cookies = resp.header_values("Set-Cookie");
            if !set_cookies.is_empty() {
                let mut guard = jar.lock().unwrap_or_else(PoisonError::into_inner);
                Self::accept_cookies(source, &parsed, &mut guard, &set_cookies);
            }
        }
        let out_body = if (200..300).contains(&resp.status) {
            if resp.body.len() as u64 > 2 * 1024 * 1024 {
                return Err(Error::source_access("Authentication request failed"));
            }
            resp.body
        } else {
            Vec::new()
        };
        Ok((resp.status, out_body))
    }

    pub fn json(
        source: MusicSource,
        url: &str,
        jar: &Arc<Mutex<CookieJar>>,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
        extra_headers: &[(String, String)],
        transport: &dyn HttpTransport,
    ) -> Result<serde_json::Value> {
        let (status, bytes) = Self::request(source, url, jar, body, content_type, extra_headers, transport)?;
        if !(200..300).contains(&status) {
            return Err(Error::source_access(format!("HTTP {status}")));
        }
        let text = String::from_utf8(bytes).map_err(|_| Error::source_access("Authentication response is not UTF-8"))?;
        serde_json::from_str(text.trim()).map_err(|_| Error::source_access("Authentication response is not valid JSON"))
    }
}

/// 上游 `cleanSourceText`：去 HTML 标签、解码常用实体并去控制字符。
pub fn clean_source_text(raw: &str) -> String {
    let mut no_tags = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            no_tags.push(ch);
        }
    }
    let mut decoded = String::with_capacity(no_tags.len());
    let mut chars = no_tags.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            let mut entity = String::new();
            while entity.len() < 12 {
                match chars.peek() {
                    Some(&next) if next != ';' && next.is_ascii_alphanumeric() || (next == '#' && entity.is_empty()) => {
                        entity.push(next);
                        chars.next();
                    }
                    _ => break,
                }
            }
            if chars.peek() == Some(&';') {
                chars.next();
                match entity.as_str() {
                    "amp" => decoded.push('&'),
                    "lt" => decoded.push('<'),
                    "gt" => decoded.push('>'),
                    "quot" => decoded.push('"'),
                    "apos" => decoded.push('\''),
                    "nbsp" => decoded.push(' '),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        if let Ok(v) = u32::from_str_radix(&entity[2..], 16).map_err(|_| ()) {
                            if let Some(c) = char::from_u32(v) { decoded.push(c); }
                        }
                    }
                    _ if entity.starts_with('#') => {
                        if let Ok(v) = entity[1..].parse::<u32>() {
                            if let Some(c) = char::from_u32(v) { decoded.push(c); }
                        }
                    }
                    _ => {
                        decoded.push('&');
                        decoded.push_str(&entity);
                        decoded.push(';');
                    }
                }
            } else {
                decoded.push('&');
                decoded.push_str(&entity);
            }
        } else {
            decoded.push(ch);
        }
    }
    decoded
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct FakeTransport {
        responses: Mutex<VecDeque<HttpResponse>>,
        seen: Mutex<Vec<HttpRequest>>,
    }

    impl HttpTransport for FakeTransport {
        fn send(&self, req: &HttpRequest) -> Result<HttpResponse> {
            self.seen.lock().unwrap().push(req.clone());
            self.responses.lock().unwrap().pop_front().ok_or_else(|| Error::network("no more fake responses"))
        }
    }

    #[test]
    fn java_url_encode_matches_java_rules() {
        assert_eq!(java_url_encode("a b+c*~d"), "a+b%2Bc*%7Ed");
        assert_eq!(java_url_encode("周杰伦"), "%E5%91%A8%E6%9D%B0%E4%BC%A6");
    }

    #[test]
    fn source_http_follows_http_redirects_and_unwraps_jsonp() {
        let fake = FakeTransport {
            responses: Mutex::new(VecDeque::from(vec![
                HttpResponse { status: 302, headers: vec![("Location".to_owned(), "/api/next".to_owned())], body: vec![] },
                HttpResponse { status: 200, headers: vec![], body: b"jsonpCallback({\"songs\":[]})".to_vec() },
            ])),
            seen: Mutex::new(Vec::new()),
        };
        let http = SourceHttp { transport: &fake };
        let json = http.json("https://complexsearch.kugou.com/v2/search", None).unwrap().unwrap();
        assert!(json["songs"].is_array());
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen[1].url, "https://complexsearch.kugou.com/api/next");
    }

    #[test]
    fn auth_http_blocks_non_https_unlisted_and_userinfo_and_hides_url_on_failure() {
        let fake = FakeTransport { responses: Mutex::new(VecDeque::new()), seen: Mutex::new(Vec::new()) };
        let jar = Arc::new(Mutex::new(CookieJar::new()));
        assert!(AuthHttp::request(MusicSource::Qq, "http://y.qq.com/", &jar, None, None, &[], &fake).is_err());
        assert!(AuthHttp::request(MusicSource::Qq, "https://evil.com/", &jar, None, None, &[], &fake).is_err());
        assert!(AuthHttp::request(MusicSource::Qq, "https://user:pass@y.qq.com/", &jar, None, None, &[], &fake).is_err());
        assert!(AuthHttp::request(MusicSource::Qq, "https://y.qq.com:8443/", &jar, None, None, &[], &fake).is_err());

        struct AlwaysFail;
        impl HttpTransport for AlwaysFail {
            fn send(&self, _: &HttpRequest) -> Result<HttpResponse> {
                Err(Error::network("connection refused at https://y.qq.com/token?key=SECRET"))
            }
        }
        let err = AuthHttp::request(MusicSource::Qq, "https://y.qq.com/token?key=SECRET", &jar, None, None, &[], &AlwaysFail).unwrap_err();
        assert!(!err.to_string().contains("SECRET") && !err.to_string().contains("y.qq.com"));
    }
}

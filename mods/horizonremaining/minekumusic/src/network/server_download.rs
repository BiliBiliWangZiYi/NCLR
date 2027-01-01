//! Byte/behaviour-exact port of upstream `ServerAudioDownload.kt`.
//!
//! Channel audio never inherits the player's personal NetEase credentials. Redirects are manual
//! (up to 6), DNS answers are checked against SSRF/private ranges and proxy Fake-IP anomalies,
//! and download size is capped at 64 MiB. All methods are blocking socket reads and MUST run on
//! background worker/loader threads only.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use url::Url;

pub const CDN_DOMAINS: [&str; 4] = ["music.126.net", "music.163.com", "qqmusic.qq.com", "tc.qq.com"];
pub const MAX_SERVER_AUDIO_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_REDIRECTS: usize = 6;

pub trait ServerHttp: Send + Sync {
    fn get(&self, url: &Url) -> Result<ServerHttpResponse, String>;
}

pub struct ServerHttpResponse {
    pub status: u16,
    pub location: Option<String>,
    pub body: Box<dyn Read + Send + Sync>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct UreqServerHttp {
    agent: ureq::Agent,
}

#[cfg(target_arch = "wasm32")]
pub struct UreqServerHttp;

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqServerHttp {
    fn default() -> Self {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .build();
        Self { agent }
    }
}

#[cfg(target_arch = "wasm32")]
impl Default for UreqServerHttp {
    fn default() -> Self {
        Self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ServerHttp for UreqServerHttp {
    fn get(&self, url: &Url) -> Result<ServerHttpResponse, String> {
        let outcome = self.agent.get(url.as_str()).set("User-Agent", "Mozilla/5.0").call();
        let resp = match outcome {
            Ok(resp) => resp,
            Err(ureq::Error::Status(_, resp)) => resp,
            Err(ureq::Error::Transport(t)) => return Err(format!("transport: {}", t.kind())),
        };
        let status = resp.status();
        let location = resp.header("Location").map(str::to_owned);
        Ok(ServerHttpResponse { status, location, body: resp.into_reader() })
    }
}

#[cfg(target_arch = "wasm32")]
impl ServerHttp for UreqServerHttp {
    fn get(&self, _url: &Url) -> Result<ServerHttpResponse, String> {
        Err("server audio download is unavailable in Horizon WASM (no HTTP host API)".to_owned())
    }
}

type Lookup = Arc<dyn Fn(&str) -> Vec<IpAddr> + Send + Sync>;

#[derive(Clone)]
pub struct ServerAudioDownloader {
    lookup: Lookup,
    http: Arc<dyn ServerHttp>,
}

impl Default for ServerAudioDownloader {
    fn default() -> Self {
        Self::new(
            Arc::new(|host| {
                use std::net::ToSocketAddrs;
                (host, 0).to_socket_addrs().map(|it| it.map(|sa| sa.ip()).collect()).unwrap_or_default()
            }),
            Arc::new(UreqServerHttp::default()),
        )
    }
}

impl ServerAudioDownloader {
    pub fn new(lookup: Lookup, http: Arc<dyn ServerHttp>) -> Self {
        Self { lookup, http }
    }

    pub fn approved(&self, address: &str) -> Option<Url> {
        approved_with(address, &self.lookup)
    }

    pub fn redirect(&self, current: &Url, location: &str) -> Option<Url> {
        redirect_with(current, location, &self.lookup)
    }

    /// Downloads the server channel audio after URL/DNS/redirect checks. Returns `None` on cancel,
    /// non-2xx, too many redirects, non-CDN destination or >64 MiB body.
    pub fn read(&self, address: &str, active: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        if !active() {
            return None;
        }
        let mut url = self.approved(address)?;
        for _ in 0..MAX_REDIRECTS {
            if !active() {
                return None;
            }
            let mut resp = self.http.get(&url).ok()?;
            if (300..400).contains(&resp.status) {
                let location = resp.location?;
                url = self.redirect(&url, &location)?;
                continue;
            }
            if !(200..300).contains(&resp.status) {
                return None;
            }
            let mut out = Vec::new();
            let mut buffer = [0u8; 65_536];
            while active() {
                let n = resp.body.read(&mut buffer).ok()?;
                if n == 0 {
                    return Some(out);
                }
                if out.len() + n > MAX_SERVER_AUDIO_BYTES {
                    return None;
                }
                out.extend_from_slice(&buffer[..n]);
            }
            return None;
        }
        None
    }
}

fn is_iso_control(ch: char) -> bool {
    let c = ch as u32;
    c <= 0x1F || (0x7F..=0x9F).contains(&c)
}

fn is_fake_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 198 && (18..=19).contains(&o[1])
        }
        IpAddr::V6(_) => false,
    }
}

/// Exact port of upstream `ServerAudioDownload.isPublicAddress`.
pub fn is_public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let (a, b, c) = (o[0], o[1], o[2]);
            if v4.is_unspecified() || v4.is_loopback() || v4.is_link_local() || v4.is_private() || v4.is_multicast() {
                return false;
            }
            if a == 0 || a >= 240 || (a == 100 && (64..=127).contains(&b)) || (a == 192 && b == 0 && c == 0) {
                return false;
            }
            if (a == 192 && b == 0 && c == 2) || (a == 192 && b == 168) {
                return false;
            }
            if is_fake_ip(IpAddr::V4(v4)) || (a == 198 && b == 51 && c == 100) || (a == 203 && b == 0 && c == 113) {
                return false;
            }
            true
        }
        IpAddr::V6(v6) => {
            let b = v6.octets();
            // any/loopback/multicast/site-local (fec0::/10)/link-local (fe80::/10)
            if v6.is_unspecified() || v6.is_loopback() || v6.is_multicast() {
                return false;
            }
            if b[0] == 0xfe && (b[1] & 0xc0) == 0x80 {
                return false;
            }
            if b[0] == 0xfe && (b[1] & 0xc0) == 0xc0 {
                return false;
            }
            if (b[0] & 0xfe) == 0xfc {
                return false;
            }
            if b[0] == 0x20 && b[1] == 0x01 && b[2] == 0x0d && b[3] == 0xb8 {
                return false;
            }
            if b[0] == 0x00 && b[1] == 0x64 && b[2] == 0xff && b[3] == 0x9b {
                return false;
            }
            let mapped = b[..=9].iter().all(|&x| x == 0) && b[10] == 0xff && b[11] == 0xff;
            if mapped {
                return is_public_address(IpAddr::V4(Ipv4Addr::new(b[12], b[13], b[14], b[15])));
            }
            true
        }
    }
}

fn approved_with(address: &str, lookup: &Lookup) -> Option<Url> {
    if address.len() > 8192 || address.chars().any(|c| is_iso_control(c) || c == '\\') {
        return None;
    }
    let scheme_sep = address.find("://")?;
    let after_scheme = &address[scheme_sep + 3..];
    let auth_end_rel = after_scheme.find(['/', '?', '#']).unwrap_or(after_scheme.len());
    let authority = &after_scheme[..auth_end_rel];
    if authority.contains('@') {
        return None;
    }
    let raw_file = &after_scheme[auth_end_rel..];
    let raw_file_no_frag = raw_file.split('#').next().unwrap_or("");

    let url = Url::parse(address).ok()?;
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host).to_owned();
    if let Some(port) = url.port() {
        let default_port = if scheme == "https" { 443 } else { 80 };
        if port != default_port {
            return None;
        }
    }
    let domain = CDN_DOMAINS.iter().find(|d| host == **d || host.ends_with(&format!(".{d}"))).copied()?;

    let resolved = lookup(&host);
    if resolved.is_empty() {
        return None;
    }
    if resolved.len() == 1 && is_fake_ip(resolved[0]) {
        // Proxy synthetic-IP mode: confirm with a reference domain and never substitute a numeric
        // IP for the TLS host (keep SNI and path+query encoding intact).
        let reference = match domain {
            "qqmusic.qq.com" | "tc.qq.com" => "y.qq.com",
            "music.163.com" => "m10.music.126.net",
            _ => "music.163.com",
        };
        let other = lookup(reference);
        if other.len() != 1 || !is_fake_ip(other[0]) || other[0] == resolved[0] {
            return None;
        }
        let file = if raw_file_no_frag.is_empty() { "/".to_owned() } else if raw_file_no_frag.starts_with('?') {
            format!("/{raw_file_no_frag}")
        } else {
            raw_file_no_frag.to_owned()
        };
        return Url::parse(&format!("https://{host}{file}")).ok();
    }
    if resolved.iter().any(|ip| !is_public_address(*ip)) {
        return None;
    }
    Some(url)
}

fn redirect_with(current: &Url, location: &str, lookup: &Lookup) -> Option<Url> {
    let next = current.join(location).ok()?;
    approved_with(next.as_str(), lookup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct MockHttp {
        calls: std::sync::atomic::AtomicUsize,
        statuses: Vec<(u16, Option<String>, Vec<u8>)>,
    }

    impl ServerHttp for MockHttp {
        fn get(&self, _url: &Url) -> Result<ServerHttpResponse, String> {
            let idx = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let (status, loc, body) = self.statuses.get(idx).or_else(|| self.statuses.last()).cloned().unwrap();
            Ok(ServerHttpResponse { status, location: loc, body: Box::new(Cursor::new(body)) })
        }
    }

    fn public_lookup(_: &str) -> Vec<IpAddr> {
        vec!["8.8.8.8".parse().unwrap()]
    }

    fn proxy_lookup(host: &str) -> Vec<IpAddr> {
        let ip = match host {
            "m10.music.126.net" => "198.18.0.131",
            "music.163.com" => "198.18.0.57",
            "isure.stream.qqmusic.qq.com" => "198.18.0.123",
            "y.qq.com" => "198.18.0.149",
            other => panic!("Unexpected DNS lookup: {other}"),
        };
        vec![ip.parse().unwrap()]
    }

    fn http_only(statuses: Vec<(u16, Option<String>, Vec<u8>)>) -> Arc<MockHttp> {
        Arc::new(MockHttp { calls: std::sync::atomic::AtomicUsize::new(0), statuses })
    }

    #[test]
    fn synthetic_dns_uses_verified_https_and_keeps_encoded_parameters() {
        let dl = ServerAudioDownloader::new(Arc::new(proxy_lookup), http_only(vec![]));
        let file = "/audio%2Btrack.mp3?key=a%2Fb+z%3D&part=2";
        let netease = dl.approved(&format!("http://m10.music.126.net:80{file}")).unwrap();
        assert_eq!(netease.as_str(), format!("https://m10.music.126.net{file}"));
        let qq = dl.approved(&format!("https://isure.stream.qqmusic.qq.com{file}")).unwrap();
        assert_eq!(qq.as_str(), format!("https://isure.stream.qqmusic.qq.com{file}"));
        assert_eq!(
            dl.redirect(&qq, &format!("http://isure.stream.qqmusic.qq.com{file}")).map(|u| u.to_string()),
            Some(qq.to_string())
        );
        assert!(dl.redirect(&netease, &format!("http://198.18.0.131{file}")).is_none());
        assert!(dl.redirect(&qq, &format!("https://example.invalid{file}")).is_none());
    }

    #[test]
    fn refuses_ambiguous_dns_and_unconfirmed_fake_ip_answers() {
        let url = "https://m10.music.126.net/audio.mp3";
        assert!(ServerAudioDownloader::new(Arc::new(move |_: &str| vec!["198.18.0.131".parse().unwrap()]), http_only(vec![])).approved(url).is_none());
        assert!(ServerAudioDownloader::new(Arc::new(|_| vec!["198.18.0.131".parse().unwrap(), "192.168.1.10".parse().unwrap()]), http_only(vec![])).approved(url).is_none());
        assert!(ServerAudioDownloader::new(Arc::new(move |host: &str| if host == "music.163.com" { public_lookup(host) } else { vec!["198.18.0.131".parse().unwrap()] }), http_only(vec![])).approved(url).is_none());
        assert!(ServerAudioDownloader::new(Arc::new(proxy_lookup), http_only(vec![])).approved("http://m10.music.126.net:8080/audio.mp3").is_none());
        assert_eq!(ServerAudioDownloader::new(Arc::new(public_lookup), http_only(vec![])).approved(url).unwrap().as_str(), url);
    }

    #[test]
    fn permits_known_cd_s_only_and_rejects_private_targets_and_ssrf_redirects() {
        let dl = ServerAudioDownloader::new(Arc::new(public_lookup), http_only(vec![]));
        assert!(dl.approved("https://m10.music.126.net/song.mp3").is_some());
        assert!(dl.approved("https://isure.stream.qqmusic.qq.com/song.mp3").is_some());
        assert!(dl.approved("https://streamoc.music.tc.qq.com/song.mp3").is_some());
        for url in [
            "http://127.0.0.1/admin",
            "http://user:pass@m10.music.126.net/song.mp3",
            "https://attacker.invalid/song.mp3",
            "https://m10.music.126.net:8443/song.mp3",
            "https://music.126.net.evil.com/song.mp3",
            "https://m10.music.126.net/song.mp3\\evil",
        ] {
            assert!(dl.approved(url).is_none(), "expected reject for {url}");
        }
        let private_dl = ServerAudioDownloader::new(Arc::new(|_| vec!["192.168.1.10".parse().unwrap()]), http_only(vec![]));
        assert!(private_dl.approved("https://m10.music.126.net/song.mp3").is_none());

        let source = Url::parse("https://m10.music.126.net/song.mp3").unwrap();
        assert!(dl.redirect(&source, "http://127.0.0.1/latest").is_none());
        assert!(dl.redirect(&source, "//attacker.invalid/song.mp3").is_none());
        assert!(dl.redirect(&source, "/renewed.mp3").is_some());
    }

    #[test]
    fn redirect_loop_limit_missing_location_and_64mib_cap() {
        // Redirect chain that always points to another valid URL (self-loop): 6 hops max then reject.
        let looping = http_only(vec![(302, Some("/loop.mp3".into()), Vec::new())]);
        let dl = ServerAudioDownloader::new(Arc::new(public_lookup), looping);
        assert!(dl.read("https://m10.music.126.net/a.mp3", &|| true).is_none());

        // Missing Location on 302 -> reject.
        let no_loc = ServerAudioDownloader::new(Arc::new(public_lookup), http_only(vec![(302, None, Vec::new())]));
        assert!(no_loc.read("https://m10.music.126.net/a.mp3", &|| true).is_none());

        // Redirect once then 200 -> succeeds.
        let ok_chain = ServerAudioDownloader::new(Arc::new(public_lookup), http_only(vec![
            (301, Some("https://streamoc.music.tc.qq.com/b.mp3".into()), Vec::new()),
            (200, None, b"audio-bytes".to_vec()),
        ]));
        assert_eq!(ok_chain.read("https://m10.music.126.net/a.mp3", &|| true).unwrap(), b"audio-bytes");

        // Oversized body: cap at 64 MiB without OOM.
        let big_reader = struct_zero_reader::ZeroReader::new(MAX_SERVER_AUDIO_BYTES + 65_536);
        let http = Arc::new(CustomHttp { reader: std::sync::Mutex::new(Some(Box::new(big_reader))) });
        let big_dl = ServerAudioDownloader::new(Arc::new(public_lookup), http);
        assert!(big_dl.read("https://m10.music.126.net/a.mp3", &|| true).is_none());
    }

    #[test]
    fn non_public_ipv6_and_special_ipv4_ranges_rejected() {
        for s in ["0.0.0.0", "127.0.0.1", "169.254.1.1", "100.64.0.1", "192.0.0.1", "192.0.2.1", "198.18.0.1", "198.51.100.1", "203.0.113.1", "240.0.0.1"] {
            let ip: IpAddr = s.parse().unwrap();
            assert!(!is_public_address(ip), "{s} should be non-public");
        }
        for s in ["::1", "::", "fc00::1", "fd12::1", "fe80::1", "fec0::1", "2001:db8::1", "64:ff9b::1", "::ffff:127.0.0.1", "::ffff:192.168.1.1"] {
            let ip: IpAddr = s.parse().unwrap();
            assert!(!is_public_address(ip), "{s} should be non-public");
        }
        assert!(is_public_address("2606:4700:4700::1111".parse().unwrap()));
        assert!(is_public_address("8.8.8.8".parse().unwrap()));
    }

    struct CustomHttp { reader: std::sync::Mutex<Option<Box<dyn Read + Send + Sync>>> }
    impl ServerHttp for CustomHttp {
        fn get(&self, _: &Url) -> Result<ServerHttpResponse, String> {
            let r = self.reader.lock().unwrap().take().unwrap();
            Ok(ServerHttpResponse { status: 200, location: None, body: r })
        }
    }
    mod struct_zero_reader {
        pub struct ZeroReader { remaining: usize }
        impl ZeroReader { pub fn new(n: usize) -> Self { Self { remaining: n } } }
        impl std::io::Read for ZeroReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let n = self.remaining.min(buf.len());
                buf[..n].fill(0);
                self.remaining -= n;
                Ok(n)
            }
        }
    }
}

//! RFC 6265 风格的内存 Cookie 罐：替代 Java `java.net.CookieManager`。
//! - 按 `(domain, path, name)` 去重替换；支持 `Domain`/`Path`/`Secure`/`Max-Age`/`Expires`（含 RFC1123 日期解析）；
//! - 过期 Cookie 不写入响应 Cookie 头（Max-Age <= 0 或 Expires < now 立即删除同名项）；
//! - 序列化结构兼容上游 `NativeAccounts` 的 `{origin,name,value,domain,path,expires}` JSON。

use std::collections::BTreeMap;

use serde_json::{Value, json};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub host_only: bool,
    /// 过期时间 epoch 毫秒；`0` 表示会话 Cookie（进程内有效，持久化时写 0，重载后仍按会话 Cookie 保留）。
    pub expires_ms: i64,
}

impl Cookie {
    pub fn is_expired(&self, now_ms: i64) -> bool {
        self.expires_ms > 0 && self.expires_ms <= now_ms
    }

    pub fn matches_url(&self, url: &Url, now_ms: i64) -> bool {
        if self.is_expired(now_ms) {
            return false;
        }
        if self.secure && url.scheme() != "https" {
            return false;
        }
        let Some(host) = url.host_str().map(|h| h.to_ascii_lowercase()) else {
            return false;
        };
        let domain = self.domain.trim_start_matches('.').to_ascii_lowercase();
        let domain_ok = if self.host_only {
            host == domain
        } else {
            host == domain || host.ends_with(&format!(".{domain}"))
        };
        if !domain_ok {
            return false;
        }
        let req_path = if url.path().is_empty() { "/" } else { url.path() };
        let cpath = if self.path.is_empty() { "/" } else { self.path.as_str() };
        if cpath == "/" {
            return true;
        }
        if req_path == cpath {
            return true;
        }
        if req_path.starts_with(cpath) {
            return cpath.ends_with('/') || req_path.as_bytes().get(cpath.len()) == Some(&b'/');
        }
        false
    }
}

#[derive(Debug, Clone, Default)]
pub struct CookieJar {
    entries: BTreeMap<(String, String, String), Cookie>,
}

pub fn now_epoch_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        // WASM has no OS wall clock; relative timers use monotonic_ms.
        return (crate::network::protocol::monotonic_ms() as i64).max(0);
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, cookie: Cookie) {
        let domain = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
        let key = (domain.clone(), cookie.path.clone(), cookie.name.clone());
        if cookie.expires_ms != 0 && cookie.expires_ms <= now_epoch_ms() {
            self.entries.remove(&key);
            return;
        }
        self.entries.insert(key, cookie);
    }

    /// 解析一条 `Set-Cookie` 头并按指定 origin 校验/写入。
    pub fn store_set_cookie(&mut self, origin: &Url, header: &str, now_ms: i64) -> Option<Cookie> {
        let first = header.split(';').next().unwrap_or("").trim();
        let eq = first.find('=')?;
        if eq == 0 {
            return None;
        }
        let name = first[..eq].trim().to_owned();
        let value = first[eq + 1..].trim().to_owned();
        if name.is_empty() || name.chars().any(|c| c.is_control() || c == ';') {
            return None;
        }
        let origin_host = origin.host_str()?.to_ascii_lowercase();

        let mut domain_attr: Option<String> = None;
        let mut path_attr: Option<String> = None;
        let mut secure = false;
        let mut max_age_ms: Option<i64> = None;
        let mut expires_ms: Option<i64> = None;

        for attr in header.split(';').skip(1) {
            let attr = attr.trim();
            let (k, v) = match attr.find('=') {
                Some(p) => (attr[..p].trim().to_ascii_lowercase(), attr[p + 1..].trim().trim_matches('"').to_owned()),
                None => (attr.to_ascii_lowercase(), String::new()),
            };
            match k.as_str() {
                "domain" if !v.is_empty() => domain_attr = Some(v.to_ascii_lowercase()),
                "path" if v.starts_with('/') => path_attr = Some(v),
                "secure" => secure = true,
                "max-age" => {
                    if let Ok(secs) = v.parse::<i64>() {
                        max_age_ms = Some(secs.saturating_mul(1000));
                    }
                }
                "expires" => {
                    if let Some(ts) = parse_http_date_ms(&v) {
                        expires_ms = Some(ts);
                    }
                }
                _ => {}
            }
        }

        let host_only = domain_attr.is_none();
        let mut domain = domain_attr.unwrap_or_else(|| origin_host.clone());
        domain = domain.trim_start_matches('.').to_ascii_lowercase();
        if domain.is_empty() {
            return None;
        }
        // RFC6265 域匹配约束：origin host 必须等于 domain 或以 .domain 结尾；拒绝公共后缀裸顶级域（如 .com）
        let host_matches = origin_host == domain || origin_host.ends_with(&format!(".{domain}"));
        if !host_matches || !domain.contains('.') {
            return None;
        }

        let path = path_attr.unwrap_or_else(|| default_path(origin.path()));
        let expires_ms = match max_age_ms {
            Some(delta) => {
                if delta <= 0 {
                    // 立即过期：删除同名项
                    self.entries.remove(&(domain.clone(), path.clone(), name.clone()));
                    return None;
                }
                now_ms.saturating_add(delta)
            }
            None => expires_ms.unwrap_or(0),
        };
        if expires_ms != 0 && expires_ms <= now_ms {
            self.entries.remove(&(domain.clone(), path.clone(), name.clone()));
            return None;
        }

        let cookie = Cookie { name, value, domain: format!(".{domain}"), path, secure, host_only, expires_ms };
        self.entries.insert((domain, cookie.path.clone(), cookie.name.clone()), cookie.clone());
        Some(cookie)
    }

    pub fn header_for_url(&self, url: &Url, now_ms: i64) -> String {
        let mut matched: Vec<&Cookie> = self.entries.values().filter(|c| c.matches_url(url, now_ms)).collect();
        // RFC6265：路径更具体的排前面
        matched.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.name.cmp(&b.name)));
        matched
            .into_iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn get(&self, name: &str, now_ms: i64) -> Option<String> {
        self.entries
            .values()
            .find(|c| c.name == name && !c.is_expired(now_ms))
            .map(|c| c.value.clone())
    }

    pub fn all_active(&self, now_ms: i64) -> Vec<Cookie> {
        self.entries.values().filter(|c| !c.is_expired(now_ms)).cloned().collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 从上游 `NativeAccounts` 持久化的 cookie JSON 项恢复。
    pub fn add_persisted(&mut self, origin_url: &str, name: &str, value: &str, domain: &str, path: &str, expires_ms: i64, now_ms: i64) -> bool {
        let Ok(origin) = Url::parse(origin_url) else { return false };
        let (Some(host), Some(allowed_domain)) = (origin.host_str().map(|h| h.to_ascii_lowercase()), Some(domain.trim_start_matches('.').to_ascii_lowercase())) else {
            return false;
        };
        if host != allowed_domain && !host.ends_with(&format!(".{allowed_domain}")) {
            return false;
        }
        if expires_ms != 0 && expires_ms <= now_ms {
            return false;
        }
        self.insert(Cookie {
            name: name.to_owned(),
            value: value.to_owned(),
            domain: format!(".{allowed_domain}"),
            path: if path.starts_with('/') { path.to_owned() } else { "/".to_owned() },
            secure: true,
            host_only: false,
            expires_ms,
        });
        true
    }

    pub fn to_persisted_array(&self, origin_url: &str) -> Vec<Value> {
        self.all_active(now_epoch_ms())
            .into_iter()
            .map(|c| {
                json!({
                    "origin": origin_url,
                    "name": c.name,
                    "value": c.value,
                    "domain": c.domain,
                    "path": c.path,
                    "expires": c.expires_ms,
                })
            })
            .collect()
    }
}

fn default_path(req_path: &str) -> String {
    if !req_path.starts_with('/') || req_path == "/" {
        return "/".to_owned();
    }
    match req_path.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(idx) => req_path[..idx].to_owned(),
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// 解析常见 HTTP `Expires` 日期：`Wed, 30 Dec 2026 12:34:56 GMT` / `Wed, 30-Dec-26 12:34:56 GMT`。
pub fn parse_http_date_ms(text: &str) -> Option<i64> {
    let cleaned: String = text.chars().map(|c| if c == '-' { ' ' } else { c }).collect();
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let mut day: Option<i64> = None;
    let mut month: Option<i64> = None;
    let mut year: Option<i64> = None;
    let mut time: Option<(i64, i64, i64)> = None;

    for raw_tok in &tokens {
        let tok = raw_tok.trim_matches(',');
        if let Some((h, rest)) = tok.split_once(':') {
            let parts: Vec<&str> = tok.split(':').collect();
            if parts.len() == 3 && h.len() <= 2 {
                if let (Ok(hh), Ok(mm), Ok(ss)) = (parts[0].parse(), parts[1].parse(), parts[2].parse()) {
                    time = Some((hh, mm, ss));
                    let _ = rest;
                    continue;
                }
            }
        }
        let lower = tok.to_ascii_lowercase();
        let m = match lower.as_str() {
            "jan" | "january" => 1,
            "feb" | "february" => 2,
            "mar" | "march" => 3,
            "apr" | "april" => 4,
            "may" => 5,
            "jun" | "june" => 6,
            "jul" | "july" => 7,
            "aug" | "august" => 8,
            "sep" | "sept" | "september" => 9,
            "oct" | "october" => 10,
            "nov" | "november" => 11,
            "dec" | "december" => 12,
            _ => 0,
        };
        if m != 0 {
            month = Some(m);
            continue;
        }
        if tok.chars().all(|c| c.is_ascii_digit()) {
            if tok.len() == 4 {
                year = tok.parse().ok();
            } else if tok.len() <= 2 && day.is_none() {
                day = tok.parse().ok();
            } else if tok.len() == 2 {
                let y: i64 = tok.parse().ok()?;
                year = Some(if y >= 70 { 1900 + y } else { 2000 + y });
            }
        }
    }
    let (y, mo, d) = (year?, month?, day?);
    let (hh, mm, ss) = time.unwrap_or((0, 0, 0));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, mo, d);
    Some(((days * 86400 + hh * 3600 + mm * 60 + ss) as i64) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_cookie_domain_path_secure_and_expiry_rules() {
        let mut jar = CookieJar::new();
        let origin = Url::parse("https://music.163.com/login").unwrap();
        assert!(jar.store_set_cookie(&origin, "MUSIC_U=abc123; Domain=.music.163.com; Path=/; Secure; Max-Age=3600", now_epoch_ms()).is_some());
        assert!(jar.store_set_cookie(&origin, "csrf=xyz; Path=/", now_epoch_ms()).is_some());
        // 拒绝跨域设置到非父域 cookie
        assert!(jar.store_set_cookie(&origin, "evil=1; Domain=qq.com; Path=/", now_epoch_ms()).is_none());
        // 拒绝裸公共后缀
        assert!(jar.store_set_cookie(&origin, "root=1; Domain=com; Path=/", now_epoch_ms()).is_none());
        // Max-Age=0 删除同名 Cookie
        jar.store_set_cookie(&origin, "MUSIC_U=gone; Domain=.music.163.com; Max-Age=0", now_epoch_ms());
        assert_eq!(jar.get("MUSIC_U", now_epoch_ms()), None);

        let same_host = Url::parse("https://music.163.com/eapi/test").unwrap();
        assert!(jar.header_for_url(&same_host, now_epoch_ms()).contains("csrf=xyz"));
        let sub = Url::parse("https://interface3.music.163.com/eapi/test").unwrap();
        assert!(!jar.header_for_url(&sub, now_epoch_ms()).contains("csrf="));
        // 未指定 Domain 的 host_only cookie 不发给子域
        assert!(!jar.header_for_url(&Url::parse("https://api.music.163.com/").unwrap(), now_epoch_ms()).contains("csrf="));

        assert_eq!(parse_http_date_ms("Wed, 30 Dec 2026 12:34:56 GMT"), Some(1_798_634_096_000));
    }

    #[test]
    fn persisted_roundtrip_rejects_wrong_domain() {
        let mut jar = CookieJar::new();
        assert!(jar.add_persisted("https://y.qq.com/", "qqmusic_key", "k1", ".qq.com", "/", 0, now_epoch_ms()));
        assert!(!jar.add_persisted("https://evil.com/", "qqmusic_key", "k2", ".qq.com", "/", 0, now_epoch_ms()));
        assert_eq!(jar.get("qqmusic_key", now_epoch_ms()).as_deref(), Some("k1"));
    }
}

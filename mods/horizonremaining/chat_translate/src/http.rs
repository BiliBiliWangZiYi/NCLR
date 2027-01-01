//! A small HTTP/1.1 client for an OpenAI-compatible `/chat/completions` endpoint.
//!
//! The mod only needs plain HTTP for local servers (Ollama, LM Studio, vLLM and
//! friends). Keeping the client here avoids adding a TLS/native provider to the
//! native mod build. An `https://` base URL is refused with a clear message.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// The endpoint and key read from the environment.
#[derive(Clone, Debug)]
pub struct ApiConfig {
    pub base_url: String,
    pub api_key: String,
}

/// Short activation keywords attached whenever chat context is present.
/// This is a tunable variable: placeholder wording for now, to be adjusted
/// after the prompt A/B (no full Minecraft framing here).
pub const CONTEXT_KEYWORDS: &str = "Minecraft 方块 服务器 玩家 生存 物品 生物 聊天";

/// Recent chat context attached to a translation request.
pub struct ChatContext<'a> {
    /// Previous player chat lines, oldest first: `(sender, message)`.
    pub recent: &'a [(String, String)],
    /// Player IDs recently active in chat.
    pub active_ids: &'a [String],
}

impl ApiConfig {
    /// `OPENAI_BASE_URL` (or `OPENAI_API_BASE`) and `OPENAI_API_KEY`.
    ///
    /// The default is Ollama's OpenAI-compatible endpoint. The key is optional
    /// and is never logged.
    pub fn from_env() -> Self {
        let base_url = std::env::var("OPENAI_BASE_URL")
            .or_else(|_| std::env::var("OPENAI_API_BASE"))
            .unwrap_or_else(|_| "http://127.0.0.1:11434/v1".to_owned());
        let api_key = std::env::var("OPENAI_API_KEY").unwrap_or_default();
        Self { base_url, api_key }
    }
}

/// Translate `text` into `target_name` (`target_code`) with `model`.
pub fn translate(
    config: &ApiConfig,
    model: &str,
    target_name: &str,
    target_code: &str,
    text: &str,
    context: Option<&ChatContext<'_>>,
) -> Result<String, String> {
    let base = config.base_url.trim().trim_end_matches('/');
    let (host, port, path) = parse_http_url(base)?;
    let path = format!("{}/chat/completions", path.trim_end_matches('/'));
    let prompt = build_prompt(target_name, target_code, text, context);
    let body = serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
        "temperature": 0,
        "stream": false,
    });
    let body = serde_json::to_vec(&body).map_err(|e| format!("request encoding failed: {e}"))?;

    let mut stream = connect(&host, port)?;
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if !config.api_key.is_empty() {
        request.push_str(&format!("Authorization: Bearer {}\r\n", config.api_key));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|()| stream.write_all(&body))
        .map_err(|e| format!("request failed: {e}"))?;

    let response = read_all(&mut stream)?;
    let (status, headers, body) = split_response(&response)?;
    let body = if headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
    }) {
        decode_chunked(body)?
    } else {
        body.to_vec()
    };
    if !(200..300).contains(&status) {
        let detail = serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .pointer("/error/message")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| {
                String::from_utf8_lossy(&body)
                    .trim()
                    .chars()
                    .take(300)
                    .collect()
            });
        return Err(format!("server returned HTTP {status}: {detail}"));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| format!("invalid JSON response: {e}"))?;
    let content = value
        .pointer("/choices/0/message/content")
        .ok_or_else(|| "response has no choices[0].message.content".to_owned())?;
    let text = match content {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join(""),
        _ => return Err("response content is not text".to_owned()),
    };
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("the translation server returned an empty response".to_owned());
    }
    if looks_like_prompt_echo(&text) {
        return Err("the translation server echoed the prompt".to_owned());
    }
    Ok(text)
}

fn context_block(context: Option<&ChatContext<'_>>) -> String {
    let Some(context) = context else {
        return String::new();
    };
    if context.recent.is_empty() && context.active_ids.is_empty() {
        return String::new();
    }
    let mut block =
        String::from("Recent chat (oldest first; context only, do not translate these lines):\n");
    for (sender, message) in context.recent {
        block.push_str(sender);
        block.push_str(": ");
        block.push_str(message);
        block.push('\n');
    }
    if !context.active_ids.is_empty() {
        block.push_str("Active player IDs: ");
        block.push_str(&context.active_ids.join(", "));
        block.push_str(".\n");
    }
    block.push_str("Game context: ");
    block.push_str(CONTEXT_KEYWORDS);
    block.push_str(".\n");
    block.push_str(
        "Keep player IDs, their shorthand forms, /commands, and Minecraft identifiers \
         exactly as written; never translate or transliterate them.\n\n",
    );
    block
}

fn build_prompt(
    target_name: &str,
    target_code: &str,
    text: &str,
    context: Option<&ChatContext<'_>>,
) -> String {
    let context = context_block(context);
    if target_code == "zh-Hans"
        && let Some(terms) = crate::glossary::matched_terms(text)
    {
        if !context.is_empty() {
            return format!(
                "You are a professional translator for Minecraft multiplayer chat. Minecraft is a sandbox game \
                 about mining, crafting, building, exploring, fighting mobs, and redstone. The recent chat, \
                 player IDs and game context above \"Message to translate:\" are context only: do not translate \
                 them and do not repeat these instructions. Translate the message after \"Message to translate:\" \
                 into {target_name} ({target_code}), using natural Chinese and standard Minecraft terminology. \
                 Produce only the translation of that message, without any additional explanations, commentary, \
                 or the term list itself.\n\nCommon Minecraft and server terms (use these when they fit the context):\n\
                 {terms}.\n\n{context}Message to translate:\n{text}",
                terms = terms.join("; ")
            );
        }
        return format!(
            "You are a professional translator for Minecraft multiplayer chat. Minecraft is a sandbox game \
             about mining, crafting, building, exploring, fighting mobs, and redstone. Translate the following \
             message into {target_name} ({target_code}), using natural Chinese and standard Minecraft terminology. \
             Produce only the translation of the message below, without any additional explanations, commentary, \
             or the term list itself.\n\nCommon Minecraft and server terms (use these when they fit the context):\n\
             {terms}.\n\n{context}Message to translate:\n{text}",
            terms = terms.join("; ")
        );
    }
    if !context.is_empty() {
        return format!(
            "You are a professional translator. The recent chat, player IDs and game context above \
             \"Message to translate:\" are context only: do not translate them and do not repeat these \
             instructions. Translate the message after \"Message to translate:\" into {target_name} ({target_code}). \
             Produce only the translation of that message, without any additional explanations or commentary.\n\n\
             {context}Message to translate:\n{text}"
        );
    }
    format!(
        "You are a professional translator. Translate the following text into {target_name} ({target_code}). \
         Produce only the translation, without any additional explanations or commentary.\n\n{text}"
    )
}

fn looks_like_prompt_echo(text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "You are a professional translator",
        "Common Minecraft and server terms",
        "Message to translate:",
        "Produce only the translation",
        "mb = 我的错",
        "gm = 早上好",
        "Recent chat (oldest first",
        "Active player IDs:",
        "Keep player IDs",
    ];
    MARKERS
        .iter()
        .filter(|marker| text.contains(**marker))
        .count()
        >= 2
}

fn connect(host: &str, port: u16) -> Result<TcpStream, String> {
    let mut last = None;
    for address in (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {host}: {e}"))?
    {
        match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(90)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
                return Ok(stream);
            }
            Err(error) => last = Some(error),
        }
    }
    Err(format!(
        "cannot connect to {host}:{port}: {}",
        last.map_or_else(|| "no address".to_owned(), |e| e.to_string())
    ))
}

/// Fetch the model IDs advertised by an OpenAI-compatible `/models` endpoint.
/// Uses short timeouts so the settings screen can probe several local gateways
/// (Ollama, Magpie, CC Switch, LM Studio, vLLM, ...) without hanging.
pub fn list_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    let base = base_url.trim().trim_end_matches('/');
    let (host, port, path) = parse_http_url(base)?;
    let path = format!("{}/models", path.trim_end_matches('/'));
    let address = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {host}: {e}"))?
        .next()
        .ok_or_else(|| format!("no address for {host}:{port}"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300))
        .map_err(|e| format!("cannot connect to {host}:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    let mut request =
        format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    if !api_key.trim().is_empty() {
        request.push_str(&format!("Authorization: Bearer {}\r\n", api_key.trim()));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("request failed: {e}"))?;
    let response = read_all(&mut stream)?;
    let (status, headers, body) = split_response(&response)?;
    let body = if headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
    }) {
        decode_chunked(body)?
    } else {
        body.to_vec()
    };
    if !(200..300).contains(&status) {
        return Err(format!("server returned HTTP {status}"));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| format!("invalid JSON response: {e}"))?;
    let ids = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "response has no data array".to_owned())?
        .iter()
        .filter_map(|item| item.get("id").and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(ids)
}

fn read_all(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&buffer[..n]);
                if out.len() > 8 * 1024 * 1024 {
                    return Err("response is too large".to_owned());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("response read failed: {error}")),
        }
    }
    Ok(out)
}

type Headers = Vec<(String, String)>;

fn split_response(response: &[u8]) -> Result<(u16, Headers, &[u8]), String> {
    let end = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| "response has no HTTP headers".to_owned())?;
    let head = std::str::from_utf8(&response[..end])
        .map_err(|_| "response headers are not UTF-8".to_owned())?;
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| "response has no status line".to_owned())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .collect();
    Ok((status, headers, &response[end + 4..]))
}

fn decode_chunked(mut body: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|window| window == b"\r\n")
            .ok_or_else(|| "chunked response ended before its size line".to_owned())?;
        let size_text = std::str::from_utf8(&body[..line_end])
            .map_err(|_| "chunk size is not UTF-8".to_owned())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| format!("invalid chunk size {size_text:?}"))?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err("chunked response is truncated".to_owned());
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// OpenAI-compatible endpoints are supported; use a local http server or a reverse proxy".to_owned())?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err("the API URL has no host".to_owned());
    }
    let (host, port) = if let Some(after) = authority.strip_prefix('[') {
        let end = after
            .find(']')
            .ok_or_else(|| "invalid IPv6 host".to_owned())?;
        let host = &after[..end];
        let port = after[end + 1..].strip_prefix(':').map_or(Ok(80), |port| {
            port.parse::<u16>().map_err(|_| "invalid port".to_owned())
        })?;
        (host.to_owned(), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        match port.parse::<u16>() {
            Ok(port) => (host.to_owned(), port),
            Err(_) => (authority.to_owned(), 80),
        }
    } else {
        (authority.to_owned(), 80)
    };
    if host.is_empty() {
        return Err("the API URL has no host".to_owned());
    }
    Ok((host, port, path.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_default_and_a_path() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:11434/v1").unwrap(),
            ("127.0.0.1".to_owned(), 11434, "/v1".to_owned())
        );
        assert_eq!(
            parse_http_url("http://localhost").unwrap(),
            ("localhost".to_owned(), 80, String::new())
        );
        assert!(parse_http_url("https://example.com/v1").is_err());
    }

    #[test]
    fn decodes_chunked_bodies() {
        assert_eq!(
            decode_chunked(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n").unwrap(),
            b"hello world"
        );
    }

    #[test]
    fn chinese_prompt_uses_only_matched_terms() {
        let prompt = build_prompt(
            "Chinese (Simplified)",
            "zh-Hans",
            "There is a creeper near the chunks",
            None,
        );
        assert!(prompt.contains("Minecraft is a sandbox game"));
        assert!(prompt.contains("creeper = 苦力怕"));
        assert!(prompt.contains("chunks = 区块"));
        assert!(prompt.contains("mb = 我的错"));
        assert!(!prompt.contains("mace = 重锤"));
        assert!(prompt.contains("Message to translate:"));
        assert!(prompt.contains("term list itself"));
    }

    #[test]
    fn generic_chat_keeps_the_generic_prompt() {
        let prompt = build_prompt(
            "Chinese (Simplified)",
            "zh-Hans",
            "He said it's agent.",
            None,
        );
        assert!(prompt.starts_with("You are a professional translator."));
        assert!(!prompt.contains("Minecraft"));
        assert!(!prompt.contains("creeper"));
    }

    #[test]
    fn other_targets_do_not_use_the_chinese_glossary() {
        let prompt = build_prompt("English", "en", "There is a creeper near the chunks", None);
        assert!(prompt.starts_with("You are a professional translator."));
        assert!(!prompt.contains("Minecraft"));
        assert!(!prompt.contains("苦力怕"));
    }

    #[test]
    fn abbreviations_activate_the_core_glossary() {
        let prompt = build_prompt("Chinese (Simplified)", "zh-Hans", "gm", None);
        assert!(prompt.contains("gm = 早上好"));
        assert!(prompt.contains("Minecraft is a sandbox game"));
    }

    #[test]
    fn context_attaches_ids_and_short_keywords_without_framing() {
        let recent = vec![
            ("2Lost4Minecraft".to_owned(), "2 keys".to_owned()),
            ("lastuniverse".to_owned(), "albatrkz is cute".to_owned()),
        ];
        let active = vec!["2Lost4Minecraft".to_owned(), "lastuniverse".to_owned()];
        let ctx = ChatContext {
            recent: &recent,
            active_ids: &active,
        };
        let prompt = build_prompt("Spanish", "es", "yo 2lost what should i play?", Some(&ctx));
        assert!(prompt.starts_with("You are a professional translator."));
        assert!(prompt.contains("Recent chat (oldest first; context only"));
        assert!(prompt.contains("2Lost4Minecraft: 2 keys"));
        assert!(prompt.contains("lastuniverse: albatrkz is cute"));
        assert!(prompt.contains("Active player IDs: 2Lost4Minecraft, lastuniverse."));
        assert!(prompt.contains(CONTEXT_KEYWORDS));
        assert!(prompt.contains("Keep player IDs, their shorthand forms"));
        assert!(prompt.contains("Message to translate:\nyo 2lost what should i play?"));
        // Always-on context uses short keywords, not the full Minecraft framing.
        assert!(!prompt.contains("sandbox game"));
    }

    #[test]
    fn gated_glossary_context_keeps_matched_terms_and_context() {
        let recent = vec![("albatrkz".to_owned(), "flaying forever".to_owned())];
        let active = vec!["albatrkz".to_owned()];
        let ctx = ChatContext {
            recent: &recent,
            active_ids: &active,
        };
        let prompt = build_prompt("Chinese (Simplified)", "zh-Hans", "we cooked", Some(&ctx));
        assert!(prompt.contains("Minecraft is a sandbox game"));
        assert!(prompt.contains("we cooked = 我们赢了/干得漂亮"));
        assert!(prompt.contains("albatrkz: flaying forever"));
        assert!(prompt.contains("Active player IDs: albatrkz."));
        assert!(prompt.ends_with("Message to translate:\nwe cooked"));
    }

    #[test]
    fn empty_context_keeps_the_original_prompts() {
        let recent: Vec<(String, String)> = Vec::new();
        let active: Vec<String> = Vec::new();
        let ctx = ChatContext {
            recent: &recent,
            active_ids: &active,
        };
        assert_eq!(
            build_prompt("Chinese (Simplified)", "zh-Hans", "hello", Some(&ctx)),
            build_prompt("Chinese (Simplified)", "zh-Hans", "hello", None)
        );
        assert_eq!(
            build_prompt("Chinese (Simplified)", "zh-Hans", "gm", Some(&ctx)),
            build_prompt("Chinese (Simplified)", "zh-Hans", "gm", None)
        );
    }

    #[test]
    fn detects_context_prompt_echo() {
        assert!(looks_like_prompt_echo(
            "Recent chat (oldest first; context only, do not translate these lines):\n\
             Alex: hi\nActive player IDs: Alex.\nMessage to translate:\nhello"
        ));
    }

    #[test]
    fn context_prompt_snapshot() {
        let recent = vec![
            ("2Lost4Minecraft".to_owned(), "2 keys".to_owned()),
            ("lastuniverse".to_owned(), "albatrkz is cute".to_owned()),
        ];
        let active = vec!["2Lost4Minecraft".to_owned(), "lastuniverse".to_owned()];
        let ctx = ChatContext {
            recent: &recent,
            active_ids: &active,
        };
        let prompt = build_prompt(
            "Chinese (Simplified)",
            "zh-Hans",
            "yo 2lost what should i play?",
            Some(&ctx),
        );
        println!("BEGIN\n{prompt}\nEND");
    }

    #[test]
    fn detects_a_prompt_echo() {
        assert!(looks_like_prompt_echo(
            "Common Minecraft and server terms (use these when they fit the context): mb = 我的错; gm = 早上好"
        ));
        assert!(looks_like_prompt_echo(
            "You are a professional translator for Minecraft multiplayer chat. Message to translate:"
        ));
        assert!(!looks_like_prompt_echo("你好，服务器里有一只苦力怕。"));
    }

    #[test]
    #[ignore = "needs a local OpenAI-compatible server"]
    fn live_translation_round_trip() {
        let config = ApiConfig::from_env();
        let out = translate(
            &config,
            "translategemma:4b",
            "Chinese (Simplified)",
            "zh-Hans",
            "Hello, welcome to the server!",
            None,
        )
        .expect("translation");
        assert!(out.chars().any(char::is_alphabetic), "{out:?}");
    }

    #[test]
    #[ignore = "needs a local OpenAI-compatible server"]
    fn live_translation_uses_the_minecraft_glossary() {
        let config = ApiConfig::from_env();
        let out = translate(
            &config,
            "translategemma:4b",
            "Chinese (Simplified)",
            "zh-Hans",
            "The creeper is in the chunks.",
            None,
        )
        .expect("translation");
        assert!(out.contains("苦力怕") || out.contains("爬行者"), "{out:?}");
        assert!(out.contains("区块") || out.contains("数据块"), "{out:?}");
    }

    #[test]
    #[ignore = "needs a local OpenAI-compatible server"]
    fn live_translation_with_context_preserves_ids() {
        let config = ApiConfig::from_env();
        let model = std::env::var("TRANSLATE_TEST_MODEL")
            .unwrap_or_else(|_| "hy-mt3-1.8b-mc:q8_0".to_owned());
        let recent = vec![
            ("2Lost4Minecraft".to_owned(), "2 keys".to_owned()),
            ("lastuniverse".to_owned(), "albatrkz is cute".to_owned()),
        ];
        let active = vec!["2Lost4Minecraft".to_owned(), "lastuniverse".to_owned()];
        let context = ChatContext {
            recent: &recent,
            active_ids: &active,
        };
        let out = translate(
            &config,
            &model,
            "Chinese (Simplified)",
            "zh-Hans",
            "yo 2lost what should i play? solos bw or doubles",
            Some(&context),
        )
        .expect("translation");
        assert!(out.to_lowercase().contains("2lost"), "{out:?}");
        assert!(!out.contains("我输了"), "{out:?}");
    }

    #[test]
    fn list_models_reads_openai_compatible_endpoint() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap();
            assert!(
                std::str::from_utf8(&buf[..n])
                    .unwrap()
                    .starts_with("GET /v1/models HTTP/1.1")
            );
            let body =
                r#"{"object":"list","data":[{"id":"hy-mt3-1.8b:q8_0"},{"id":"hy-mt3-7b:q4_k_m"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        let ids = list_models(&format!("http://127.0.0.1:{port}/v1"), "").unwrap();
        server.join().unwrap();
        assert_eq!(ids, vec!["hy-mt3-1.8b:q8_0", "hy-mt3-7b:q4_k_m"]);
    }
}

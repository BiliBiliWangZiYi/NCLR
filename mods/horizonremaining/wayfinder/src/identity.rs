//! Identities and on-disk path helpers: game folder location, server/save source, dimension and
//! map folder names, and every `data_files()` path the mod uses.

use mod_api::ClientServer;

use crate::model::selection::SURFACE_LAYER;

const MAX_COMPONENT_BYTES: usize = 128;

pub fn sanitize_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dot = false;
    for c in input.chars() {
        if c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') {
            out.push('_');
            prev_dot = false;
        } else if c == '.' {
            if !prev_dot {
                out.push('.');
            }
            prev_dot = true;
        } else {
            out.push(c);
            prev_dot = false;
        }
    }
    if out.len() > MAX_COMPONENT_BYTES {
        let mut end = MAX_COMPONENT_BYTES;
        while end > 0 && !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    if out.is_empty() {
        out.push('_');
    }
    let base = out.split('.').next().unwrap_or("");
    let reserved = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|r| base.eq_ignore_ascii_case(r));
    let bytes = base.as_bytes();
    let com_lpt = bytes.len() == 4
        && (bytes[..3].eq_ignore_ascii_case(b"COM") || bytes[..3].eq_ignore_ascii_case(b"LPT"))
        && matches!(bytes[3], b'1'..=b'9');
    if reserved || com_lpt {
        out.insert(0, '_');
    }
    out
}

/// The address without a trailing `:port` (IPv6 brackets kept).
pub fn address_without_port(address: &str) -> String {
    let trimmed = address.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((ip, _)) = rest.split_once(']') {
            return format!("[{ip}]");
        }
        return trimmed.to_owned();
    }
    match trimmed.rsplit_once(':') {
        Some((host, _port)) if !host.contains(':') && !host.is_empty() => host.to_owned(),
        _ => trimmed.to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Singleplayer,
    Multiplayer,
}

/// A world source identity: a save folder (singleplayer) or a server address (multiplayer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldSource {
    /// `local_<save>`, `server_<address>` or `server_unknown`.
    pub folder: String,
    /// What the UI shows.
    pub label: String,
    pub kind: SourceKind,
}

impl WorldSource {
    pub fn from_server(
        server: Option<&ClientServer>,
        differentiate_by_address: bool,
    ) -> Option<Self> {
        let server = server?;
        if server.integrated_local
            && let Some(folder) = server.save_folder.clone()
        {
            let label = server
                .name
                .clone()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| folder.clone());
            return Some(Self {
                folder: format!("local_{}", sanitize_component(&folder)),
                label,
                kind: SourceKind::Singleplayer,
            });
        }
        if let Some(address) = server.address.clone() {
            let key = if differentiate_by_address {
                address_without_port(&address)
            } else {
                "shared".to_owned()
            };
            let key = if key.is_empty() {
                "unknown".to_owned()
            } else {
                key
            };
            return Some(Self {
                folder: format!("server_{}", sanitize_component(&key)),
                label: address,
                kind: SourceKind::Multiplayer,
            });
        }
        if server.name.is_some() {
            return Some(Self {
                folder: "server_unknown".to_owned(),
                label: server.name.clone().unwrap_or_default(),
                kind: SourceKind::Multiplayer,
            });
        }
        None
    }
}

/// Folder name of a dimension (`overworld`, `the_nether`, `the_end`, `<ns>__<path>`).
pub fn dimension_folder(dimension: &str) -> String {
    match dimension {
        "minecraft:overworld" => "overworld".to_owned(),
        "minecraft:the_nether" => "the_nether".to_owned(),
        "minecraft:the_end" => "the_end".to_owned(),
        other => {
            let (ns, path) = other.split_once(':').unwrap_or(("minecraft", other));
            let ns = sanitize_component(&escape_dim_component(ns));
            let path = sanitize_component(&escape_dim_component(path).replace('/', "~"));
            format!("{ns}__{path}")
        }
    }
}

fn escape_dim_component(raw: &str) -> String {
    raw.replace('%', "%25")
        .replace('_', "%5F")
        .replace('~', "%7E")
}

fn unescape_dim_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = bytes[i + 1].to_ascii_uppercase();
            let lo = bytes[i + 2].to_ascii_uppercase();
            let decoded = match (hi, lo) {
                (b'2', b'5') => Some('%'),
                (b'5', b'F') => Some('_'),
                (b'7', b'E') => Some('~'),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                i += 3;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Inverse of [`dimension_folder`]: converts a folder name back to a dimension id.
pub fn folder_to_dimension(folder: &str) -> String {
    match folder {
        "overworld" | "null" => "minecraft:overworld".to_owned(),
        "the_nether" | "DIM-1" => "minecraft:the_nether".to_owned(),
        "the_end" | "DIM1" => "minecraft:the_end".to_owned(),
        other => {
            if let Some((ns, path)) = other.split_once("__") {
                format!(
                    "{}:{}",
                    unescape_dim_component(ns),
                    unescape_dim_component(&path.replace('~', "/"))
                )
            } else if let Some((ns, path)) = other.split_once('$') {
                format!("{ns}:{}", path.replace('%', "/"))
            } else {
                other.to_owned()
            }
        }
    }
}

/// Coordinate scale factor for a dimension (Nether = 8.0, others = 1.0).
pub fn dim_coord_scale(dimension: &str) -> f64 {
    if dimension == "minecraft:the_nether" {
        8.0
    } else {
        1.0
    }
}

/// Short dimension tag shown on cross-dimension waypoints.
pub fn dimension_short_tag(dimension: &str) -> &'static str {
    match dimension {
        "minecraft:overworld" => "[OW]",
        "minecraft:the_nether" => "[N]",
        "minecraft:the_end" => "[E]",
        _ => "[D]",
    }
}

/// A readable localized label for a dimension key.
pub fn dimension_label_tr(host: &dyn mod_api::ClientHost, dimension: &str) -> String {
    match dimension {
        "minecraft:overworld" => crate::i18n::tr(host, "wayfinder.dim.overworld", "Overworld"),
        "minecraft:the_nether" => crate::i18n::tr(host, "wayfinder.dim.the_nether", "Nether"),
        "minecraft:the_end" => crate::i18n::tr(host, "wayfinder.dim.the_end", "The End"),
        other => other.to_owned(),
    }
}

/// A readable label for a dimension key (untranslated fallback).
#[cfg(test)]
#[allow(dead_code)]
pub fn dimension_label(dimension: &str) -> &str {
    match dimension {
        "minecraft:overworld" => "Overworld",
        "minecraft:the_nether" => "Nether",
        "minecraft:the_end" => "The End",
        other => other,
    }
}

pub fn layer_folder(layer: i32) -> Option<String> {
    if layer == SURFACE_LAYER {
        None
    } else {
        Some(format!("caves/{}", layer))
    }
}

/// A region file path inside the mod's data folder (`.../wayfinder/`).
pub fn region_path(source: &str, dim: &str, map_id: &str, layer: i32, rx: i32, rz: i32) -> String {
    match layer_folder(layer) {
        None => format!("worlds/{source}/{dim}/maps/{map_id}/r.{rx}.{rz}.wfd"),
        Some(caves) => format!("worlds/{source}/{dim}/maps/{map_id}/{caves}/r.{rx}.{rz}.wfd"),
    }
}

pub fn dimension_config_path(source: &str, dim: &str) -> String {
    format!("worlds/{source}/{dim}/dimension.json")
}

#[cfg(test)]
pub fn map_meta_path(source: &str, dim: &str, map_id: &str) -> String {
    format!("worlds/{source}/{dim}/maps/{map_id}/meta.json")
}

pub fn waypoints_path(source: &str, subworld: &str, dim: &str) -> String {
    format!("waypoints/{source}/{subworld}/{dim}.json")
}

pub fn config_path() -> String {
    "config.json".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_matches_path_rules() {
        let s = sanitize_component("my:server?port/1");
        assert!(mod_api::ConfigPath::new(&s).is_ok(), "{s}");
        let s = sanitize_component("world.");
        assert!(mod_api::ConfigPath::new(&s).is_ok(), "{s}");
        assert_eq!(sanitize_component("default"), "default");
        let s = sanitize_component("CON");
        assert!(mod_api::ConfigPath::new(&s).is_ok());
        assert_ne!(s.to_ascii_uppercase(), "CON");
        for reserved in ["NUL", "COM1", "LPT1"] {
            let r = sanitize_component(reserved);
            assert_ne!(r.to_ascii_uppercase(), reserved);
            assert!(mod_api::ConfigPath::new(&r).is_ok(), "{r}");
        }
        let long_utf8 = format!("{}. ", "ą".repeat(100));
        let capped = sanitize_component(&long_utf8);
        assert!(capped.len() <= 128, "len={}", capped.len());
        assert!(!capped.ends_with('.') && !capped.ends_with(' '));
        assert!(std::str::from_utf8(capped.as_bytes()).is_ok());
    }

    #[test]
    fn addresses_drop_port_but_keep_ipv6() {
        assert_eq!(
            address_without_port("play.example.org:25565"),
            "play.example.org"
        );
        assert_eq!(address_without_port("play.example.org"), "play.example.org");
        assert_eq!(address_without_port("[::1]:25565"), "[::1]");
        assert_eq!(address_without_port("::1"), "::1");
    }

    #[test]
    fn dimension_folders() {
        assert_eq!(dimension_folder("minecraft:overworld"), "overworld");
        assert_eq!(dimension_folder("minecraft:the_nether"), "the_nether");
        assert_eq!(dimension_folder("minecraft:the_end"), "the_end");
        assert_eq!(
            dimension_folder("mymod:custom/creative"),
            "mymod__custom~creative"
        );
        // Path traversal characters in custom namespace are sanitized.
        assert!(!dimension_folder("../evil:ns/p").contains('/'));
        assert_eq!(folder_to_dimension("overworld"), "minecraft:overworld");
        assert_eq!(folder_to_dimension("the_nether"), "minecraft:the_nether");
        assert_eq!(folder_to_dimension("the_end"), "minecraft:the_end");
        assert_eq!(folder_to_dimension("null"), "minecraft:overworld");
        assert_eq!(folder_to_dimension("DIM-1"), "minecraft:the_nether");
        assert_eq!(folder_to_dimension("DIM1"), "minecraft:the_end");
        assert_eq!(
            folder_to_dimension("mymod__custom~creative"),
            "mymod:custom/creative"
        );
        assert_eq!(
            folder_to_dimension("mymod$custom%creative"),
            "mymod:custom/creative"
        );
        for dim in [
            "my__mod:a__b/c_d",
            "mymod:path_with_under__scores~tilde/percent%",
        ] {
            let folder = dimension_folder(dim);
            assert_eq!(folder_to_dimension(&folder), dim, "folder={folder}");
        }
        assert_eq!(dim_coord_scale("minecraft:the_nether"), 8.0);
        assert_eq!(dim_coord_scale("minecraft:overworld"), 1.0);
    }

    #[test]
    fn paths_are_valid_config_paths() {
        let p = region_path(
            "server_play.example.org",
            "overworld",
            "default",
            SURFACE_LAYER,
            -1,
            12,
        );
        assert_eq!(
            p,
            "worlds/server_play.example.org/overworld/maps/default/r.-1.12.wfd"
        );
        assert!(mod_api::ConfigPath::new(&p).is_ok());
        let cave = region_path("local_World", "the_nether", "default", 64, 0, 0);
        assert!(cave.contains("/caves/64/"));
        assert!(mod_api::ConfigPath::new(&cave).is_ok());
        for path in [
            dimension_config_path("S", "overworld"),
            map_meta_path("S", "overworld", "default"),
            waypoints_path("S", "default", "overworld"),
            config_path(),
        ] {
            assert!(mod_api::ConfigPath::new(&path).is_ok(), "{path}");
        }
    }

    #[test]
    fn sources_from_server() {
        let single = ClientServer {
            name: Some("My World".into()),
            address: None,
            integrated_local: true,
            save_folder: Some("My_World".into()),
        };
        let s = WorldSource::from_server(Some(&single), true).unwrap();
        assert_eq!(s.folder, "local_My_World");
        assert_eq!(s.label, "My World");
        assert_eq!(s.kind, SourceKind::Singleplayer);

        let mp = ClientServer {
            name: None,
            address: Some("mc.example.org:25565".into()),
            integrated_local: false,
            save_folder: None,
        };
        let s = WorldSource::from_server(Some(&mp), true).unwrap();
        assert_eq!(s.folder, "server_mc.example.org");
        assert_eq!(s.kind, SourceKind::Multiplayer);
        let s = WorldSource::from_server(Some(&mp), false).unwrap();
        assert_eq!(s.folder, "server_shared");
        assert!(mod_api::ConfigPath::new(&s.folder).is_ok());
    }
}

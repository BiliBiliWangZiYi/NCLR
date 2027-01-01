//! The messages between the client half and the server half, and who may use which mode.
//!
//! Channels (`mod_id:name`, Horizon's `native_net`):
//! - `hub_effortless:c2s` client → server: `hello:1`,
//!   `build:<mode>:<options>:<face>:<x,y,z>;<x,y,z>[;<x,y,z>][:m=<modifiers>][:r]`, `undo`, `redo`
//!   (`r`: each block a random one of the hotbar's, as the original's randomizer bag).
//! - `hub_effortless:s2c` server → client: `modes:<id>,<id>,...[,modifiers]`,
//!   `limits:<max blocks>,<axis limit>,<reach>`.
//!
//! Who may use what is decided on the server (`grants`: the `effortless modes` command, which the
//! progression mod runs): the server sends the result as `modes:<comma list>`, the client offers
//! only those modes, and the server refuses a build in any other.

use super::grants::{Grant, MODIFIERS};
use super::modifiers::Modifiers;
use super::shapes::{Mode, Options, P};

pub const C2S: &str = "hub_effortless:c2s";
pub const S2C: &str = "hub_effortless:s2c";
/// What the client says when it joins and every few seconds after: it has this mod (v1).
pub const HELLO: &str = "hello:1";
/// No message is longer (Horizon's cap is 30 000 bytes; ours are tiny).
pub const MAX_LEN: usize = 256;

/// A message from the client.
#[derive(Clone, Debug, PartialEq)]
pub enum ToServer {
    Hello(u32),
    Build(Build),
    Undo,
    Redo,
}

/// A finished shape: the mode, its options, the face the first click was on and the clicks.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub mode: Mode,
    pub options: Options,
    /// The face the first click hit (`[0, 1, 0]` the top): for logs' axis and the like.
    pub face: P,
    pub clicks: Vec<P>,
    /// Mirror, array, radial mirror (`Modifiers::default()`: none; then not on the wire).
    pub modifiers: Modifiers,
    /// Each block a random one of the hotbar's blocks, weighted by their counts.
    pub random: bool,
}

fn pos(s: &str) -> Option<P> {
    let v: Vec<i32> = s.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    let p: P = v.try_into().ok()?;
    // Inside the world's ±30 million and its height, generously.
    (p[0].abs() <= 30_000_000 && p[2].abs() <= 30_000_000 && (-2048..=4096).contains(&p[1])).then_some(p)
}

fn fmt_pos(p: P) -> String {
    format!("{},{},{}", p[0], p[1], p[2])
}

impl Build {
    pub fn encode(&self) -> String {
        let clicks: Vec<String> = self.clicks.iter().map(|p| fmt_pos(*p)).collect();
        let mut text = format!("build:{}:{}:{}:{}", self.mode.id(), self.options.encode(), fmt_pos(self.face), clicks.join(";"));
        if self.modifiers.any() {
            text.push(':');
            text.push_str(&self.modifiers.encode());
        }
        if self.random {
            text.push_str(":r");
        }
        text
    }
}

impl ToServer {
    pub fn encode(&self) -> String {
        match self {
            ToServer::Hello(v) => format!("hello:{v}"),
            ToServer::Build(b) => b.encode(),
            ToServer::Undo => "undo".into(),
            ToServer::Redo => "redo".into(),
        }
    }

    /// Reads a client's bytes; None for anything malformed (a player's own input).
    pub fn decode(data: &[u8]) -> Option<ToServer> {
        if data.len() > MAX_LEN {
            return None;
        }
        let text = std::str::from_utf8(data).ok()?;
        if let Some(v) = text.strip_prefix("hello:") {
            return v.parse().ok().map(ToServer::Hello);
        }
        match text {
            "undo" => return Some(ToServer::Undo),
            "redo" => return Some(ToServer::Redo),
            _ => {}
        }
        let rest = text.strip_prefix("build:")?;
        let mut parts = rest.split(':');
        let mode = Mode::from_id(parts.next()?)?;
        let options = Options::decode(parts.next()?)?;
        let face = pos(parts.next()?)?;
        let clicks: Vec<P> = parts.next()?.split(';').map(pos).collect::<Option<_>>()?;
        let (mut modifiers, mut random) = (Modifiers::default(), false);
        let mut seen_m = false;
        for extra in parts.by_ref() {
            if extra == "r" && !random {
                random = true;
            } else if !seen_m && !random {
                modifiers = Modifiers::decode(extra)?;
                seen_m = true;
            } else {
                return None;
            }
        }
        if face.iter().map(|c| c.abs()).sum::<i32>() != 1 {
            return None;
        }
        if mode == Mode::Disabled || clicks.len() != mode.clicks() {
            return None;
        }
        Some(ToServer::Build(Build { mode, options, face, clicks, modifiers, random }))
    }
}

/// The server's limits for one player (`ServerConfig` in the original, per game mode here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most blocks one build places.
    pub max_blocks: u32,
    /// Most blocks along one axis (`maxBlocksPerAxis`).
    pub axis_limit: i32,
    /// How far from the eye a click may be (`buildModeReach`).
    pub reach: i32,
}

impl Limits {
    pub const CREATIVE: Limits = Limits { max_blocks: 10_000, axis_limit: 128, reach: 128 };
    pub const SURVIVAL: Limits = Limits { max_blocks: 512, axis_limit: 32, reach: 24 };

    pub fn for_game_mode(game_mode: i32) -> Limits {
        if game_mode == 1 { Limits::CREATIVE } else { Limits::SURVIVAL }
    }
}

/// A message from the server.
#[derive(Clone, Debug, PartialEq)]
pub enum ToClient {
    /// The modes the player may use (Disabled and Single always among them) and whether the
    /// modifiers (mirror, array, radial mirror) are open.
    Modes(Vec<Mode>, bool),
    Limits(Limits),
    /// A line for the player, in Ukrainian as `words` lists it, with its values.
    Say(String, Vec<String>),
}

impl ToClient {
    pub fn encode(&self) -> String {
        match self {
            ToClient::Modes(m, modifiers) => {
                let mut ids: Vec<&str> = m.iter().map(|m| m.id()).collect();
                if *modifiers {
                    ids.push(MODIFIERS);
                }
                format!("modes:{}", ids.join(","))
            }
            ToClient::Limits(l) => format!("limits:{},{},{}", l.max_blocks, l.axis_limit, l.reach),
            ToClient::Say(line, values) => {
                let mut text = format!("say:{line}");
                for v in values {
                    text.push('\t');
                    text.push_str(v);
                }
                text
            }
        }
    }

    pub fn decode(data: &[u8]) -> Option<ToClient> {
        if data.len() > MAX_LEN * 4 {
            return None;
        }
        let text = std::str::from_utf8(data).ok()?;
        if let Some(rest) = text.strip_prefix("say:") {
            let mut parts = rest.split('\t').map(str::to_owned);
            return Some(ToClient::Say(parts.next()?, parts.collect()));
        }
        if let Some(list) = text.strip_prefix("modes:") {
            let modifiers = list.split(',').map(str::trim).any(|w| w == MODIFIERS || w == "all");
            return Some(ToClient::Modes(parse_modes(list), modifiers));
        }
        let l = text.strip_prefix("limits:")?;
        let v: Vec<i64> = l.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [m, a, r]: [i64; 3] = v.try_into().ok()?;
        Some(ToClient::Limits(Limits {
            max_blocks: m.clamp(1, 1_000_000) as u32,
            axis_limit: a.clamp(1, 1024) as i32,
            reach: r.clamp(1, 1024) as i32,
        }))
    }
}

/// A comma list of mode ids; unknown ids are skipped (a newer server's modes). `all` means every
/// mode. Disabled and Single are always in it: they are vanilla placing.
pub fn parse_modes(list: &str) -> Vec<Mode> {
    let mut out = vec![Mode::Disabled, Mode::Single];
    for id in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if id == "all" {
            return Mode::ALL.to_vec();
        }
        if let Some(m) = Mode::from_id(id)
            && !out.contains(&m)
        {
            out.push(m);
        }
    }
    // The menu's order.
    out.sort_by_key(|m| Mode::ALL.iter().position(|a| a == m));
    out
}

/// Which modes a player may use, and whether the modifiers: everything in creative; in survival
/// and adventure what the server granted them (`effortless modes`, run by the progression mod),
/// else only Single. Spectators none.
///
/// `granted` is None until anything was granted: the default policy ("until progression says
/// otherwise, survival gets Single only").
pub fn allowed_modes(game_mode: i32, granted: Option<&Grant>) -> (Vec<Mode>, bool) {
    match game_mode {
        1 => (Mode::ALL.to_vec(), true),
        3 => (vec![Mode::Disabled], false),
        _ => {
            let g = granted.cloned().unwrap_or_default();
            let ids: Vec<&str> = g.modes.iter().map(|m| m.id()).collect();
            (parse_modes(&ids.join(",")), g.modifiers)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_round_trip() {
        let mut b = Build {
            mode: Mode::Cube,
            options: Options::default(),
            face: [0, 1, 0],
            clicks: vec![[1, 64, -2], [5, 64, 3], [5, 70, 3]],
            modifiers: Modifiers::default(),
            random: false,
        };
        let text = b.encode();
        assert_eq!(text, "build:cube:0000:0,1,0:1,64,-2;5,64,3;5,70,3");
        assert_eq!(ToServer::decode(text.as_bytes()), Some(ToServer::Build(b.clone())));
        b.modifiers = Modifiers { mirror: 1, array: 2, offset: [4, 0, 0], radial: 0, center2: [3, 129, 5] };
        let text = b.encode();
        assert_eq!(text, "build:cube:0000:0,1,0:1,64,-2;5,64,3;5,70,3:m=1,2,4,0,0,0,3,129,5");
        assert_eq!(ToServer::decode(text.as_bytes()), Some(ToServer::Build(b.clone())));
        b.random = true;
        assert_eq!(ToServer::decode(b.encode().as_bytes()), Some(ToServer::Build(b.clone())));
        assert!(b.encode().ends_with(":m=1,2,4,0,0,0,3,129,5:r"));
        assert!(ToServer::decode(b"build:single:0000:0,1,0:1,64,-2:r").is_some());
        assert!(ToServer::decode(b"build:single:0000:0,1,0:1,64,-2:r:r").is_none());
        assert!(ToServer::decode(b"build:single:0000:0,1,0:1,64,-2:r:m=1,0,0,0,0,0,3,129,5").is_none());
        // A single block with a mirror: one click.
        assert!(ToServer::decode(b"build:single:0000:0,1,0:1,64,-2:m=1,0,0,0,0,0,3,129,5").is_some());
    }

    #[test]
    fn bad_builds_are_refused() {
        for bad in [
            "build:cube:0000:0,1,0:1,64,-2;5,64,3",         // two clicks for a three-click mode
            "build:wall:0000:0,2,0:1,64,-2;5,64,3",         // not a unit face
            "build:disabled:0000:0,1,0:1,64,-2",            // disabled builds nothing
            "build:nope:0000:0,1,0:1,64,-2;5,64,3",
            "build:wall:9000:0,1,0:1,64,-2;5,64,3",
            "build:wall:0000:0,1,0:1,64;5,64,3",
            "build:wall:0000:0,1,0:1,99999,0;5,64,3",       // outside the world
            "build:wall:0000:0,1,0:1,64,0;5,64,3:extra",
            "build:wall:0000:0,1,0:1,64,0;5,64,3:m=9,0,0,0,0,0,0,0,0",
            "build:wall:0000:0,1,0:1,64,0;5,64,3:m=1,0,0,0,0,0,0,0,0:more",
            "nonsense",
        ] {
            assert_eq!(ToServer::decode(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(ToServer::decode(&[b'x'; MAX_LEN + 1]), None);
        assert_eq!(ToServer::decode(&[0xff, 0xfe]), None);
    }

    #[test]
    fn small_messages() {
        assert_eq!(ToServer::decode(b"undo"), Some(ToServer::Undo));
        assert_eq!(ToServer::decode(b"redo"), Some(ToServer::Redo));
        assert_eq!(ToServer::decode(HELLO.as_bytes()), Some(ToServer::Hello(1)));
        assert_eq!(ToServer::Undo.encode(), "undo");
    }

    #[test]
    fn modes_message() {
        let m = ToClient::Modes(vec![Mode::Disabled, Mode::Single, Mode::Line, Mode::Wall], false);
        assert_eq!(m.encode(), "modes:disabled,single,line,wall");
        assert_eq!(ToClient::decode(b"modes:wall,line,bogus"), Some(m));
        assert_eq!(ToClient::decode(b"modes:all"), Some(ToClient::Modes(Mode::ALL.to_vec(), true)));
        assert_eq!(ToClient::decode(b"modes:"), Some(ToClient::Modes(vec![Mode::Disabled, Mode::Single], false)));
        let m = ToClient::Modes(vec![Mode::Disabled, Mode::Single, Mode::Cube], true);
        assert_eq!(m.encode(), "modes:disabled,single,cube,modifiers");
        assert_eq!(ToClient::decode(m.encode().as_bytes()), Some(m));
    }

    #[test]
    fn limits_message() {
        let l = ToClient::Limits(Limits::SURVIVAL);
        assert_eq!(ToClient::decode(l.encode().as_bytes()), Some(l));
        assert_eq!(
            ToClient::decode(b"limits:0,99999,5"),
            Some(ToClient::Limits(Limits { max_blocks: 1, axis_limit: 1024, reach: 5 }))
        );
        assert_eq!(ToClient::decode(b"limits:1,2"), None);
    }

    #[test]
    fn default_policy() {
        assert_eq!(allowed_modes(1, None), (Mode::ALL.to_vec(), true));
        assert_eq!(allowed_modes(0, None), (vec![Mode::Disabled, Mode::Single], false));
        assert_eq!(allowed_modes(2, None), (vec![Mode::Disabled, Mode::Single], false));
        assert_eq!(allowed_modes(3, None), (vec![Mode::Disabled], false));
        let granted = Grant { modes: vec![Mode::Wall, Mode::Line], modifiers: true };
        assert_eq!(allowed_modes(0, Some(&granted)), (vec![Mode::Disabled, Mode::Single, Mode::Line, Mode::Wall], true));
        assert_eq!(allowed_modes(0, Some(&Grant::default())), (vec![Mode::Disabled, Mode::Single], false));
        // Creative ignores grants.
        assert_eq!(allowed_modes(1, Some(&Grant::default())).0.len(), Mode::ALL.len());
    }
}

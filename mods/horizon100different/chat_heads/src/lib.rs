// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.
//
// A port to Horizon of Chat Heads by dzwdz (https://github.com/dzwdz/chat_heads), 1.3.4.

//! Chat Heads: the sender's head next to their name in chat.
//!
//! The game draws a player head inside text by itself (`TextObject::Player`), with the skin the
//! Tab list has for that player. So the mod only edits each incoming line: it finds out whose it
//! is (`detect`) and puts a head component where their name starts. Client-side only.
mod aliases;
mod detect;

use detect::{Click, Found, Kind, Node, Player, Spot, Step};
use mod_api::text::{Text, TextClick, TextContent, TextObject, TextProfile, TextStyle};
use mod_api::{
    ClientChatReceivedEvent, ClientDisconnectingEvent, ClientHost, ConfigPath, Flow, Hooks,
    Registrar, RegistrationContext, SettingSpec,
};
use std::sync::atomic::{AtomicBool, Ordering};

const ENABLED: &str = "enabled";
const POSITION: &str = "position";
const DETECTION: &str = "detection";
const SMART: &str = "smart";
const SYSTEM: &str = "system";
const LEARN: &str = "learn_nicknames";
const SHADOW: &str = "shadow";
const GAP: &str = "gap";

// `position`, in the order of its options.
const BEFORE_LINE: u32 = 1;
// `detection`, in the order of its options.
const SERVER_ONLY: u32 = 1;
const TEXT_ONLY: u32 = 2;

const ALIASES_FILE: &str = "aliases.txt";

#[derive(Default)]
struct ChatHeads {
    /// Whether this server has named the sender of a message. From then on a message it names
    /// nobody for is most likely not a player's, unless smart guessing is off.
    server_names_senders: AtomicBool,
}

/// The parts of `text` that sender detection looks at.
fn mirror(text: &Text) -> Node {
    let kind = match &text.content {
        TextContent::Literal(value) => Kind::Literal(value.clone()),
        TextContent::Translatable { key, arguments, .. } => Kind::Translatable {
            key: key.clone(),
            args: arguments.iter().map(mirror).collect(),
        },
        TextContent::Object(TextObject::Player { .. }) => Kind::Head,
        _ => Kind::Other,
    };
    let click = match &text.style.click {
        None => Click::Inherit,
        Some(TextClick::SuggestCommand(command)) => match command.strip_prefix("/tell ") {
            Some(name) => Click::Tell(name.trim().to_owned()),
            None => Click::Other,
        },
        Some(_) => Click::Other,
    };
    Node { kind, click, children: text.children.iter().map(mirror).collect() }
}

/// The words of `text`, without styles. Translation keys are left unresolved.
fn plain(text: &Text) -> String {
    let mut out = String::new();
    let mut pending = vec![text];
    while let Some(node) = pending.pop() {
        match &node.content {
            TextContent::Literal(value) => out.push_str(value),
            TextContent::Translatable { arguments, .. } => {
                for argument in arguments {
                    out.push_str(&plain(argument));
                }
            }
            _ => {}
        }
        pending.extend(node.children.iter().rev());
    }
    out
}

fn node_at<'a>(root: &'a mut Text, path: &[Step]) -> Option<&'a mut Text> {
    let mut node = root;
    for step in path {
        node = match *step {
            Step::Child(i) => node.children.get_mut(i)?,
            Step::Arg(i) => match &mut node.content {
                TextContent::Translatable { arguments, .. } => arguments.get_mut(i)?,
                _ => return None,
            },
        };
    }
    Some(node)
}

/// A style that takes none of the decorations of the text around it.
fn undecorated() -> TextStyle {
    let mut style = TextStyle::default();
    style.bold = Some(false);
    style.italic = Some(false);
    style.underlined = Some(false);
    style.strikethrough = Some(false);
    style.obfuscated = Some(false);
    style
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 16 && name.bytes().all(|b| (0x21..=0x7E).contains(&b))
}

/// The head of `found`'s player, and the pixels of space after it.
fn head(found: &Found, shadow: bool, gap: usize) -> Vec<Text> {
    let mut profile = TextProfile::default();
    profile.id = Some([(found.uuid >> 64) as u64, found.uuid as u64]);
    if valid_name(&found.name) {
        profile.name = Some(found.name.clone());
    }
    let mut style = undecorated();
    // The head is tinted with the text colour, like any glyph.
    style.color = Some("white".to_owned());
    if !shadow {
        style.shadow_color = Some(0);
    }
    let object = TextObject::Player {
        profile,
        hat: true,
        // What a copied or logged line reads in the head's place.
        fallback: Some(Box::new(Text::literal(""))),
    };
    let mut parts = vec![Text::new(TextContent::Object(object)).with_style(style)];
    if gap > 0 {
        // The font's zero-width non-joiner has no width, and bold adds one pixel to it.
        let mut space = undecorated();
        space.bold = Some(true);
        parts.push(Text::literal("\u{200c}".repeat(gap)).with_style(space));
    }
    parts
}

/// Makes `node` read as `parts` followed by what it read as before.
fn put_before(node: &mut Text, mut parts: Vec<Text>) {
    let old = std::mem::replace(node, Text::literal(""));
    parts.push(old);
    node.children = parts;
}

fn insert(message: &mut Text, spot: &Spot, parts: Vec<Text>) {
    match spot {
        Spot::Front => put_before(message, parts),
        Spot::Before(path) => {
            if let Some(node) = node_at(message, path) {
                put_before(node, parts);
            }
        }
        Spot::Inside(path, at) => {
            let Some(node) = node_at(message, path) else {
                return;
            };
            let TextContent::Literal(value) = &node.content else {
                return;
            };
            let (left, right) = detect::split_legacy(value, *at);
            if left.is_empty() {
                put_before(node, parts);
            } else {
                node.content = TextContent::Literal(left);
                let mut children = parts;
                children.push(Text::literal(right));
                children.append(&mut node.children);
                node.children = children;
            }
        }
    }
}

/// The nicknames kept in the mod's data folder, after learning one from `server_message` if it
/// is `/realname`'s answer about someone online. A player's own chat line is never passed here,
/// or anyone could write themselves a nickname into the file.
fn nicknames(
    host: &dyn ClientHost,
    server_message: Option<&Text>,
    players: &[Player],
) -> Vec<(String, String)> {
    let Ok(path) = ConfigPath::new(ALIASES_FILE) else {
        return Vec::new();
    };
    let files = host.data_files();
    let mut text = files
        .read(&path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    if let Some(message) = server_message
        && host.setting_bool(LEARN).unwrap_or(true)
        && let Some((nickname, name)) = aliases::from_realname(&detect::strip_codes(&plain(message)))
        && players.iter().any(|player| player.name == name)
        && let Some(updated) = aliases::add(&text, &nickname, &name)
        && files.write(&path, updated.as_bytes()).is_ok()
    {
        text = updated;
    }
    aliases::parse(&text)
}

#[mod_api::horizon_mod]
impl Hooks for ChatHeads {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Labels are translation keys. They are the English words themselves, so they read
        // right with no language file; assets/chat_heads/lang/ translates them.
        let settings = [
            SettingSpec::toggle(ENABLED, "Show chat heads", true),
            SettingSpec::choice(
                POSITION,
                "Head position",
                ["Before the name", "Before the line"],
                BEFORE_LINE as usize,
            ),
            SettingSpec::choice(
                DETECTION,
                "Find the sender by",
                ["Server data, then the text", "Server data only", "The text only"],
                0,
            )
            .tooltip("If the server names the wrong senders, pick \"The text only\"."),
            SettingSpec::toggle(SMART, "Smart guessing", true)
                .tooltip("Stop guessing from the text once the server has told us who is talking."),
            SettingSpec::toggle(SYSTEM, "Heads in server messages", true)
                .tooltip("Many servers send player chat as server messages."),
            SettingSpec::toggle(LEARN, "Learn nicknames from /realname", true)
                .tooltip("Nicknames are kept in horizon-mod-data/chat_heads/aliases.txt, where you can add your own."),
            SettingSpec::toggle(SHADOW, "Head shadow", false),
            SettingSpec::range(GAP, "Space after the head (pixels)", 0.0, 4.0, 1.0, 1.0),
        ];
        for setting in settings {
            let _ = r.register_setting(setting);
        }
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        let host: &dyn ClientHost = host;
        let on = |key: &str| host.setting_bool(key).unwrap_or(true);
        // The action bar has no senders.
        if event.cancelled || event.overlay || !on(ENABLED) || (event.system && !on(SYSTEM)) {
            return Flow::Continue;
        }
        let Some(list) = host.client_session().client_tab_list() else {
            return Flow::Continue;
        };
        let players: Vec<Player> = list
            .entries
            .iter()
            // The TAB plugin's layouts fill the list with fake players of these names.
            .filter(|entry| !entry.name.starts_with("|slot_"))
            .map(|entry| Player {
                uuid: entry.uuid,
                name: detect::strip_codes(&entry.name),
                display: detect::strip_codes(&plain(&entry.display)),
            })
            .collect();
        let server_message = (event.system && event.sender == 0).then_some(&*event.message);
        let aliases = nicknames(host, server_message, &players);

        let mode = host.setting_choice(DETECTION).unwrap_or(0);
        // Showcase Item's line names the item's owner, whoever the server says sent it.
        let shared_item = matches!(
            &event.message.content,
            TextContent::Translatable { key, .. } if key == "showcaseitem.misc.shared_item"
        );
        let sender = if mode == TEXT_ONLY || shared_item {
            None
        } else {
            let named = players
                .iter()
                .find(|player| event.sender != 0 && player.uuid == event.sender);
            if named.is_some() {
                self.server_names_senders.store(true, Ordering::Relaxed);
            } else if mode == SERVER_ONLY
                || (on(SMART) && self.server_names_senders.load(Ordering::Relaxed))
            {
                return Flow::Continue;
            }
            named
        };

        let Some(mut found) = detect::detect(&mirror(event.message), sender, &players, &aliases)
        else {
            return Flow::Continue;
        };
        if host.setting_choice(POSITION).unwrap_or(BEFORE_LINE) == BEFORE_LINE {
            found.spot = Spot::Front;
        }
        let gap = host.setting_f64(GAP).unwrap_or(1.0).clamp(0.0, 4.0) as usize;
        let parts = head(&found, host.setting_bool(SHADOW).unwrap_or(false), gap);
        insert(event.message, &found.spot, parts);
        Flow::Continue
    }

    fn client_disconnecting(&self, _host: &dyn ClientHost, _event: &mut ClientDisconnectingEvent) {
        self.server_names_senders.store(false, Ordering::Relaxed);
    }
}

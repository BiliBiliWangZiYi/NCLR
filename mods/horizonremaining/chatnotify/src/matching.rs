//! The string half of `util/text/MessageUtil.java`: triggers, sender detection, replacement text.
//! The styled half is in `core.rs`, compiled into the chat.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use fancy_regex::Regex;

use crate::config::Trigger;

/// The start and end of each group of one match; group 0 is the whole match.
pub type Groups = Vec<Option<(usize, usize)>>;

/// Every match in order, as successive `Matcher.find` calls give them.
pub fn find_all(pattern: &Regex, text: &str) -> Vec<Groups> {
    pattern
        .captures_iter(text)
        .map_while(Result::ok)
        .map(|c| (0..c.len()).map(|i| c.get(i).map(|m| (m.start(), m.end()))).collect())
        .collect()
}

/// `(?iU)(?<!\w)(\W?)str(\W?)(?!\w)`.
pub fn normal_search(text: &str) -> Option<Regex> {
    Regex::new(&format!(r"(?i)(?<!\w)(\W?){}(\W?)(?!\w)", fancy_regex::escape(text))).ok()
}

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text).unwrap_or(false))
}

/// `StyleUtil.styleSearch`: case aside, anywhere.
pub fn style_search(text: &str) -> Option<Regex> {
    Regex::new(&format!("(?i){}", fancy_regex::escape(text))).ok()
}

/// `FormatUtil.stripCodes`: a section sign and the character after it.
pub fn strip_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether a NORMAL or REGEX trigger is in the message; KEY triggers are looked up in the tree.
pub fn plain_hit(trigger: &Trigger, clean: &str, clean_owned: &str) -> Option<Vec<Groups>> {
    use crate::config::TriggerType;
    match trigger.kind {
        TriggerType::Normal => {
            let pattern = normal_search(&trigger.string)?;
            if !pattern.is_match(clean_owned).unwrap_or(false) {
                return None;
            }
            let found = find_all(&pattern, clean);
            (!found.is_empty()).then_some(found)
        }
        TriggerType::Regex => {
            let found = find_all(trigger.pattern.as_ref()?, clean);
            (!found.is_empty()).then_some(found)
        }
        TriggerType::Key => None,
    }
}

/// An inclusion or exclusion trigger: NORMAL against the owner-checked text.
pub fn filter_hit(trigger: &Trigger, clean: &str, clean_owned: &str) -> bool {
    use crate::config::TriggerType;
    match trigger.kind {
        TriggerType::Normal => matches(&normal_search(&trigger.string), clean_owned),
        TriggerType::Regex => matches(&trigger.pattern, clean),
        TriggerType::Key => false,
    }
}

// --- Sender detection --------------------------------------------------------------------------

/// What the player sent lately, to know their own lines when they come back.
static RECENT: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

fn recent() -> std::sync::MutexGuard<'static, Vec<(Instant, String)>> {
    RECENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// `replaceFirst(prefix, "")`: the prefix is read as a pattern, as the Java does.
fn without_prefix(message: &str, prefix: &str) -> String {
    match Regex::new(prefix) {
        Ok(pattern) => pattern.replace(message, "").trim().to_owned(),
        Err(_) => message.replacen(prefix, "", 1).trim().to_owned(),
    }
}

/// `ClientPacketListenerMixin.chatnotify$storeMessage` and `$storeCommand` (`command` without its
/// slash). One clock for both: the Java's two made the entries expire at random.
pub fn sent(message: &str, command: bool) {
    let prefixes = crate::config::with(|c| c.prefixes.clone());
    let now = Instant::now();
    let until = now + Duration::from_secs(5);
    let message = if command { format!("/{message}") } else { message.to_owned() };
    let found = prefixes.iter().find(|p| message.starts_with(p.as_str()));
    let plain = found.map(|p| without_prefix(&message, p));
    let mut recent = recent();
    recent.retain(|(at, _)| *at >= now);
    match plain {
        Some(plain) if !plain.is_empty() => recent.push((until, plain)),
        _ if !command => recent.push((until, message)),
        _ => {}
    }
}

/// `checkOwner`: the message with the player's own name cut out when the line is theirs.
pub fn check_owner(clean: &str, user: &[Trigger]) -> String {
    let mut recent = recent();
    let mut owned = clean.to_owned();
    let mut i = 0;
    while i < recent.len() {
        let at = Regex::new(&format!("(?i){}", fancy_regex::escape(&recent[i].1)))
            .ok()
            .and_then(|p| find_all(&p, clean).last().and_then(|g| g[0]));
        if let Some((start, _)) = at {
            let prefix = &clean[..start];
            for trigger in user {
                let found = normal_search(&trigger.string).and_then(|p| find_all(&p, prefix).into_iter().next());
                if let Some(groups) = found
                    && let (Some(whole), Some(before), Some(after)) = (groups[0], groups[1], groups[2])
                {
                    recent.remove(i);
                    let keep_to = whole.0 + (before.1 - before.0);
                    let resume = whole.1 - (after.1 - after.0);
                    owned = format!("{}{}", &clean[..keep_to], &clean[resume..]);
                    break;
                }
            }
        }
        i += 1;
    }
    owned
}

// --- Replacement and response text ---------------------------------------------------------------

/// `$` is the section sign in a replacement message, `$$` a dollar.
pub fn dollar_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '$' if chars.peek() == Some(&'$') => {
                chars.next();
                out.push('$');
            }
            '$' => out.push('§'),
            c => out.push(c),
        }
    }
    out
}

/// A response's `(n)` become the trigger's groups.
pub fn substitute(response: &str, text: &str, groups: &Groups) -> String {
    let mut out = response.to_owned();
    for (i, group) in groups.iter().enumerate() {
        let value = group.map_or("", |(a, b)| &text[a..b]);
        out = out.replace(&format!("({i})"), value);
    }
    out
}

// --- What came in --------------------------------------------------------------------------------

/// `ChatNotify.unmodifiedChat`: the last lines as they came, for the translation-key picker.
static UNMODIFIED: Mutex<std::collections::VecDeque<String>> =
    Mutex::new(std::collections::VecDeque::new());

/// The line's component, as JSON: the client's own JSON values cannot cross into the mod.
pub fn remember(component: String) {
    let mut lines = UNMODIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if lines.len() > 30 {
        lines.pop_front();
    }
    lines.push_back(component);
}

pub fn remembered() -> Vec<String> {
    UNMODIFIED.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

// --- The trigger editor's recent messages --------------------------------------------------------

/// A recent message as the editor lists it.
pub struct PreviewLine {
    pub hit: bool,
    pub text: mod_api::Text,
    pub plain: String,
    pub keys: Vec<String>,
}

/// Given by the game half, which has the message's styles: (component JSON, trigger, style,
/// restyle it, every instance).
pub type Previewer = fn(&str, &Trigger, &crate::config::TextStyle, bool, bool) -> Option<PreviewLine>;

static PREVIEWER: std::sync::OnceLock<Previewer> = std::sync::OnceLock::new();

pub fn set_previewer(previewer: Previewer) {
    let _ = PREVIEWER.set(previewer);
}

pub fn preview(lines: &[String], trigger: &Trigger, style: &crate::config::TextStyle, restyle: bool, all: bool) -> Vec<PreviewLine> {
    let Some(previewer) = PREVIEWER.get() else { return Vec::new() };
    lines.iter().filter_map(|line| previewer(line, trigger, style, restyle, all)).collect()
}

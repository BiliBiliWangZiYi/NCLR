//! For Horizon (a module of the game's chat): the styled half of
//! `util/text/MessageUtil.java`, `StyleUtil.java` and `FormatUtil.java`, on the client's own
//! text so that click and hover events stay.

use horizon_client_core::text::Text;
use mod_chatnotify::config::{
    self, CommonDetectionMode, Config, FormatMode, NotifMode, ResponseType, RestyleMode, TargetType, TextStyle, Trigger,
    TriggerType,
};
use mod_chatnotify::effects::{self, Effect};
use mod_chatnotify::matching::{self, Groups};
use serde_json::{Value, json};

/// What becomes of a message.
pub enum Processed {
    Unchanged,
    Changed(Text),
    Dropped,
}

/// A chat line in place; false removes it.
pub fn process_any(line: &mut dyn std::any::Any) -> bool {
    let Some(text) = line.downcast_mut::<Text>() else { return true };
    match process(text) {
        Processed::Unchanged => true,
        Processed::Changed(changed) => {
            *text = changed;
            true
        }
        Processed::Dropped => false,
    }
}

/// Which of the three HUD texts.
#[derive(Clone, Copy)]
pub enum Line {
    ActionBar,
    Title,
    Subtitle,
}

/// `HudMixin` and the three wraps of `ClientPacketListenerMixin`: the text to show, or None when
/// a replacement removed it.
pub fn hud_line(line: Line, from_packet: bool, text: Text) -> Option<Text> {
    let mode = config::with(|c| match line {
        Line::ActionBar => c.action_bar_detection_mode,
        Line::Title => c.title_detection_mode,
        Line::Subtitle => c.subtitle_detection_mode,
    });
    let handled = mode == CommonDetectionMode::Hud || (from_packet && mode == CommonDetectionMode::Packet);
    if !handled {
        return Some(text);
    }
    match process(&text) {
        Processed::Unchanged => Some(text),
        Processed::Changed(changed) => Some(changed),
        Processed::Dropped => None,
    }
}

/// `MessageUtil.processMessage`.
pub fn process(message: &Text) -> Processed {
    if message.plain().trim().is_empty() {
        return Processed::Unchanged;
    }
    matching::remember(message.component().to_string());
    let clean = message.resolve_legacy().plain();
    let clean = matching::strip_codes(&clean);
    config::with(|config| {
        let debug = config.debug_mode == config::DebugMode::All;
        let user = config.user_notif().triggers.clone();
        let owned = matching::check_owner(&clean, &user);
        if debug {
            log::warn!("[chatnotify] processing {clean:?}; owner-checked {owned:?}");
        }
        let result = try_notify(config, message, clean.clone(), owned);
        if debug {
            match &result {
                Processed::Unchanged => log::warn!("[chatnotify] unchanged"),
                Processed::Changed(t) => log::warn!("[chatnotify] changed: {:?}", t.component()),
                Processed::Dropped => log::warn!("[chatnotify] removed"),
            }
        }
        result
    })
}

// --- The trigger editor ---------------------------------------------------------------------------

/// `TriggerEditorList.addChatMessages`, for one recent message.
pub fn preview(line: &str, trigger: &Trigger, style: &TextStyle, restyle_on: bool, all: bool) -> Option<matching::PreviewLine> {
    fn keys(value: &Value, found: &mut Vec<String>) {
        if let Value::Array(a) = value {
            return a.iter().for_each(|v| keys(v, found));
        }
        if let Some(key) = value.get("translate").and_then(Value::as_str) {
            found.push(key.to_owned());
        }
        if let Some(extra) = value.get("extra").and_then(Value::as_array) {
            extra.iter().for_each(|v| keys(v, found));
        }
    }
    let component: Value = serde_json::from_str(line).ok()?;
    let message = horizon_client_core::component::to_text(&component, &mut |s| Text::literal(s));
    let clean = matching::strip_codes(&message.resolve_legacy().plain());
    let plain = matching::strip_codes(&message.plain());
    let mut trigger = trigger.clone();
    trigger.compile();
    trigger.style_target.compile();
    let mut found = None;
    let mut key = None;
    let hit = match trigger.kind {
        TriggerType::Key => {
            key = key_search(&component, &trigger.string);
            key.is_some()
        }
        TriggerType::Normal => {
            found = matching::normal_search(&trigger.string).map(|p| matching::find_all(&p, &clean)).filter(|g| !g.is_empty());
            found.is_some()
        }
        TriggerType::Regex => {
            found = trigger.pattern.as_ref().map(|p| matching::find_all(p, &clean)).filter(|g| !g.is_empty());
            found.is_some()
        }
    };
    let restyled = (restyle_on && hit)
        .then(|| restyle(&message, &clean, &trigger, found.as_deref(), key.as_deref(), style, all))
        .flatten();
    let shown = restyled.as_ref().unwrap_or(&message);
    let text = crate::api_text::to_api(shown).ok()?;
    let mut found_keys = Vec::new();
    keys(&component, &mut found_keys);
    Some(matching::PreviewLine { hit, text, plain, keys: found_keys })
}

// --- Translation keys ----------------------------------------------------------------------------

/// `keySearch`: the first component, depth first through the siblings, whose translation key
/// holds `key`; `.` is the whole message. The path is the sibling index at each level.
fn key_search(component: &serde_json::Value, key: &str) -> Option<Vec<usize>> {
    use serde_json::Value;
    if key == "." {
        return Some(Vec::new());
    }
    let (translate, siblings): (Option<&str>, Vec<&Value>) = match component {
        Value::Object(o) => (
            o.get("translate").and_then(Value::as_str),
            o.get("extra").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
        ),
        Value::Array(a) => match a.split_first() {
            Some((first, rest)) => {
                (first.get("translate").and_then(Value::as_str), rest.iter().collect())
            }
            None => (None, Vec::new()),
        },
        _ => (None, Vec::new()),
    };
    if translate.is_some_and(|t| t.contains(key)) {
        return Some(Vec::new());
    }
    for (i, sibling) in siblings.into_iter().enumerate() {
        if let Some(mut path) = key_search(sibling, key) {
            path.insert(0, i);
            return Some(path);
        }
    }
    None
}

fn hit(trigger: &Trigger, message: &Text, clean: &str, owned: &str) -> bool {
    match trigger.kind {
        TriggerType::Key => key_search(&message.component(), &trigger.string).is_some(),
        _ => matching::filter_hit(trigger, clean, owned),
    }
}

/// `MessageUtil.tryNotify`.
fn try_notify(config: &mut Config, original: &Text, mut clean: String, mut owned: String) -> Processed {
    let own = owned != clean;
    let restyle_all = config.restyle_mode == RestyleMode::AllInstances;
    let (mode, source, check_own) = (config.notif_mode, config.sound_source, config.check_own_messages);
    let mut message = original.clone();
    let mut changed = false;
    let mut triggered = false;
    let mut sounded = false;
    for notif in &mut config.notifications {
        if !notif.can_be_triggered(own, check_own) {
            continue;
        }
        for index in 0..notif.triggers.len() {
            let trigger = &notif.triggers[index];
            if trigger.string.trim().is_empty() {
                continue;
            }
            let mut found: Option<Vec<Groups>> = None;
            let mut key: Option<Vec<usize>> = None;
            if trigger.kind == TriggerType::Key {
                key = key_search(&message.component(), &trigger.string);
                if key.is_none() {
                    continue;
                }
            } else {
                found = matching::plain_hit(trigger, &clean, &owned);
                if found.is_none() {
                    continue;
                }
            }
            if notif.inclusion_enabled
                && notif.inclusion_triggers.iter().any(|t| !hit(t, &message, &clean, &owned))
            {
                continue;
            }
            if notif.exclusion_enabled
                && notif.exclusion_triggers.iter().any(|t| hit(t, &message, &clean, &owned))
            {
                continue;
            }
            if notif.countdown > 0 {
                if notif.restart_cooldown_on_trigger {
                    notif.countdown = i64::from(notif.cooldown);
                }
                continue;
            }
            triggered = true;
            notif.countdown = i64::from(notif.cooldown);
            if !sounded || mode == NotifMode::All {
                // `playSound`.
                let sound = &notif.sound;
                sounded = match config::identifier(&sound.id) {
                    Some(id) if sound.enabled && sound.volume > 0.0 => {
                        let delay = if notif.delay == 0 || !notif.sound_sync { 0 } else { notif.delay };
                        effects::push(delay, Effect::Sound { id, source, volume: sound.volume, pitch: sound.pitch });
                        true
                    }
                    _ => false,
                };
            }
            let regex_groups = if notif.triggers[index].kind == TriggerType::Regex { found.as_deref() } else { None };
            // `sendResponses`.
            if notif.response_enabled {
                let mut total = 0;
                for response in &notif.responses {
                    let mut sending = response.string.clone();
                    if response.kind == ResponseType::Regex
                        && let Some(groups) = regex_groups.and_then(<[_]>::first)
                    {
                        sending = matching::substitute(&sending, &clean, groups);
                    }
                    total += response.delay_ticks;
                    effects::respond(response, sending, total);
                }
            }
            if let Some(restyled) = restyle(
                &message,
                &clean,
                &notif.triggers[index],
                found.as_deref(),
                key.as_deref(),
                &notif.text_style,
                restyle_all,
            ) {
                message = restyled;
                changed = true;
            }
            let delay = notif.delay;
            let fill = |template: &str| -> Text {
                if template.trim().is_empty() {
                    message.clone()
                } else {
                    convert(template, regex_groups, &clean, &message)
                }
            };
            if notif.status_bar_msg_enabled {
                let text = Box::new(fill(&notif.status_bar_msg).resolve_legacy());
                effects::push(delay, Effect::StatusBar { text, stay: notif.status_bar_stay });
            }
            if notif.title_msg_enabled {
                let title = Box::new(fill(&notif.title_msg).resolve_legacy());
                let subtitle = notif
                    .subtitle_msg_enabled
                    .then(|| Box::new(fill(&notif.subtitle_msg).resolve_legacy()) as effects::ClientText);
                effects::push(
                    delay,
                    Effect::Title {
                        title,
                        subtitle,
                        fade_in: notif.title_fade_in,
                        stay: notif.title_stay,
                        fade_out: notif.title_fade_out,
                    },
                );
            }
            if notif.toast_msg_enabled {
                let text = Box::new(fill(&notif.toast_msg).resolve_legacy());
                effects::push(delay, Effect::Toast { text, millis: i64::from(notif.toast_stay) * 50 });
            }
            if notif.typed_msg_enabled {
                effects::push(0, Effect::Type { text: fill(&notif.typed_msg).plain() });
            }
            if notif.clipboard_msg_enabled {
                effects::push(0, Effect::Clipboard { text: fill(&notif.clipboard_msg).plain() });
            }
            if notif.replacement_msg_enabled {
                message = convert(&notif.replacement_msg, regex_groups, &clean, &message);
                changed = true;
                let text = message.plain();
                clean = matching::strip_codes(&text);
                owned = clean.clone();
                if text.trim().is_empty() {
                    return Processed::Dropped;
                }
                message = message.resolve_legacy();
            }
            break;
        }
        if triggered && mode == NotifMode::Single {
            break;
        }
    }
    if changed { Processed::Changed(message) } else { Processed::Unchanged }
}

/// Lays `style` over the bytes `start..end` of the text.
fn restyle_range(text: &Text, start: usize, end: usize, style: &TextStyle) -> Text {
    let mut out = Vec::new();
    let mut at = 0;
    for span in text.clone().into_spans() {
        let length = span.text.len();
        let from = start.saturating_sub(at).min(length);
        let to = end.saturating_sub(at).min(length);
        at += length;
        if from >= to || !span.text.is_char_boundary(from) || !span.text.is_char_boundary(to) {
            out.push(span);
            continue;
        }
        if from > 0 {
            let mut before = span.clone();
            before.text = span.text[..from].to_owned();
            out.push(before);
        }
        let mut inside = span.clone();
        inside.text = span.text[from..to].to_owned();
        if style.do_color {
            inside.style.color = Some(style.color as u32 & 0xFF_FFFF);
        }
        let set = |mode: FormatMode, field: &mut Option<bool>| {
            if mode != FormatMode::Disabled {
                *field = Some(mode == FormatMode::On);
            }
        };
        set(style.bold, &mut inside.style.bold);
        set(style.italic, &mut inside.style.italic);
        set(style.underlined, &mut inside.style.underlined);
        set(style.strikethrough, &mut inside.style.strikethrough);
        set(style.obfuscated, &mut inside.style.obfuscated);
        out.push(inside);
        if to < length {
            let mut after = span.clone();
            after.text = span.text[to..].to_owned();
            out.push(after);
        }
    }
    Text::from_spans(out)
}

/// `StyleUtil.restyle`; None when the message is left as it is.
fn restyle(
    message: &Text,
    clean: &str,
    trigger: &Trigger,
    found: Option<&[Groups]>,
    key: Option<&[usize]>,
    style: &TextStyle,
    all: bool,
) -> Option<Text> {
    if !style.is_enabled() {
        return None;
    }
    let converted = message.resolve_legacy();
    let target = &trigger.style_target;
    let mut out = None;
    let mut restyled = false;
    if target.enabled && !target.string.trim().is_empty() {
        let found_target = match target.kind {
            TargetType::Normal => matching::style_search(&target.string).map(|p| matching::find_all(&p, clean)),
            TargetType::Regex => target.pattern.as_ref().map(|p| matching::find_all(p, clean)),
            TargetType::Capturing => {
                if trigger.kind == TriggerType::Regex
                    && let Some(groups) = found.and_then(<[_]>::first)
                {
                    for (i, group) in groups.iter().enumerate().skip(1) {
                        if target.group_indexes.contains(&i) {
                            restyled = true;
                            out = Some(match group {
                                Some((a, b)) => restyle_range(&converted, *a, *b, style),
                                None => converted.clone(),
                            });
                        }
                    }
                }
                None
            }
        };
        if let Some(matches) = found_target
            && !matches.is_empty()
        {
            restyled = true;
            let mut text = converted.clone();
            for groups in matches.iter().take(if all { usize::MAX } else { 1 }) {
                if let Some((a, b)) = groups[0] {
                    text = restyle_range(&text, a, b, style);
                }
            }
            out = Some(text);
        }
    }
    if restyled {
        return out;
    }
    // The Java restyles the untouched copy each time round, so with "all instances" it is the
    // last match of the trigger that ends up coloured.
    let chosen = found.and_then(|m| if all { m.last() } else { m.first() });
    match trigger.kind {
        TriggerType::Normal => {
            let groups = chosen?;
            let (whole, before, after) = (groups[0]?, groups[1]?, groups[2]?);
            let start = whole.0 + (before.1 - before.0);
            let end = whole.1 - (after.1 - after.0);
            Some(restyle_range(&converted, start, end, style))
        }
        TriggerType::Regex => {
            let (a, b) = chosen?[0]?;
            Some(restyle_range(&converted, a, b, style))
        }
        TriggerType::Key => Some(restyle_key(message, key?, style)),
    }
}

/// `StyleUtil.restyleKey`: the matched component and everything inside it.
fn restyle_key(message: &Text, path: &[usize], style: &TextStyle) -> Text {
    let mut component = message.component();
    let mut node = &mut component;
    for &index in path {
        node = match node {
            Value::Array(a) => &mut a[index + 1],
            Value::Object(o) => &mut o["extra"][index],
            other => other,
        };
    }
    restyle_all(node, style);
    horizon_client_core::component::to_text(&component, &mut |s| Text::literal(s))
}

/// `StyleUtil.restyleAll`: the style, on this component, its component arguments and siblings.
fn restyle_all(component: &mut Value, style: &TextStyle) {
    match component {
        Value::String(text) => {
            *component = json!({ "text": text.clone() });
            restyle_all(component, style);
        }
        Value::Array(parts) => {
            for part in parts {
                restyle_all(part, style);
            }
        }
        Value::Object(o) => {
            if let Some(Value::Array(args)) = o.get_mut("with") {
                for arg in args {
                    if arg.is_object() || arg.is_array() {
                        restyle_all(arg, style);
                    }
                }
            }
            if let Some(Value::Array(siblings)) = o.get_mut("extra") {
                for sibling in siblings {
                    restyle_all(sibling, style);
                }
            }
            for (key, mode) in [
                ("bold", style.bold),
                ("italic", style.italic),
                ("underlined", style.underlined),
                ("strikethrough", style.strikethrough),
                ("obfuscated", style.obfuscated),
            ] {
                if mode != FormatMode::Disabled {
                    o.insert(key.to_owned(), Value::Bool(mode == FormatMode::On));
                }
            }
            if style.do_color {
                o.insert("color".to_owned(), Value::String(format!("#{:06X}", style.color as u32 & 0xFF_FFFF)));
            }
        }
        _ => {}
    }
}

/// `MessageUtil.convertMsg`: `$` codes, `§(n)` as plain group text and `(n)` as the group with
/// the message's own styling.
fn convert(template: &str, found: Option<&[Groups]>, clean: &str, message: &Text) -> Text {
    let mut template = matching::dollar_codes(template);
    let Some(groups) = found.and_then(<[_]>::first) else {
        return Text::literal(template);
    };
    for (i, group) in groups.iter().enumerate() {
        let value = group.map_or("", |(a, b)| &clean[a..b]);
        template = template.replace(&format!("§({i})"), value);
    }
    let styled = message.resolve_legacy();
    let mut places: Vec<(usize, usize)> = Vec::new();
    for i in 0..groups.len() {
        let token = format!("({i})");
        places.extend(template.match_indices(&token).map(|(at, _)| (at, i)));
    }
    if places.is_empty() {
        return Text::literal(template);
    }
    places.sort_unstable();
    let chars = |byte: usize| clean.get(..byte).map_or(0, |s| s.chars().count());
    let mut spans = Vec::new();
    let mut from = 0;
    for (at, i) in places {
        spans.extend(Text::literal(&template[from..at]).into_spans());
        if let Some((a, b)) = groups[i] {
            spans.extend(styled.slice(chars(a), chars(b)).into_spans());
        }
        from = at + format!("({i})").len();
    }
    spans.extend(Text::literal(&template[from..]).into_spans());
    Text::from_spans(spans)
}

//! `WhereIsItClient`, `SearchInvoker` and its two invokers: Chest Tracker's memories and the server.
use super::criteria::{Context, Criterion, SearchRequest, from_stack};
use super::{net, render};
use crate::config::wii;
use crate::util::{lit, styled, tr};
use crate::{colour, providers, storage};
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// `POST_FADEOUT_REPEAT_PERIOD_TICKS`.
const POST_FADEOUT: i64 = 20 * 20;

thread_local! {
    static COUNTER: Cell<i64> = const { Cell::new(0) };
    /// The requests on their way, for ten seconds each.
    static WAITING: RefCell<Vec<(i64, Instant)>> = const { RefCell::new(Vec::new()) };
    static CLOSED_THIS_SEARCH: Cell<bool> = const { Cell::new(false) };
    static IN_GAME: Cell<bool> = const { Cell::new(false) };
}

fn send(h: &dyn ClientHost, channel: &str, bytes: Vec<u8>) -> bool {
    let id = PayloadId(channel.to_owned());
    h.queue_payload_to_server(&id, PayloadBytes(bytes)).is_ok()
}

pub fn joined(h: &dyn ClientHost) {
    IN_GAME.set(true);
    send(h, net::CAPABILITIES, vec![1]);
}
pub fn left() {
    IN_GAME.set(false);
    render::clear_results();
}

/// The part of `START_LEVEL_TICK` that needs no key.
pub fn tick() {
    render::increment_ticks();
    if render::ticks_since_search() > i64::from(wii().common.fadeout_time_ticks) + POST_FADEOUT {
        render::clear_results();
    }
}

/// The search key in the world.
pub fn key_in_world(h: &dyn ClientHost) {
    let held = h.local_player().and_then(|p| {
        let hand = |hand| h.living(p.entity())?.hand_item(h, hand);
        hand(Hand::Main).or_else(|| hand(Hand::Off))
    });
    match held.filter(|_| wii().client.search_using_item_in_hand) {
        Some(stack) => {
            let mut request = SearchRequest::default();
            request.accept(h, from_stack(h, &stack, inventory_context(h)));
            if request.has_criteria() {
                do_search(h, request);
            }
        }
        None => render::reset_search_time(),
    }
}

/// `Context.inventory()`: while sneaking, the very same item. The sneak key counts as let go in
/// every screen (`KeyMapping.releaseAll`), so there it is always the plain one.
fn inventory_context(h: &dyn ClientHost) -> Context {
    let sneaking = h.local_player().and_then(|p| p.entity().is_shift_key_down(h)) == Some(true);
    if sneaking { Context::InventoryPrecise } else { Context::Inventory }
}

/// The search key in a screen; `ghosts` are the recipe book's items in the slot under the mouse.
pub fn key_in_screen(h: &dyn ClientHost, mouse: [f64; 2], hovered: Option<ItemStack>, ghosts: Vec<ItemStack>) {
    if !IN_GAME.get() {
        return;
    }
    let host = h;
    let mut request = SearchRequest::default();
    if let Some(stack) = hovered {
        request.accept(host, from_stack(host, &stack, Context::Inventory));
    }
    if wii().client.compatibility.jei_support {
        crate::api::under_mouse(host, mouse, &mut request);
    }
    if !ghosts.is_empty() && wii().client.compatibility.recipe_book_support {
        let any = ghosts.iter().map(|s| from_stack(host, s, Context::Recipe)).collect();
        request.accept(host, Criterion::AnyOf(any).compact());
    }
    if request.has_criteria() {
        do_search(h, request);
    } else {
        render::reset_search_time();
    }
}

/// `SearchInvoker.doSearch`.
pub fn do_search(h: &dyn ClientHost, request: SearchRequest) -> bool {
    render::reset_search_time();
    render::clear_results();
    render::set_last_request(request.clone());
    CLOSED_THIS_SEARCH.set(false);
    colour::refresh();
    let config = wii();
    if config.client.debug.print_search_requests_in_chat {
        for line in pretty(&request.save(h)) {
            crate::later(crate::Later::Chat(line));
        }
    }
    let ours = search_memories(h, &request);
    let theirs = ask_server(h, &request);
    let any = ours || theirs;
    if !any {
        let title = tr("whereisit.config.title");
        let line = tr("gui.whereisit.not_installed_serverside");
        crate::toast::send(h, crate::toast::dark("whereisit", title, line));
    } else if config.client.play_sound_on_request {
        let mut sound = SoundPlay::ui("minecraft:block.note_block.chime");
        (sound.pitch, sound.volume) = (2.0, 0.5);
        h.play_local_sound(&sound, 0);
    }
    any
}

/// `ChestTrackerWhereIsItPlugin`.
fn search_memories(h: &dyn ClientHost, request: &SearchRequest) -> bool {
    let Some(key) = providers::current_key(h) else { return false };
    let Some(results) = storage::with_bank(|b| b.search(h, &key, request)) else { return false };
    if !results.is_empty() {
        receive(h, results);
    }
    true
}

/// `SearchInvokerDefaults`.
fn ask_server(h: &dyn ClientHost, request: &SearchRequest) -> bool {
    let id = COUNTER.get() + 1;
    if !send(h, net::SEARCH, net::write_search(h, id, request)) {
        return false;
    }
    COUNTER.set(id);
    WAITING.with_borrow_mut(|w| {
        w.retain(|w| w.1.elapsed() < Duration::from_secs(10));
        w.push((id, Instant::now()));
    });
    true
}

/// `ClientboundResultsPacket`'s receiver.
pub fn results_packet(h: &dyn ClientHost, bytes: &[u8]) {
    let Some(packet) = net::read_results(h, bytes, crate::native::stack_length) else { return };
    if packet.id == net::WHEREIS_COMMAND_ID {
        render::reset_search_time();
        receive(h, packet.results);
    } else {
        let waiting = WAITING.with_borrow_mut(|w| {
            let i = w.iter().position(|w| w.0 == packet.id && w.1.elapsed() < Duration::from_secs(10));
            i.map(|i| w.remove(i))
        });
        if waiting.is_some() {
            receive(h, packet.results);
        }
    }
    render::set_last_request(packet.request);
}

/// `recieveResults`.
pub fn receive(h: &dyn ClientHost, results: Vec<net::SearchResult>) {
    render::add_results(h, results);
    if wii().client.close_gui_on_found_results && !CLOSED_THIS_SEARCH.replace(true) {
        crate::later(crate::Later::CloseScreen);
    }
}

// ---- TextUtil --------------------------------------------------------------

fn coloured(s: impl Into<String>, colour: &str) -> Text {
    styled(lit(s), |t| t.color = Some(colour.into()))
}

/// `TextUtil.prettyPrint`.
fn pretty(root: &Tag) -> Vec<Text> {
    const COLOURS: [&str; 9] =
        ["red", "gold", "yellow", "green", "dark_green", "aqua", "blue", "light_purple", "dark_purple"];
    fn join(mut a: Text, b: Text) -> Text {
        a.children.push(b);
        a
    }
    /// `NbtUtils.toPrettyComponent`.
    fn value(t: &Tag) -> Text {
        let number = |v: String, suffix: &str| join(coloured(v, "gold"), coloured(suffix, "red"));
        let array = |kind: &str, all: Vec<Text>| {
            let mut out = join(join(lit("["), coloured(kind, "red")), lit(";"));
            for (i, v) in all.into_iter().enumerate() {
                out = join(join(out, lit(if i == 0 { " " } else { ", " })), v);
            }
            join(out, lit("]"))
        };
        match t {
            Tag::String(s) => {
                // `StringTag.quoteAndEscape`: the quote the text does not have first.
                let s = s.to_string_lossy();
                let quote = if s.find(['"', '\'']).is_some_and(|i| s[i..].starts_with('"')) { '\'' } else { '"' };
                let escaped = s.replace('\\', "\\\\").replace(quote, &format!("\\{quote}"));
                join(join(lit(quote), coloured(escaped, "green")), lit(quote))
            }
            Tag::Byte(v) => number(v.to_string(), "b"),
            Tag::Short(v) => number(v.to_string(), "s"),
            Tag::Int(v) => coloured(v.to_string(), "gold"),
            Tag::Long(v) => number(v.to_string(), "L"),
            Tag::Float(v) => number(format!("{:?}", f32::from_bits(*v)), "f"),
            Tag::Double(v) => number(format!("{:?}", f64::from_bits(*v)), "d"),
            Tag::ByteArray(v) => array("B", v.iter().map(|v| number((*v as i8).to_string(), "B")).collect()),
            Tag::IntArray(v) => array("I", v.iter().map(|v| coloured(v.to_string(), "gold")).collect()),
            Tag::LongArray(v) => array("L", v.iter().map(|v| number(v.to_string(), "L")).collect()),
            Tag::End | Tag::List(_) | Tag::Compound(_) => lit(""),
        }
    }
    fn compound(out: &mut Vec<Text>, mut first: Option<Text>, indent: usize, c: &Compound) {
        let mut entries: Vec<_> = c.iter().map(|(k, v)| (k.to_string_lossy(), v)).collect();
        // The order of the tag's `HashMap`: by bucket.
        let mut buckets = 16;
        while entries.len() * 4 > buckets * 3 {
            buckets *= 2;
        }
        entries.sort_by_key(|e| {
            let hash = e.0.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c.into()));
            (hash ^ hash >> 16) as usize & (buckets - 1)
        });
        for (key, v) in entries {
            let name = join(coloured(key, COLOURS[indent % COLOURS.len()]), coloured(": ", "white"));
            let prefix = match first.take() {
                Some(first) => join(first, name),
                None => name,
            };
            match v {
                Tag::Compound(c) => {
                    out.push(prefix);
                    compound(out, None, indent + 1, c);
                }
                Tag::List(l) => {
                    out.push(prefix);
                    list(out, indent + 1, l);
                }
                v => out.push(join(prefix, value(v))),
            }
        }
    }
    fn list(out: &mut Vec<Text>, indent: usize, l: &[Tag]) {
        for t in l {
            let prefix = coloured(format!("{}* ", "  ".repeat(indent.saturating_sub(1))), "white");
            match t {
                Tag::Compound(c) => compound(out, Some(prefix), indent, c),
                Tag::List(l) => list(out, indent + 1, l),
                t => out.push(join(prefix, value(t))),
            }
        }
    }
    let mut out = vec![lit("Search Request:")];
    match root {
        Tag::Compound(c) => compound(&mut out, None, 0, c),
        t => compound(&mut out, None, 0, &[("request".into(), t.clone())].into_iter().collect()),
    }
    out
}

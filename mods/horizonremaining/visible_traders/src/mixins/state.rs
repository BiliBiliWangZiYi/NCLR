//! Visible Traders support module, injected into `game::items::trading`.
//!
//! Holds the game-typed preview data, its attachment key (persisted under
//! `horizon:attachments`), and the helpers the mixin functions call. The
//! in-memory `PREVIEW` cache exists so the render/scroll/click mixins can read
//! the preview without re-borrowing `self.station` (which `draw_merchant` and
//! friends already hold).
//!
//! In server-thread mode the client window is a guest of the hub (`remote`), so
//! the server computes the preview and sends it as a clientbound payload; the
//! client keeps it in `mod_visible_traders::CLIENT_PREVIEWS` keyed by window.
//! The mixins read from that store when `remote.is_some()`, and from `PREVIEW`
//! in singleplayer (`--in-frame`).

use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Per-frame row cursor for the offer buttons `draw_merchant` draws in order.
static ROW_REAL: AtomicUsize = AtomicUsize::new(0);
static ROW_SCROLL: AtomicUsize = AtomicUsize::new(0);
static ROW_NEXT: AtomicUsize = AtomicUsize::new(0);

/// The one preview shown while a merchant menu is open (singleplayer: at most
/// one menu at a time).
static PREVIEW: Mutex<Option<PreviewData>> = Mutex::new(None);

/// The last merged row count logged from `draw_merchant`, so the count log is
/// written once per change, never per frame.
static LAST_ROWS: Mutex<Option<usize>> = Mutex::new(None);

/// The last container a received preview was logged for, so "payload received"
/// is written once per window, never per frame.
static LAST_RECEIVED: Mutex<Option<i32>> = Mutex::new(None);

/// One future trade level's preview, with the xoroshiro state words captured
/// *before* the offers were rolled (so a later level-up can tell whether the
/// sequence moved on).
#[derive(Clone)]
pub struct PreviewLevel {
    pub level: i32,
    pub offers: Vec<crate::merchant::MerchantOffer>,
    pub seq_lo: u64,
    pub seq_hi: u64,
}

/// A villager's persisted preview.
#[derive(Clone)]
pub struct PreviewData {
    pub version: u32,
    pub seed: u64,
    pub novice_sig: u64,
    pub profession: String,
    pub variant: String,
    pub level: i32,
    pub levels: Vec<PreviewLevel>,
}

impl Default for PreviewData {
    fn default() -> Self {
        Self {
            version: mod_visible_traders::preview::VERSION,
            seed: 0,
            novice_sig: 0,
            profession: String::new(),
            variant: String::new(),
            level: 0,
            levels: Vec::new(),
        }
    }
}

/// The attachment key: persisted under `horizon:attachments`, never synced
/// (singleplayer only), not copied across mob conversion.
pub static PREVIEW_KEY: mod_api::AttachmentType<PreviewData> = mod_api::AttachmentType {
    namespace: "visible_traders",
    name: "preview",
    default: PreviewData::default,
    codec: Some(mod_api::AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

fn encode(data: &PreviewData) -> Result<horizon_core::nbt::Compound, mod_api::AttachmentError> {
    let levels = data
        .levels
        .iter()
        .map(|e| {
            horizon_core::nbt::Tag::compound([
                ("level", horizon_core::nbt::Tag::Int(e.level)),
                ("offers", crate::entity_nbt::offers_to_nbt(&e.offers)),
                ("seq_lo", horizon_core::nbt::Tag::Long(e.seq_lo as i64)),
                ("seq_hi", horizon_core::nbt::Tag::Long(e.seq_hi as i64)),
            ])
        })
        .collect::<Vec<_>>();
    let tag = horizon_core::nbt::Tag::compound([
        ("version", horizon_core::nbt::Tag::Int(data.version as i32)),
        ("seed", horizon_core::nbt::Tag::Long(data.seed as i64)),
        (
            "novice_sig",
            horizon_core::nbt::Tag::Long(data.novice_sig as i64),
        ),
        (
            "profession",
            horizon_core::nbt::Tag::String(data.profession.as_str().into()),
        ),
        (
            "variant",
            horizon_core::nbt::Tag::String(data.variant.as_str().into()),
        ),
        ("level", horizon_core::nbt::Tag::Int(data.level)),
        ("levels", horizon_core::nbt::Tag::List(levels)),
    ]);
    match tag {
        horizon_core::nbt::Tag::Compound(map) => Ok(map),
        _ => Err(mod_api::AttachmentError::Encode),
    }
}

fn int_of(map: &horizon_core::nbt::Compound, key: &str) -> Option<i32> {
    match horizon_core::nbt::compound_field(map, key) {
        Some(horizon_core::nbt::Tag::Int(v)) => Some(*v),
        Some(horizon_core::nbt::Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

fn long_of(map: &horizon_core::nbt::Compound, key: &str) -> Option<u64> {
    match horizon_core::nbt::compound_field(map, key) {
        Some(horizon_core::nbt::Tag::Long(v)) => Some(*v as u64),
        Some(horizon_core::nbt::Tag::Int(v)) => Some(*v as u64),
        _ => None,
    }
}

fn string_of(map: &horizon_core::nbt::Compound, key: &str) -> Option<String> {
    match horizon_core::nbt::compound_field(map, key) {
        Some(horizon_core::nbt::Tag::String(v)) => Some(v.to_string_lossy()),
        _ => None,
    }
}

fn decode(map: &horizon_core::nbt::Compound) -> Result<PreviewData, mod_api::AttachmentError> {
    let mut levels = Vec::new();
    if let Some(horizon_core::nbt::Tag::List(items)) =
        horizon_core::nbt::compound_field(map, "levels")
    {
        for item in items {
            let horizon_core::nbt::Tag::Compound(l) = item else {
                continue;
            };
            let Some(level) = int_of(l, "level") else {
                continue;
            };
            let offers = horizon_core::nbt::compound_field(l, "offers")
                .and_then(crate::entity_nbt::offers_from_nbt)
                .unwrap_or_default();
            levels.push(PreviewLevel {
                level,
                offers,
                seq_lo: long_of(l, "seq_lo").unwrap_or(0),
                seq_hi: long_of(l, "seq_hi").unwrap_or(0),
            });
        }
    }
    Ok(PreviewData {
        version: int_of(map, "version").unwrap_or(0) as u32,
        seed: long_of(map, "seed").unwrap_or(0),
        novice_sig: long_of(map, "novice_sig").unwrap_or(0),
        profession: string_of(map, "profession").ok_or(mod_api::AttachmentError::Decode)?,
        variant: string_of(map, "variant").ok_or(mod_api::AttachmentError::Decode)?,
        level: int_of(map, "level").ok_or(mod_api::AttachmentError::Decode)?,
        levels,
    })
}

#[derive(Clone)]
struct SessionSnapshot {
    profession: String,
    variant: String,
    level: i32,
    xp: i32,
    villager: bool,
    origin: [f64; 3],
    offers: Vec<crate::merchant::MerchantOffer>,
}

fn snapshot(session: &crate::merchant::Session) -> SessionSnapshot {
    SessionSnapshot {
        profession: session.profession.clone(),
        variant: session.variant.clone(),
        level: session.level,
        xp: session.xp,
        villager: session.villager,
        origin: session.origin,
        offers: session.offers.clone(),
    }
}

fn uuid_words_to_u128(w: [i32; 4]) -> u128 {
    (u128::from(w[0] as u32) << 96)
        | (u128::from(w[1] as u32) << 64)
        | (u128::from(w[2] as u32) << 32)
        | u128::from(w[3] as u32)
}

fn entity_uuid(game: &super::Game<'_>, mob: u32) -> Option<u128> {
    game.persist
        .uuids
        .get(&mob)
        .copied()
        .map(uuid_words_to_u128)
}

/// Hash only the immutable parts of the real level-1 offers: item ids, base
/// counts (before demand/discounts/Hero of the Village) and components
/// (including enchantments). Uses, prices, special prices and demand are
/// deliberately ignored.
pub fn novice_signature(offers: &[crate::merchant::MerchantOffer]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    offers.len().hash(&mut hasher);
    for offer in offers {
        offer.base_cost_a.stack.hash(&mut hasher);
        match &offer.cost_b {
            Some(cost) => {
                1u8.hash(&mut hasher);
                cost.stack.hash(&mut hasher);
            }
            None => 0u8.hash(&mut hasher),
        }
        offer.result.hash(&mut hasher);
    }
    let signature = hasher.finish();
    if signature == 0 { 1 } else { signature }
}

fn sequence_levels(
    trades: &crate::merchant::Trades,
    profession: &str,
    level: i32,
) -> Vec<(String, i32)> {
    let mut entries = Vec::new();
    for lvl in mod_visible_traders::preview::future_levels(level) {
        let set = trades.set_for(profession, lvl);
        if !trades.sets.contains_key(&set) {
            continue;
        }
        if let Some(sequence) = trades.sequence(&set) {
            entries.push((sequence, lvl));
        }
    }
    entries
}

/// Generate the future-level previews for `snapshot` using the per-villager
/// seed. Each level gets its own deterministic Xoroshiro state; the world's
/// `RandomSequences` are never read or advanced.
fn compute_preview_for(
    game: &super::Game<'_>,
    snapshot: &SessionSnapshot,
    seed: u64,
    novice_sig: u64,
) -> PreviewData {
    let mut data = PreviewData {
        version: mod_visible_traders::preview::VERSION,
        seed,
        novice_sig,
        profession: snapshot.profession.clone(),
        variant: snapshot.variant.clone(),
        level: snapshot.level,
        levels: Vec::new(),
    };
    if !snapshot.villager {
        return data;
    }
    let trades = &game.stations().trades;
    let items = game.items();
    let enchantments = &game.stations().enchantments;
    for level in mod_visible_traders::preview::future_levels(snapshot.level) {
        let set = trades.set_for(&snapshot.profession, level);
        if !trades.sets.contains_key(&set) || trades.sequence(&set).is_none() {
            continue;
        }
        let (lo, hi) = mod_visible_traders::preview::derive_level_seed(seed, level);
        let mut random = horizon_core::random::XoroshiroRandom::from_state(lo, hi);
        let ctx = crate::merchant::TradeContext {
            items,
            enchantments,
            variant: &snapshot.variant,
            origin: snapshot.origin,
            maps: None,
        };
        let offers = trades.offers_from_set(&ctx, &set, &mut random);
        data.levels.push(PreviewLevel {
            level,
            offers,
            seq_lo: lo,
            seq_hi: hi,
        });
    }
    data
}

fn ensure_preview_data(
    game: &mut super::Game<'_>,
    mob: u32,
    snapshot: &SessionSnapshot,
) -> PreviewData {
    let existing = PREVIEW_KEY
        .get_existing(game, mod_api::Holder::Entity(mob))
        .ok()
        .flatten();
    let current_sig = if snapshot.level == 1 && snapshot.xp == 0 {
        novice_signature(&snapshot.offers)
    } else {
        0
    };
    let invalid = match &existing {
        None => Some("missing preview"),
        Some(e) if e.version != mod_visible_traders::preview::VERSION || e.seed == 0 => {
            Some("old preview schema/seed")
        }
        Some(e) if e.profession != snapshot.profession || e.variant != snapshot.variant => {
            Some("profession/type changed")
        }
        Some(e)
            if mod_visible_traders::preview::novice_invalidated(
                e.novice_sig,
                current_sig,
                snapshot.level,
                snapshot.xp,
            ) =>
        {
            Some("novice level-1 offers changed")
        }
        Some(_) => None,
    };
    if let Some(reason) = invalid {
        let seed = mod_visible_traders::preview::fresh_seed(entity_uuid(game, mob));
        log::info!("[visible_traders] mob {mob}: assigned new seed {seed:#018x} ({reason})");
        let sig = if snapshot.level == 1 && snapshot.xp == 0 {
            current_sig
        } else {
            0
        };
        return compute_preview_for(game, snapshot, seed, sig);
    }
    let mut data = existing.expect("validated");
    if data.level != snapshot.level {
        if snapshot.level > data.level {
            data.level = snapshot.level;
            data.levels.retain(|entry| entry.level > snapshot.level);
            data.profession = snapshot.profession.clone();
            data.variant = snapshot.variant.clone();
            if snapshot.level == 1 && snapshot.xp == 0 {
                data.novice_sig = current_sig;
            }
            log::info!(
                "[visible_traders] mob {mob}: level-up -> {}; seed {:#018x} retained, {} future level(s) remain",
                data.level,
                data.seed,
                data.levels.len()
            );
        } else {
            let seed = mod_visible_traders::preview::fresh_seed(entity_uuid(game, mob));
            log::info!(
                "[visible_traders] mob {mob}: assigned new seed {seed:#018x} (level moved back)"
            );
            let sig = if snapshot.level == 1 && snapshot.xp == 0 {
                current_sig
            } else {
                0
            };
            return compute_preview_for(game, snapshot, seed, sig);
        }
    } else if snapshot.level == 1 && snapshot.xp == 0 && data.novice_sig == 0 {
        data.novice_sig = current_sig;
    }
    data
}

/// Install the villager seed's derived Xoroshiro states for every future
/// level on the open session. The world's lent sequences are returned
/// untouched first, so `random_sequences.dat` is never advanced for future
/// levels; `merchant_closed` discards the derived states instead of returning
/// them to the world.
fn apply_seed_to_session(game: &mut super::Game<'_>, mob: u32, data: &PreviewData) {
    let entries = sequence_levels(&game.stations().trades, &data.profession, data.level);
    let Some(session) = game
        .station
        .as_mut()
        .and_then(|s| s.merchant.as_mut())
        .map(|m| &mut *m.session)
    else {
        return;
    };
    let old: Vec<String> = session.sequences.keys().cloned().collect();
    for id in old {
        if let Some(random) = session.sequences.remove(&id) {
            game.rand_sequences.give_back(id, random);
        }
    }
    for (id, level) in entries {
        let (lo, hi) = mod_visible_traders::preview::derive_level_seed(data.seed, level);
        session.sequences.insert(
            id,
            horizon_core::random::XoroshiroRandom::from_state(lo, hi),
        );
    }
    log::info!(
        "[visible_traders] mob {mob}: seed {:#018x} applied to open session for future trades",
        data.seed
    );
}

/// Persist `data` to the mob's attachment and publish it to the in-memory
/// cache for the open menu.
pub fn store(game: &mut super::Game<'_>, mob: u32, data: PreviewData) {
    let _ = PREVIEW_KEY.set(game, mod_api::Holder::Entity(mob), data.clone());
    *PREVIEW.lock().unwrap() = Some(data);
}

/// Called after a merchant opened: ensure this villager has its own preview
/// attachment and arm the open session with the same seed-derived RNGs for
/// every future level (so the real level-up uses exactly the previewed offers
/// and the real `maps` implementation).
pub fn on_open(game: &mut super::Game<'_>, mob: u32) {
    let snapshot = {
        let Some(session) = game
            .station
            .as_ref()
            .and_then(|s| s.merchant.as_ref())
            .map(|m| &m.session)
        else {
            return;
        };
        if !session.villager {
            return;
        }
        snapshot(session)
    };
    let data = ensure_preview_data(game, mob, &snapshot);
    apply_seed_to_session(game, mob, &data);
    store(game, mob, data);
}

/// Reconcile after a trade: keep the villager seed, prune only levels that
/// were unlocked by a level-up, and create/reroll only when the profession,
/// type or novice level-1 offers actually changed.
pub fn reconcile(game: &mut super::Game<'_>, mob: u32, session: &crate::merchant::Session) {
    if !session.villager {
        return;
    }
    let snapshot = snapshot(session);
    let data = ensure_preview_data(game, mob, &snapshot);
    store(game, mob, data);
}

/// Clear a preview when the villager's offers are about to be rolled from
/// scratch (the profession was lost/changed: `set_profession` cleared the
/// offers and set `unset`). This covers breaking a workstation and retaking
/// the same profession.
pub fn invalidate_unset(game: &mut super::Game<'_>, index: usize) {
    let Some(mob) = game.mobs.get(index) else {
        return;
    };
    if mob.species() != crate::mobs::Species::Villager {
        return;
    }
    let unset = mob.extra.trade.as_ref().is_none_or(|t| t.unset);
    if !unset {
        return;
    }
    let id = mob.id;
    if let Ok(Some(_)) = PREVIEW_KEY.remove(game, mod_api::Holder::Entity(id)) {
        log::info!(
            "[visible_traders] preview invalidated for mob {id}: offers reset (profession lost/changed)"
        );
    }
}

/// Discard the seed-derived session RNGs on close so they are never given
/// back into the world's `RandomSequences`.
pub fn discard_sequences(_game: &mut super::Game<'_>, session: &mut crate::merchant::Session) {
    session.sequences.clear();
}

/// Refresh the open LAN guest merchant's session RNGs after a mod edits its
/// level, without lending or giving back global sequences.
pub fn lan_refresh_sequences(game: &mut super::Game<'_>, conn: u32) -> bool {
    let Some(gm) = game
        .lan
        .as_ref()
        .and_then(|host| host.play.get(&conn))
        .and_then(|play| play.merchant.as_ref())
    else {
        return false;
    };
    let Some(mob) = gm.merchant.mob else {
        return false;
    };
    let snap = snapshot(&gm.merchant.session);
    if !snap.villager {
        return false;
    }
    let existing = PREVIEW_KEY
        .get_existing(game, mod_api::Holder::Entity(mob))
        .ok()
        .flatten();
    let Some(data) = existing.filter(|e| {
        e.seed != 0
            && e.version == mod_visible_traders::preview::VERSION
            && e.profession == snap.profession
            && e.variant == snap.variant
    }) else {
        return false;
    };
    let entries = sequence_levels(&game.stations().trades, &snap.profession, snap.level);
    let Some(gm) = game
        .lan
        .as_mut()
        .and_then(|host| host.play.get_mut(&conn))
        .and_then(|play| play.merchant.as_mut())
    else {
        return false;
    };
    let session = &mut gm.merchant.session;
    session.sequences.clear();
    for (id, level) in entries {
        let (lo, hi) = mod_visible_traders::preview::derive_level_seed(data.seed, level);
        session.sequences.insert(
            id,
            horizon_core::random::XoroshiroRandom::from_state(lo, hi),
        );
    }
    true
}

/// Clear the in-memory cache (called at the start of every merchant open).
pub fn clear() {
    *PREVIEW.lock().unwrap() = None;
}

// ---------------------------------------------------------------------------
// The clientbound payload: the same NBT encoding as the attachment, so every
// item stack keeps its full component patch (stored_enchantments, etc.).
// ---------------------------------------------------------------------------

/// Serialize a preview for the clientbound payload.
pub fn previews_to_bytes(data: &PreviewData) -> Vec<u8> {
    let Ok(compound) = encode(data) else {
        return Vec::new();
    };
    horizon_core::nbt::write_network(
        &horizon_core::nbt::Tag::Compound(compound),
        horizon_core::nbt::Limits::default(),
    )
    .unwrap_or_default()
}

/// Deserialize a preview from the clientbound payload.
pub fn previews_from_bytes(bytes: &[u8]) -> Option<PreviewData> {
    let (tag, _) = horizon_core::nbt::Tag::from_network_bytes(bytes, None).ok()?;
    let horizon_core::nbt::Tag::Compound(map) = tag else {
        return None;
    };
    decode(&map).ok()
}

// ---------------------------------------------------------------------------
// The active preview: the payload store in server-thread mode, else the cache.
// ---------------------------------------------------------------------------

/// The preview shown for the open merchant menu: from the client's payload
/// store when this `Game` is a remote guest, else the singleplayer cache.
///
/// For a remote guest this also publishes the resolved preview to [`PREVIEW`],
/// so the mixins that cannot re-borrow `game` (`total_rows`, `future_levels_flat`,
/// reached from `merchant_scroll` / `merchant_drag` / `merchant_click` where the
/// station is already mutably borrowed) read the same value.
pub fn active_preview(game: &super::Game<'_>) -> Option<PreviewData> {
    if game.remote.is_some() {
        let (container, name) = game.remote_menu();
        let preview = if name == "minecraft:merchant" {
            mod_visible_traders::client_previews(container).and_then(|b| previews_from_bytes(&b))
        } else {
            None
        };
        if preview.is_some() {
            let mut last = LAST_RECEIVED.lock().unwrap();
            if *last != Some(container) {
                *last = Some(container);
                log::info!("[visible_traders] preview payload received for container {container}");
            }
        }
        *PREVIEW.lock().unwrap() = preview.clone();
        return preview;
    }
    PREVIEW.lock().unwrap().clone()
}

/// Send the locked future offers of an open guest merchant to the guest
/// (server side, `lan_send_offers` at open and after each level-up). Reads
/// only the session's lent sequences; it never touches `session.offers`, the
/// villager's `Offers`, or `random_sequences.dat`.
pub fn lan_send_previews(
    game: &mut crate::game::Game<'_>,
    conn: u32,
    mob: Option<u32>,
    session: &mut crate::merchant::Session,
    container: i32,
) {
    if !session.villager {
        return;
    }
    let Some(id) = mob else {
        return;
    };
    let snap = snapshot(session);
    let data = ensure_preview_data(game, id, &snap);
    store(game, id, data.clone());
    let levels = data.levels.len();
    let offers: usize = data.levels.iter().map(|e| e.offers.len()).sum();
    let Some(player) = guest_player_ref(&*game, conn) else {
        return;
    };
    log::info!(
        "[visible_traders] merchant {container}: {levels} locked levels, {offers} offers generated"
    );
    let bytes = previews_to_bytes(&data);
    let host: &mut dyn mod_api::ServerHost = game;
    if mod_visible_traders::send_merchant_previews(host, player, container, bytes) {
        log::info!("[visible_traders] preview payload sent for container {container}");
    } else {
        log::warn!("[visible_traders] preview payload for container {container} was not sent");
    }
}

/// The `PlayerRef` of the LAN guest on connection `conn`.
fn guest_player_ref(game: &crate::game::Game<'_>, conn: u32) -> Option<mod_api::PlayerRef> {
    let epoch = game.native_lifecycle.epoch()?;
    let guest = game
        .lan
        .as_ref()?
        .hub
        .guests
        .iter()
        .find(|g| g.conn == conn)?;
    Some(mod_api::__private::game::player_ref(
        mod_api::EntityRef::new(epoch, guest.entity_id as u32),
        guest.uuid,
    ))
}

/// Log the rendered row count once per change, never per frame.
fn log_count(total: usize) {
    let mut last = LAST_ROWS.lock().unwrap();
    if *last != Some(total) {
        *last = Some(total);
        log::info!("[visible_traders] merchant shows {total} rows");
    }
}

/// Merge real offers with the cached future offers (real first).
pub fn merge(
    game: &super::Game<'_>,
    offers: Vec<crate::merchant::MerchantOffer>,
) -> Vec<crate::merchant::MerchantOffer> {
    let mut out = offers;
    if let Some(preview) = active_preview(game) {
        for entry in &preview.levels {
            out.extend(entry.offers.iter().cloned());
        }
    }
    log_count(out.len());
    out
}

/// Total rendered rows (real offers + cached future rows).
pub fn total_rows(real: usize) -> usize {
    real + PREVIEW
        .lock()
        .unwrap()
        .as_ref()
        .map_or(0, |p| p.levels.iter().map(|e| e.offers.len()).sum::<usize>())
}

/// Remember the real offer count and scroll before `draw_merchant` draws its
/// visible offer rows, and reset the per-frame row cursor.
pub fn begin_rows(game: &super::Game<'_>) {
    let (real, scroll) = game
        .station
        .as_ref()
        .and_then(|s| s.merchant.as_ref())
        .map_or((0, 0), |m| (m.session.offers.len(), m.scroll));
    ROW_REAL.store(real, Ordering::Relaxed);
    ROW_SCROLL.store(scroll, Ordering::Relaxed);
    ROW_NEXT.store(0, Ordering::Relaxed);
}

/// The background sprite for the next offer row: future (locked) rows use the
/// dark disabled button, with no hover highlight, while their items and counts
/// are drawn on top unchanged.
pub fn row_sprite(sprite: &str) -> &str {
    let row = ROW_NEXT.fetch_add(1, Ordering::Relaxed);
    let index = ROW_SCROLL.load(Ordering::Relaxed) + row;
    if index >= ROW_REAL.load(Ordering::Relaxed) {
        "gui/sprites/widget/button_disabled"
    } else {
        sprite
    }
}



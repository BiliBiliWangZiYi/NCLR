//! Horizon port of Reliquified Artifacts (`reliquified_artifacts`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics behavior (`1.21.1-1.0.9`).
//! Pure domain rules live in `rules.rs` and `catalog.rs` (zero Horizon types,
//! unit-tested in `tests/logic`). Horizon host glue lives here and in `game.rs`.

pub mod catalog;
pub mod rules;
mod game;

use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Shared runtime state held across hooks and item parts.
#[derive(Default)]
pub struct State {
    /// Awakened mimics keyed by runtime entity id.
    mimics: Mutex<HashMap<u32, rules::AwakenedMimic>>,
    /// Deterministic counter mixed into loot seeds (no wall-clock time).
    spawn_seq: Mutex<u64>,
    /// Total chests transformed into mimics this session.
    transforms_total: Mutex<u64>,
    /// Whether `artifacts:mimic` is registered (checked in `Hooks::server_started`).
    has_artifacts_mimic: AtomicBool,
    /// Cached `ItemKey`s for any `artifacts:*` relics loaded in this host (populated in `server_started`).
    relic_items: Mutex<HashMap<String, ItemKey>>,
    /// Resolved `minecraft:dust` particle key registered during `Hooks::register`.
    dust_particle: OnceLock<ParticleKey>,
}

impl State {
    fn next_seed(&self, pos: [i32; 3], relic_count: u32) -> u64 {
        let mut seq = self.spawn_seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.wrapping_add(1);
        let mut h = 0x517C_C1B7_2722_0A95u64 ^ *seq;
        h ^= (pos[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= (pos[1] as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= (pos[2] as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= (relic_count as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        h
    }
}

/// Item behaviour part for `reliquified_artifacts:mimi_dust`.
struct MimiDustPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for MimiDustPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((Text::literal(""), u32::MAX));
        let mut style = text::TextStyle::default();
        style.color = Some("dark_purple".to_string());
        event.lines.push((
            Text::translate_with_fallback(
                rules::MIMI_DUST_TOOLTIP_KEY,
                rules::MIMI_DUST_TOOLTIP_FALLBACK,
                vec![],
            )
            .with_style(style),
            u32::MAX,
        ));
    }

    /// Right-clicking a chest containing mimificable artifacts transforms it into a mimic
    /// scaled by `relic_count^1.7` for both health and attack damage.
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Pass);
        };
        let level = host.level(host.dimension())?;
        let may_build = host.player(event.player).and_then(|p| p.may_build(&*host)) == Some(true);
        if !may_build {
            return Some(InteractionResult::Fail);
        }
        let block = game::block_id(&*host, level, event.pos).unwrap_or_default();
        if !rules::is_chest_block(&block) {
            return Some(InteractionResult::Fail);
        }
        let Some(items) = level.capability(host, &ITEMS, event.pos, None) else {
            return Some(InteractionResult::Fail);
        };

        let size = items.size(host);
        let mut matches: Vec<(usize, ItemResource, u32)> = Vec::new();
        let mut relic_count: u32 = 0;
        for slot in 0..size {
            let Some(res) = items.resource(host, slot) else { continue };
            let amount = items.amount(host, slot);
            if amount == 0 {
                continue;
            }
            let id = res.item().id(&*host);
            if catalog::is_mimificable(&id) {
                relic_count = relic_count.saturating_add(amount);
                matches.push((slot, res, amount));
            }
        }

        let Some(stats) = rules::compute_mimic_stats(relic_count) else {
            game::tell(
                host,
                event.player,
                "[Reliquified Artifacts] Chest contains no mimificable artifacts (tag reliquified_artifacts:mimificable).",
            );
            return Some(InteractionResult::Fail);
        };

        // Drain matched slots transactionally before removing the block so relics aren't duplicated.
        let _ = host.transaction(|host, tx| {
            for (slot, res, amount) in &matches {
                let _ = items.extract(host, tx, *slot, res, *amount);
            }
            Ok::<(), ()>(())
        });

        // Consume 1 Mimi-Dust unless creative mode (via ENTITY_ITEMS, not hurt_and_break,
        // because mimi_dust is stackable and non-damageable).
        let creative = host.player(event.player).and_then(|p| p.is_creative(&*host)) == Some(true);
        if !creative {
            let dust_res = ItemResource::of(event.stack);
            let _ = game::consume_held_item(host, event.player, event.hand, &dust_res);
        }

        // Remove chest block.
        let _ = game::set_block(host, level, event.pos, "minecraft:air");

        let seed = self.0.next_seed(event.pos, stats.relic_count);
        let mut rng = rules::Rng::new(seed);
        let pool: Vec<&str> = catalog::RELICS.iter().map(|r| r.item_id).collect();
        let drop_count = rules::mimic_drop_count(stats.relic_count) as usize;
        let loot_ids: Vec<String> = rules::pick_mimic_loot(&pool, drop_count, seed)
            .into_iter()
            .map(String::from)
            .collect();

        let center = [
            f64::from(event.pos[0]) + 0.5,
            f64::from(event.pos[1]) + 0.5,
            f64::from(event.pos[2]) + 0.5,
        ];
        let spawn_at = [center[0], f64::from(event.pos[1]), center[2]];

        // Prefer parent mod's `artifacts:mimic` when loaded; otherwise fall back honestly.
        let use_native_mimic = self.0.has_artifacts_mimic.load(Ordering::Relaxed);
        let kind = if use_native_mimic {
            rules::ARTIFACTS_MIMIC_ENTITY
        } else {
            rules::FALLBACK_MIMIC_ENTITY
        };

        let mut nbt = Compound::new();
        nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
        nbt.insert("relicCount".into(), Tag::Int(stats.relic_count as i32));
        if !use_native_mimic {
            nbt.insert("CustomName".into(), Tag::String("Awakened Mimic".into()));
        }

        let dim = host.dimension().to_string();
        if let Some(eid) = game::summon(host, &dim, kind, spawn_at, nbt) {
            let _ = game::apply_mimic_attributes(host, eid, stats.max_health_bonus);
            if let Ok(mut map) = self.0.mimics.lock() {
                map.insert(
                    eid,
                    rules::AwakenedMimic {
                        relic_count: stats.relic_count,
                        loot_ids,
                        used_fallback_entity: !use_native_mimic,
                    },
                );
            }
        }
        if let Ok(mut total) = self.0.transforms_total.lock() {
            *total = total.saturating_add(1);
        }

        let pitch = rules::mimi_dust_spawn_pitch(rng.next_f32());
        let rgb = rules::mimi_dust_spark_rgb(rng.next_u64() as u32, rng.next_u64() as u32, rng.next_u64() as u32);
        game::play_sound(host, level, rules::MIMI_DUST_SOUND, center, SoundSource::Hostile, 1.3, pitch);
        game::spawn_mimi_particles(host, level, self.0.dust_particle.get().copied(), center, rgb);

        let note = if use_native_mimic {
            format!(
                "[Reliquified Artifacts] Awakened mimic (relicCount={}, +{:.1} HP/ATK).",
                stats.relic_count, stats.max_health_bonus
            )
        } else {
            format!(
                "[Reliquified Artifacts] Awakened fallback mimic ({}, relicCount={}, +{:.1} HP/ATK; artifacts:mimic not loaded).",
                rules::FALLBACK_MIMIC_ENTITY,
                stats.relic_count,
                stats.max_health_bonus
            )
        };
        game::tell(host, event.player, note);
        Some(InteractionResult::SuccessServer)
    }
}

#[derive(Default)]
pub struct ReliquifiedArtifacts {
    state: Arc<State>,
}

const PUBLIC_COMMANDS: [&str; 5] = [
    "reliquified_artifacts info",
    "reliquified_artifacts catalog",
    "reliquified_artifacts category <cat:word>",
    "reliquified_artifacts relic <relic:id> [level:integer]",
    "reliquified_artifacts mimic <count:integer>",
];

const OP_COMMANDS: [&str; 1] = ["reliquified_artifacts dust"];

fn format_info(state: &State, has_artifacts_mimic: bool) -> String {
    let active = state.mimics.lock().map(|m| m.len()).unwrap_or(0);
    let total = state.transforms_total.lock().map(|t| *t).unwrap_or(0);
    format!(
        "[Reliquified Artifacts] {} reliquified artifacts across 7 categories | artifacts:mimic={} | mimics active={} total={}",
        catalog::RELICS.len(),
        if has_artifacts_mimic { "loaded" } else { "fallback:minecraft:evoker" },
        active,
        total,
    )
}

fn format_catalog() -> String {
    let cats = [
        catalog::RelicCategory::Held,
        catalog::RelicCategory::Bracelet,
        catalog::RelicCategory::Charm,
        catalog::RelicCategory::Feet,
        catalog::RelicCategory::Hands,
        catalog::RelicCategory::Hat,
        catalog::RelicCategory::Necklace,
    ];
    let parts: Vec<String> = cats
        .iter()
        .map(|c| format!("{}:{}", c.as_str(), catalog::relics_in_category(*c).count()))
        .collect();
    format!("[Reliquified Artifacts] Categories ({} total): {}", catalog::RELICS.len(), parts.join(", "))
}

fn format_category(cat_name: &str) -> String {
    let Some(cat) = catalog::RelicCategory::parse(cat_name) else {
        return format!(
            "[Reliquified Artifacts] Unknown category '{}'. Valid: held, bracelet, charm, feet, hands, hat, necklace.",
            cat_name
        );
    };
    let ids: Vec<&str> = catalog::relics_in_category(cat).map(|r| r.id).collect();
    format!("[Reliquified Artifacts] {} ({}): {}", cat.as_str(), ids.len(), ids.join(", "))
}

fn format_relic(id: &str, level: u32) -> String {
    let Some(def) = catalog::find_relic(id) else {
        return format!("[Reliquified Artifacts] Unknown relic '{}'. Try e.g. artifacts:crystal_heart.", id);
    };
    let mut parts = Vec::new();
    for ab in def.abilities {
        let lv = level.min(ab.max_level);
        let stats: Vec<String> = ab
            .stats
            .iter()
            .map(|st| format!("{}={:.2}", st.id, st.value_at(st.init_mid(), lv, ab.max_level)))
            .collect();
        let ranks = catalog::unlocked_ranks(ab, lv);
        let rk_str = if ranks.is_empty() { "none".to_string() } else { ranks.join(",") };
        parts.push(format!("{}[lv={}/{} ranks={}]({})", ab.id, lv, ab.max_level, rk_str, stats.join(", ")));
    }
    format!(
        "[Reliquified Artifacts] {} [{}]: {}",
        def.item_id,
        def.category.as_str(),
        parts.join(" | ")
    )
}

fn format_mimic(count: i32) -> String {
    if count <= 0 {
        return "[Reliquified Artifacts] count must be >= 1 (0 artifacts causes Mimi-Dust to fail without consuming).".into();
    }
    let Some(stats) = rules::compute_mimic_stats(count as u32) else {
        return "[Reliquified Artifacts] count must be >= 1.".into();
    };
    let pool: Vec<&str> = catalog::RELICS.iter().map(|r| r.item_id).collect();
    let sample = rules::pick_mimic_loot(&pool, (count.min(4)) as usize, 0xA11CE_0001 ^ (count as u64));
    format!(
        "[Reliquified Artifacts] Mimic relicCount={} => +{:.2} HP, +{:.2} ATK (formula: n^1.7) | sample loot: {}",
        stats.relic_count,
        stats.max_health_bonus,
        stats.attack_damage_bonus,
        sample.join(", ")
    )
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&rules::MOD_ID) {
        return None;
    }
    match words.as_slice() {
        ["reliquified_artifacts", "info"] => {
            let has_mimic = state.has_artifacts_mimic.load(Ordering::Relaxed);
            Some(format_info(state, has_mimic))
        }
        ["reliquified_artifacts", "catalog"] => Some(format_catalog()),
        ["reliquified_artifacts", "category"] => {
            let Some(CommandArgumentValue::String(cat)) = command.argument("cat") else {
                return Some("[Reliquified Artifacts] Missing category name.".into());
            };
            Some(format_category(cat))
        }
        ["reliquified_artifacts", "relic"] => {
            let relic_id = match command.argument("relic") {
                Some(CommandArgumentValue::Id(id)) => id.to_string(),
                Some(CommandArgumentValue::String(id)) => id.clone(),
                _ => return Some("[Reliquified Artifacts] Missing relic id.".into()),
            };
            let level = match command.argument("level") {
                Some(CommandArgumentValue::Integer(v)) => (*v).max(0) as u32,
                _ => 0,
            };
            Some(format_relic(&relic_id, level))
        }
        ["reliquified_artifacts", "mimic"] => {
            let Some(CommandArgumentValue::Integer(count)) = command.argument("count") else {
                return Some("[Reliquified Artifacts] Missing relic count.".into());
            };
            Some(format_mimic(*count))
        }
        ["reliquified_artifacts", "dust"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some("[Reliquified Artifacts] Run this command as a player to receive Mimi-Dust.".into());
            };
            if game::give_item(host, player.uuid(), rules::MIMI_DUST_ID, 1) {
                Some("[Reliquified Artifacts] Gave 1x reliquified_artifacts:mimi_dust.".into())
            } else {
                Some("[Reliquified Artifacts] Item reliquified_artifacts:mimi_dust is not registered in this host.".into())
            }
        }
        _ => None,
    }
}

/// Rewrite the `"artifacts"` mod-name tooltip line for wearable reliquified artifacts,
/// matching upstream `TooltipHandler.onTooltip`.
fn annotate_artifact_tooltip(item_id: &str, lines: &mut [(Text, u32)]) -> bool {
    let Some(def) = catalog::find_relic(item_id) else {
        return false;
    };
    if def.category == catalog::RelicCategory::Held {
        return false;
    }
    for (line, color) in lines.iter_mut() {
        let starts_artifacts = match &line.content {
            text::TextContent::Literal(s) => s.starts_with("artifacts"),
            _ => false,
        };
        if starts_artifacts {
            let original = line.clone();
            let mut style = text::TextStyle::default();
            style.color = Some("dark_gray".to_string());
            let replaced = Text::literal("")
                .with_style(style)
                .append(original)
                .append(Text::literal(" | "))
                .append(Text::translate_with_fallback(
                    rules::MODIFIED_TOOLTIP_KEY,
                    rules::MODIFIED_TOOLTIP_FALLBACK,
                    vec![],
                ));
            *line = replaced;
            *color = u32::MAX;
            return true;
        }
    }
    false
}

/// Process mimic loot drops on death, mirroring `MimicHandler.onLivingDrops`.
/// Returns `(tracked, granted_drops)` where `tracked` is true if `entity_id` was an awakened mimic.
fn handle_mimic_drops(
    state: &State,
    host: &mut dyn ServerHost,
    entity_id: u32,
    causing_entity: u32,
    drops: &mut Vec<ItemDrop>,
) -> (bool, u32) {
    let entry = state.mimics.lock().ok().and_then(|mut m| m.remove(&entity_id));
    let Some(mimic) = entry else {
        return (false, 0);
    };
    let pos = game::entity_position(&*host, entity_id).unwrap_or([0.0, 0.0, 0.0]);
    let cached = state.relic_items.lock().ok();
    let mut granted = 0u32;
    for item_id in &mimic.loot_ids {
        let key = cached.as_ref().and_then(|m| m.get(item_id).copied());
        if let Some(key) = key {
            if let Some(stack) = ItemStack::new(key, 1) {
                drops.push(ItemDrop::new(stack, pos, [0.0, 0.1, 0.0], 10));
                granted += 1;
            }
        }
    }
    drop(cached);
    let killer_uuid = host.entity(causing_entity).and_then(|e| {
        host.players()
            .server_players()
            .into_iter()
            .find(|p| p.entity() == e)
            .map(|p| p.uuid())
    });
    if let Some(uuid) = killer_uuid {
        if granted > 0 {
            game::tell(
                host,
                uuid,
                format!(
                    "[Reliquified Artifacts] Mimic defeated! Dropped {}/{} relic loot items.",
                    granted,
                    rules::mimic_drop_count(mimic.relic_count)
                ),
            );
        } else {
            game::tell(
                host,
                uuid,
                format!(
                    "[Reliquified Artifacts] Mimic defeated (rolled {} relics; parent artifacts items not loaded).",
                    rules::mimic_drop_count(mimic.relic_count)
                ),
            );
        }
    }
    (true, granted)
}

#[mod_api::horizon_mod]
impl Hooks for ReliquifiedArtifacts {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let key = r.item_key(rules::MIMI_DUST_ID);
        r.item_part(key, MimiDustPart(self.state.clone()));
        let _ = self.state.dust_particle.set(r.particle_key("minecraft:dust"));
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        let has_mimic = game::has_entity_type(&*host, rules::ARTIFACTS_MIMIC_ENTITY);
        self.state.has_artifacts_mimic.store(has_mimic, Ordering::Relaxed);
        if let Ok(mut cache) = self.state.relic_items.lock() {
            cache.clear();
            for key in host.item_keys() {
                let id = key.id(&*host);
                if catalog::is_mimificable(&id) {
                    cache.insert(id, key);
                }
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in PUBLIC_COMMANDS {
            event.commands.push(Command::new(usage));
        }
        for usage in OP_COMMANDS {
            event.commands.push(Command::op(usage, 2));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = event.stack.item().id(host);
        let _ = annotate_artifact_tooltip(&id, event.lines);
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        let _ = handle_mimic_drops(
            &self.state,
            host,
            event.entity,
            event.source.causing as u32,
            event.drops,
        );
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(ReliquifiedArtifacts::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_id(rules::MIMI_DUST_ID));
            assert_eq!(catalog::RELICS.len(), 48);
        });
    }

    #[test]
    fn commands_list_uses_valid_horizon_argument_kinds() {
        for usage in PUBLIC_COMMANDS {
            let cmd = Command::new(usage);
            assert_eq!(cmd.level, 0);
        }
        for usage in OP_COMMANDS {
            let cmd = Command::op(usage, 2);
            assert_eq!(cmd.level, 2);
        }
        assert!(PUBLIC_COMMANDS.contains(&"reliquified_artifacts info"));
        assert!(PUBLIC_COMMANDS.contains(&"reliquified_artifacts relic <relic:id> [level:integer]"));
        assert!(PUBLIC_COMMANDS.contains(&"reliquified_artifacts mimic <count:integer>"));
    }

    #[test]
    fn info_catalog_category_relic_and_mimic_commands_work() {
        let mut host = FakeHost::new();
        let state = State::default();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };
        let dim = DimensionKey::OVERWORLD;

        let info_cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "info".into()],
            vec![],
            dim,
            [0.0; 3],
        );
        let info = run_command(&state, &mut host, &src, &info_cmd).unwrap();
        assert!(info.contains("48 reliquified artifacts"), "got: {info}");

        let cat_cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "catalog".into()],
            vec![],
            dim,
            [0.0; 3],
        );
        let cat = run_command(&state, &mut host, &src, &cat_cmd).unwrap();
        assert!(cat.contains("charm:8") && cat.contains("feet:9") && cat.contains("hat:9"), "got: {cat}");

        let cat_one = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "category".into()],
            vec![CommandArgument::new("cat".into(), CommandArgumentValue::String("hands".into()))],
            dim,
            [0.0; 3],
        );
        let hands = run_command(&state, &mut host, &src, &cat_one).unwrap();
        assert!(hands.contains("vampiric_glove") && hands.contains("digging_claws"), "got: {hands}");

        let relic_cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "relic".into()],
            vec![
                CommandArgument::new("relic".into(), CommandArgumentValue::String("artifacts:crystal_heart".into())),
                CommandArgument::new("level".into(), CommandArgumentValue::Integer(5)),
            ],
            dim,
            [0.0; 3],
        );
        let relic = run_command(&state, &mut host, &src, &relic_cmd).unwrap();
        assert!(relic.contains("bastion,recuperation,survival"), "got: {relic}");
        assert!(relic.contains("bonus_health=12.00"), "got: {relic}");

        // Horizon <relic:id> may pass CommandArgumentValue::Id and normalize bare ids to minecraft:*.
        let relic_id_arg = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "relic".into()],
            vec![
                CommandArgument::new(
                    "relic".into(),
                    CommandArgumentValue::Id(Identifier::parse("minecraft:crystal_heart").unwrap()),
                ),
                CommandArgument::new("level".into(), CommandArgumentValue::Integer(5)),
            ],
            dim,
            [0.0; 3],
        );
        let relic_by_id = run_command(&state, &mut host, &src, &relic_id_arg).unwrap();
        assert!(relic_by_id.contains("artifacts:crystal_heart") && relic_by_id.contains("bonus_health=12.00"), "got: {relic_by_id}");

        let beef_cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "relic".into()],
            vec![
                CommandArgument::new(
                    "relic".into(),
                    CommandArgumentValue::Id(Identifier::parse("artifacts:everlasting_beef").unwrap()),
                ),
                CommandArgument::new("level".into(), CommandArgumentValue::Integer(10)),
            ],
            dim,
            [0.0; 3],
        );
        let beef = run_command(&state, &mut host, &src, &beef_cmd).unwrap();
        assert!(beef.contains("regeneration=10.00") && beef.contains("healing=5.00"), "got: {beef}");

        let mimic_cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "mimic".into()],
            vec![CommandArgument::new("count".into(), CommandArgumentValue::Integer(4))],
            dim,
            [0.0; 3],
        );
        let mimic = run_command(&state, &mut host, &src, &mimic_cmd).unwrap();
        assert!(mimic.contains("relicCount=4") && mimic.contains("10.56"), "got: {mimic}");

        let mimic_zero = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "mimic".into()],
            vec![CommandArgument::new("count".into(), CommandArgumentValue::Integer(0))],
            dim,
            [0.0; 3],
        );
        let mz = run_command(&state, &mut host, &src, &mimic_zero).unwrap();
        assert!(mz.contains(">= 1"), "got: {mz}");

        let other = CommandInvocation::new(vec!["minecraft".into(), "say".into()], vec![], dim, [0.0; 3]);
        assert!(run_command(&state, &mut host, &src, &other).is_none());
    }

    #[test]
    fn dust_command_handles_console_source_honestly() {
        let mut host = FakeHost::new();
        let state = State::default();
        let cmd = CommandInvocation::new(
            vec!["reliquified_artifacts".into(), "dust".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        let msg = run_command(&state, &mut host, &CommandSource::Console { permission: PermissionLevel::Owners }, &cmd).unwrap();
        assert!(msg.contains("as a player"), "got: {msg}");
    }

    #[test]
    fn format_unknown_category_and_relic_return_helpful_errors() {
        assert!(format_category("wings").contains("Unknown category"));
        assert!(format_relic("artifacts:not_a_relic", 3).contains("Unknown relic"));
    }

    #[test]
    fn mimi_dust_info_reports_fallback_when_artifacts_absent() {
        let state = State::default();
        let line = format_info(&state, false);
        assert!(line.contains("fallback:minecraft:evoker"));
        let line_native = format_info(&state, true);
        assert!(line_native.contains("artifacts:mimic=loaded"));
    }

    #[test]
    fn tooltip_annotation_matches_wearable_relic_rule() {
        let mut lines = vec![
            (Text::literal("Crystal Heart"), u32::MAX),
            (Text::literal("artifacts"), u32::MAX),
        ];
        assert!(annotate_artifact_tooltip("artifacts:crystal_heart", &mut lines));
        assert_eq!(lines[1].0.style.color.as_deref(), Some("dark_gray"));
        assert_eq!(lines[1].0.children.len(), 3);

        // Held relics (e.g. everlasting_beef) are skipped by upstream TooltipHandler.
        let mut held_lines = vec![(Text::literal("artifacts"), u32::MAX)];
        assert!(!annotate_artifact_tooltip("artifacts:everlasting_beef", &mut held_lines));
        assert!(held_lines[0].0.children.is_empty());

        // Non-artifact items are untouched.
        let mut vanilla_lines = vec![(Text::literal("artifacts"), u32::MAX)];
        assert!(!annotate_artifact_tooltip("minecraft:diamond", &mut vanilla_lines));
    }

    #[test]
    fn handle_mimic_drops_tracks_and_removes_mimic_entry() {
        let mut host = FakeHost::new();
        let state = State::default();
        state.mimics.lock().unwrap().insert(
            77,
            rules::AwakenedMimic {
                relic_count: 2,
                loot_ids: vec!["artifacts:crystal_heart".into(), "artifacts:flippers".into()],
                used_fallback_entity: true,
            },
        );
        let mut drops = Vec::new();
        let (tracked, granted) = handle_mimic_drops(&state, &mut host, 77, 0, &mut drops);
        assert!(tracked);
        assert_eq!(granted, 0);
        assert!(drops.is_empty());
        assert!(state.mimics.lock().unwrap().is_empty());

        // Second call sees entity already removed.
        let (tracked_again, _) = handle_mimic_drops(&state, &mut host, 77, 0, &mut drops);
        assert!(!tracked_again);
    }
}

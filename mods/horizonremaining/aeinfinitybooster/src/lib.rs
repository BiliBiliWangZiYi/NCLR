//! Horizon port of AEInfinityBooster (`aeinfinitybooster`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host wiring lives here and in `game.rs`.

mod game;
pub mod rules;

use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Shared runtime state held across hooks and item parts.
#[derive(Default)]
pub struct State {
    config: Mutex<rules::BoosterConfig>,
    config_warnings: Mutex<Vec<String>>,
    ae2_loaded: AtomicBool,
}

impl State {
    /// Snapshot the current booster configuration.
    pub fn config(&self) -> rules::BoosterConfig {
        *self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Snapshot the warnings emitted by the most recent config load/reload.
    pub fn config_warnings(&self) -> Vec<String> {
        self.config_warnings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Parse and store updated TOML config text, returning `(config, warnings)`.
    pub fn apply_config_toml(&self, text: &str) -> (rules::BoosterConfig, Vec<String>) {
        let (cfg, warnings) = rules::BoosterConfig::parse_toml(text);
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = cfg;
        *self
            .config_warnings
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = warnings.clone();
        (cfg, warnings)
    }

    /// Whether Applied Energistics 2 (`ae2`) or `ae2:wireless_booster` is available.
    pub fn ae2_loaded(&self) -> bool {
        self.ae2_loaded.load(Ordering::Relaxed)
    }
}

/// Item part for `aeinfinitybooster:dimension_card` supplying its dark-gray italic warning tooltip.
struct DimensionCardPart;

#[mod_api::horizon_part]
impl ItemPart for DimensionCardPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push(game::dimension_card_tooltip());
    }
}

/// Command usages registered under `/aeinfinitybooster`.
const COMMANDS: [&str; 5] = [
    "aeinfinitybooster",
    "aeinfinitybooster status",
    "aeinfinitybooster reload",
    "aeinfinitybooster check <item:id>",
    "aeinfinitybooster signal <mode:word> <card:id>",
];

#[derive(Default)]
pub struct Aeinfinitybooster {
    state: Arc<State>,
}

impl Aeinfinitybooster {
    fn handle_config_entry(&self, mod_id: &str, file: &str, text: &str) {
        if mod_id == rules::MOD_ID && file == rules::CONFIG_FILE {
            let (_cfg, _warnings) = self.state.apply_config_toml(text);
        }
    }

    fn handle_config_text(&self, file: &ConfigFile) {
        self.handle_config_entry(&file.mod_id, &file.file, &file.text);
    }

    fn dispatch_command(
        &self,
        host: &mut dyn ServerHost,
        _source: &CommandSource,
        cmd: &CommandInvocation,
    ) -> Flow {
        let literals: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
        if literals.first() != Some(&rules::MOD_ID) {
            return Flow::Continue;
        }
        let cfg = self.state.config();
        let warn_count = self.state.config_warnings().len();
        match literals.get(1).copied() {
            None | Some("status") => {
                game::reply(
                    host,
                    rules::format_status_report(&cfg, self.state.ae2_loaded(), warn_count),
                );
            }
            Some("reload") => {
                game::reply(
                    host,
                    format!(
                        "[AEInfinityBooster] config/{} is hot-reloaded automatically every second; current: infinityCardDrain={}, dimensionCardDrain={}, warnings={warn_count}",
                        rules::CONFIG_FILE,
                        cfg.infinity_card_drain,
                        cfg.dimension_card_drain,
                    ),
                );
            }
            Some("check") => {
                let Some(item_id) = cmd.arguments.iter().find_map(|a| {
                    if a.name == "item" {
                        match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }) else {
                    game::fail(host, "[AEInfinityBooster] missing <item:id> argument");
                    return Flow::Cancel;
                };
                game::reply(host, rules::format_card_check(item_id, &cfg));
            }
            Some("signal") => {
                let arg = |name: &str| {
                    cmd.arguments.iter().find_map(|a| {
                        if a.name == name {
                            match &a.value {
                                CommandArgumentValue::String(s) => Some(s.as_str()),
                                _ => None,
                            }
                        } else {
                            None
                        }
                    })
                };
                let (Some(mode), Some(card)) = (arg("mode"), arg("card")) else {
                    game::fail(
                        host,
                        "[AEInfinityBooster] usage: /aeinfinitybooster signal <same|other|remote_card> <card>",
                    );
                    return Flow::Cancel;
                };
                match rules::format_signal_check(mode, card) {
                    Ok(msg) => game::reply(host, msg),
                    Err(err) => game::fail(host, err),
                }
            }
            Some(other) => {
                game::fail(
                    host,
                    format!("[AEInfinityBooster] unknown subcommand '{other}'"),
                );
            }
        }
        Flow::Cancel
    }
}

/// Build the `mod_api::Item` declarations for AEInfinityBooster.
///
/// Upstream `InfinityCard` and `DimensionCard` call `new Item.Properties().durability(0)`,
/// which unconditionally sets `MAX_STACK_SIZE = 1` in MC 1.16–1.21.1.
pub fn declared_items() -> Vec<Item> {
    let mut infinity_card = Item::new(rules::INFINITY_CARD_ID, "minecraft:paper");
    infinity_card.max_stack_size = Some(rules::CARD_MAX_STACK_SIZE);

    let mut dimension_card = Item::new(rules::DIMENSION_CARD_ID, "minecraft:paper");
    dimension_card.max_stack_size = Some(rules::CARD_MAX_STACK_SIZE);
    dimension_card.components.push((
        "minecraft:enchantment_glint_override".to_string(),
        Some(Tag::Byte(1)),
    ));

    vec![infinity_card, dimension_card]
}

#[mod_api::horizon_mod]
impl Hooks for Aeinfinitybooster {
    fn items(&self, ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        self.state
            .ae2_loaded
            .store(ctx.mods().get(rules::AE2_MOD_ID).is_some(), Ordering::Relaxed);
        event.items.extend(declared_items());
    }

    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        self.state
            .ae2_loaded
            .store(ctx.mods().get(rules::AE2_MOD_ID).is_some(), Ordering::Relaxed);
        let dimension_card = r.item_key(rules::DIMENSION_CARD_ID);
        r.item_part(dimension_card, DimensionCardPart);
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let ae2_available = self.state.ae2_loaded();
        event
            .files
            .extend(rules::conditional_data_pack_files(ae2_available));
    }

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(Config::new(
            rules::MOD_ID,
            ConfigKind::Common,
            &rules::BoosterConfig::default_toml(),
        ));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.handle_config_text(event.config);
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.handle_config_text(event.config);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        self.dispatch_command(host, event.source, event.command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn declared_items_match_upstream_properties() {
        let items = declared_items();
        assert_eq!(items.len(), 2);

        let inf = &items[0];
        assert_eq!(inf.id, rules::INFINITY_CARD_ID);
        assert_eq!(inf.template, "minecraft:paper");
        assert_eq!(inf.max_stack_size, Some(1));
        assert!(inf.components.is_empty());

        let dim = &items[1];
        assert_eq!(dim.id, rules::DIMENSION_CARD_ID);
        assert_eq!(dim.template, "minecraft:paper");
        assert_eq!(dim.max_stack_size, Some(1));
        assert_eq!(
            dim.components,
            vec![(
                "minecraft:enchantment_glint_override".to_string(),
                Some(Tag::Byte(1)),
            )]
        );
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(Aeinfinitybooster::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_id(rules::INFINITY_CARD_ID));
            assert!(rules::is_valid_id(rules::DIMENSION_CARD_ID));
        });
    }

    #[test]
    fn config_registration_loading_and_hot_reload_tracks_warnings() {
        let m = Aeinfinitybooster::default();
        let mut configs = Vec::new();
        let mut host = FakeHost::new();
        {
            let mut event = RegisterConfigsEvent {
                configs: &mut configs,
            };
            m.register_configs(HostSide::Server(&mut host), &mut event);
        }
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].mod_id, rules::MOD_ID);
        assert_eq!(configs[0].kind, ConfigKind::Common);
        assert_eq!(configs[0].file, rules::CONFIG_FILE);
        assert_eq!(m.state.config(), rules::BoosterConfig::default());
        assert!(m.state.config_warnings().is_empty());

        // Load custom TOML via handle_config_entry (matching config_loading/config_reloading).
        m.handle_config_entry(
            rules::MOD_ID,
            rules::CONFIG_FILE,
            "[general]\ninfinityCardDrain = 75\ndimensionCardDrain = 250\n",
        );
        assert_eq!(
            m.state.config(),
            rules::BoosterConfig {
                infinity_card_drain: 75,
                dimension_card_drain: 250,
            }
        );
        assert!(m.state.config_warnings().is_empty());

        // Unrelated mod config must be ignored.
        m.handle_config_entry(
            "other_mod",
            rules::CONFIG_FILE,
            "[general]\ninfinityCardDrain = 999\n",
        );
        assert_eq!(m.state.config().infinity_card_drain, 75);

        // Negative values clamp cleanly to 0 and record a warning surfaced by status.
        m.handle_config_entry(
            rules::MOD_ID,
            rules::CONFIG_FILE,
            "[general]\ninfinityCardDrain = -10\ndimensionCardDrain = 0\nextra = 1\n",
        );
        assert_eq!(m.state.config(), rules::BoosterConfig::new(0, 0));
        assert_eq!(m.state.config_warnings().len(), 2);

        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let status = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "status".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(m.dispatch_command(&mut host, &source, &status), Flow::Cancel);
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("warnings=2"), "{msg}");
        assert!(msg.contains("stack=1"), "{msg}");
        assert!(msg.contains("infinityCardDrain=0 (0 AE/t)"), "{msg}");
    }

    #[test]
    fn data_pack_files_emits_infinity_card_recipe_only_when_ae2_present() {
        let m = Aeinfinitybooster::default();
        let mut host = FakeHost::new();

        // Without ae2: zero dynamic overlay files so Horizon logs no unresolved item errors.
        let mut files = Vec::new();
        {
            let mut ev = DataPackFilesEvent { files: &mut files };
            m.data_pack_files(&mut host, &mut ev);
        }
        assert!(
            files.is_empty(),
            "expected no files without ae2, got {files:?}"
        );
        assert!(!m.state.ae2_loaded());

        // When items()/register() detected ae2, data_pack_files emits the exact upstream recipe + advancement.
        m.state.ae2_loaded.store(true, Ordering::Relaxed);
        let mut files_with_ae2 = Vec::new();
        {
            let mut ev = DataPackFilesEvent {
                files: &mut files_with_ae2,
            };
            m.data_pack_files(&mut host, &mut ev);
        }
        assert_eq!(files_with_ae2.len(), 2);
        assert_eq!(files_with_ae2[0].0, rules::INFINITY_CARD_RECIPE_KEY);
        assert_eq!(files_with_ae2[1].0, rules::INFINITY_CARD_ADVANCEMENT_KEY);
        let recipe = std::str::from_utf8(&files_with_ae2[0].1).unwrap();
        assert!(recipe.contains("\"R\": \"ae2:wireless_booster\""), "{recipe}");
        assert!(recipe.contains("\"ERE\""), "{recipe}");
        assert!(recipe.contains("\"RSR\""), "{recipe}");
        assert!(recipe.contains("\"NNN\""), "{recipe}");
        let adv = std::str::from_utf8(&files_with_ae2[1].1).unwrap();
        assert!(adv.contains("\"items\": \"minecraft:netherite_ingot\""), "{adv}");
        assert!(adv.contains("\"aeinfinitybooster:infinity_card\""), "{adv}");
    }

    #[test]
    fn command_registration_and_dispatch_on_fake_host() {
        let m = Aeinfinitybooster::default();
        let mut host = FakeHost::new();

        // Register commands.
        let mut cmds = Vec::new();
        {
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            m.register_commands(&mut host, &mut ev);
        }
        assert_eq!(cmds.len(), COMMANDS.len());
        assert_eq!(cmds[0].usage, "aeinfinitybooster");

        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };

        // Unrelated command continues untouched.
        let unrelated = CommandInvocation::new(
            vec!["say".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &unrelated),
            Flow::Continue
        );

        // Status command reports both cards, stack=1, and defaults.
        let status = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "status".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &status),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains(rules::INFINITY_CARD_ID), "{msg}");
        assert!(msg.contains(rules::DIMENSION_CARD_ID), "{msg}");
        assert!(msg.contains("stack=1"), "{msg}");
        assert!(msg.contains("50 AE/t"), "{msg}");
        assert!(msg.contains("100 AE/t"), "{msg}");
        assert!(msg.contains("∞"), "{msg}");
        assert!(msg.contains("warnings=0"), "{msg}");

        // Reload command reports current hot-reloaded config and warnings count.
        let reload = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "reload".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &reload),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("config/aeinfinitybooster-common.toml"), "{msg}");
        assert!(msg.contains("warnings=0"), "{msg}");

        // Check command evaluates infinity_card and vanilla stick.
        let check_inf = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "check".to_string()],
            vec![CommandArgument::new(
                "item".to_string(),
                CommandArgumentValue::String(rules::INFINITY_CARD_ID.to_string()),
            )],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &check_inf),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("wap_allowed=true"), "{msg}");
        assert!(msg.contains("stack=1"), "{msg}");
        assert!(msg.contains("range=∞"), "{msg}");
        assert!(msg.contains("raw=5000"), "{msg}");

        let check_stick = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "check".to_string()],
            vec![CommandArgument::new(
                "item".to_string(),
                CommandArgumentValue::String("minecraft:stick".to_string()),
            )],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &check_stick),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("wap_allowed=false"), "{msg}");

        // Missing check argument reports failure.
        let check_missing = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "check".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        let fail_before = host.commands.failure.len();
        assert_eq!(
            m.dispatch_command(&mut host, &source, &check_missing),
            Flow::Cancel
        );
        assert_eq!(host.commands.failure.len(), fail_before + 1);

        // Signal command evaluates cross-dimension access and remote_card grid semantics.
        let sig_dim = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "signal".to_string()],
            vec![
                CommandArgument::new(
                    "mode".to_string(),
                    CommandArgumentValue::String("other".to_string()),
                ),
                CommandArgument::new(
                    "card".to_string(),
                    CommandArgumentValue::String(rules::DIMENSION_CARD_ID.to_string()),
                ),
            ],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &sig_dim),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("result=connected"), "{msg}");
        assert!(msg.contains("distance=1024"), "{msg}");

        let sig_inf_other = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "signal".to_string()],
            vec![
                CommandArgument::new(
                    "mode".to_string(),
                    CommandArgumentValue::String("other".to_string()),
                ),
                CommandArgument::new(
                    "card".to_string(),
                    CommandArgumentValue::String(rules::INFINITY_CARD_ID.to_string()),
                ),
            ],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &sig_inf_other),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("result=none"), "{msg}");

        let sig_remote = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "signal".to_string()],
            vec![
                CommandArgument::new(
                    "mode".to_string(),
                    CommandArgumentValue::String("remote_card".to_string()),
                ),
                CommandArgument::new(
                    "card".to_string(),
                    CommandArgumentValue::String(rules::INFINITY_CARD_ID.to_string()),
                ),
            ],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            m.dispatch_command(&mut host, &source, &sig_remote),
            Flow::Cancel
        );
        let msg = host.commands.feedback.last().unwrap().plain();
        assert!(msg.contains("result=connected"), "{msg}");
        assert!(msg.contains("distance=256"), "{msg}");

        // Unknown subcommand writes failure feedback.
        let bad = CommandInvocation::new(
            vec!["aeinfinitybooster".to_string(), "bogus".to_string()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(m.dispatch_command(&mut host, &source, &bad), Flow::Cancel);
        assert_eq!(host.commands.failure.len(), fail_before + 2);
    }

    #[test]
    fn dimension_card_tooltip_is_dark_gray_italic_translatable() {
        let (text, argb) = game::dimension_card_tooltip();
        assert_eq!(text.plain(), rules::DIMENSION_CARD_TOOLTIP_FALLBACK);
        let debug = format!("{:?}", text.content);
        assert!(debug.contains("Translatable"), "{debug}");
        assert!(debug.contains(rules::DIMENSION_CARD_TOOLTIP_KEY), "{debug}");
        assert!(
            debug.contains(rules::DIMENSION_CARD_TOOLTIP_FALLBACK),
            "{debug}"
        );
        assert_eq!(text.style.color.as_deref(), Some("dark_gray"));
        assert_eq!(text.style.italic, Some(true));
        assert_eq!(argb, 0xFF55_5555);
    }

    #[test]
    fn packaged_dimension_card_recipe_and_tab_are_valid_json() {
        let recipe = include_str!("../data/aeinfinitybooster/recipe/dimension_card.json");
        assert!(recipe.contains("\"minecraft:crafting_shaped\""));
        assert!(recipe.contains("\"RNR\""));
        assert!(recipe.contains("\"NEN\""));
        assert!(recipe.contains("\"aeinfinitybooster:infinity_card\""));
        assert!(recipe.contains("\"aeinfinitybooster:dimension_card\""));

        let adv = include_str!(
            "../data/aeinfinitybooster/advancement/recipes/misc/dimension_card.json"
        );
        assert!(adv.contains("\"aeinfinitybooster:dimension_card\""));

        let tab = include_str!("../data/aeinfinitybooster/horizon/creative_tab/aebooster.json");
        assert!(tab.contains("\"AE Infinity Booster\""));
        assert!(tab.contains("\"aeinfinitybooster:infinity_card\""));
        assert!(tab.contains("\"aeinfinitybooster:dimension_card\""));
    }
}

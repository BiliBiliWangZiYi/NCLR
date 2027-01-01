//! Overloaded Armor Bar for Horizon — the one `impl Hooks` at the crate root.
//!
//! The jar cancels vanilla's `ARMOR_LEVEL` layer and draws its own coloured
//! icons above it. Horizon draws the armour, hearts, food and air rows in one
//! pass, so the faithful surface is `health_hud`: answer with the mod's armour
//! row (the ported family) plus the vanilla rows the replacement displaces.
//! All rules live in `runtime.rs` with no `mod_api` types.
pub mod config;
pub mod runtime;

use std::borrow::Cow;
use std::sync::atomic::{AtomicI32, Ordering};

use mod_api::{
    self, ClientHost, Command, CommandEvent, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent,
    Flow, GuiDraw, HealthHudEvent, Hooks, HostSide, RegisterClientCommandsEvent,
    RegisterConfigsEvent, Text, client::hud_layout::Blend,
};

/// The last armour value the HUD hook saw, for the parsed in-game readout.
static LAST_ARMOR: AtomicI32 = AtomicI32::new(-1);

const MOD_ID: &str = "overloadedarmorbar";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// A client probe: `/oab hud` reports the live plan the HUD hook computed;
    /// `/oab plan <n>` reports the same pure rule for any armour value. The
    /// harness reads the exact line from `horizon-ctl messages`.
    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("oab hud"));
        event.commands.push(Command::new("oab plan <armor:word>"));
        event.commands.push(Command::new(
            "oab config <showEmptyArmorIcons:word> <alwaysShowArmorBar:word>",
        ));
    }

    /// Register `config/overloadedarmorbar-client.toml` as a **Client** config:
    /// the window writes the default text at startup and announces it on the
    /// client, which is what makes this a genuinely client-side config read.
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        let default = runtime::format_config(&runtime::Config::default());
        event.configs.push(
            mod_api::Config::new(MOD_ID, ConfigKind::Client, &default).file(config::CONFIG_FILE),
        );
    }

    /// The game read one of our configs: hand its text to the pure parser.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            config::loaded(&event.config.text);
        }
    }

    /// The player's config file changed on disk: re-read it.
    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            config::loaded(&event.config.text);
        }
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let line = match runtime::parse_probe(event.command) {
            runtime::Probe::Hud => {
                let armor = LAST_ARMOR.load(Ordering::Relaxed);
                if armor < 0 {
                    "oab hud unavailable".to_owned()
                } else {
                    runtime::hud_line(armor, &config::current(host))
                }
            }
            runtime::Probe::Plan(armor) => runtime::plan_line(armor),
            runtime::Probe::Config(write) => {
                let cfg = runtime::apply_config_write(&config::current(host), &write);
                let armor = LAST_ARMOR.load(Ordering::Relaxed).max(0);
                match config::write(host, &runtime::format_config(&cfg)) {
                    Ok(()) => format!(
                        "oab config showEmptyArmorIcons={} alwaysShowArmorBar={} empty={} colors={}",
                        cfg.show_empty,
                        cfg.always_show,
                        runtime::empty_icon_count(armor, &cfg),
                        cfg.colors
                            .iter()
                            .map(|c| c.hex())
                            .collect::<Vec<_>>()
                            .join(",")
                    ),
                    Err(e) => format!("oab config write failed: {e}"),
                }
            }
            runtime::Probe::Unknown => return Flow::Continue,
        };
        let _ = host.chat_line(Text::literal(line));
        Flow::Cancel
    }

    /// Replace the whole player-health pass: our armour icons, then the
    /// hearts, food and air rows the vanilla layout would have drawn.
    fn health_hud(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut HealthHudEvent<'_>,
    ) -> Option<Vec<GuiDraw>> {
        let i = &event.inputs;
        let input = runtime::HudInputs {
            tick: i.tick,
            health: i.health,
            max_health: i.max_health,
            absorption: i.absorption,
            armor: i.armor,
            food: i.food,
            saturation: i.saturation,
            hardcore: i.hardcore,
            hunger: i.hunger,
            under_water: i.under_water,
            air: i.air,
            max_air: i.max_air,
            vehicle_hearts: i.vehicle_hearts,
        };
        LAST_ARMOR.store(input.armor, Ordering::Relaxed);
        let plan = runtime::health_draws(&input, event.wi, event.hi, config::snapshot());
        Some(plan.into_iter().map(gui_draw).collect())
    }
}

/// Map one plain draw from `runtime` into the SDK's `GuiDraw` variant.
fn gui_draw(draw: runtime::Draw) -> GuiDraw {
    match draw {
        runtime::Draw::Sprite {
            sprite,
            x,
            y,
            w,
            h,
            region,
            color,
        } => GuiDraw::Sprite {
            sprite: Cow::Owned(sprite),
            x,
            y,
            w,
            h,
            region,
            color,
            blend: Blend::Textured,
        },
    }
}

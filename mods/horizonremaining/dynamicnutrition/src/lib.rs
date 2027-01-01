//! Dynamic Nutrition for Horizon: five nutrients, filled by what a player eats and emptied by the food
//! they burn. Each gives an effect when it is high and another when it is low. The server keeps the
//! levels and works out what foods are worth; the client shows them.
mod balance;
mod catalog;
mod client;
mod commands;
mod effects;
mod finder;
mod nutrient;
mod screen;
mod server;
mod settings;
mod state;
mod table;
mod text;
mod words;
mod words_data;

use std::sync::{Mutex, MutexGuard, OnceLock};

use mod_api::{
    ClientHost, ClientPlayerLoggingOutEvent, ClientTickPostEvent, ComputeFogColorEvent, Config, ConfigKind,
    ConfigLoadingEvent, ConfigReloadingEvent, EffectKey, Flow, GatherEffectScreenTooltipsEvent, GuiLayer,
    GuiLayerDrawEvent, GuiLayerPlacement, Hooks, HostSide, HudStatusLayoutEvent, ItemTooltipEvent,
    KeyConflictContext, KeyRegistration, LevelRandomHost, LivingDamagePostEvent, LivingDamagePreEvent,
    LivingEntityUseItemFinishEvent, MobEffectRemoveEvent, PayloadId, PlayerArmSwingEvent, PlayerLoggedInEvent,
    PlayerLoggedOutEvent, PlayerRespawnedEvent, RegisterCommandsEvent, RegisterConfigsEvent,
    RegisterGuiLayersEvent, Registrar, RegistrationContext, RenderFogEvent, RenderTooltipGatherComponentsEvent, RunModCommandEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, ServerHost, ServerTickEvent, ServerTickPhase, SettingChangedEvent, TagsUpdateCause,
    TagsUpdatedEvent, ToClient,
};

pub const ID: &str = "dynamicnutrition";
/// The key that opens the bars.
pub const KEY: &str = "open_screen";
const LAYER: &str = "dynamicnutrition:strip";

/// What registration hands out.
pub struct Keys {
    pub foods: ToClient<server::Foods>,
    pub rules: ToClient<server::Rules>,
    pub well_nourished: EffectKey,
    pub malnourished: EffectKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

/// A panic elsewhere does not take the mod's state with it.
pub fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct DynamicNutrition;

#[mod_api::horizon_mod]
impl Hooks for DynamicNutrition {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(registrar);
        registrar.register_key_mapping(
            KeyRegistration::new(KEY, "key.keyboard.n")
                .label("key.dynamicnutrition.open_screen")
                .category("key.categories.dynamicnutrition")
                .context(KeyConflictContext::InGame),
        );
        let well_nourished = registrar.effect_key("dynamicnutrition:well_nourished");
        let malnourished = registrar.effect_key("dynamicnutrition:malnourished");
        let mut payloads = registrar.payload_handlers();
        let mut view = payloads.registrar("1");
        let id = |name: &str| PayloadId(format!("{ID}:{name}"));
        let foods = view.play_to_client_typed::<server::Foods>(id("foods"), |foods, _| {
            client::client().take_foods(foods);
            Ok(())
        });
        let rules = view.play_to_client_typed::<server::Rules>(id("rules"), |rules, _| {
            client::client().take_rules(rules);
            Ok(())
        });
        let _ = KEYS.set(Keys { foods, rules, well_nourished, malnourished });
    }

    fn register_configs(&self, _: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        let config = Config::new(ID, ConfigKind::Common, effects::DEFAULT);
        event.configs.push(config.file(effects::FILE));
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        read_config(&event.config.mod_id, &event.config.text);
    }

    fn config_reloading(&self, _: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        read_config(&event.config.mod_id, &event.config.text);
    }

    // The server.

    fn tags_updated(&self, host: HostSide<'_>, event: &mut TagsUpdatedEvent) {
        if let (HostSide::Server(host), TagsUpdateCause::ServerDataLoad { .. }) = (host, &event.cause) {
            server::rebuild(host);
        }
    }

    fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server::joined(event.player);
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server::left(event.player);
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        server::respawned(host, event.player);
    }

    fn player_arm_swing(&self, _: &mut dyn ServerHost, event: &mut PlayerArmSwingEvent<'_>) {
        server::swung(event.player);
    }

    fn living_entity_use_item_finish(&self, host: HostSide<'_>, event: &mut LivingEntityUseItemFinishEvent<'_>) {
        // A mob's meal names the mob; a player's does not.
        if let (HostSide::Server(host), None) = (host, event.entity)
            && let Some(player) = host.players().acting_player()
        {
            let item = event.stack.item().id(host);
            server::eaten(host, player, &item);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickEnd { .. } = event.phase {
            settings::load(&*host);
            server::tick(host);
        }
    }

    fn living_damage_pre(&self, _: &mut dyn LevelRandomHost, event: &mut LivingDamagePreEvent<'_>) {
        if event.kind != "minecraft:player" {
            return;
        }
        let through = server::let_through(event.entity, event.source.damage_type);
        if through < 1.0 {
            let softened = event.container.new_damage() * through;
            event.container.set_new_damage(softened);
        }
    }

    fn living_damage_post(&self, _: &mut dyn LevelRandomHost, event: &mut LivingDamagePostEvent<'_>) {
        server::hit(event.entity, event.source);
    }

    fn mob_effect_remove(&self, _: &mut dyn ServerHost, event: &mut MobEffectRemoveEvent) -> Flow {
        let ours = keys().is_some_and(|keys| [keys.well_nourished, keys.malnourished].contains(&event.effect));
        if ours && !server::may_remove() { Flow::Cancel } else { Flow::Continue }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        commands::register(event);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        commands::run(host, event)
    }

    // The client.

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        settings::load(&*host);
        client::tick(host);
        screen::tick(host);
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        settings::read(&*host);
    }

    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        client::left();
    }

    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        let placement = GuiLayerPlacement::Above("minecraft:player_health".into());
        event.layers.push(GuiLayer { id: LAYER.into(), placement });
    }

    fn hud_status_layout(&self, _: &mut dyn ClientHost, event: &mut HudStatusLayoutEvent<'_>) {
        client::mounted(event.facts.vehicle_health_hearts);
    }

    fn gui_layer_draw(&self, _: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer == LAYER {
            client::draw_strip(event.draw);
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if !settings::TOOLTIP.on() {
            return;
        }
        let item = event.stack.item().id(host);
        let name = |id: &str| client::item_name(host, id);
        let lines = client::food_lines(&client::client(), &item, event.advanced, name);
        // The texts carry their own colours.
        event.lines.extend(lines.into_iter().map(|line| (line, u32::MAX)));
    }

    /// The game breaks a tooltip's lines at 170 pixels, which cuts off the last nutrient of a food that
    /// has all five. The tooltip gets as wide as that line is.
    fn render_tooltip_gather_components(&self, host: &dyn ClientHost, event: &mut RenderTooltipGatherComponentsEvent<'_>) -> Flow {
        const USUAL: i32 = 170;
        if settings::TOOLTIP.on() {
            let item = event.stack.item().id(host);
            let lines = client::food_lines(&client::client(), &item, false, |_| mod_api::Text::literal(""));
            let wide = lines.first().and_then(|line| host.text_width(line).ok()).unwrap_or(0);
            if wide > USUAL {
                event.max_width = event.max_width.max(wide);
            }
        }
        Flow::Continue
    }

    fn gather_effect_screen_tooltips(&self, host: &dyn ClientHost, event: &mut GatherEffectScreenTooltipsEvent<'_>) {
        let Some(keys) = keys() else {
            return;
        };
        let good = event.effect.id == keys.well_nourished;
        if !good && event.effect.id != keys.malnourished {
            return;
        }
        let lines = client::effect_lines(host, good);
        if lines.is_empty() {
            return;
        }
        if event.tooltip.is_empty() {
            let name = if good { "well_nourished" } else { "malnourished" };
            event.tooltip.push((text::say(&format!("effect.dynamicnutrition.{name}")), u32::MAX));
        }
        event.tooltip.extend(lines.into_iter().map(|line| (line, u32::MAX)));
    }

    fn render_fog(&self, _: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        client::fog(event.fog_type, event.fog);
    }

    fn compute_fog_color(&self, _: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
        client::fog_color(event.rgb);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if screen::ours(host) {
            screen::draw(host, event.draw, event.screen);
        } else {
            screen::draw_button(event.draw, event.screen);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if screen::ours(host) {
            screen::pressed(host, event.screen, event.button, event.modifiers)
        } else {
            screen::press_button(host, event.screen, event.button)
        }
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if screen::ours(host) { screen::dragged(host, event.screen, event.button) } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if screen::ours(host) { screen::released(event.button) } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if screen::ours(host) { screen::scrolled(event.scroll[1]) } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if screen::ours(host) { screen::key(host, event.key, event.modifiers) } else { Flow::Continue }
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if screen::ours(host) { screen::typed(host, event.c) } else { Flow::Continue }
    }
}

fn read_config(owner: &str, text: &str) {
    if owner == ID {
        effects::read_file(text);
        server::extras_changed();
    }
}

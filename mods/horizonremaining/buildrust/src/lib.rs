//! BuildRust on the engine: it reads the world, lets the `bc` crate decide and writes it back.

mod glue;

use mod_api::*;

#[derive(Default)]
pub struct BuildRust;

#[mod_api::horizon_mod]
impl mod_api::Hooks for BuildRust {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        glue::register(r);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            glue::after::level_tick(host, event.level);
        }
    }

    fn modify_baking_result(
        &self,
        context: &RegistrationContext,
        event: &mut ModifyBakingResultEvent<'_, '_>,
    ) {
        glue::pipe_kit::models_baked(context, event.models);
    }

    fn register_fluid_models(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterFluidModelsEvent<'_>,
    ) {
        glue::ground_gen::fluid_models(event.models);
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        glue::after::stopped();
        glue::blueprints::stopped();
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = event.stack.item().id(host);
        if id.starts_with("buildrust:")
            && let Some(name) = glue::blueprints::tooltip(&id, event.stack)
        {
            event.lines.push((Text::literal(&name), 0xAA_AAAA));
        }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        match glue::builders::key(host, event.key) {
            true => Flow::Cancel,
            false => Flow::Continue,
        }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        match glue::builders::typed(host, event.c) {
            true => Flow::Cancel,
            false => Flow::Continue,
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        glue::builders::send(host);
    }
}

//! Upscaling with NVIDIA DLSS in place of the game's own, on the player's request. The two `[[native.mixin]]` helpers in
//! `src/mixins/` are compiled into the game's upscale and Vulkan start-up steps and call this crate.
#[cfg(windows)]
mod library;
#[cfg(windows)]
mod ngx;
#[cfg(windows)]
mod upscaler;
#[cfg(windows)]
pub use ngx::{Device, Frame, Image, Shape};
#[cfg(windows)]
pub use upscaler::{EXTENSIONS, Upscaler, active};

use mod_api::Hooks;

#[derive(Default)]
struct Mod;

// shortcut: Windows only, the mod does nothing elsewhere; NVIDIA has a Linux library too, add it once someone can test it.
#[mod_api::horizon_mod]
#[cfg_attr(not(windows), allow(unused_variables))]
impl Hooks for Mod {
    #[cfg(windows)]
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let mut settings = mod_api::SettingSpecBuilder::new("dlss_upscaling");
        settings.toggle("enabled", false);
        for setting in settings.build() {
            if let Err(e) = registrar.register_setting(setting.spec) {
                eprintln!("dlss_upscaling: setting not registered: {e:?}");
            }
        }
    }

    #[cfg(windows)]
    fn client_tick_post(&self, host: &mut dyn mod_api::ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        use mod_api::{ModToast, Text};
        use upscaler::Notice;
        // Every tick (a cached read): settings cannot be read any earlier, client setup included.
        upscaler::set_enabled(host.on("dlss_upscaling") && host.setting_bool("enabled") == Some(true));
        for notice in upscaler::take_notices() {
            let (key, detail) = match notice {
                Notice::Downloading => ("downloading", vec![]),
                Notice::Downloaded => ("downloaded", vec![]),
                Notice::Failed(e) => ("failed", vec![Text::literal(e)]),
            };
            let toast = ModToast::new(Text::translate("dlss_upscaling.name", vec![]))
                .description(Text::translate(format!("dlss_upscaling.notice.{key}"), detail))
                .token("state");
            let _ = host.add_toast(toast);
        }
    }
}

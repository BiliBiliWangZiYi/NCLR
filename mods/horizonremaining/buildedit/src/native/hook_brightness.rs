// For Horizon: see the manifest. The light table never gets darker than 0.6 times this value.
fn buildedit_brightness(value: f32) -> f32 {
    value.max(mod_buildedit::editor::config::light() / 0.6)
}

// For Horizon: see the manifest. Mods that draw over the whole interface ask whether F1 hides it.
fn buildedit_hud_hidden(hidden: bool) -> bool {
    hidden || mod_buildedit::editor::is_open()
}

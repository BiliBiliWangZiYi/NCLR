// `MixinGameModeSwitcherScreen`.
fn gamemode_apply(value: bool) -> bool {
    value || mod_bactromod::gamemode_switcher_allowed()
}

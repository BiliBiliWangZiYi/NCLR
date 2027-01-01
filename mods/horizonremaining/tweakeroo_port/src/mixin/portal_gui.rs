// `MixinScreen.isAllowedInPortal`.
fn tw_portal_gui(value: bool) -> bool {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    value || disabled(dis::PORTAL_GUI_CLOSING)
}

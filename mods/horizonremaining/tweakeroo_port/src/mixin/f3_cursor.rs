// `tweakF3Cursor`: the debug crosshair without the debug overlay.
fn tw_f3_cursor(value: bool) -> bool {
    value || mod_tweakeroo_port::flags::tweak(mod_tweakeroo_port::options::tw::F3_CURSOR)
}

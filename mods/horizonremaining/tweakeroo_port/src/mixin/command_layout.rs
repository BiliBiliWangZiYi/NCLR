// The command block screen's own buttons, moved up to make room (`addExtraFields`).
fn tw_command_layout(value: Vec<(Button, f32, f32, f32)>, cart: bool) -> Vec<(Button, f32, f32, f32)> {
    let mut value = value;
    if cart || !mod_tweakeroo_port::flags::tweak(mod_tweakeroo_port::options::tw::COMMAND_BLOCK_EXTRA_FIELDS) {
        return value;
    }
    for (button, _, y, _) in &mut value {
        match button {
            Button::Mode | Button::Conditional | Button::Auto => *y = 158.0,
            Button::Done | Button::Cancel => *y = 204.0,
            Button::Output => {}
        }
    }
    value
}

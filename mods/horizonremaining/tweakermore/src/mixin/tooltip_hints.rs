fn tm_tooltip_hints(this: &Game<'_>, stack: &ItemStack, value: Vec<(horizon_client::text::Text, u32)>) -> Vec<(horizon_client::text::Text, u32)> {
    let mut value = value;
    crate::game::client_tick::tweakermore_more::tooltip(this, stack, &mut value);
    value
}

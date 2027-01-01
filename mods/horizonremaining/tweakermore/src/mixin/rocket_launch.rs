fn tm_rocket_launch(this: &mut Game<'_>, value: bool) -> bool {
    if value && this.lan_acting.is_none() {
        ::mod_tweakermore::flags::rocket_used();
    }
    value
}

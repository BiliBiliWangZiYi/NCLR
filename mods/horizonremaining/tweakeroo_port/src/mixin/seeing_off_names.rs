// Name tags are collected.
fn tw_seeing_off_names(value: Vec<NameTag>) -> Vec<NameTag> {
    mod_tweakeroo_port::flags::seeing(false);
    value
}

fn skill_commands(commands: &mut Vec<crate::game::kst_types::NativeCommand>) {
    crate::game::kotost_skilltree::register_commands(commands);
}

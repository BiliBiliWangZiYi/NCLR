// `DebugHudMixin`: the roll after the position's "Facing".
fn barrel_roll_debug(d: &mut Displayer) {
    let roll = mod_do_a_barrel_roll::state().player.roll;
    d.fact(Group::Position, "Roll", Fact::default().value(format!("{roll:.1}")));
}

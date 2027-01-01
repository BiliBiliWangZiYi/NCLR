// spectatorTeleportMenuIncludeSpectator: spectators are listed too, in grey italics.
fn tm_spectator_members(value: Vec<Member>) -> Vec<Member> {
    let mut value = value;
    if ::mod_tweakermore::flags::on("spectatorTeleportMenuIncludeSpectator") {
        for member in value.iter_mut().filter(|m| !m.enabled) {
            member.enabled = true;
            member.name = format!("\u{a7}7\u{a7}o{}", member.name);
        }
    }
    value
}

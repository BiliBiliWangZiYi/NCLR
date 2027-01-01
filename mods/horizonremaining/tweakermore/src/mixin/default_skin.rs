// steveAlexOnlyDefaultSkins: `DefaultPlayerSkin.get` as before 1.19.3, by the UUID hash's last bit.
fn tm_default_skin(value: (String, bool), uuid: u128) -> (String, bool) {
    if !mod_tweakermore::flags::on("steveAlexOnlyDefaultSkins") || value.0 != horizon_client::tab_list::default_skin(uuid) {
        return value;
    }
    let half = ((uuid >> 64) as u64) ^ (uuid as u64);
    let slim = ((half >> 32) as u32 ^ half as u32) & 1 == 1;
    (if slim { "entity/player/slim/alex" } else { "entity/player/wide/steve" }.to_owned(), slim)
}

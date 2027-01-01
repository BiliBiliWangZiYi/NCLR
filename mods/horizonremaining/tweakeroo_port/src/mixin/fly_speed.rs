// `MixinAbilities`: the flying speed while `tweakFlySpeed` is on, else the game's own again.
fn tw_fly_speed(game: &mut Game<'_>) {
    let may_fly = game.may_fly();
    if let Some(player) = &mut game.player {
        let own = mod_tweakeroo_port::stash::take::<f32>("fly_speed_own");
        match mod_tweakeroo_port::flags::fly_speed().filter(|_| may_fly) {
            Some(speed) => {
                mod_tweakeroo_port::stash::put("fly_speed_own", own.unwrap_or(player.flying_speed));
                player.flying_speed = speed;
            }
            None => {
                if let Some(own) = own {
                    player.flying_speed = own;
                }
            }
        }
    }
}

fn local_player(game: &Game<'_>) {
    mod_paperdoll::horizon::local_player::on_client_tick_post(game.player_model.as_ref().map(|m| {
        mod_paperdoll::horizon::local_player::LocalPlayerState {
            y_head_rot: m.head_yaw,
            y_head_rot_o: m.previous_head_yaw,
            visually_swimming: m.extra.swim.visually,
            in_water: m.extra.swim.in_water,
            swim_amount: m.extra.swim.amount(1.0),
            auto_spin_attack: m.extra.auto_spin_attack,
            invisible: game.own_invisible(),
        }
    }));
}

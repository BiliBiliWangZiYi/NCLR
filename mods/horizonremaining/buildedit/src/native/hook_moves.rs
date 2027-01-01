// For Horizon: see the manifest.
fn buildedit_moves(value: horizon_client::sprint::Keys) -> horizon_client::sprint::Keys {
    crate::game::remote::buildedit_ingame::moves(value)
}

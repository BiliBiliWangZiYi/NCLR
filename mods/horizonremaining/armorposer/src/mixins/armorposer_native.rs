// For Horizon (a module of `game::network::remote`): what the armor stand screens read from the
// client's entity list that the mod API gives the server only.

use super::Game;

pub(crate) fn tick(game: &mut Game<'_>) {
    let stands = game
        .armor_stands
        .iter()
        .map(|a| {
            let uuid = game.persist.uuids.get(&a.id).map_or(0, |words| {
                words.iter().fold(0u128, |u, w| (u << 32) | u128::from(*w as u32))
            });
            mod_armorposer::client::state::ClientStand {
                id: a.id,
                uuid,
                name: a.custom_name.as_ref().map(|name| name.plain().to_string()),
                position: [f64::from(a.position.x), f64::from(a.position.y), f64::from(a.position.z)],
                yaw: a.yaw,
                small: a.small,
                show_arms: a.show_arms,
                no_base_plate: a.no_base_plate,
                invisible: a.invisible,
                no_gravity: a.no_gravity,
                name_visible: a.name_visible,
                scale: a.scale,
                pose: a.pose,
            }
        })
        .collect();
    mod_armorposer::client::state::set_stands(stands);
}

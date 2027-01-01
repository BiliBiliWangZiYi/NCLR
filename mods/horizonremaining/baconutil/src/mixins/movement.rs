fn freecam_motion(keys: horizon_client::sprint::Keys) -> horizon_client::sprint::Keys {
    if mod_baconutil::capture_motion(keys.direction(), keys.jump, keys.shift, keys.sprint) {
        horizon_client::sprint::Keys {
            sprint_suppressed: true,
            ..Default::default()
        }
    } else {
        keys
    }
}

// vehicleFakeSneaking: `VehicleFakeSneakingHelper.adjustMovement` for the boat the player steers.
fn tm_boat_edge(value: Vec3, this: &Game<'_>, boat: &Boat, controlled: bool, scene: &mut EntityCollisions<'_, SceneCollisions<'_, '_>>) -> Vec3 {
    if !controlled || value.y > 0.0 || !boat.on_ground || !::mod_tweakermore::flags::on("vehicleFakeSneaking") {
        return value;
    }
    let bounds = this.client_boat_bounds(boat);
    let (min, max) = (bounds.min_position(), bounds.max_position());
    // A boat's `maxUpStep` is 0.
    let mut can_fall = |x: f64, z: f64| {
        let below = Aabb::new(Vec3::new(min.x + x + 1.0e-5, min.y - 1.0e-5, min.z + z + 1.0e-5), Vec3::new(max.x + x - 1.0e-5, min.y, max.z + z - 1.0e-5));
        horizon_client::collisions::no_collision_with_context(scene, below, CollisionContext::position(min.y))
    };
    let step = |v: f64| if v.abs() <= 0.05 { 0.0 } else { v - 0.05f64.copysign(v) };
    let (mut x, mut z) = (value.x, value.z);
    while x != 0.0 && can_fall(x, 0.0) {
        x = step(x);
    }
    while z != 0.0 && can_fall(0.0, z) {
        z = step(z);
    }
    while x != 0.0 && z != 0.0 && can_fall(x, z) {
        (x, z) = (step(x), step(z));
    }
    Vec3::new(x, value.y, z)
}

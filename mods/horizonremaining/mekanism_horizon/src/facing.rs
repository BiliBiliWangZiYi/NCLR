//! Which way a Mekanism block faces when placed, as `AttributeStateFacing` sets it: toward the
//! player (four ways for machines, six for energy cubes, `PLAYER_LOCATION`), or the clicked face
//! for lasers, QIO blocks, the sorter, the alarm and glow panels (`SELECTED_FACE`).

use crate::generated::{ALL_FACING, HORIZONTAL_FACING};
use mod_api::{BlockState, Direction, LevelHost, PlacementContext, Registrar, StateForPlacementEvent};

/// The horizontal direction a player looking along `yaw` faces (`Direction.fromYRot`).
pub fn horizontal_from_yaw(yaw: f32) -> &'static str {
    let quarter = ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    ["south", "west", "north", "east"][quarter as usize]
}

pub fn opposite(direction: &'static str) -> &'static str {
    match direction {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        _ => "up",
    }
}

/// The six-way facing toward a player (`AttributeStateFacing.getStateForPlacement`: up or down
/// past a rounded pitch of 65, else four ways).
pub fn six_way(yaw: f32, pitch: f32) -> &'static str {
    let height = pitch.round();
    if height >= 65.0 {
        "up"
    } else if height <= -65.0 {
        "down"
    } else {
        opposite(horizontal_from_yaw(yaw))
    }
}

fn name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// Four-way facing for a placement. The current ABI carries the placer's
/// angles directly and no longer distinguishes a directional source.
pub fn horizontal_for(context: &PlacementContext) -> &'static str {
    opposite(horizontal_from_yaw(context.yaw))
}

pub fn six_way_for(context: &PlacementContext) -> &'static str {
    six_way(context.yaw, context.pitch)
}

struct FaceHorizontal;
#[mod_api::horizon_part]
impl mod_api::BlockPart for FaceHorizontal {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let facing = horizontal_for(&event.context);
        level.state_with_property(event.state, "facing", facing).map(Some)
    }
}

struct FaceAll;
#[mod_api::horizon_part]
impl mod_api::BlockPart for FaceAll {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let facing = six_way_for(&event.context);
        level.state_with_property(event.state, "facing", facing).map(Some)
    }
}

/// Blocks that face the face they were placed against (`FacePlacementType.SELECTED_FACE`).
pub fn faces_selected(id: &str) -> bool {
    matches!(
        id,
        "mekanism:laser"
            | "mekanism:laser_amplifier"
            | "mekanism:laser_tractor_beam"
            | "mekanism:logistical_sorter"
            | "mekanism:qio_dashboard"
            | "mekanism:qio_importer"
            | "mekanism:qio_exporter"
            | "mekanism:qio_redstone_adapter"
            | "mekanism:industrial_alarm"
    ) || id.ends_with("_glow_panel")
}

struct FaceSelected;
#[mod_api::horizon_part]
impl mod_api::BlockPart for FaceSelected {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        level.state_with_property(event.state, "facing", name(event.context.face)).map(Some)
    }
}

pub fn register(r: &mut dyn Registrar) {
    for id in HORIZONTAL_FACING {
        let key = r.block_key(id);
        r.block_part(key, FaceHorizontal);
    }
    for id in ALL_FACING {
        let key = r.block_key(id);
        if faces_selected(id) {
            r.block_part(key, FaceSelected);
        } else {
            r.block_part(key, FaceAll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_maps_like_vanilla() {
        assert_eq!(horizontal_from_yaw(0.0), "south");
        assert_eq!(horizontal_from_yaw(90.0), "west");
        assert_eq!(horizontal_from_yaw(180.0), "north");
        assert_eq!(horizontal_from_yaw(-90.0), "east");
        assert_eq!(horizontal_from_yaw(-135.1), "north");
    }

    #[test]
    fn machines_face_the_placer() {
        // A player looking north places a machine whose front faces south, toward them.
        assert_eq!(opposite(horizontal_from_yaw(180.0)), "south");
        assert_eq!(six_way(0.0, 80.0), "up");
        assert_eq!(six_way(0.0, -80.0), "down");
        // Mekanism turns up or down only past a rounded pitch of 65.
        assert_eq!(six_way(0.0, 64.4), "north");
        assert_eq!(six_way(0.0, 64.6), "up");
        assert_eq!(six_way(0.0, -64.6), "down");
    }

    #[test]
    fn lasers_qio_blocks_and_glow_panels_face_the_clicked_face() {
        for id in ["mekanism:laser", "mekanism:qio_exporter", "mekanism:industrial_alarm", "mekanismadditions:red_glow_panel"] {
            assert!(faces_selected(id), "{id}");
            assert!(ALL_FACING.contains(&id), "{id}");
        }
        assert!(!faces_selected("mekanism:basic_energy_cube"));
        assert!(!faces_selected("mekanism:quantum_entangloporter"));
    }

    #[test]
    fn placers_face_the_player_angles() {
        let mut player = PlacementContext::new(mod_api::BlockPos::new(0, 0, 0), Direction::Up, None);
        player.yaw = 180.0;
        player.pitch = 80.0;
        assert_eq!((horizontal_for(&player), six_way_for(&player)), ("south", "up"));
    }
}

//! Pure data model: coordinates, tiles, region files, shading, waypoints, map selection.
//! Nothing here touches the game API, so it is unit-testable without a game host.

pub mod coords;
pub mod region;
pub mod selection;
pub mod shading;
pub mod slime;
pub mod tile;
pub mod waypoint;

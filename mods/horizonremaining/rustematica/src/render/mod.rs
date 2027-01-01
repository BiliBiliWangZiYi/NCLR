//! Ghost rendering: runtime blockstate parsing, model resolution and helpers.

pub mod baked;
pub mod block_models;
pub mod ghost;
pub mod layers;
pub mod overlays;
pub mod worker;

pub use baked::{ghost_alpha, status_rgb, tint_index_color};
pub use block_models::{
    candidate_models_for_block, heuristic_models_for_block, model_transform, BlockModelResolver,
    ModelPart, ResolvedPart, ResolvedRenderState,
};
pub use ghost::{
    box_lines, build_cube_quads, collect_placement_blocks, filter_by_layer, is_in_view,
    is_unplaced_ghost, matches_render_style, origin_marker_lines, region_outline_lines,
    unplaced_block_outline_lines, GhostBlockData, GhostRendererState, ModelStateCache,
};
pub use layers::*;
pub use overlays::*;
pub use worker::{
    collect_snapshot, prepare_ghost_blocks, worker_compare, WorkerState, WorldSnapshot,
};

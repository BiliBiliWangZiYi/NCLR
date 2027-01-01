//! Every number and default the function list leaves open, in one place. `known` ones are
//! documented; all others are our choice and free to change.

/// Editor camera: blocks a second at 100 %.
pub const FLY_SPEED: f64 = 10.9;
pub const FLY_FAST: f64 = 4.0;
/// Degrees per pixel of mouse travel, at the game's sensitivity of 50 %.
pub const TURN: f64 = 0.15;
/// Points a click of the left button may slip, and milliseconds it may take.
pub const CLICK: f32 = 4.0;
pub const CLICK_MS: u128 = 400;
/// A press of the button that looks around turns nothing before the mouse went so many pixels.
pub const TURN_SLACK: f64 = 3.0;
/// One line of the wheel: the share of the way to the block under the mouse, and blocks at least.
pub const ZOOM: f64 = 0.12;
pub const ZOOM_LEAST: f64 = 0.6;
/// While it goes round a point the camera comes no nearer to it.
pub const ZOOM_NEAR: f64 = 2.0;
/// How far away the ground counts at most, and what the sky counts as.
pub const ZOOM_FAR: f64 = 256.0;
pub const ZOOM_SKY: f64 = 48.0;
/// Seconds a zoom takes to come within a third of its end.
pub const ZOOM_EASE: f64 = 0.06;
/// One line of the wheel while flying, and percent the wheel sets.
pub const SPEED_STEP: f64 = 1.08;
pub const SPEEDS: [f64; 2] = [5.0, 5000.0];
/// Milliseconds without a turn after which the wheel starts anew: until then it goes on doing
/// what it began, also when a trackpad rolls on.
pub const WHEEL_REST: u128 = 250;
/// How far the mouse picks blocks in the editor (known: tools work up to 128 chunks away).
pub const EDITOR_REACH: f64 = 2048.0;
/// Distance over which a drag past every block follows the plane of the press.
pub const PLANE_REACH: f64 = 512.0;
/// Known: 100 000 blocks for magic select and extrude, 128 for the builder's.
pub const CONNECTED_LIMIT: usize = 100_000;
pub const BUILDER_CONNECTED_LIMIT: usize = 128;
/// Time a tick may spend on writing blocks before the rest waits for the next one.
pub const WRITE_MS_PER_TICK: f32 = 25.0;
/// Edits of at least so many chunk columns are written down first, so that they can be finished or
/// taken back if the game ends in the middle.
pub const JOURNAL_COLUMNS: usize = 64;
/// An edit that needs no more than this is finished as the world closes. A longer one too if that
/// is the shorter way, else it is taken back.
pub const FINISH_MS: f32 = 1500.0;
/// History kept in memory before the oldest entries go.
pub const HISTORY_BYTES: usize = 512 << 20;
/// Bulldozer: time held before it breaks fast, and blocks a tick then.
pub const BULLDOZER_WARM_UP_TICKS: u32 = 10;
pub const BULLDOZER_PER_TICK: u32 = 1;
/// Box select in the air with nothing behind it: blocks in front of the eye.
pub const SKY_CORNER: f64 = 10.0;
/// Angel placement: blocks in front of the eye.
pub const ANGEL_DISTANCE: f64 = 4.0;
/// Blocks to each side.
pub const SYMMETRY_RANGE: i32 = 128;
/// The windows are laid out for a screen this high and grow with larger ones.
pub const UI_HEIGHT: f32 = 900.0;

// Package A: the editor's shell.
/// Seconds of build-up at full momentum, and the momentum that feels like the game's own flight.
pub const FLY_MOMENTUM: f64 = 0.6;
pub const VANILLA_MOMENTUM: f64 = 0.35;
/// Known: the slider ends at 999 %, the buttons go on.
pub const FLY_SLIDER: f64 = 999.0;
/// Pixels of a drag that change a brush radius by one.
pub const RADIUS_DRAG: f64 = 12.0;
/// Known: 16 recently used blocks in the palette.
pub const RECENT: usize = 16;
/// Blocks a drop on the world may flood.
pub const FLOOD_LIMIT: usize = 100_000;
/// The docks at first, in points: the sides' width, the tools above their options, the active
/// block above the lists.
pub const DOCK_WIDTH: f32 = 292.0;
pub const OPTIONS_WIDTH: f32 = 276.0;
/// Icons of blocks in windows, points.
pub const SLOT: f32 = 34.0;
/// How far a dropped block floods from where it fell.
pub const FLOOD_REACH: i32 = 128;
/// "Show biomes": blocks to each side of the camera, and seconds until the ground is looked at again.
pub const BIOMES_AROUND: i32 = 112;
pub const BIOMES_AFRESH: f32 = 3.0;
/// Seconds the tool lags behind at full smoothing.
pub const SMOOTHING: f64 = 0.4;
// ---- B: world and placement
/// Blocks not placed yet.
/// The largest selection, in sections of 16x16x16: about a thousand million blocks.
pub const SELECTED_SECTIONS: u64 = 1 << 18;
/// Copies of what is held at once, and blocks of them all.
pub const COPIES: usize = 10_000;
/// So many of them are shown while they are held.
pub const COPIES_SHOWN: usize = 256;
/// The widest gap magic select jumps over, and the seconds it looks for more.
pub const MAGIC_RANGE: i32 = 32;
pub const MAGIC_SECONDS: f32 = 3.0;
pub const COPIED_BLOCKS: u64 = 16_000_000;
pub const GHOST_OPACITY: f32 = 0.72;
/// Faces of a ghost at most; a clip with more shows only its outline.
pub const GHOST_COLUMNS: usize = 4096;
/// Threads that make ghosts.
pub const GHOST_THREADS: usize = 3;

// ---- C: terrain tools and masks
pub mod terrain {
    /// Voronoi edges: how fast the noise rises from a border to 1.
    pub const EDGE_GAIN: f32 = 2.5;
    pub const SPLATTER_BEND: f64 = 0.35;
    /// The end of the sliders; Ctrl+click goes beyond.
    pub const SCALE_MAX: f32 = 128.0;
    pub const RADIUS_MAX: i32 = 64;
    /// Blocks of the box round a brush at most, of that round all it reads, and sections of 16x16x16
    /// one stroke may change: more takes gigabytes.
    pub const BRUSH_BLOCKS: f64 = 1e8;
    pub const READ_BLOCKS: f64 = 3e8;
    /// Ground moves no further up or down: worlds end at 2032.
    pub const ENDS: i32 = 2048;
    pub const STROKE_SECTIONS: usize = 40_000;
    /// Radius * radius * height of the largest brush shown block by block.
    pub const PREVIEWED: f64 = 4.5e6;
    /// Blocks of the box round the largest brush whose result is shown before a click.
    pub const TRIED: f64 = 60_000.0;
    /// How high the world counts for that; brushes may be higher.
    pub const HIGH: i32 = 384;
    /// The widest blur, in blocks to each side, and how far up and down ground is looked for.
    pub const BLUR_REACH: usize = 64;
    pub const GROUND_REACH: i32 = 4096;
    /// Blocks a click takes hold of or changes at most.
    pub const CLICK_BLOCKS: usize = 4_000_000;
    pub const RADIUS: i32 = 5;
    /// Threads a brush may use at most.
    pub const THREADS: usize = 6;
    /// Round brushes touch the ground this often within one radius of a stroke.
    pub const TOUCHES_PER_RADIUS: i32 = 8;
    /// A jump of the mouse over more blocks than this is not drawn through the air between.
    pub const GAP: i32 = 48;
    /// The client has an edit's blocks this long after the server is done.
    pub const SETTLE_MS: u64 = 120;
    /// A brush over the world.
    pub const BRUSH: [u8; 4] = [61, 127, 217, 46];
    /// While its result is shown under it.
    pub const BRUSH_FAINT: [u8; 4] = [61, 127, 217, 12];
    /// Faces of blocks a tool takes away, and of cells whose biome changes.
    pub const GONE: [u8; 4] = [255, 70, 60, 90];
    /// Blocks round the mouse that the biome painter shows in their new colours.
    pub const BIOME_TRY: i32 = 16;
    pub const PAINTED: [u8; 4] = [90, 230, 120, 80];
    /// How far new ground looks for a block to copy.
    pub const MATERIAL_REACH: i32 = 6;
    /// The largest standard deviation of blurring tools, and the border "Fix edges" fades over.
    pub const BLUR_MAX: f32 = 5.0;
    pub const EDGE_BLOCKS: f32 = 3.0;
    /// Elevation and slope move this many top layers and plants this high with the ground.
    pub const SKIN: i32 = 4;
    pub const PLANTS: i32 = 2;
    pub const ELEVATION_RADIUS: i32 = 10;
    pub const ELEVATION_LIMIT: i32 = 24;
    pub const ELEVATION_RATE: f32 = 8.0;
    pub const ELEVATION_AMOUNT: f32 = 4.0;
    pub const ELEVATION_SMOOTHING: f32 = 0.2;
    pub const SMOOTHINGS_PER_SECOND: f32 = 12.0;
    /// Sculpt: blocks pushed out are strength * (a + radius * b), at most c of the radius.
    pub const SCULPT_PUSH: [f32; 3] = [0.5, 0.1, 0.8];
    /// Slope: length of the drawn grid's cells, and the share of the brush that is not faded at sharpness 0.
    pub const SLOPE_GRID: i32 = 4;
    /// Places the noise painter looks at to know how its noise is spread.
    pub const NOISE_SAMPLES: usize = 4096;
    /// Weld and melt: how blurred, and where the border is. 0.5 leaves flat ground alone.
    pub const WELD_STRENGTH: f32 = 2.0;
    pub const WELD_THRESHOLD: f32 = 0.5;
    /// Rock: how rough the noise is in rock radii, and the share of a rock near which it melds.
    pub const ROCK_NOISE_SCALE: f32 = 0.7;
    pub const ROCK_MELD_NEAR: f32 = 0.08;
    /// Shatter: blocks between cracks, and their width.
    pub const SHATTER: [f32; 2] = [10.0, 1.5];
    pub const DISTORT: [f32; 2] = [8.0, 3.0];
    pub const ROUGHEN_RATIO: f32 = 0.3;
    /// Hover previews of floodfill and extrude count at most this many blocks.
    pub const PREVIEW_LIMIT: usize = 20_000;
    /// Biome cells round the mouse that "Visualize biome" looks at.
    pub const BIOME_VIEW: i32 = 14;
    /// The gradient painter's longest gradient.
    pub const GRADIENT_MAX: f32 = 128.0;
    /// Fluid ball: blocks a flow may reach for each step of quality.
    pub const FLUID_QUALITY: i32 = 3;
    pub const FLUID_BLOCKS: usize = 20_000;
    /// Slopes for the angle mask: solid blocks are counted this far round a block.
    pub const NORMAL_REACH: i32 = 2;
}
/// Blocks of work a held clip is turned with at once; more goes to a thread.
pub const SMALL_CLIP: f64 = 150_000.0;
/// Magic select looks at chunks so far from the click.
pub const MAGIC_REACH: i32 = 512;
/// Distance of the lasso's rays on a plane one block ahead (about a screen point and a half).
pub const LASSO_STEP: f64 = 0.0015;

// ---- E: normal play
pub mod ingame {
    /// Infinite reach without a limit ends here.
    pub const REACH: f64 = 1024.0;
    /// Invisible blocks are looked for so far round the eye.
    pub const INVISIBLE_REACH: i32 = 16;
    /// The orbit camera turns round what is no farther than this.
    pub const ORBIT_REACH: f64 = 256.0;
    /// Seconds the axis stays while the wheel goes on turning.
    pub const AXIS_HOLD: f32 = 0.7;
    /// Copies of a stack drawn with blocks; more only as an outline.
    pub const STACK_GHOSTS: usize = 256;
    /// Blocks of a smear worked out at once for its preview; more shows only its outline.
    pub const SMEAR_PREVIEW: u64 = 60_000;
    /// Blocks a second at 100 %, as the game flies; sprinting doubles it.
    pub const FLY_SPEED: f64 = 10.9;
}
// ---- D: building tools
/// How far "Extend to ground" looks down.
pub const GROUND_REACH: i32 = 384;
pub mod build {
    /// The end of the sliders for sizes; typing goes beyond.
    pub const SIZE_MAX: f64 = 128.0;
    pub const RADIUS_MAX: f32 = 16.0;
    /// Stamps in one go.
    pub const STAMPS: usize = 4096;
    /// How far a stamp's columns fall or rise to the ground.
    pub const FALL: i32 = 32;
    /// Blocks of a surface between points at most.
    pub const SURFACE_BLOCKS: f64 = 1e7;
    /// Blocks of a path at most, and cells looked at for it.
    pub const PATH_BLOCKS: f64 = 1.5e8;
    pub const PATH_WORK: f64 = 5e9;
    /// Blocks of all copies "Modify" makes, of all stamps of a stroke and of a text at most.
    pub const COPIED: f64 = 1e8;
    pub const STAMPED: f64 = 5e7;
    pub const TEXT_BLOCKS: f64 = 5e6;
    /// Places of a shape's box at most (640 blocks each way).
    pub const CELLS_MAX: f64 = 2.7e8;
}
/// Lua scripts.
pub mod script {
    use std::time::Duration;
    /// A script takes so much longer than a built-in brush: its largest brush is smaller.
    pub const EFFORT: f64 = 12.0;
    /// For one block; a script that runs once; one step of a stroke on one thread.
    pub const ONE: Duration = Duration::from_secs(2);
    pub const ONCE: Duration = Duration::from_secs(20);
    pub const STEP: Duration = Duration::from_secs(20);
    /// Steps of the interpreter between two looks at clock and memory.
    pub const SLICE: i32 = 4096;
    /// Bytes a script may hold, on each thread; and the longest text it can make in one go.
    pub const MEMORY: usize = 96 << 20;
    pub const TEXT: usize = 1 << 20;
    /// Blocks one run may set.
    pub const BLOCKS: usize = 4_000_000;
    // ---- custom tools
    /// Reading a tool's file; a run (its preview too).
    pub const LOAD: Duration = Duration::from_millis(500);
    pub const RUN: Duration = Duration::from_secs(20);
    /// Blocks `paint` may set in one call, and all calls for one piece of a step.
    pub const BLOCKS_EACH: usize = 10_000;
    pub const BLOCKS_PART: usize = 1_000_000;
    /// Sections of 16 x 16 x 16 a run may write in, and blocks one `fill...` may look at.
    pub const SECTIONS: usize = 4096;
    pub const FILL: i64 = 8_000_000;
    /// How far from its points or its brush a tool reads and writes, unless it asks for more.
    pub const REACH: i32 = 32;
    pub const REACH_MOST: i32 = 256;
    /// The longest file read, and the largest icon in pixels.
    pub const FILE: u64 = 1 << 20;
    pub const ICON: u32 = 256;
    /// Lines of `print` kept.
    pub const LINES: usize = 100;
}

/// Annotations.
pub mod note {
    /// How far fluids are looked for, in blocks.
    pub const REACH: f64 = 256.0;
    /// Between two points of a line drawn by hand, and how many it has at most.
    pub const SPACING: f64 = 0.08;
    pub const POINTS: usize = 20_000;
    /// Blocks an area is looked for in.
    pub const AREA: u64 = 8_000_000;
    /// A picture's file and its pixels.
    pub const BYTES: u64 = 24 << 20;
    /// Requests waiting for their answer; the game allows 8.
    pub const AT_ONCE: usize = 6;
    pub const PIXELS: usize = 4096 * 4096;
}

// ---- F: operations, files, entities
/// Autoshade: directions looked into from each block, and how far.
pub const SHADE_RAYS: usize = 48;
pub const SHADE_REACH: f64 = 12.0;
/// How far a shadow falls.
pub const SHADOW_REACH: f64 = 256.0;
/// Light that reaches what the sun does not.
pub const SHADE_AMBIENT: f32 = 0.35;
/// Blocks per unit of lightness in a colour field, L from 0 to 100.
pub const FIELD_SCALE: f32 = 0.5;
pub mod entities {
    /// How far display entities, and markers and interactions, can be taken.
    pub const REACH: [f64; 2] = [8.0, 24.0];
    /// The same in the editor, whose camera stands further off.
    pub const EDITOR_REACH: [f64; 2] = [64.0, 64.0];
    /// Blocks a drag or a nudge goes by, and degrees a ring does.
    pub const STEP: f64 = 0.0625;
    pub const TURN: f64 = 5.0;
    /// A node's size for each block of distance.
    pub const NODE: f64 = 0.014;
    /// A change that rests so long becomes a step of the history.
    pub const REST_MS: u64 = 300;
}

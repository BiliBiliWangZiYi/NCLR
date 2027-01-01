//! Pictures for tools and buttons: own drawings on a field of 24 x 24, in one colour (the
//! mouse in two). An outline is what is there, a filled part is what the tool changes.
//!
//! A picture is layers, each `kind:path` with `|` between. Kinds: `l` a light line, `a` an accent
//! line, `f` filled with the accent, `w` filled light, `k` a light outline that hides what is under
//! it. After the kind may follow the line's width (1.7 without), `~` for dashes, `%60` for how solid
//! it is. A path is SVG's, and `O cx cy rx ry` an ellipse, `R x y w h [r]` a rectangle.
//!
//! Each picture is worked out once per size, pixel by pixel, into one texture: that keeps the edges
//! as soft as a browser's at every scale.
use crate::script::icon::Line;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, vec2};
use std::collections::HashMap;
use std::sync::Mutex;

const ICONS: &[(&str, &str)] = &[
    ("box_select", "l:M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4|l:R8.500 8.500 7 7"),
    ("magic_select", "l:M4 20l9.500-9.500M17 3v6M14 6h6M19.500 12v4M17.500 14h4M9.500 3v4M7.500 5h4"),
    ("freehand_select", "l~:M5 14c-2-5 2-10 8-9s8 6 6 10-10 6-14-1z|l:O12 12 2.500 2.500"),
    ("lasso_select", "l:M9.900 14.800c.700.100 1.400.200 2.100.200 5 0 8.500-2.300 8.500-5.300S17 4.500 12 4.500 3.500 6.700 3.500 9.700c0 1.700 1.100 3.200 3 4.100|l:O8 15.500 2 2|l:M7 17.300c-.500 1.700-1.500 2.700-3 3.200"),
    ("ruler", "l:M3 15.500L15.500 3 21 8.500 8.500 21zM7 11.500l2 2M10 8.500l3 3M13 5.500l2 2"),
    ("annotation", "l:M4 5h16v11h-9l-4 4v-4H4zM8 9h8M8 12h5"),
    ("painter", "l:R4 3.500 13 5.500 1|l:M17 6.200h3.500v5.300H11V15|l:R9.500 15 3 6 .800"),
    ("noise_painter", "l:R3.500 3.500 17 17 1.500|l:O8 8 .700 .700O13.500 7.500 .500 .500O16.500 11.500 .700 .700O9 13 .500 .500O7.500 16.700 .600 .600O13 15.700 .800 .800O12 11 .400 .400O17 16.800 .400 .400"),
    ("gradient_painter", "l:R3.500 3.500 17 17 1.500|l:M6.300 3.500v17M9.700 3.500v17M14.300 3.500v17"),
    ("biome_painter", "l:M12 2.500l4.700 6.200h-2.300l4.200 6h-13.200l4.200-6H7.300zM12 14.700v6M6.500 20.700h11"),
    ("script_brush", "l:M8 7l-5 5 5 5M16 7l5 5-5 5M13.500 5l-3 14"),
    ("shape", "l:O9 9 5.500 5.500|k:R10.500 10.500 10 10"),
    ("path", "l:M6.500 16.500C8 9 16 15 17.500 7.500|l:O5.700 18.500 2.200 2.200|l:O18.300 5.500 2.200 2.200"),
    ("modelling", "l:M5 7c4 2 9-2 14-1M19 6c1 4-1 8 0 11M19 17c-5-1-10 2-14 1M5 18c1-4-1-7 0-11|k:M3.300 5.300h3.400v3.400H3.300zM17.300 4.300h3.400v3.400h-3.400zM17.300 15.300h3.400v3.400h-3.400zM3.300 16.300h3.400v3.400H3.300z"),
    ("text", "l1.900:M5.500 19.500L12 4l6.500 15.500M8 14h8"),
    ("stamp", "l:M9.500 3.500h5l-1 8.500h-3zM5 12h14v4.500H5zM5 20.500h14"),
    ("freehand_draw", "l:M14 4l6 6-8 8-6 0 0-6zM3 21.500c4-2 7 1 11-1"),
    ("modify", "l:M12 3v18M3 12h18M9.500 5.500L12 3l2.500 2.500M9.500 18.500L12 21l2.500-2.500M5.500 9.500L3 12l2.500 2.500M18.500 9.500L21 12l-2.500 2.500"),
    ("sculpt_draw", "l:M2.500 19.500h4c3 0 2.500-7 5.500-7s2.500 7 5.500 7h4M12 9V3M9.500 5.500L12 3l2.500 2.500"),
    ("rock", "l:M3.500 18.500L6 9.500 12.500 4.500 19 9.500l1.500 9zM6 9.500l6 2.500 7-2.500M12 12l-1.500 6.500"),
    ("weld", "l:M3 5h5.500v14H3zM15.500 5H21v14h-5.500zM8.500 8.500c2 2 5 2 7 0M8.500 15.500c2-2 5-2 7 0"),
    ("melt", "l:M4 4h16v7.500a2 2 0 0 1-4 0 2 2 0 0 0-4 0v6a2 2 0 0 1-4 0v-4.500a2 2 0 0 0-4 0z"),
    ("floodfill", "l:M4 11l7-7 7 7-7 7zM4 11h14M20.300 14.500c1.200 1.700 1.800 2.600 1.800 3.500a1.800 1.800 0 0 1-3.600 0c0-.900.600-1.800 1.800-3.500z"),
    ("fluid_ball", "l:O12 12 9 9|l:M12 6.500c2.700 3.500 4 5.500 4 7.300a4 4 0 0 1-8 0c0-1.800 1.300-3.800 4-7.300z"),
    ("elevation", "l:M2.500 19.500l6.500-10 3.500 5 2-3 5.500 8zM18.500 9.500v-6M16 6l2.500-2.500L21 6"),
    ("slope", "l:M4 19.500V5.500l16 14z"),
    ("smooth", "l:M3 8.500l3-4 3 4 3-4 3 4 3-4 3 4M3 17.500c3-3 6-3 9 0s6 3 9 0"),
    ("roughen", "l:M3 7c3-3 6-3 9 0s6 3 9 0M3 19l3-5 3 4 3-6 3 5 3-4 3 6"),
    ("distort", "l:M5 4c3 5-3 11 0 16M12 4c3 5-3 11 0 16M19 4c3 5-3 11 0 16M5 4h14M5 20h14"),
    ("shatter", "l:M4 4h16v16H4zM12 4l-2 6 4 3-3 7M10 10l-6 2M14 13l6-3"),
    ("extrude", "l:M4 14h16v6.500H4zM12 14V3.500M8.500 7L12 3.500 15.500 7"),
    ("blend", "l:O9 12 6 6|l:O15 12 6 6"),
    ("solid_sphere", "l1.2:O12 12 9.300 9.300|l1.2%60:M2.700 12c0 4.800 18.600 4.800 18.600 0"),
    ("solid_cuboid", "l1.2:M12 2.500l8.500 4.700v9.600L12 21.500l-8.500-4.700V7.200zM3.500 7.200L12 12l8.500-4.800M12 12v9.500"),
    ("solid_octahedron", "l1.2:M12 2l9 9.500L12 22 3 11.500zM3 11.500l6.500 3 11.500-3M12 2L9.500 14.500 12 22"),
    ("solid_supersphere", "l1.2:M12 2.700c2.700 0 7.600 2.700 8.200 4.600.600 1.900.600 7.500 0 9.400-.600 1.900-5.500 4.600-8.200 4.600s-7.600-2.700-8.200-4.600c-.600-1.900-.600-7.500 0-9.400C4.400 5.400 9.300 2.700 12 2.700z|l1.2%60:M4 8.300c1.700 2 5.600 3.700 8 3.700s6.300-1.700 8-3.700M12 12v9"),
    ("solid_cylinder", "l1.2:O12 5.500 7.500 3|l1.2:M4.500 5.500v13c0 4 15 4 15 0v-13"),
    ("solid_tube", "l1.2:O12 5.500 7.500 3|l1.2:O12 5.500 4 1.500|l1.2:M4.500 5.500v13c0 4 15 4 15 0v-13"),
    ("solid_cone", "l1.2:M12 2.500L4.500 18c0 4.300 15 4.300 15 0z|l1.2%60:M4.500 18c0-4 15-4 15 0"),
    ("solid_pyramid", "l1.2:M12 3L3 16.500l8 5 10-5.500zM12 3l-1 18.500"),
    ("solid_torus", "l1.2:O12 12 9.500 6.300|l1.2:M6.800 11c2 3.300 8.400 3.300 10.400 0M8.200 12.300c1.700-2 5.900-2 7.600 0"),
    ("solid_dodecahedron", "l1.2:M12.00 2.40L17.64 4.23L21.13 9.03L21.13 14.97L17.64 19.77L12.00 21.60L6.36 19.77L2.87 14.97L2.87 9.03L6.36 4.23zM12.00 6.40L17.33 10.27L15.29 16.53L8.71 16.53L6.67 10.27zM12.00 6.40L12.00 2.40M17.33 10.27L21.13 9.03M15.29 16.53L17.64 19.77M8.71 16.53L6.36 19.77M6.67 10.27L2.87 9.03"),
    ("solid_icosahedron", "l1.2:M12.00 2.40L20.31 7.20L20.31 16.80L12.00 21.60L3.69 16.80L3.69 7.20zM12.00 6.60L16.68 14.70L7.32 14.70zM12.00 6.60L3.69 7.20M12.00 6.60L12.00 2.40M12.00 6.60L20.31 7.20M16.68 14.70L20.31 7.20M16.68 14.70L20.31 16.80M16.68 14.70L12.00 21.60M7.32 14.70L12.00 21.60M7.32 14.70L3.69 16.80M7.32 14.70L3.69 7.20"),
    ("solid_supercylinder", "l1.2:M6.500 3.300c3-.800 8-.800 11 0 2.600.800 2.600 3.600 0 4.400-3 .800-8 .800-11 0-2.600-.800-2.600-3.600 0-4.400z|l1.2:M4.500 5.500V18c0 1.200.700 1.900 2 2.300 3 .900 8 .900 11 0 1.300-.400 2-1.100 2-2.300V5.500"),
    ("solid_capsule", "l1.2:R6.500 2.500 11 19 5.500|l1.2%60:M6.500 8c0 2.800 11 2.800 11 0M6.500 15c0 2.800 11 2.800 11 0"),
    ("solid_disk", "l1.2:O12 11 9.500 4.500|l1.2:M2.500 11v2c0 6 19 6 19 0v-2"),
    ("solid_plane", "l1.2:M12 5.500l9.500 5.500v2L12 18.500 2.500 13v-2zM2.500 11l9.500 5.500 9.500-5.500M12 16.500v2"),
    ("solid_polygon", "l1.2:M7 6.500h10l4.500 4.500v2L17 17.500H7L2.500 13v-2zM2.500 11L7 15.500h10l4.500-4.500M7 15.500v2M17 15.500v2"),
    ("solid_superellipse", "l1.2:M6 6.500c3-1 9-1 12 0 4.700 1.600 4.700 7.400 0 9-3 1-9 1-12 0-4.700-1.600-4.700-7.400 0-9z|l1.2:M2.500 11v2c.200 2 1.400 3.700 3.500 4.500 3 1 9 1 12 0 2.100-.800 3.300-2.500 3.500-4.500v-2"),
    ("solid_spiral", "l1.4:M12 12c0-1.500 2.700-1.500 2.700.700 0 3.100-5.700 3.100-5.700-.700 0-5 9-5 9 .700 0 6.600-12.300 6.600-12.300-.700 0-8.500 15.600-8.500 15.600.700"),
    ("shape_sphere", "l:O12 12 8 8|l:M4 12c4 3.5 12 3.5 16 0"),
    ("shape_cube", "l:M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"),
    ("shape_cylinder", "l:O12 6 7 3|l:M5 6v12c0 4 14 4 14 0V6"),
    ("shape_cone", "l:M12 3l8 15c-4 4-12 4-16 0z"),
    ("shape_disc", "l:O12 12 9 4"),
    ("shape_cuboid", "l:M12 6.5l8.5 3.500v5L12 18.500 3.500 15v-5zM3.500 10l8.500 3.500 8.500-3.500M12 13.500v5"),
    ("shape_capsule", "l:R7 3 10 18 5M7 8c0 3.500 10 3.500 10 0"),
    ("shape_octahedron", "l:M12 3l8 9-8 9-8-9zM4 12c3 3 13 3 16 0"),
    ("shape_bicone", "l:M12 2.500l7 9.500-7 9.500L5 12zM5 12c0 3.200 14 3.200 14 0"),
    ("ramp_middle", "l:O12 12 9 9|l%60:O12 12 5.6 5.6|f:O12 12 2.4 2.4"),
    ("help", "l:O12 12 9.500 9.500|l:M9 9.800c0-4.300 6-4.300 6-.6 0 2.500-3 2.500-3 5|f:O12 17.300 1.300 1.300"),
    ("meet_flat", "f:M4 4h5.300v16H4z|f%60:M9.300 4h5.300v16H9.300z|f%30:M14.600 4h5.400v16h-5.400z"),
    ("meet_mixed", "f:M4 4h4v4H4zM4 8h4v4H4zM4 12h4v4H4zM4 16h4v4H4zM8 8h4v4H8zM8 16h4v4H8zM12 4h4v4h-4zM16 12h4v4h-4z|l%50:R4 4 16 16"),
    ("meet_soft", "f:M4 4h6v16H4z|f:M10 8h4v4h-4zM10 16h4v4h-4zM14 4h3v4h-3z|l%50:R4 4 16 16"),
    ("cover_whole", "f%45:R3 4 18 16|l:R3 4 18 16|l:M3 9.300h18M3 14.600h18M9 4v5.300M15 9.300v5.300M9 14.600v5.400"),
    ("cover_brush", "l%60:R3 4 18 16|f:O12 12 4.500 4.500"),
    ("cover_box", "l~:R3 4 18 16|f:R7 8 10 8"),
    ("ramp_side", "f:M4 4h3v16H4z|f%60:M10.500 4h3v16h-3z|f%30:M17 4h3v16h-3z"),
    ("ramp_height", "f:M4 17h16v3H4z|f%60:M4 11.500h16v3H4z|f%30:M4 6h16v3H4z"),
    ("ramp_stroke", "a2.4:M3 18C5 9 10 9 12 12|l%60:M12 12c2 3 6 3 8-6|f:O3.500 18 2 2"),
    ("ramp_points", "l~:M6 17L18 7|f:O5 18 2.600 2.600|k:O19 6 2.600 2.600"),
    ("ramp_round", "f:O12 12 2.600 2.600|l~:O12 12 9 9|l:M12 12h9"),
    ("way_chance", "f:R4 4 4 4R14 3 4 4R9 10 4 4R17 11 4 4R3 16 4 4R13 17 4 4"),
    ("way_patches", "f:M4 4h9v4H9v4H4zM15 11h5v9h-9v-5h4z"),
    ("mask_surface", "f:M3 3h18v18H3zM7.5 7.5v9h9v-9z"),
    ("mask_top", "l:M4 8.5h16V20H4z|f:M3.2 3.500h17.600v5H3.200z"),
    ("mask_under", "l:M4 4h16v11.5H4z|f:M3.200 15.500h17.600v5H3.200z"),
    ("mask_wall", "l:M8.500 4h7v16h-7z|f:M3.500 3.200h5v17.600h-5zM15.500 3.200h5v17.600h-5z"),
    ("mask_edge", "l:M5.500 5.500h13v13h-13z|f:R3 3 5.500 5.500R15.500 3 5.500 5.500R3 15.500 5.500 5.500R15.500 15.500 5.500 5.500"),
    ("mask_nook", "l2.4:M5 3.500V19h15.500|f:R7.500 9.500 7 7"),
    ("mask_air", "l~:M4.500 4.500h15v15h-15z"),
    ("mask_ground", "l2.4:M3 19.500h18|l~:M7 6h10v10H7z"),
    ("mask_solid", "f:R4.500 4.500 15 15"),
    ("mask_touch", "l:M3 6.500h8.500v11H3z|f:R12.500 5.600 8.800 12.800"),
    ("mask_near", "l~:O12 12 9 9|f:O12 12 3.500 3.500"),
    ("mask_away", "l:O12 12 8.500 8.500M6 6l12 12"),
    ("mask_above", "l:M3.500 20h17|f:M12 3l6 6.500h-3.800V16.500h-4.400V9.500H6z"),
    ("mask_below", "l:M3.500 4h17|f:M12 21l6-6.500h-3.800V7.500h-4.400v7H6z"),
    ("mask_sky", "f:O12 12 4.300 4.300|l:M12 2.500v3M12 18.500v3M2.500 12h3M18.500 12h3M5.300 5.300l2 2M16.700 16.700l2 2M18.700 5.300l-2 2M7.300 16.700l-2 2"),
    ("mask_cover", "l2.6:M3 5h18|f:R7.500 11 9 9"),
    ("mask_inside", "l~:M3.500 3.500h17v17h-17z|f:R8 8 8 8"),
    ("mask_outside", "l~:M8.500 8.500h7v7h-7z|f:M3 3h18v18H3zM6 6v12h12V6z"),
    ("mask_flat", "f:M3 13h18v5H3z"),
    ("mask_steep", "f:M4 19.500h16.500V4z"),
    ("pipette", "l:M12.500 7.500l4 4M14.500 9.500L8 16l-4 4M12.500 7.500L5.500 14.500 4 20l5.500-1.500 7-7|f:M14 6l2.600-2.600a2.400 2.400 0 0 1 4 4L18 10z"),
    ("clentaminator", "l:M3 9h7l3 3-3 3H3zM5 15v5|f:O17 12 1.5 1.5O20.5 7.5 1.3 1.3O20.5 16.5 1.3 1.3"),
    ("display_entity", "l:R3.500 3.500 17 17 1.500|l:M12 7l5 5-5 5-5-5z"),
    ("custom", "l:M9 3.5h6v4h5v5.5h-3.5v3H20v4.5H4V7.5h5z|f:O12 14 2.6 2.6"),
    ("undo", "l1.9:M8.5 4.5L4 9l4.5 4.5M4 9h10a5.5 5.5 0 0 1 0 11H9"),
    ("redo", "l1.9:M15.5 4.5L20 9l-4.5 4.5M20 9H10a5.5 5.5 0 0 0 0 11h5"),
    ("reset", "l2.2:M4 4.5V10h5.500M4.500 10a8 8 0 1 1-.300 4.500"),
    ("add", "l2:M12 5v14M5 12h14"),
    ("remove", "l2:M5 12h14"),
    ("close", "l2:M6 6l12 12M18 6L6 18"),
    ("delete", "l:M4.5 6.5h15M9.5 6.5v-3h5v3M6.5 6.5l1 14h9l1-14M10.5 10.5v6M13.5 10.5v6"),
    ("right", "l2.8:M9 5l7 7-7 7"),
    ("down", "l2.8:M5 9l7 7 7-7"),
    ("up", "l2.8:M5 15l7-7 7 7"),
    ("info", "l:O12 12 8.5 8.5|a2.2:M12 11.2v5|f:O12 7.8 1.4 1.4"),
    ("check", "l2.8:M5 12.5l5 5L19.5 7"),
    ("back", "l2:M11 5l-7 7 7 7M4 12h16"),
    ("grip", "w:O9 6 1.4 1.4O15 6 1.4 1.4O9 12 1.4 1.4O15 12 1.4 1.4O9 18 1.4 1.4O15 18 1.4 1.4"),
    ("folder", "l:M3 6h6l2 2.5h10V19H3z"),
    ("refresh", "l1.9:M19.5 12a7.5 7.5 0 1 1-2.5-5.6M20 3.5V8h-4.5"),
    ("search", "l2.2:O10 10 6.5 6.5M15 15l6 6"),
    ("save", "l:M4 4h12.5L20 7.5V20H4zM8 4v4.5h7V4M7.5 20v-6.5h9V20"),
    ("copy", "l:M8.5 8.5H20V20H8.5zM15.5 8.5V4H4v11.5h4.5"),
    ("paste", "l:M8.5 5.5H5V21h14V5.5h-3.5M8.5 3.5h7v4h-7z"),
    ("edit", "l:M16.5 4l3.5 3.5L8.5 19 4 20l1-4.5zM14 6.5l3.5 3.5"),
    ("play", "w:M7 4l13 8-13 8z"),
    ("stop", "w:M6 6h12v12H6z"),
    ("pin", "l:M8.5 3.5h7L15 10l3.5 4h-13L9 10zM12 14v7"),
    ("tag", "l:M3.5 3.5H12l8.5 8.5-8.5 8.5L3.5 12z|w:O8 8 1.5 1.5"),
    ("image", "l:M3.5 5h17v14h-17zM3.5 16l5-5 4 4 3-3 5 5|w:O15.5 9 1.5 1.5"),
    ("flip", "l~:M12 3v18|l:M9 7v10H3.5zM15 7v10h5.5z"),
    ("turn_left", "l1.9:M4.5 5v5h5M5 10a7.5 7.5 0 1 1-.5 4"),
    ("turn_right", "l1.9:M19.5 5v5h-5M19 10a7.5 7.5 0 1 0 .5 4"),
    ("more", "w:O6 12 1.6 1.6O12 12 1.6 1.6O18 12 1.6 1.6"),
    ("mouse_right", "l1.3:R6.2 4.2 11.6 15.6 5.5|f:M12 4.5h1a5 5 0 0 1 4.5 5v1.5H12z"),
    ("alt", "l1.3:R3 5.5 18 13 3|l1.5:M7 9.500h2.500l4 5H17M13.500 9.500H17"),
    ("mouse_left", "l1.3:R6.2 4.2 11.6 15.6 5.5|f:M12 4.5h-1a5 5 0 0 0-4.5 5v1.5H12z"),
    ("mouse_middle", "l1.3:R6.2 4.2 11.6 15.6 5.5|a2.4:M12 7.5v4"),
];
/// Pictures of custom tools (`icon.png`), by the tool's id.
static OWN: std::sync::Mutex<std::collections::BTreeMap<String, Own>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
enum Own {
    New(egui::ColorImage),
    Ready(egui::TextureHandle),
}
/// The pictures custom tools draw themselves (`icon` in the script).
static LINES: std::sync::Mutex<std::collections::BTreeMap<String, Vec<Line>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
pub fn lines(id: &str, all: Vec<Line>) {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned(), all);
}
fn sketch(p: &Painter, rect: Rect, id: &str, light: Color32, accent: Color32) -> bool {
    let all = LINES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(all) = all.get(id).filter(|l| !l.is_empty()) else { return false };
    let k = rect.width() / 24.0;
    for l in all {
        let ink = if l.amber { accent } else { light };
        let points: Vec<Pos2> = l.points.iter().map(|q| rect.min + vec2(q[0], q[1]) * k).collect();
        let stroke = Stroke::new((1.75 * k).max(1.0), ink);
        if l.closed && l.amber {
            p.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        } else if l.closed {
            p.add(Shape::closed_line(points, stroke));
        } else {
            p.add(Shape::line(points, stroke));
        }
    }
    true
}
/// Gives a tool a picture of its own, or takes it away.
pub fn own(id: &str, image: Option<egui::ColorImage>) {
    let mut all = OWN.lock().unwrap_or_else(|e| e.into_inner());
    match image {
        Some(i) => _ = all.insert(id.to_owned(), Own::New(i)),
        None => _ = all.remove(id),
    }
}
/// Draws the picture given with [`own`]; false if there is none.
fn drawn(p: &Painter, rect: Rect, id: &str) -> bool {
    let mut all = OWN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(own) = all.get_mut(id) else { return false };
    if let Own::New(i) = own {
        *own = Own::Ready(p.ctx().load_texture(id, std::mem::take(i), egui::TextureOptions::NEAREST));
    }
    if let Own::Ready(t) = own {
        p.image(t.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    true
}
pub fn ids() -> impl Iterator<Item = &'static str> {
    ICONS.iter().map(|i| i.0)
}
#[cfg(test)]
pub fn has(id: &str) -> bool {
    ICONS.iter().any(|i| i.0 == id)
}

type V = [f32; 2];
/// A path as lines; true where it closes.
fn outlines(d: &str) -> Vec<(Vec<V>, bool)> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out: Vec<(Vec<V>, bool)> = Vec::new();
    let (mut at, mut from): (V, V) = ([0.0; 2], [0.0; 2]);
    let mut c = b'M';
    // The second control point of the last curve, for `S`.
    let mut bend: Option<V> = None;
    let number = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && matches!(b[*i], b' ' | b',') {
            *i += 1;
        }
        let start = *i;
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' && !dot || b[*i] == b'-' && *i == start) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[start..*i].parse().ok()
    };
    loop {
        while i < b.len() && b[i] == b' ' {
            i += 1;
        }
        if i >= b.len() {
            return out;
        }
        if b[i].is_ascii_alphabetic() {
            c = b[i];
            i += 1;
        }
        let count = match c.to_ascii_uppercase() { b'H' | b'V' => 1, b'C' => 6, b'Q' | b'S' | b'O' => 4, b'R' => 4, b'A' => 7, b'Z' => 0, _ => 2 };
        let mut n = [0.0f32; 7];
        for v in n.iter_mut().take(count) {
            let Some(got) = number(&mut i) else { return out };
            *v = got;
        }
        let to = |x: f32, y: f32| if c.is_ascii_lowercase() { [at[0] + x, at[1] + y] } else { [x, y] };
        let curve = |a: V, p: V, q: V, z: V| (1..=14).map(move |k| {
            let t = k as f32 / 14.0;
            let u = 1.0 - t;
            std::array::from_fn(|j| u * u * u * a[j] + 3.0 * u * u * t * p[j] + 3.0 * u * t * t * q[j] + t * t * t * z[j])
        });
        let add = |out: &mut Vec<(Vec<V>, bool)>, more: &mut dyn Iterator<Item = V>| if let Some(l) = out.last_mut() { l.0.extend(more) };
        let last = bend.take();
        match c.to_ascii_uppercase() {
            b'M' => {
                at = to(n[0], n[1]);
                from = at;
                out.push((vec![at], false));
                c = if c == b'm' { b'l' } else { b'L' };
            }
            b'Z' => {
                if let Some(l) = out.last_mut() {
                    l.1 = true;
                }
                at = from;
            }
            b'O' => out.push(((0..36).map(|k| { let (s, co) = (k as f32 * 10.0).to_radians().sin_cos(); [n[0] + n[2] * co, n[1] + n[3] * s] }).collect(), true)),
            b'R' => {
                let r = if i < b.len() && b[i] == b' ' { number(&mut i).unwrap_or(0.0) } else { 0.0 };
                let mut l = Vec::new();
                for (k, (x, y)) in [(n[0] + n[2] - r, n[1] + r), (n[0] + n[2] - r, n[1] + n[3] - r), (n[0] + r, n[1] + n[3] - r), (n[0] + r, n[1] + r)].into_iter().enumerate() {
                    for s in 0..=if r > 0.0 { 6 } else { 0 } {
                        let (si, co) = ((k as f32 - 1.0) * 90.0 + s as f32 * 15.0).to_radians().sin_cos();
                        l.push([x + r * co, y + r * si]);
                    }
                }
                out.push((l, true));
            }
            b'H' | b'V' => {
                let z = match c { b'H' => [n[0], at[1]], b'h' => [at[0] + n[0], at[1]], b'V' => [at[0], n[0]], _ => [at[0], at[1] + n[0]] };
                add(&mut out, &mut std::iter::once(z));
                at = z;
            }
            b'C' => {
                let (p, q, z) = (to(n[0], n[1]), to(n[2], n[3]), to(n[4], n[5]));
                add(&mut out, &mut curve(at, p, q, z));
                (at, bend) = (z, Some(q));
            }
            b'S' => {
                let p = last.map_or(at, |l| [2.0 * at[0] - l[0], 2.0 * at[1] - l[1]]);
                let (q, z) = (to(n[0], n[1]), to(n[2], n[3]));
                add(&mut out, &mut curve(at, p, q, z));
                (at, bend) = (z, Some(q));
            }
            b'Q' => {
                let (p, z) = (to(n[0], n[1]), to(n[2], n[3]));
                let near = |e: V| std::array::from_fn(|j| e[j] + (p[j] - e[j]) * 2.0 / 3.0);
                add(&mut out, &mut curve(at, near(at), near(z), z));
                at = z;
            }
            b'A' => {
                let z = to(n[5], n[6]);
                add(&mut out, &mut arc(at, n[0], n[1], n[3] != 0.0, n[4] != 0.0, z).into_iter());
                at = z;
            }
            _ => {
                let z = to(n[0], n[1]);
                add(&mut out, &mut std::iter::once(z));
                at = z;
            }
        }
    }
}
/// SVG's arc without a turned ellipse.
fn arc(a: V, rx: f32, ry: f32, large: bool, sweep: bool, z: V) -> Vec<V> {
    let half = [(a[0] - z[0]) / 2.0, (a[1] - z[1]) / 2.0];
    let short = ((half[0] / rx).powi(2) + (half[1] / ry).powi(2)).sqrt().max(1.0);
    let (rx, ry) = (rx * short, ry * short);
    let q = (half[0] / rx).powi(2) + (half[1] / ry).powi(2);
    let k = ((1.0 - q).max(0.0) / q.max(1e-9)).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let c = [k * rx * half[1] / ry, -k * ry * half[0] / rx];
    let mid = [c[0] + (a[0] + z[0]) / 2.0, c[1] + (a[1] + z[1]) / 2.0];
    let turn = |p: V| ((p[1] - mid[1]) / ry).atan2((p[0] - mid[0]) / rx);
    let (from, mut by) = (turn(a), turn(z) - turn(a));
    let full = std::f32::consts::TAU;
    if sweep && by < 0.0 { by += full }
    if !sweep && by > 0.0 { by -= full }
    (1..=14).map(|i| { let (s, co) = (from + by * i as f32 / 14.0).sin_cos(); [mid[0] + rx * co, mid[1] + ry * s] }).collect()
}
/// How far `p` is from the lines, and whether it lies inside them.
fn near(all: &[(Vec<V>, bool)], p: V, filled: bool) -> (f32, bool) {
    let (mut best, mut wind) = (f32::MAX, 0);
    for (l, closed) in all {
        let n = l.len();
        for i in 0..if *closed || filled { n } else { n.saturating_sub(1).max(1) } {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = ((e[0] * d[0] + e[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
            best = best.min((e[0] - d[0] * t).powi(2) + (e[1] - d[1] * t).powi(2));
            if (a[1] <= p[1]) != (b[1] <= p[1]) && (d[0] * e[1] - d[1] * e[0]) * d[1] < 0.0 {
                wind += if d[1] > 0.0 { 1 } else { -1 };
            }
        }
    }
    (best.sqrt(), wind != 0)
}
/// Cuts lines into dashes.
fn dashes(all: Vec<(Vec<V>, bool)>, on: f32, off: f32) -> Vec<(Vec<V>, bool)> {
    let mut out = Vec::new();
    for (mut l, closed) in all {
        if closed {
            l.push(l[0]);
        }
        let (mut way, mut now) = (0.0f32, vec![l[0]]);
        for w in l.windows(2) {
            let long = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
            let mut done = 0.0;
            while done < long {
                let part = way % (on + off);
                let step = (if part < on { on - part } else { on + off - part }).max(1e-3).min(long - done);
                done += step;
                way += step;
                let p = std::array::from_fn(|j| w[0][j] + (w[1][j] - w[0][j]) * done / long);
                if part < on {
                    now.push(p);
                } else {
                    now = vec![p];
                }
                if part < on && (way % (on + off) >= on - 1e-3 || way % (on + off) < 1e-3) {
                    out.push((std::mem::take(&mut now), false));
                    now.push(p);
                }
            }
        }
        if now.len() > 1 {
            out.push((now, false));
        }
    }
    out
}
/// How much of each pixel of a picture `px` wide is light and how much accent.
fn raster(layers: &str, px: usize) -> [Vec<f32>; 2] {
    let k = px as f32 / 24.0;
    let mut out = [vec![0.0f32; px * px], vec![0.0f32; px * px]];
    for layer in layers.split('|') {
        let (head, d) = layer.split_once(':').unwrap_or(("l", layer));
        let kind = head.chars().next().unwrap_or('l');
        let (rest, solid) = head[1..].split_once('%').map_or((&head[1..], 1.0), |(r, s)| (r, s.parse::<f32>().unwrap_or(100.0) / 100.0));
        let width = rest.trim_end_matches('~').parse::<f32>().unwrap_or(1.7);
        let mut all = outlines(d);
        if rest.ends_with('~') {
            all = dashes(all, 2.4, 2.6);
        }
        let half = (width * k).max(1.0) / 2.0;
        let filled = matches!(kind, 'f' | 'w' | 'k');
        let accent = usize::from(matches!(kind, 'a' | 'f'));
        for y in 0..px {
            for x in 0..px {
                let (far, inside) = near(&all, [(x as f32 + 0.5) / k, (y as f32 + 0.5) / k], filled);
                let far = far * k;
                let line = (half - far + 0.5).clamp(0.0, 1.0);
                let area = (0.5 + if inside { far } else { -far }).clamp(0.0, 1.0);
                let i = y * px + x;
                if kind == 'k' {
                    let hide = area.max(line);
                    out.iter_mut().for_each(|o| o[i] *= 1.0 - hide);
                }
                let c = if filled && kind != 'k' { area } else { line } * solid;
                out[1 - accent][i] *= 1.0 - c;
                out[accent][i] += (1.0 - out[accent][i]) * c;
            }
        }
    }
    out
}
/// All pictures of one run, in one texture: the light part, and the accent beside it.
struct Sheet {
    texture: TextureHandle,
    known: HashMap<(usize, usize), [usize; 2]>,
    /// Where the next one goes, and how high the row is.
    next: [usize; 3],
}
const SHEET: usize = 1024;
static SHEETS: Mutex<Option<Sheet>> = Mutex::new(None);
fn place(p: &Painter, icon: usize, px: usize) -> (egui::TextureId, [usize; 2]) {
    let mut lock = SHEETS.lock().unwrap_or_else(|e| e.into_inner());
    let new = || Sheet { texture: p.ctx().load_texture("buildedit icons", egui::ColorImage::filled([SHEET, SHEET], Color32::TRANSPARENT), egui::TextureOptions::NEAREST), known: HashMap::new(), next: [0; 3] };
    let s = lock.get_or_insert_with(new);
    if let Some(at) = s.known.get(&(icon, px)) {
        return (s.texture.id(), *at);
    }
    let [mut x, mut y, mut high] = s.next;
    if x + 2 * px + 2 > SHEET {
        (x, y, high) = (0, y + high, 0);
    }
    if y + px + 1 > SHEET {
        *s = new();
        (x, y, high) = (0, 0, 0);
    }
    let parts = raster(ICONS[icon].1, px);
    let pixels = (0..px).flat_map(|r| parts.iter().flat_map(move |l| l[r * px..(r + 1) * px].iter())).map(|c| Color32::from_white_alpha((c * 255.0).round() as u8)).collect();
    s.texture.set_partial([x, y], egui::ColorImage::new([2 * px, px], pixels), egui::TextureOptions::NEAREST);
    s.next = [x + 2 * px + 1, y, high.max(px + 1)];
    s.known.insert((icon, px), [x, y]);
    (s.texture.id(), [x, y])
}
/// The sheet belongs to a context; a new one starts anew.
pub fn forget() {
    *SHEETS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// The picture `id` in one colour; tools without one get the first letters of their name.
pub fn draw(p: &Painter, rect: Rect, id: &str, name: &str, color: Color32) {
    tones(p, rect, id, name, color, color);
}
/// The picture `id` in its two tones.
pub fn tones(p: &Painter, rect: Rect, id: &str, name: &str, light: Color32, accent: Color32) {
    if id.starts_with("custom_") && (drawn(p, rect, id) || sketch(p, rect, id, light, accent)) {
        return;
    }
    let id = if id.starts_with("custom_") && name.is_empty() { "custom" } else { id.trim_end_matches("_tool") };
    let Some(icon) = ICONS.iter().position(|i| i.0 == id) else {
        let words: Vec<&str> = name.split([' ', '_']).filter(|w| !w.is_empty()).collect();
        let text: String = if words.len() > 1 { words.iter().take(2).filter_map(|w| w.chars().next()).collect() } else { name.chars().take(2).collect() };
        p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(rect.width() * 0.62), light);
        return;
    };
    let ppp = p.ctx().pixels_per_point();
    let px = (rect.width() * ppp).round().clamp(4.0, 200.0) as usize;
    let (texture, at) = place(p, icon, px);
    let size = px as f32 / ppp;
    let min = ((rect.center() - vec2(size, size) / 2.0).to_vec2() * ppp).round() / ppp;
    let on = Rect::from_min_size(min.to_pos2(), vec2(size, size));
    for (i, color) in [light, accent].into_iter().enumerate() {
        let uv = |x: usize, y: usize| egui::pos2(x as f32 / SHEET as f32, y as f32 / SHEET as f32);
        let x = at[0] + i * px;
        p.image(texture, on, Rect::from_min_max(uv(x, at[1]), uv(x + px, at[1] + px)), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_picture_can_be_read_and_fills_its_field() {
        for (id, layers) in ICONS {
            let [light, accent] = raster(layers, 22);
            let ink: f32 = light.iter().chain(&accent).sum();
            assert!((8.0..300.0).contains(&ink), "{id}: {ink}");
            for layer in layers.split('|') {
                for p in outlines(layer.split_once(':').unwrap().1).iter().flat_map(|l| &l.0) {
                    assert!(p.iter().all(|v| (-0.5..=24.5).contains(v)), "{id}: {p:?}");
                }
            }
        }
    }
}

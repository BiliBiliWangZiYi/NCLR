//! Procedural RGBA8 UI icon and radar marker atlases.

pub const UI_SHEET_SIDE: u32 = 128;
pub const MARKER_SHEET_SIDE: u32 = 64;

pub const ICON_SETTINGS: [f32; 4] = [0.0, 0.0, 20.0, 20.0];
pub const ICON_FOOTPRINT: [f32; 4] = [24.0, 0.0, 5.0, 5.0];

pub const ICON_MAPS: [f32; 4] = [0.0, 24.0, 16.0, 16.0];
pub const ICON_MAPS_OPEN: [f32; 4] = [20.0, 24.0, 16.0, 16.0];
pub const ICON_CAVE: [f32; 4] = [40.0, 24.0, 16.0, 16.0];
pub const ICON_WAYPOINTS: [f32; 4] = [60.0, 24.0, 16.0, 16.0];
pub const ICON_EYE_ON: [f32; 4] = [80.0, 24.0, 16.0, 16.0];
pub const ICON_EYE_OFF: [f32; 4] = [100.0, 24.0, 16.0, 16.0];

pub const ICON_PLAYERS: [f32; 4] = [0.0, 44.0, 16.0, 16.0];
pub const ICON_RADAR_ON: [f32; 4] = [20.0, 44.0, 16.0, 16.0];
pub const ICON_RADAR_OFF: [f32; 4] = [40.0, 44.0, 16.0, 16.0];
pub const ICON_EXPORT: [f32; 4] = [60.0, 44.0, 16.0, 16.0];
pub const ICON_CONTROLS: [f32; 4] = [80.0, 44.0, 16.0, 16.0];
pub const ICON_ZOOM_IN: [f32; 4] = [100.0, 44.0, 16.0, 16.0];

pub const ICON_ZOOM_OUT: [f32; 4] = [0.0, 64.0, 16.0, 16.0];

pub const MARKER_SKULL: [f32; 4] = [0.0, 0.0, 9.0, 9.0];
pub const MARKER_DOT_SQUARE: [f32; 4] = [12.0, 0.0, 8.0, 8.0];
pub const MARKER_DOT_SMOOTH: [f32; 4] = [24.0, 0.0, 8.0, 8.0];
pub const MARKER_DOT_9: [f32; 4] = [0.0, 16.0, 9.0, 9.0];
pub const MARKER_DOT_11: [f32; 4] = [12.0, 16.0, 11.0, 11.0];
pub const MARKER_DOT_15: [f32; 4] = [26.0, 16.0, 15.0, 15.0];
pub const MARKER_DOT_21: [f32; 4] = [0.0, 36.0, 21.0, 21.0];

const W: [u8; 4] = [255, 255, 255, 255];
const D: [u8; 4] = [24, 24, 24, 255];

fn blank(side: usize) -> Vec<u8> {
    vec![0u8; side * side * 4]
}

#[inline]
fn set_px(buf: &mut [u8], side: usize, x: i32, y: i32, c: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as usize) < side && (y as usize) < side {
        let i = ((y as usize) * side + (x as usize)) * 4;
        buf[i..i + 4].copy_from_slice(&c);
    }
}

fn fill_rect(buf: &mut [u8], side: usize, x: i32, y: i32, w: i32, h: i32, c: [u8; 4]) {
    for yy in y..(y + h) {
        for xx in x..(x + w) {
            set_px(buf, side, xx, yy, c);
        }
    }
}

/// Stamp an ASCII pixel-art bitmap (`'#'` = white, `'s'` = light shadow, `'d'` = dark outline,
/// `'.'` = transparent) anchored at `(ox, oy)`.
fn stamp(buf: &mut [u8], side: usize, ox: i32, oy: i32, rows: &[&str]) {
    const S: [u8; 4] = [195, 195, 195, 255];
    for (dy, line) in rows.iter().enumerate() {
        for (dx, b) in line.bytes().enumerate() {
            let c = match b {
                b'#' => W,
                b's' => S,
                b'd' => D,
                _ => continue,
            };
            set_px(buf, side, ox + dx as i32, oy + dy as i32, c);
        }
    }
}

/// Overlay a crisp diagonal "disabled" slash across a `16×16` icon anchored at `(ox, oy)`.
fn draw_slash(buf: &mut [u8], side: usize, ox: i32, oy: i32) {
    for i in 2..=13 {
        let x = ox + i;
        let y = oy + (15 - i);
        set_px(buf, side, x, y - 1, D);
        set_px(buf, side, x, y + 1, D);
    }
    for i in 2..=13 {
        let x = ox + i;
        let y = oy + (15 - i);
        set_px(buf, side, x, y, W);
    }
}

/// Draw a bordered filled circle centered inside `[ox, oy, d, d]`.
fn draw_dot(buf: &mut [u8], side: usize, ox: i32, oy: i32, d: i32, smooth: bool, bordered: bool) {
    let r = d as f32 * 0.5;
    let inner = (r - if bordered { 1.4 } else { 0.3 }).max(0.5);
    for dy in 0..d {
        for dx in 0..d {
            let dist = ((dx as f32 + 0.5 - r).powi(2) + (dy as f32 + 0.5 - r).powi(2)).sqrt();
            if !smooth {
                if dist <= inner {
                    set_px(buf, side, ox + dx, oy + dy, W);
                } else if bordered && dist <= r {
                    set_px(buf, side, ox + dx, oy + dy, [20, 20, 20, 255]);
                }
            } else if bordered {
                if dist <= inner - 0.5 {
                    set_px(buf, side, ox + dx, oy + dy, W);
                } else if dist <= inner + 0.5 {
                    let t = (inner + 0.5 - dist).clamp(0.0, 1.0);
                    let v = (20.0 + 235.0 * t).round() as u8;
                    set_px(buf, side, ox + dx, oy + dy, [v, v, v, 255]);
                } else if dist <= r {
                    let a = ((r - dist).clamp(0.0, 1.0) * 255.0).round() as u8;
                    if a > 0 {
                        set_px(buf, side, ox + dx, oy + dy, [20, 20, 20, a]);
                    }
                }
            } else if dist <= r {
                let a = ((r - dist).clamp(0.0, 1.0) * 255.0).round() as u8;
                if a > 0 {
                    set_px(buf, side, ox + dx, oy + dy, [255, 255, 255, a]);
                }
            }
        }
    }
}

/// Build the `128×128` RGBA8 world-map UI icon atlas.
pub fn build_ui_icons_sheet() -> Vec<u8> {
    let s = UI_SHEET_SIDE as usize;
    let mut b = blank(s);

    // Settings gear [0, 0, 20, 20]
    stamp(
        &mut b,
        s,
        ICON_SETTINGS[0] as i32,
        ICON_SETTINGS[1] as i32,
        &[
            "........dddd........",
            ".......d####d.......",
            "...dd..d####d..dd...",
            "..d##dd######dd##d..",
            "..d##############d..",
            "...d###dd##dd###d...",
            "...d##d......d##d...",
            ".dd###d..dd..d###dd.",
            "d#####d.d..d.d#####d",
            "d####s..d..d..s####d",
            "d####s..d..d..s####d",
            "d#####d.d..d.d#####d",
            ".dd###d..dd..d###dd.",
            "...d##d......d##d...",
            "...d###dd##dd###d...",
            "..d##############d..",
            "..d##dd######dd##d..",
            "...dd..d####d..dd...",
            ".......d####d.......",
            "........dddd........",
        ],
    );

    // Footprint dot [24, 0, 5, 5]
    draw_dot(
        &mut b,
        s,
        ICON_FOOTPRINT[0] as i32,
        ICON_FOOTPRINT[1] as i32,
        5,
        true,
        false,
    );

    // Folded map [0, 24, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_MAPS[0] as i32,
        ICON_MAPS[1] as i32,
        &[
            "................",
            "..dddd....dddd..",
            ".d####d..d####d.",
            ".d#ss#dddd#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d#ss#s##s#ss#d.",
            ".d####s##s####d.",
            "..dddd####dddd..",
            "......dddd......",
            "................",
            "................",
        ],
    );

    // Open/unfolded map variant [20, 24, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_MAPS_OPEN[0] as i32,
        ICON_MAPS_OPEN[1] as i32,
        &[
            "................",
            ".ddddddddddddd..",
            "d####d###d####d.",
            "d####d###d####d.",
            "d#ss#d###d#ss#d.",
            "d#ss#d#s#d#ss#d.",
            "d####d###d####d.",
            "d####d###d####d.",
            "d#s##d#s#d##s#d.",
            "d#s##d#s#d##s#d.",
            "d####d###d####d.",
            "d####d###d####d.",
            ".ddddddddddddd..",
            "................",
            "................",
            "................",
        ],
    );

    // Cave arch [40, 24, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_CAVE[0] as i32,
        ICON_CAVE[1] as i32,
        &[
            "................",
            "....dddddddd....",
            "..dd########dd..",
            ".d####ssss####d.",
            ".d###d....d###d.",
            ".d##d......d##d.",
            "d##d........d##d",
            "d##d........d##d",
            "d##d........d##d",
            "d##d........d##d",
            "d##d........d##d",
            "d##d........d##d",
            "d###dddddddd###d",
            ".ddddddddddddd..",
            "................",
            "................",
        ],
    );

    // Waypoints pin [60, 24, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_WAYPOINTS[0] as i32,
        ICON_WAYPOINTS[1] as i32,
        &[
            "................",
            ".....dddddd.....",
            "...dd######dd...",
            "..d###dddd###d..",
            "..d##d....d##d..",
            "..d##d....d##d..",
            "..d###dddd###d..",
            "...d########d...",
            "...d##ssss##d...",
            "....d######d....",
            ".....d####d.....",
            "......d##d......",
            ".......dd.......",
            "................",
            "................",
            "................",
        ],
    );

    // Render waypoints eye [80, 24, 16, 16]
    let eye_rows: [&str; 16] = [
        "................",
        "................",
        "................",
        ".....dddddd.....",
        "...dd######dd...",
        "..d###d##d###d..",
        ".d###d####d###d.",
        ".d##d##dd##d##d.",
        ".d###d####d###d.",
        "..d###d##d###d..",
        "...dd######dd...",
        ".....dddddd.....",
        "................",
        "................",
        "................",
        "................",
    ];
    stamp(
        &mut b,
        s,
        ICON_EYE_ON[0] as i32,
        ICON_EYE_ON[1] as i32,
        &eye_rows,
    );
    stamp(
        &mut b,
        s,
        ICON_EYE_OFF[0] as i32,
        ICON_EYE_OFF[1] as i32,
        &eye_rows,
    );
    draw_slash(&mut b, s, ICON_EYE_OFF[0] as i32, ICON_EYE_OFF[1] as i32);

    // Players silhouette [0, 44, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_PLAYERS[0] as i32,
        ICON_PLAYERS[1] as i32,
        &[
            "................",
            ".....dddddd.....",
            "....d######d....",
            "....d######d....",
            "....d##ss##d....",
            ".....dddddd.....",
            "....dddddddd....",
            "..dd########dd..",
            ".d###ssssss###d.",
            ".d############d.",
            ".d############d.",
            ".d###d####d###d.",
            "..ddd.dddd.ddd..",
            "................",
            "................",
            "................",
        ],
    );

    // Radar concentric rings [20, 44, 16, 16] and slashed variant [40, 44, 16, 16]
    let radar_rows: [&str; 16] = [
        "................",
        ".....dddddd.....",
        "...dd######dd...",
        "..d#d......d#d..",
        ".d#d..dddd..d#d.",
        ".d#..d####d..#d.",
        ".d#..d#dd#d..#d.",
        ".d#..d#..#d..#d.",
        ".d#..d#dd#d..#d.",
        ".d#..d####d..#d.",
        ".d#d..dddd..d#d.",
        "..d#d......d#d..",
        "...dd######dd...",
        ".....dddddd.....",
        "................",
        "................",
    ];
    stamp(
        &mut b,
        s,
        ICON_RADAR_ON[0] as i32,
        ICON_RADAR_ON[1] as i32,
        &radar_rows,
    );
    stamp(
        &mut b,
        s,
        ICON_RADAR_OFF[0] as i32,
        ICON_RADAR_OFF[1] as i32,
        &radar_rows,
    );
    draw_slash(
        &mut b,
        s,
        ICON_RADAR_OFF[0] as i32,
        ICON_RADAR_OFF[1] as i32,
    );

    // Export PNG tray + arrow [60, 44, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_EXPORT[0] as i32,
        ICON_EXPORT[1] as i32,
        &[
            "................",
            "......dddd......",
            "......d##d......",
            "......d##d......",
            "......d##d......",
            "...ddd####ddd...",
            "...d########d...",
            "....d######d....",
            ".....d####d.....",
            "..dd..d##d..dd..",
            ".d##d..dd..d##d.",
            ".d##dddddddd##d.",
            ".d############d.",
            "..dddddddddddd..",
            "................",
            "................",
        ],
    );

    // Controls keycap [80, 44, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_CONTROLS[0] as i32,
        ICON_CONTROLS[1] as i32,
        &[
            "................",
            "..dddddddddddd..",
            ".d############d.",
            ".d#ss######ss#d.",
            ".d#s#d#dd#d#s#d.",
            ".d#s#d####d#s#d.",
            ".d#s#d#dd#d#s#d.",
            ".d#s#d####d#s#d.",
            ".d#ss######ss#d.",
            ".d#ssssssssss#d.",
            ".d#s########s#d.",
            ".d#ssssssssss#d.",
            ".d############d.",
            "..dddddddddddd..",
            "................",
            "................",
        ],
    );

    // Zoom in '+' [100, 44, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_ZOOM_IN[0] as i32,
        ICON_ZOOM_IN[1] as i32,
        &[
            "................",
            "................",
            "......dddd......",
            "......d##d......",
            "......d##d......",
            "......d##d......",
            "..dddd####dddd..",
            "..d##########d..",
            "..d#ssssssss#d..",
            "..dddd####dddd..",
            "......d##d......",
            "......d##d......",
            "......d##d......",
            "......dddd......",
            "................",
            "................",
        ],
    );

    // Zoom out '-' [0, 64, 16, 16]
    stamp(
        &mut b,
        s,
        ICON_ZOOM_OUT[0] as i32,
        ICON_ZOOM_OUT[1] as i32,
        &[
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "..dddddddddddd..",
            "..d##########d..",
            "..d#ssssssss#d..",
            "..dddddddddddd..",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
        ],
    );

    b
}

/// Build the `64×64` RGBA8 radar dots and deathpoint skull atlas.
pub fn build_markers_sheet() -> Vec<u8> {
    let s = MARKER_SHEET_SIDE as usize;
    let mut b = blank(s);

    // Death skull [0, 0, 9, 9]
    stamp(
        &mut b,
        s,
        MARKER_SKULL[0] as i32,
        MARKER_SKULL[1] as i32,
        &[
            "..ddddd..",
            ".d#####d.",
            "d#######d",
            "d#dd#dd#d",
            "d#dd#dd#d",
            "d###d###d",
            ".d#s#s#d.",
            "..d#d#d..",
            "...ddd...",
        ],
    );

    // Crisp square dot [12, 0, 8, 8]
    let (sq_x, sq_y) = (MARKER_DOT_SQUARE[0] as i32, MARKER_DOT_SQUARE[1] as i32);
    fill_rect(&mut b, s, sq_x, sq_y, 8, 8, [20, 20, 20, 255]);
    fill_rect(&mut b, s, sq_x + 1, sq_y + 1, 6, 6, W);

    // Smooth round dot [24, 0, 8, 8]
    draw_dot(
        &mut b,
        s,
        MARKER_DOT_SMOOTH[0] as i32,
        MARKER_DOT_SMOOTH[1] as i32,
        8,
        true,
        true,
    );

    // Bordered round dots at 9, 11, 15, 21
    draw_dot(
        &mut b,
        s,
        MARKER_DOT_9[0] as i32,
        MARKER_DOT_9[1] as i32,
        9,
        true,
        true,
    );
    draw_dot(
        &mut b,
        s,
        MARKER_DOT_11[0] as i32,
        MARKER_DOT_11[1] as i32,
        11,
        true,
        true,
    );
    draw_dot(
        &mut b,
        s,
        MARKER_DOT_15[0] as i32,
        MARKER_DOT_15[1] as i32,
        15,
        true,
        true,
    );
    draw_dot(
        &mut b,
        s,
        MARKER_DOT_21[0] as i32,
        MARKER_DOT_21[1] as i32,
        21,
        true,
        true,
    );

    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_sheets_have_expected_size_and_opaque_icons() {
        let icons = build_ui_icons_sheet();
        let markers = build_markers_sheet();
        let ui_side = UI_SHEET_SIDE as usize;
        let mk_side = MARKER_SHEET_SIDE as usize;
        assert_eq!(icons.len(), ui_side * ui_side * 4);
        assert_eq!(markers.len(), mk_side * mk_side * 4);
        let alpha = |buf: &[u8], side: usize, rect: [f32; 4]| {
            let cx = (rect[0] + rect[2] * 0.5) as usize;
            let cy = (rect[1] + rect[3] * 0.5) as usize;
            buf[(cy * side + cx) * 4 + 3]
        };
        for rect in [
            ICON_SETTINGS,
            ICON_FOOTPRINT,
            ICON_MAPS,
            ICON_MAPS_OPEN,
            ICON_CAVE,
            ICON_WAYPOINTS,
            ICON_EYE_ON,
            ICON_EYE_OFF,
            ICON_PLAYERS,
            ICON_RADAR_ON,
            ICON_RADAR_OFF,
            ICON_EXPORT,
            ICON_CONTROLS,
            ICON_ZOOM_IN,
            ICON_ZOOM_OUT,
        ] {
            let has_opaque = (rect[1] as usize..(rect[1] + rect[3]) as usize).any(|y| {
                (rect[0] as usize..(rect[0] + rect[2]) as usize)
                    .any(|x| icons[(y * ui_side + x) * 4 + 3] == 255)
            });
            assert!(has_opaque, "UI icon {rect:?} is completely transparent");
        }
        assert_eq!(alpha(&icons, ui_side, ICON_MAPS_OPEN), 255);
        assert_eq!(alpha(&icons, ui_side, ICON_EYE_OFF), 255);
        assert_eq!(alpha(&icons, ui_side, ICON_RADAR_OFF), 255);
        assert_eq!(alpha(&icons, ui_side, ICON_ZOOM_IN), 255);
        for rect in [
            MARKER_SKULL,
            MARKER_DOT_SQUARE,
            MARKER_DOT_SMOOTH,
            MARKER_DOT_9,
            MARKER_DOT_11,
            MARKER_DOT_15,
            MARKER_DOT_21,
        ] {
            assert_eq!(
                alpha(&markers, mk_side, rect),
                255,
                "marker {rect:?} center not opaque"
            );
        }
    }
}

use super::font::{label, label_width};
use super::*;

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: Option<[f32; 2]>) {
    let full = mouse.is_some();
    let mut map = atlas();
    if map.open != full || map.world.is_empty() || (map.band.is_some() && !map.caves_allowed) {
        return;
    }
    let [screen_width, screen_height] = draw.size();
    let rect = map_bounds(screen_width, screen_height, full);
    let [x, y, map_width, map_height] = rect;
    let camera = host.camera();
    let yaw = camera.as_ref().map_or(0., |cam| cam.yaw).to_radians();
    let (rotating, magnification) = {
        let session = data();
        let prefs = &session.prefs;
        (
            !full && prefs.rotate_map,
            2f32.powi(prefs.map_zoom + i32::from(prefs.cave_zoom && map.band.is_some())),
        )
    };
    let (sin, cos) = if !rotating {
        (0., 1.)
    } else {
        let (sn, cs) = yaw.sin_cos();
        (-sn, -cs)
    };
    let rotate = |dx: f32, dz: f32| [dx * cos + dz * sin, dz * cos - dx * sin];
    let partial = camera
        .as_ref()
        .map_or(1., |cam| cam.partial_tick.clamp(0., 1.) as f64);
    let player: Position =
        std::array::from_fn(|i| map.previous[i] + partial * (map.location[i] - map.previous[i]));
    if full {
        map.rect = rect;
        map.pixel_scale = host.gui_scale().unwrap_or(1) as f32;
        draw.fill([0., 0., screen_width, screen_height], 0xff0b1017);
    }
    let Viewport {
        anchor, zoom: lod, ..
    } = map
        .uploaded_view
        .filter(|view| view.full == full)
        .unwrap_or_else(|| map.viewport());
    let texture_size = if full {
        WORLD_TEXTURE_SIZE
    } else {
        MINIMAP_TEXTURE_SIZE
    } as f32;
    let blocks_per_pixel = if full {
        map.blocks_per_pixel()
    } else {
        MINIMAP_SPAN as f32 / (map_width * magnification)
    };
    let step = 2f32.powi(lod);
    let center: Position = if full {
        // Snap to screen pixels so the map doesn't jitter when you drag it
        let quantum = (blocks_per_pixel / map.pixel_scale) as f64;
        map.center.map(|c| (c / quantum).round() * quantum)
    } else {
        player
    };
    draw_background(draw, rect, full);
    if map.texture_ready && map.uploaded_view.is_some_and(|view| view.full == full) {
        let [source_width, source_height] = [
            map_width * blocks_per_pixel / step,
            map_height * blocks_per_pixel / step,
        ];
        let [source_x, source_y] = std::array::from_fn(|i| {
            texture_size * 0.5 + (center[i] - anchor[i] as f64) as f32 / step
        });
        let source_rect = [
            source_x - source_width / 2.,
            source_y - source_height / 2.,
            source_width,
            source_height,
        ];
        if full {
            // Clip to the cache or a fast drag can show other sprites from the atlas
            let x0 = source_rect[0].max(0.);
            let y0 = source_rect[1].max(0.);
            let width = (source_rect[0] + source_width).min(texture_size) - x0;
            let height = (source_rect[1] + source_height).min(texture_size) - y0;
            if width > 0. && height > 0. {
                let px = step / blocks_per_pixel;
                draw.sprite(
                    IMAGE,
                    [x0, y0, width, height],
                    [
                        x + (x0 - source_rect[0]) * px,
                        y + (y0 - source_rect[1]) * px,
                        width * px,
                        height * px,
                    ],
                    None,
                );
            }
        } else if (source_x - texture_size / 2.)
            .abs()
            .max((source_y - texture_size / 2.).abs())
            + source_width * 0.708
            < texture_size / 2.
        {
            ROTATION.set(Some([sin, cos]));
            draw.sprite(IMAGE, source_rect, rect, None);
            ROTATION.set(None);
        }
    }
    if full && map.grid {
        draw_grid(draw, [map_width, map_height], center, blocks_per_pixel);
    }
    let project = |[bx, bz]: Position| {
        let [dx, dz] = rotate((bx - center[0]) as f32, (bz - center[1]) as f32);
        [
            x + map_width / 2. + dx / blocks_per_pixel,
            y + map_height / 2. + dz / blocks_per_pixel,
        ]
    };
    let inside = |[u, v]: [f32; 2]| {
        u >= x + 4. && u < x + map_width - 4. && v >= y + 4. && v < y + map_height - 4.
    };
    let mut marker = |pos: GridPosition, name: &str, color: u32| {
        let [u, v] = project(pos.map(|v| v as f64 + 0.5));
        if !inside([u, v]) {
            return;
        }
        draw.fill([u - 2., v - 2., 5., 5.], 0xdd000000);
        draw.fill([u - 1., v - 1., 3., 3.], color);
        if full && v > y + 13. {
            let tw = draw.text_width(name);
            draw.text(
                name,
                [
                    (u - tw / 2.).clamp(1., (screen_width - tw - 1.).max(1.)),
                    v - 12.,
                ],
                color,
                true,
            );
        }
    };
    {
        let session = data();
        if session.prefs.on(Points) && !(full && map.hide_points) {
            for point in session
                .points
                .iter()
                .filter(|p| p.world == map.world && p.dim == map.dim)
            {
                marker(
                    [point.xyz[0].floor() as i32, point.xyz[2].floor() as i32],
                    &point.label,
                    0xff65e9ff,
                );
            }
        }
        if session.prefs.on(Death)
            && let Some(dead) = host
                .local_player()
                .and_then(|p| p.last_death_location(host))
            && dead.dimension().to_string() == map.dim
        {
            let b = dead.pos();
            marker([b.x, b.z], "Last death", 0xffff6357);
        }
    }
    let [u, v] = project(player);
    if inside([u, v]) {
        draw_player(draw, [u, v], rotating, yaw);
    }
    if let Some(mouse) = mouse {
        let [dx, dz] = map.offset(mouse);
        let pos = format!(
            "X {}   Z {}",
            (center[0] + (dx * blocks_per_pixel) as f64).floor() as i32,
            (center[1] + (dz * blocks_per_pixel) as f64).floor() as i32
        );
        map.controls(draw, mouse, &pos);
    } else {
        let py = host
            .local_player()
            .and_then(|p| p.entity().position(host))
            .map_or(map.feet, |p| p[1].floor() as i32);
        let coords = format!("{}, {}, {}", map.player[0], py, map.player[1]);
        let cx = x + map_width / 2.;
        let cy = y + map_height / 2.;
        for (name, dx, dz) in [("N", 0., -1.), ("E", 1., 0.), ("S", 0., 1.), ("W", -1., 0.)] {
            let [rx, ry] = rotate(dx, dz);
            let edge = (map_width / 2. + 1.5) / rx.abs().max(ry.abs());
            label(draw, name, cx + rx * edge, cy + ry * edge, 0.76, 0xffffffff);
        }
        let scale = (map_width / label_width(&coords)).min(0.82);
        label(draw, &coords, cx, y + map_height + 11., scale, 0xffffffff);
        if map.band.is_some() {
            label(
                draw,
                &format!("Y {}", map.top),
                x + 14.,
                y + 6.,
                0.65,
                0xffffe4ab,
            );
        }
    }
}
thread_local! {
    static ROTATION: std::cell::Cell<Option<[f32;2]>> = const { std::cell::Cell::new(None) };
}

pub fn map_rotation() -> Option<[f32; 2]> {
    ROTATION.get()
}

fn draw_grid(
    draw: &mut dyn DrawContext,
    [map_width, map_height]: [f32; 2],
    center: Position,
    blocks_per_pixel: f32,
) {
    let stride = if blocks_per_pixel > 3. { 128. } else { 16. };
    for axis in 0..2 {
        let mut pos = ([map_width, map_height][axis] / 2.
            - center[axis].rem_euclid(stride) as f32 / blocks_per_pixel)
            .rem_euclid(stride as f32 / blocks_per_pixel);
        while pos < [map_width, map_height][axis] {
            draw.fill(
                if axis == 0 {
                    [pos, 0., 0.5, map_height]
                } else {
                    [0., pos, map_width, 0.5]
                },
                0x55ffffff,
            );
            pos += stride as f32 / blocks_per_pixel;
        }
    }
}

fn draw_player(draw: &mut dyn DrawContext, [u, v]: [f32; 2], rotating: bool, yaw: f32) {
    if !rotating {
        let (sin, cos) = yaw.sin_cos();
        let point = |forward: f32, right: f32| {
            [
                u - forward * sin - right * cos,
                v + forward * cos - right * sin,
            ]
        };
        for (tip, wing, tail, notch, ink) in [
            (3.8, 2.9, -2.7, -1.45, 0xff101115),
            (2.4, 1.75, -1.5, -0.65, 0xffffffff),
        ] {
            for sign in [-1., 1.] {
                let apex = point(tip, 0.);
                draw.quad(
                    [apex, point(tail, wing * sign), point(notch, 0.), apex],
                    ink,
                );
            }
        }
    } else {
        // The cross stays put when the map rotates
        for (r, color) in [(2.35, 0xb8452246), (1.85, 0xfffdfbff)] {
            draw.fill([u - r, v - 0.45, r * 2., 0.9], color);
            draw.fill([u - 0.45, v - r, 0.9, r * 2.], color);
        }
        draw.fill([u - 0.48, v - 0.48, 0.96, 0.96], 0xffd071b5);
    }
}

fn map_bounds(screen_width: f32, screen_height: f32, full: bool) -> [f32; 4] {
    let side = (screen_height * 0.32)
        .clamp(56., 94.)
        .min(screen_width * 0.27)
        .floor();
    if full {
        [0., 0., screen_width, screen_height]
    } else {
        let [u, v] = data().prefs.map_position;
        [
            (screen_width * u)
                .round()
                .clamp(6., (screen_width - side - 6.).max(6.)),
            (screen_height * v)
                .round()
                .clamp(6., (screen_height - side - 61.).max(6.)),
            side,
            side,
        ]
    }
}

fn draw_background(draw: &mut dyn DrawContext, rect: [f32; 4], full: bool) {
    let [x, y, map_width, map_height] = rect;
    if !full {
        // Close the bottom edge too
        draw.fill(
            [x - 3., y - 3., map_width + 6., map_height + 6.],
            0xff111115,
        );
        draw.fill_gradient(
            [x - 2.5, y - 2.5, map_width + 5., map_height + 5.],
            0xffdedede,
            0xff99999c,
        );
        draw.fill(
            [x - 1.5, y - 1.5, map_width + 3., map_height + 3.],
            0xff606164,
        );
        draw.fill(
            [x - 0.75, y - 0.75, map_width + 1.5, map_height + 1.5],
            0xff242428,
        );
    }
    draw.fill(rect, if full { 0xff050505 } else { 0xff151d26 });
}

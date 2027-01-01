use super::*;

fn location(host: &dyn ClientHost) -> Option<([f64; 3], String)> {
    let player = host.local_player()?;
    Some((
        player.entity().position(host)?,
        player.dimension(host)?.to_string(),
    ))
}

pub fn add(host: &dyn ClientHost) -> bool {
    if let Some((xyz, dim)) = location(host) {
        let mut session = data();
        let world = session.world.clone();
        if world.is_empty() || !xyz.iter().all(|value| value.is_finite()) {
            return false;
        }
        let label = Point::next_label(&session.points);
        session.points.push(Point {
            world,
            dim,
            xyz,
            label,
        });
        session.dirty = true;
        return true;
    }
    false
}

pub fn mark(host: &mut dyn ClientHost) {
    let message = if !add(host) {
        "Can't get your position rn"
    } else if data().read_only {
        "Waypoint added for this session"
    } else {
        "Waypoint added"
    };
    let _ = host.show_action_bar(Text::literal(message));
}

pub fn tick(host: &dyn ClientHost) {
    let mut session = data();
    session.tick += 1;
    let tick = session.tick;
    if session.world.is_empty() || tick % 100 == 0 {
        drop(session);
        let world = crate::maps::world_id(host);
        session = data();
        if let Some((_, name)) = world {
            session.world = name;
        }
    }
    if tick % 8 != 1 || !session.prefs.on(Light) {
        return;
    }
    let radius = session.prefs.radius;
    drop(session);
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(pos) = player.entity().position(host) else {
        return;
    };
    let Some(level) = player.level(host) else {
        return;
    };
    let [x, y, z] = pos.map(|n| n.floor() as i32);
    let mut dark_spots = vec![];
    for block_x in x - radius..=x + radius {
        for block_z in z - radius..=z + radius {
            for block_y in [y, y - 1, y + 1] {
                if level.brightness(host, LightLayer::Block, [block_x, block_y, block_z]) != Some(0)
                {
                    continue;
                }
                if host
                    .block_collision([block_x, block_y - 1, block_z])
                    .iter()
                    .any(|v| v[4] >= 0.99)
                    && [block_y, block_y + 1].iter().all(|&check_y| {
                        level
                            .block_state(host, [block_x, check_y, block_z])
                            .is_some_and(|state| {
                                matches!(
                                    state.block().id(host).as_str(),
                                    "minecraft:air" | "minecraft:cave_air"
                                )
                            })
                    })
                {
                    dark_spots.push([
                        block_x as f64 + 0.5,
                        block_y as f64 + 0.04,
                        block_z as f64 + 0.5,
                    ]);
                    break;
                }
            }
        }
    }
    data().dark_spots = dark_spots;
}

fn freecam_origin() -> Option<[f64; 3]> {
    let state = Mod.state();
    if !state.freecam_enabled {
        return None;
    }
    state.camera.as_ref().map(|(cam, _)| cam.position)
}

pub fn world(host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
    if !matches!(event.stage, RenderLevelStage::AfterLevel) {
        return;
    }
    let Some((pos, dim)) = location(host) else {
        return;
    };
    let camera = freecam_origin();
    let origin = camera.unwrap_or(pos);
    let session = data();
    let prefs = &session.prefs;
    if prefs.on(Photo) && prefs.layers[0] {
        return;
    }
    let mut lines = vec![];
    if prefs.on(Chunks) {
        let [x, y, z] = pos.map(|v| v.floor());
        let (chunk_x, chunk_z) = (x.div_euclid(16.) * 16., z.div_euclid(16.) * 16.);
        let mut line = |from, to| {
            lines.push(WorldLine::new(
                from,
                to,
                COLORS[prefs.color],
                1.5,
                WorldDepth::Tested,
            ))
        };
        for i in [0., 16.] {
            for j in 0..=8 {
                let t = y - 2. + j as f64 + 0.05;
                line([chunk_x + i, t, chunk_z], [chunk_x + i, t, chunk_z + 16.]);
                line([chunk_x, t, chunk_z + i], [chunk_x + 16., t, chunk_z + i]);
            }
            for j in 0..=8 {
                let k = j as f64 * 2.;
                line(
                    [chunk_x + i, y - 2., chunk_z + k],
                    [chunk_x + i, y + 6., chunk_z + k],
                );
                line(
                    [chunk_x + k, y - 2., chunk_z + i],
                    [chunk_x + k, y + 6., chunk_z + i],
                );
            }
        }
    }
    if prefs.on(Light) {
        for &[x, y, z] in &session.dark_spots {
            for k in [-0.3, 0.3] {
                lines.push(WorldLine::new(
                    [x - 0.3, y, z - k],
                    [x + 0.3, y, z + k],
                    0xffff3838,
                    2.,
                    WorldDepth::Tested,
                ));
            }
        }
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
    let mut marker = |position: [f64; 3], name: &str, color| {
        let [x, y, z] = position;
        let distance = (origin[0] - x).hypot(origin[2] - z).hypot(origin[1] - y);
        let _ = event.draw.text(
            &WorldText::new(
                [x, y + 2., z],
                format!("{name}  {distance:.0}m"),
                color,
                WorldDepth::ThroughWalls,
            )
            .background()
            .scale_with_distance(),
        );
    };
    if prefs.on(Points) {
        for point in session
            .points
            .iter()
            .filter(|v| v.world == session.world && v.dim == dim)
            .take(64)
        {
            marker(point.xyz, &point.label, 0xff74eaff);
        }
    }
    if prefs.on(Marker) && camera.is_some() {
        marker(pos, "Player", 0xffffdc62);
    }
}

// Draw this on the HUD so the marker stays visible past render distance
// Use yaw when it's behind you
fn death_marker(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(death) = player.last_death_location(host) else {
        return;
    };
    let Some((pos, dim)) = location(host) else {
        return;
    };
    if death.dimension().to_string() != dim {
        return;
    }
    let origin = freecam_origin().unwrap_or(pos);
    let b = death.pos();
    let [x, y, z] = [b.x as f64 + 0.5, b.y as f64, b.z as f64 + 0.5];
    let distance = (origin[0] - x).hypot(origin[2] - z).hypot(origin[1] - y);
    let mut label = format!("Last death  {distance:.0}m");
    let [screen_width, height] = draw.size();
    let mut center = [screen_width / 2., height / 2.];
    if let Some([u, v, _]) = host.project([x, y + 2., z]) {
        center = [(1. + u) * screen_width / 2., (1. - v) * height / 2.];
        let margin = draw.text_width(&label) / 2. + 7.;
        if center[1] < 9. {
            label.insert_str(0, "^ ");
        } else if center[1] > height - 49. {
            label.insert_str(0, "v ");
        } else if center[0] < margin {
            label.insert_str(0, "< ");
        } else if center[0] > screen_width - margin {
            label.push_str(" >");
        }
    } else if let Some(cam) = host.camera() {
        let (sin, cos) = (cam.yaw as f64).to_radians().sin_cos();
        let side = -(x - cam.position[0]) * cos - (z - cam.position[2]) * sin;
        let forward = -(x - cam.position[0]) * sin + (z - cam.position[2]) * cos;
        if forward >= 0. || side.hypot(forward) < 0.5 {
            if y + 2. >= cam.position[1] + cam.eye_height as f64 {
                center[1] = 0.;
                label.insert_str(0, "^ ");
            } else {
                center[1] = height;
                label.insert_str(0, "v ");
            }
        } else if side < 0. {
            center[0] = 0.;
            label.insert_str(0, "< Behind  ");
        } else {
            center[0] = screen_width;
            label.push_str("  Behind >");
        }
    } else {
        return;
    }
    let width = draw.text_width(&label) + 6.;
    let left = (center[0] - width / 2.)
        .clamp(4., (screen_width - width - 4.).max(4.))
        .floor();
    let top = (center[1] - 6.).clamp(3., (height - 55.).max(3.)).floor();
    draw.fill([left, top, width, 13.], 0xaa100606);
    draw.text(&label, [left + 3., top + 2.], 0xffff6955, true);
}

pub fn draw(host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
    if event.gui_hidden || !host.playing() {
        return;
    }
    let show = {
        let session = data();
        let prefs = &session.prefs;
        prefs.on(Death) && !(prefs.on(Photo) && prefs.layers[0])
    };
    if show {
        death_marker(host, event.batch);
    }
}

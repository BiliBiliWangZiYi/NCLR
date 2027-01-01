use super::{ASIAN, HARNESSED, PACK_VISUALS, SITTING, STEPPE, tusks};
use mod_api::{AttachmentHolder, AttachmentQueries, BlockEntityDrawContext, ClientHost, RenderLivingPostEvent};
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}};

thread_local! {
    static GEAR: RefCell<BTreeMap<u32, (i64, i64, Option<u32>)>> = const { RefCell::new(BTreeMap::new()) };
    static KNEEL: RefCell<BTreeMap<u32, (f32, f32)>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn update_client(host: &dyn ClientHost) {
    let mut gear = BTreeMap::<u32, (i64, i64, Option<u32>)>::new();
    if let Ok(rows) = host.query(&HARNESSED) {
        for row in rows.iter().filter_map(Result::ok) {
            if let AttachmentHolder::Entity(body) = row.holder {
                gear.entry(body.id()).or_default().0 = *row.value;
            }
        }
    }
    if let Ok(rows) = host.query(&PACK_VISUALS) {
        for row in rows.iter().filter_map(Result::ok) {
            if let AttachmentHolder::Entity(body) = row.holder {
                gear.entry(body.id()).or_default().1 = *row.value;
            }
        }
    }
    if let Ok(rows) = host.query(tusks::attachment()) {
        for row in rows.iter().filter_map(Result::ok) {
            if let AttachmentHolder::Entity(body) = row.holder {
                gear.entry(body.id()).or_default().2 = tusks::color(*row.value);
            }
        }
    }
    GEAR.with_borrow_mut(|current| *current = gear);

    let mut sitting = BTreeSet::new();
    if let Ok(rows) = host.query(&SITTING) {
        for row in rows.iter().filter_map(Result::ok) {
            if let AttachmentHolder::Entity(body) = row.holder && *row.value != 0 {
                sitting.insert(body.id());
            }
        }
    }
    KNEEL.with_borrow_mut(|poses| {
        poses.retain(|&id, (before, after)| {
            *before = *after;
            if sitting.remove(&id) { *after = (*after + 0.2).min(1.0); }
            else { *after = (*after - 0.2).max(0.0); }
            *before > 0.0 || *after > 0.0
        });
        poses.extend(sitting.into_iter().map(|id| (id, (0.0, 0.2))));
    });
}

pub fn kneel(id: u32, partial: f32) -> f32 {
    KNEEL.with_borrow(|poses| poses.get(&id).map_or(0.0, |&(a, b)| a + (b - a) * partial.clamp(0.0, 1.0)))
}

pub fn lower_body(draw: &mut dyn BlockEntityDrawContext, kneel: f32) {
    draw.translate([0.0, -0.49 * kneel, 0.0]);
}

pub fn render_gear(event: &mut RenderLivingPostEvent<'_>) {
    let Some((harness, packs, tusks)) = GEAR.with_borrow(|gear| gear.get(&event.entity.id).copied()) else { return; };
    if event.entity.baby { return; }
    let kind = event.entity.kind;
    let scale = match kind {
        ASIAN => 2.4 / 2.10,
        STEPPE => 3.6 / 2.19,
        "mocreatures_horizon:mammoth_woolly" => 3.0 / 2.19,
        _ => 3.0 / 2.10,
    };
    let draw: &mut dyn BlockEntityDrawContext = event.draw;
    let cube = crate::color_box;
    draw.push();
    draw.scale([scale; 3]);
    if event.entity.death_time > 0 {
        draw.rotate_about([0.0, 0.0, 1.0],
            ((event.entity.death_time as f32 + event.entity.partial) / 20.0).clamp(0.0, 1.0) * 90.0,
            [0.0, 1.1, 0.0]);
    }
    lower_body(draw, kneel(event.entity.id, event.entity.partial));
    if let Some(color) = tusks {
        let tip = if matches!(kind, STEPPE | "mocreatures_horizon:mammoth_woolly") { 1.91 } else { 1.72 };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], (-event.entity.head_yaw).clamp(-28.0, 28.0), [0.0, 1.6, 0.64]);
        for side in [-1.0_f32, 1.0] {
            let x = 0.34 * side;
            cube(draw, [x - 0.082, 1.14, 1.31], [x + 0.082, 1.46, tip - 0.08], color);
            cube(draw, [x - 0.063, 1.18, tip - 0.10], [x + 0.063, 1.35, tip + 0.18], color);
            cube(draw, [x - 0.088, 1.13, 1.42], [x + 0.088, 1.47, 1.50], 0x5b3926);
        }
        draw.pop();
    }
    if harness == 0 { draw.pop(); return; }
    let leather = 0x6d4227;
    let gold = 0xe0aa3c;
    let wood = 0x9a693c;
    for z in [-0.83, 0.29] {
        cube(draw, [-0.715, 2.05, z], [0.715, 2.10, z + 0.13], leather);
        for side in [-1.0_f32, 1.0] {
            let x = 0.70 * side;
            cube(draw, [x - 0.05, 1.23, z], [x + 0.05, 2.05, z + 0.13], leather);
            cube(draw, [x - 0.066, 1.60, z - 0.02], [x + 0.066, 1.73, z + 0.15], gold);
        }
    }
    if kind == ASIAN && harness >= 2 {
        let red = 0xa82b36;
        cube(draw, [-0.74, 2.10, -0.91], [0.74, 2.16, 0.48], red);
        for x in [-0.77, 0.68] {
            cube(draw, [x, 1.31, -0.91], [x + 0.09, 2.10, 0.48], red);
            cube(draw, [x, 1.28, -0.92], [x + 0.10, 1.37, 0.49], gold);
        }
        cube(draw, [-0.33, 2.10, 0.86], [0.33, 2.18, 1.18], red);
    }
    if harness == 3 {
        cube(draw, [-0.83, 2.19, -0.93], [0.83, 2.32, 0.50], wood);
        for x in [-0.83, 0.72] {
            for z in [-0.93, 0.39] {
                let height = if kind == ASIAN { 2.99 } else { 2.58 };
                cube(draw, [x, 2.32, z], [x + 0.11, height, z + 0.11], wood);
            }
            cube(draw, [x, 2.54, -0.93], [x + 0.10, 2.62, 0.50], wood);
        }
        if kind == ASIAN {
            cube(draw, [-0.93, 2.94, -1.00], [0.93, 3.05, 0.57], gold);
            cube(draw, [-0.84, 3.05, -0.93], [0.84, 3.15, 0.50], 0xa82b36);
        }
    }
    for index in 0..packs {
        let x = if index % 2 == 0 { -1.05 } else { 0.69 };
        let z = if index < 2 { -0.54 } else { -1.09 };
        cube(draw, [x, 1.33, z], [x + 0.36, 1.91, z + 0.51], wood);
        cube(draw, [x - 0.01, 1.55, z - 0.01], [x + 0.37, 1.62, z + 0.52], leather);
    }
    draw.pop();
}

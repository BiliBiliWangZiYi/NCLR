//! Thin helpers bridging `rules` and Horizon 26.4.1 host traits.

use crate::rules::{
    AnalyserConfig, AnalyserMode, ColorData, GlobalPos, LinkFlag, NetworkData, NodeFlag,
    OverlayPlan, TickConfig, FALLBACK_SCAN_MAX_NODES,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering cleanly from poison.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve an item stack's registry ID string (e.g. `"ae2netanalyser:network_analyser"`).
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Resolve a block's registry ID string at `pos`.
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let key = level.block(host, pos)?;
    Some(key.id(host))
}

fn decode_mode_from_tag(tag: &Tag) -> Option<AnalyserMode> {
    match tag {
        Tag::String(js) => AnalyserMode::parse(&String::from_utf16_lossy(&js.0)),
        _ => None,
    }
}

/// Encode `AnalyserConfig` to an NBT compound matching component `ae2netanalyser:analyzer_config`.
pub fn encode_analyser_config(cfg: &AnalyserConfig) -> Compound {
    let mut root = Compound::new();
    root.insert("mode".into(), Tag::String(cfg.mode.serialized_name().into()));
    root.insert("node_size".into(), Tag::Float(cfg.node_size.to_bits()));
    let mut colors = Compound::new();
    for flag in NodeFlag::ALL {
        let key = format!("node_{}", flag.serialized_name().to_ascii_lowercase());
        colors.insert(
            key.as_str().into(),
            Tag::Int(cfg.color_for_node(flag).to_argb_u32() as i32),
        );
    }
    for flag in LinkFlag::ALL {
        let key = format!("link_{}", flag.serialized_name().to_ascii_lowercase());
        colors.insert(
            key.as_str().into(),
            Tag::Int(cfg.color_for_link(flag).to_argb_u32() as i32),
        );
    }
    root.insert("colors".into(), Tag::Compound(colors));
    root
}

/// Decode `AnalyserConfig` from an NBT compound, falling back to defaults for missing keys.
pub fn decode_analyser_config(nbt: &Compound) -> AnalyserConfig {
    let mut cfg = AnalyserConfig::default();
    if let Some(tag) = nbt.get(&"mode".into())
        && let Some(parsed) = decode_mode_from_tag(tag)
    {
        cfg.mode = parsed;
    }
    if let Some(Tag::Float(bits)) = nbt.get(&"node_size".into()) {
        cfg.set_node_size(f32::from_bits(*bits));
    }
    if let Some(Tag::Compound(colors)) = nbt.get(&"colors".into()) {
        let from_argb = |v: i32| {
            let u = v as u32;
            ColorData::new(
                ((u >> 24) & 0xFF) as f32 / 255.0,
                ((u >> 16) & 0xFF) as f32 / 255.0,
                ((u >> 8) & 0xFF) as f32 / 255.0,
                (u & 0xFF) as f32 / 255.0,
            )
        };
        for flag in NodeFlag::ALL {
            let key = format!("node_{}", flag.serialized_name().to_ascii_lowercase());
            if let Some(Tag::Int(argb)) = colors.get(&key.as_str().into()) {
                cfg.set_node_color(flag, from_argb(*argb));
            }
        }
        for flag in LinkFlag::ALL {
            let key = format!("link_{}", flag.serialized_name().to_ascii_lowercase());
            if let Some(Tag::Int(argb)) = colors.get(&key.as_str().into()) {
                cfg.set_link_color(flag, from_argb(*argb));
            }
        }
    }
    cfg
}

/// Encode `TickConfig` to an NBT compound matching component `ae2netanalyser:tick_config`.
pub fn encode_tick_config(cfg: &TickConfig) -> Compound {
    let mut root = Compound::new();
    root.insert("duration".into(), Tag::Int(cfg.duration_secs as i32));
    root.insert("op1".into(), Tag::Byte(i8::from(cfg.op1)));
    root.insert("op2".into(), Tag::Byte(i8::from(cfg.op2)));
    root.insert("op3".into(), Tag::Byte(i8::from(cfg.op3)));
    root.insert("op4".into(), Tag::Byte(i8::from(cfg.op4)));
    root
}

/// Decode `TickConfig` from an NBT compound.
pub fn decode_tick_config(nbt: &Compound) -> TickConfig {
    let mut cfg = TickConfig::default();
    if let Some(Tag::Int(dur)) = nbt.get(&"duration".into())
        && *dur > 0
    {
        cfg.set_duration(*dur as u32);
    }
    let read_bool = |key: &str, default: bool| match nbt.get(&key.into()) {
        Some(Tag::Byte(b)) => *b != 0,
        _ => default,
    };
    cfg.op1 = read_bool("op1", cfg.op1);
    cfg.op2 = read_bool("op2", cfg.op2);
    cfg.op3 = read_bool("op3", cfg.op3);
    cfg.op4 = read_bool("op4", cfg.op4);
    cfg
}

/// Wrapper implementing `mod_api::Component` for raw NBT compound components.
pub struct NbtCompound(pub &'static str);

impl Component for NbtCompound {
    type Value = Compound;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// Read `AnalyserConfig` from an item stack component, if present.
pub fn read_analyser_config(stack: &ItemStack, comp_id: &'static str) -> Option<AnalyserConfig> {
    let nbt = stack.get(&NbtCompound(comp_id))?;
    Some(decode_analyser_config(&nbt))
}

/// Read `TickConfig` from an item stack component, if present.
pub fn read_tick_config(stack: &ItemStack, comp_id: &'static str) -> Option<TickConfig> {
    let nbt = stack.get(&NbtCompound(comp_id))?;
    Some(decode_tick_config(&nbt))
}

/// Persist an NBT compound component onto the item in `player`'s `hand`.
pub fn set_hand_component(
    host: &mut dyn ServerHost,
    player: u128,
    hand: Hand,
    comp_id: &'static str,
    nbt: Compound,
) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(mut stack) = living.hand_item(host, hand) else {
        return false;
    };
    if stack.set(&NbtCompound(comp_id), nbt).is_err() {
        return false;
    }
    living.set_hand_item(host, hand, Some(stack)).is_ok()
}

/// Read `GlobalPos` from an item stack component, if present.
pub fn read_global_pos(stack: &ItemStack, comp_id: &'static str) -> Option<GlobalPos> {
    let nbt = stack.get(&NbtCompound(comp_id))?;
    decode_global_pos(&nbt)
}

/// Encode `GlobalPos` to NBT.
pub fn encode_global_pos(pos: &GlobalPos) -> Compound {
    let mut root = Compound::new();
    root.insert("dimension".into(), Tag::String(pos.dimension.as_str().into()));
    root.insert("x".into(), Tag::Int(pos.pos[0]));
    root.insert("y".into(), Tag::Int(pos.pos[1]));
    root.insert("z".into(), Tag::Int(pos.pos[2]));
    root
}

/// Decode `GlobalPos` from NBT.
pub fn decode_global_pos(nbt: &Compound) -> Option<GlobalPos> {
    let Tag::String(dim_js) = nbt.get(&"dimension".into())? else {
        return None;
    };
    let (Some(Tag::Int(x)), Some(Tag::Int(y)), Some(Tag::Int(z))) = (
        nbt.get(&"x".into()),
        nbt.get(&"y".into()),
        nbt.get(&"z".into()),
    ) else {
        return None;
    };
    Some(GlobalPos::new(
        String::from_utf16_lossy(&dim_js.0),
        [*x, *y, *z],
    ))
}

/// Match upstream `RequestBox.checkPermission`: allow singleplayer owner or op (`level >= 1`).
pub fn player_can_profile(host: &dyn ServerHost, player: u128) -> bool {
    let Some(p) = host.player(player) else {
        return false;
    };
    p.is_singleplayer_owner(host) || p.permission_level(host).unwrap_or(0) >= 1
}

/// Scan connected AE2-family blocks adjacent to `origin` in `level`.
pub fn scan_level_network(host: &dyn Host, level: LevelRef, origin: [i32; 3]) -> NetworkData {
    crate::rules::build_network_data_from_scan(origin, FALLBACK_SCAN_MAX_NODES, |pos| {
        block_id_at(host, level, pos)
    })
}

/// Convert a `LevelDimension` to its canonical dimension ID string.
pub fn level_dimension_id(dim: LevelDimension, fallback: &str) -> String {
    match dim {
        LevelDimension::Overworld => "minecraft:overworld".to_owned(),
        LevelDimension::Nether => "minecraft:the_nether".to_owned(),
        LevelDimension::End => "minecraft:the_end".to_owned(),
        _ => fallback.to_owned(),
    }
}

/// Render a pure `OverlayPlan` onto Horizon's `WorldDrawContext`.
pub fn submit_overlay_plan(draw: &mut dyn WorldDrawContext, plan: &OverlayPlan) {
    let mut quads = Vec::with_capacity(plan.boxes.len() * 6);
    let mut lines = Vec::with_capacity(plan.lines.len() + plan.boxes.len() * 12);
    let depth = WorldDepth::ThroughWalls;

    for b in &plan.boxes {
        let [cx, cy, cz] = b.center;
        let h = b.half_extent;
        let x0 = cx - h;
        let x1 = cx + h;
        let y0 = cy - h;
        let y1 = cy + h;
        let z0 = cz - h;
        let z1 = cz + h;

        let faces = [
            [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            [[x1, y0, z1], [x0, y0, z1], [x0, y1, z1], [x1, y1, z1]],
            [[x0, y0, z1], [x0, y0, z0], [x0, y1, z0], [x0, y1, z1]],
            [[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]],
            [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
        ];
        for corners in faces {
            quads.push(WorldQuad::new(corners, b.argb, depth));
        }

        let outline_color = (b.argb & 0x00FF_FFFF) | 0xFF00_0000;
        let c = [
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y0, z1],
            [x0, y0, z1],
            [x0, y1, z0],
            [x1, y1, z0],
            [x1, y1, z1],
            [x0, y1, z1],
        ];
        let edges = [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        for (i, j) in edges {
            lines.push(WorldLine::new(c[i], c[j], outline_color, 1.5, depth));
        }
    }

    for l in &plan.lines {
        lines.push(WorldLine::new(l.from, l.to, l.argb, l.width, depth));
    }

    if !quads.is_empty() {
        let _ = draw.quads(&quads);
    }
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
    for label in &plan.labels {
        let wt = WorldText::new(label.at, label.text.clone(), label.argb, depth)
            .scale(0.85)
            .background();
        let _ = draw.text(&wt);
    }
}

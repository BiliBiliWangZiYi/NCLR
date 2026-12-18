//! Convert the original Join Game registry codec into the 1.20.2
//! configuration stream. The next packet after Finish is always the login.
use super::*;

const TYPES: &str = "minecraft:dimension_type";
const BIOMES: &str = "minecraft:worldgen/biome";
const DIMENSIONS: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];

#[derive(Default)]
pub(super) struct World {
    dimensions: Vec<(String, String, i32, i32, bool)>,
    pub(super) biome_ids: Vec<i32>,
    pub(super) biome_count: usize,
    pub(super) sections: usize,
    pub(super) min_y: i32,
    pub(super) sky: bool,
    pub(super) spawn_seen: bool,
    pub(super) lights: std::collections::HashMap<(i32, i32), Vec<u8>>,
    pub(super) loaded: std::collections::HashSet<(i32, i32)>,
    pub(super) positioned: bool,
    pub(super) early_bounds: Option<([i32; 2], [i32; 2])>,
}

fn name(tag: &Tag, key: &str) -> Option<String> {
    match tag.get(key) {
        Some(Tag::String(v)) => Some(v.to_string_lossy()),
        _ => None,
    }
}
fn integer(tag: &Tag, key: &str, default: i32) -> i32 {
    match tag.get(key) {
        Some(Tag::Int(v)) => *v,
        _ => default,
    }
}
fn dimension(id: i32) -> &'static str {
    match id {
        -1 => DIMENSIONS[1],
        1 => DIMENSIONS[2],
        _ => DIMENSIONS[0],
    }
}
fn registry(kind: &str, names: &[&str]) -> Tag {
    let values = names
        .iter()
        .enumerate()
        .map(|(id, &key)| {
            let element = if kind == TYPES {
                Tag::compound([
                    ("min_y", Tag::Int(0)),
                    ("height", Tag::Int(256)),
                    ("logical_height", Tag::Int(if id == 1 { 128 } else { 256 })),
                    ("has_skylight", Tag::Byte(i8::from(id == 0))),
                    ("has_ceiling", Tag::Byte(i8::from(id == 1))),
                    ("effects", Tag::String(key.into())),
                ])
            } else {
                Tag::Compound(Default::default())
            };
            Tag::compound([
                ("id", Tag::Int(id as i32)),
                ("name", Tag::String(key.into())),
                ("element", element),
            ])
        })
        .collect();
    Tag::compound([
        ("type", Tag::String(kind.into())),
        ("value", Tag::List(values)),
    ])
}

impl World {
    fn registries(&mut self, p: i32, mut codec: Tag) -> Result<Tag> {
        if p < 751 {
            codec = Tag::compound([
                (TYPES, registry(TYPES, &DIMENSIONS)),
                (BIOMES, registry(BIOMES, tables::BIOMES)),
            ]);
        }
        let Some(Tag::List(dims)) = codec.get_mut(TYPES).and_then(|t| t.get_mut("value")) else {
            return Err(fail("missing dimension types"));
        };
        self.dimensions.clear();
        for entry in dims {
            let key = name(entry, "name").ok_or_else(|| fail("missing dimension name"))?;
            let Some(Tag::Compound(data)) = entry.get_mut("element") else {
                return Err(fail("missing dimension data"));
            };
            if p < 755 {
                data.insert("height".into(), Tag::Int(256));
                data.insert("min_y".into(), Tag::Int(0));
            }
            let data = entry.get("element").unwrap();
            let height = integer(data, "height", 256);
            let min = integer(data, "min_y", 0);
            if !(16..=4064).contains(&height)
                || height % 16 != 0
                || min % 16 != 0
                || !(-2032..=2032).contains(&min)
            {
                return Err(fail("invalid dimension height"));
            }
            let effects = name(data, "effects").unwrap_or_else(|| key.clone());
            let sky = matches!(data.get("has_skylight"), Some(Tag::Byte(1)));
            self.dimensions.push((key, effects, height, min, sky));
        }
        let Some(Tag::List(biomes)) = codec.get_mut(BIOMES).and_then(|t| t.get_mut("value")) else {
            return Err(fail("missing biome registry"));
        };
        if biomes.is_empty() || biomes.len() > 65536 {
            return Err(fail("invalid biome registry size"));
        }
        self.biome_count = biomes.len();
        self.biome_ids.clear();
        // Older servers deliberately leave holes for legacy biome numbers.
        // Compact those numbers once and translate the biome array on each chunk.
        if (751..757).contains(&p) {
            for (new, entry) in biomes.iter_mut().enumerate() {
                let Some(Tag::Int(old)) = entry.get_mut("id") else {
                    return Err(fail("missing biome id"));
                };
                if !(0..=65535).contains(old) {
                    return Err(fail("invalid biome id"));
                }
                let i = *old as usize;
                if self.biome_ids.len() <= i {
                    self.biome_ids.resize(i + 1, -1);
                }
                if self.biome_ids[i] != -1 {
                    return Err(fail("duplicate biome id"));
                }
                self.biome_ids[i] = new as i32;
                *old = new as i32;
            }
        }
        Ok(codec)
    }
    fn set_dimension(
        &mut self,
        r: &mut Reader<'_>,
        p: i32,
        initial: bool,
    ) -> Result<(String, String)> {
        let (kind, world) = if p < 735 {
            let id = if initial && p < 108 {
                i32::from(r.i8()?)
            } else {
                r.i32()?
            };
            (dimension(id).to_string(), dimension(id).to_string())
        } else if (751..759).contains(&p) {
            let inline = r.named_nbt()?;
            let world = r.string(32767)?;
            let effect = name(&inline, "effects").unwrap_or_else(|| world.clone());
            let kind = self
                .dimensions
                .iter()
                .find(|d| d.0 == world && d.1 == effect)
                .or_else(|| {
                    self.dimensions.iter().find(|d| {
                        d.1 == effect
                            && d.2 == integer(&inline, "height", 256)
                            && d.3 == integer(&inline, "min_y", 0)
                    })
                })
                .ok_or_else(|| fail("unknown inline dimension"))?
                .0
                .clone();
            (kind, world)
        } else {
            (r.string(32767)?, r.string(32767)?)
        };
        let (_, _, height, min, sky) = self
            .dimensions
            .iter()
            .find(|d| d.0 == kind)
            .ok_or_else(|| fail("unknown dimension type"))?;
        self.sections = (*height / 16) as usize;
        self.min_y = *min;
        self.sky = *sky;
        self.spawn_seen = false;
        self.positioned = false;
        self.early_bounds = None;
        self.lights.clear();
        self.loaded.clear();
        Ok((kind, world))
    }
}

fn spawn_tail(p: i32, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let died = p >= 759 && r.bool()?;
    w.bool(died);
    if died {
        w.string(&r.string(32767)?);
        w.i64(r.i64()?);
    }
    w.varint(if p >= 763 { r.varint()? } else { 0 });
    if r.remaining() != 0 {
        return Err(fail("trailing spawn info"));
    }
    Ok(())
}

impl Bridge {
    pub(super) fn join(&mut self, payload: &[u8], initial: bool) -> Result<Packets> {
        let p = self.p;
        let mut r = Reader::new(payload);
        let mut w = Writer::new();
        let mut result = Vec::new();
        self.player = r.i32()?;
        self.actors = Default::default();
        self.inventory = Default::default();
        w.i32(self.player);
        let hardcore = p >= 751 && r.bool()?;
        let mode = r.u8()?;
        w.bool(hardcore || mode & 8 != 0);
        let previous = if p >= 735 { r.i8()? } else { -1 };
        let codec = if p >= 735 {
            let n = r.count(4096)?;
            w.varint(n as i32);
            for _ in 0..n {
                w.string(&r.string(32767)?);
            }
            r.named_nbt()?
        } else {
            w.varint(3);
            for name in DIMENSIONS {
                w.string(name);
            }
            Tag::End
        };
        let codec = self.world.registries(p, codec)?;
        let (kind, world) = self.world.set_dimension(&mut r, p, true)?;
        let difficulty = if p < 477 { Some(r.u8()?) } else { None };
        let seed = if p >= 573 { r.i64()? } else { 0 };
        let limit = if p >= 751 {
            r.varint()?
        } else {
            i32::from(r.u8()?)
        };
        let level = if p < 735 {
            r.string(64)?
        } else {
            String::new()
        };
        let view = if p >= 477 { r.varint()? } else { 10 };
        let simulation = if p >= 757 { r.varint()? } else { view };
        w.varint(limit);
        w.varint(view);
        w.varint(simulation);
        w.bool(p >= 47 && r.bool()?);
        w.bool(p < 573 || r.bool()?);
        w.bool(false);
        w.string(&kind);
        w.string(&world);
        w.i64(seed);
        w.u8(mode & 7);
        w.i8(previous);
        w.bool(if p >= 735 {
            r.bool()?
        } else {
            level == "debug_all_block_states"
        });
        w.bool(if p >= 735 { r.bool()? } else { level == "flat" });
        spawn_tail(p, &mut r, &mut w)?;
        if initial {
            let mut registries = Writer::new();
            registries.nbt(&codec);
            result.push((5, registries.data));
            // The pinned 1.20.2 codec uses id 3 for the clientbound
            // Finish Configuration packet. Sending id 2 leaves the session
            // in Configuration, so the first legacy Play packet is decoded
            // with the wrong state.
            result.push((
                crate::ids::configuration::clientbound::FINISH_CONFIGURATION,
                vec![],
            ));
        }
        result.push(packet("login", w.data));
        if let Some(value) = difficulty {
            result.push(packet("difficulty", vec![value, 0]));
        }
        Ok(result)
    }

    pub(super) fn respawn(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let (kind, world) = self.world.set_dimension(r, p, false)?;
        self.actors = Default::default();
        let mut w = Writer::new();
        w.string(&kind);
        w.string(&world);
        let difficulty = if p < 477 { Some(r.u8()?) } else { None };
        w.i64(if p >= 573 { r.i64()? } else { 0 });
        w.u8(r.u8()? & 7);
        let keep = if p >= 735 {
            w.i8(r.i8()?);
            w.bool(r.bool()?);
            w.bool(r.bool()?);
            r.u8()?
        } else {
            w.i8(-1);
            let level = r.string(64)?;
            w.bool(level == "debug_all_block_states");
            w.bool(level == "flat");
            0
        };
        spawn_tail(p, r, &mut w)?;
        w.u8(keep);
        let mut result = one("respawn", w);
        if let Some(value) = difficulty {
            result.push(packet("difficulty", vec![value, 0]));
        }
        Ok(result)
    }
}

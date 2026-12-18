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

struct Dimension {
    key: String,
    height: i32,
    min: i32,
    sky: bool,
    // Only 1.16.2–1.18.2 send a dimension compound instead of a key.
    inline: Option<Tag>,
}

#[derive(Default)]
pub(super) struct World {
    dimensions: Vec<Dimension>,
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
            if !crate::registry::DimensionType::valid_shape(min, height) {
                return Err(fail("invalid dimension height"));
            }
            let sky = matches!(data.get("has_skylight"), Some(Tag::Byte(1)));
            self.dimensions.push(Dimension {
                key,
                height,
                min,
                sky,
                inline: (751..759).contains(&p).then(|| data.clone()),
            });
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
            // A level key need not identify its dimension type. Match the
            // synchronized element first, then the closest compatible shape.
            let Tag::Compound(fields) = &inline else {
                return Err(fail("invalid inline dimension"));
            };
            let (height, min) = if p < 755 {
                (256, 0)
            } else {
                (
                    integer(&inline, "height", 256),
                    integer(&inline, "min_y", 0),
                )
            };
            let kind = self
                .dimensions
                .iter()
                .filter(|d| d.height == height && d.min == min)
                .max_by_key(|d| {
                    let Some(Tag::Compound(candidate)) = d.inline.as_ref() else {
                        return (false, 0, false);
                    };
                    (
                        candidate == fields,
                        fields
                            .iter()
                            .filter(|(k, v)| candidate.get(*k) == Some(*v))
                            .count(),
                        d.key == world,
                    )
                })
                .ok_or_else(|| fail("unknown inline dimension"))?
                .key
                .clone();
            (kind, world)
        } else {
            (r.string(32767)?, r.string(32767)?)
        };
        let dim = self
            .dimensions
            .iter()
            .find(|d| d.key == kind)
            .ok_or_else(|| fail("unknown dimension type"))?;
        self.sections = (dim.height / 16) as usize;
        self.min_y = dim.min;
        self.sky = dim.sky;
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
        // A proxy can send another Join Game without a new TCP login.
        // Re-enter configuration only if the synchronized registries changed.
        if initial || self.last_codec.as_ref() != Some(&codec) {
            if !initial {
                result.push(packet("start_configuration", vec![]));
            }
            let mut registries = Writer::new();
            registries.nbt(&codec);
            result.push(config_packet(cfg::REGISTRY_DATA, registries.data));
            result.push(config_packet(cfg::FINISH_CONFIGURATION, vec![]));
            self.last_codec = Some(codec);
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

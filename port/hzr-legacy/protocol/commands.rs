//! Brigadier command nodes used names until 1.19, then numeric parser ids.
//! The client needs the real tree to know which command arguments to sign.
use super::*;

fn parser(p: i32, r: &mut Reader<'_>, w: &mut Writer) -> Result<bool> {
    let id = if p < 759 {
        r.string(32767)?
    } else {
        let table = match p {
            759 | 760 => tables::PARSERS_759,
            761 => tables::PARSERS_761,
            _ => tables::PARSERS_764,
        };
        let Some(s) = by_id(table, r.varint()?) else {
            return Ok(false);
        };
        s.to_string()
    };
    let registry = match id.as_str() {
        "minecraft:mob_effect" => Some("minecraft:mob_effect"),
        "minecraft:entity_summon" => Some("minecraft:entity_type"),
        "minecraft:item_enchantment" => Some("minecraft:enchantment"),
        _ => None,
    };
    let key = match id.as_str() {
        "minecraft:nbt_compound_tag" => "minecraft:nbt",
        "minecraft:scoreboard_slot" => "minecraft:scoreboard_slot",
        "minecraft:range" => "minecraft:int_range",
        _ if registry.is_some() => "minecraft:resource",
        _ => &id,
    };
    let Some(n) = number(tables::PARSERS_764, key) else {
        return Ok(false);
    };
    w.varint(n);
    if let Some(name) = registry {
        w.string(name);
        return Ok(true);
    }
    match key {
        "brigadier:integer" | "brigadier:long" | "brigadier:float" | "brigadier:double" => {
            let flags = r.u8()?;
            w.u8(flags);
            let size = if matches!(key, "brigadier:integer" | "brigadier:float") {
                4
            } else {
                8
            };
            for flag in [1, 2] {
                if flags & flag != 0 {
                    w.bytes(r.bytes(size)?);
                }
            }
        }
        "brigadier:string" => w.varint(r.varint()?),
        "minecraft:entity" | "minecraft:score_holder" => w.u8(r.u8()?),
        "minecraft:resource"
        | "minecraft:resource_or_tag"
        | "minecraft:resource_key"
        | "minecraft:resource_or_tag_key" => w.string(&r.string(32767)?),
        "minecraft:time" => w.i32(if p >= 762 { r.i32()? } else { 0 }),
        _ if id == "minecraft:range" => {
            r.bool()?;
        }
        _ => {}
    }
    Ok(true)
}

impl Bridge {
    pub(super) fn commands(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        let count = r.count(65536)?;
        w.varint(count as i32);
        for _ in 0..count {
            let flags = r.u8()?;
            w.u8(flags);
            let children = r.count(count)?;
            w.varint(children as i32);
            for _ in 0..children {
                w.varint(r.varint()?);
            }
            if flags & 8 != 0 {
                w.varint(r.varint()?);
            }
            if flags & 3 != 0 {
                w.string(&r.string(32767)?);
            }
            if flags & 3 == 2 && !parser(self.p, r, &mut w)? {
                // Unknown parsers carry opaque properties. Dropping just the
                // tree still permits chat and commands typed by the player.
                log::warn!("NCLR protocol {}: unsupported command parser", self.p);
                return Ok(vec![]);
            }
            if flags & 16 != 0 {
                w.string(&r.string(32767)?);
            }
        }
        w.varint(r.varint()?);
        if r.remaining() != 0 {
            return Err(fail("trailing command data"));
        }
        Ok(one("declare_commands", w))
    }
}

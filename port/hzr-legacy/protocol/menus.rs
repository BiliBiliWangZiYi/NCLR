//! Merchant, anvil, book and beacon actions moved out of custom payloads
//! one release at a time. Convert only known vanilla channels and layouts.
use super::super::v1_20_2_ids::OLD_ITEM_NAMES;
use super::*;
use horizon_core::nbt::Compound;

impl Bridge {
    pub(super) fn receive_custom(&self, bytes: &[u8]) -> Result<Packets> {
        let mut r = Reader::new(bytes);
        let channel = r.string(32767)?;
        let p = self.p;
        match channel.as_str() {
            "MC|TrList" | "MC|BOpen" if p < 393 => {}
            "minecraft:trader_list" | "minecraft:book_open" if (393..477).contains(&p) => {}
            _ => {
                return Ok(self
                    .custom(&mut Reader::new(bytes), true)?
                    .map(|data| packet("custom_payload", data))
                    .into_iter()
                    .collect());
            }
        }
        let mut payload = if p < 47 {
            let len = usize::from(r.u16()?);
            Reader::new(r.bytes(len)?)
        } else {
            r
        };
        let mut w = Writer::new();
        let r = &mut payload;
        if matches!(channel.as_str(), "MC|BOpen" | "minecraft:book_open") {
            let hand = if p >= 107 && r.remaining() > 0 {
                r.varint()?
            } else {
                0
            };
            if !matches!(hand, 0 | 1) {
                return Ok(vec![]);
            }
            w.varint(hand);
            return Ok(one("open_book", w));
        }
        let window = r.i32()?;
        if !(0..=255).contains(&window) {
            return Err(fail("invalid merchant window"));
        }
        w.varint(window);
        let count = r.u8()?;
        w.varint(i32::from(count));
        for _ in 0..count {
            self.slot(r, &mut w)?;
            self.slot(r, &mut w)?;
            if r.bool()? {
                self.slot(r, &mut w)?;
            } else {
                w.bool(false);
            }
            let disabled = r.bool()?;
            w.bool(disabled);
            if p >= 47 {
                w.i32(r.i32()?);
                w.i32(r.i32()?);
            } else {
                w.i32(if disabled { 7 } else { 0 });
                w.i32(7);
            }
            w.i32(0);
            w.i32(0);
            w.f32(0.);
            w.i32(0);
        }
        // 1.7 passes Netty's entire backing array to CustomPayload instead
        // of slicing to the writer index. Only permit that zero-filled tail.
        if r.remaining() != 0 && !(p < 47 && r.rest().iter().all(|&b| b == 0)) {
            return Err(fail("trailing merchant data"));
        }
        w.varint(1);
        w.varint(0);
        w.bool(false);
        w.bool(false);
        Ok(one("trade_list", w))
    }

    fn plugin_message(&self, channel: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        if payload.len() > 32767 {
            return Err(fail("legacy plugin message too large"));
        }
        let mut w = Writer::new();
        w.string(channel);
        if self.p < 47 {
            w.i16(payload.len() as i16);
        }
        w.bytes(payload);
        Ok(number(self.profile.outgoing, "custom_payload").map(|id| body(id, &w.data)))
    }

    pub(super) fn menu_action(&self, name: &str, r: &mut Reader<'_>) -> Result<Option<Vec<u8>>> {
        let mut w = Writer::new();
        match name {
            "select_trade" if self.p < 393 => {
                w.i32(r.varint()?);
                return self.plugin_message("MC|TrSel", &w.data);
            }
            "name_item" if self.p < 393 => {
                let name = r.string(32767)?;
                if name.encode_utf16().count() > 30 {
                    return Ok(None);
                }
                if self.p < 47 {
                    w.bytes(name.as_bytes());
                } else {
                    w.string(&name);
                }
                return self.plugin_message("MC|ItemName", &w.data);
            }
            "set_beacon_effect" => {
                for _ in 0..2 {
                    let effect = if r.bool()? {
                        let mapped = r.varint()?;
                        let effects = &self.profile.effects;
                        let Some(old) =
                            (0..effects.1 as i32).find(|&id| effects.get(id) == Some(mapped))
                        else {
                            return Ok(None);
                        };
                        Some(old)
                    } else {
                        None
                    };
                    if self.p < 393 {
                        w.i32(effect.unwrap_or(0));
                    } else if self.p < 759 {
                        w.varint(effect.unwrap_or(0));
                    } else {
                        w.bool(effect.is_some());
                        if let Some(id) = effect {
                            w.varint(id);
                        }
                    }
                }
                if self.p < 393 {
                    return self.plugin_message("MC|Beacon", &w.data);
                }
            }
            "edit_book" if self.p < 756 => {
                let slot = r.varint()?;
                if !(0..=8).contains(&slot) && !(slot == 40 && self.p >= 401) {
                    return Ok(None);
                }
                let n = r.count(100)?;
                let mut pages = Vec::with_capacity(n);
                for _ in 0..n {
                    let page = r.string(1024)?;
                    if self.p < 107 && page.encode_utf16().count() > 256 {
                        return Err(fail("book page too long"));
                    }
                    pages.push(Tag::String(page.as_str().into()));
                }
                let signed = r.bool()?;
                let mut data = Compound::new();
                if signed {
                    let title = r.string(32)?;
                    data.insert("title".into(), Tag::String(title.as_str().into()));
                    data.insert(
                        "author".into(),
                        Tag::String(self.player_name.as_str().into()),
                    );
                    if self.p == 47 {
                        for page in &mut pages {
                            if let Tag::String(s) = page {
                                *s = serde_json::json!({"text":s.to_string_lossy()})
                                    .to_string()
                                    .as_str()
                                    .into();
                            }
                        }
                    }
                }
                data.insert("pages".into(), Tag::List(pages));
                let key = if signed && self.p < 107 {
                    "minecraft:written_book"
                } else {
                    "minecraft:writable_book"
                };
                let mut slot_data = Writer::new();
                slot_data.bool(true);
                slot_data
                    .varint(number(OLD_ITEM_NAMES, key).ok_or_else(|| fail("missing book id"))?);
                slot_data.i8(1);
                slot_data.nbt(&Tag::Compound(data));
                if !self.write_slot(&mut Reader::new(&slot_data.data), &mut w)? {
                    return Ok(None);
                }
                if self.p < 393 {
                    return self
                        .plugin_message(if signed { "MC|BSign" } else { "MC|BEdit" }, &w.data);
                }
                w.bool(signed);
                if self.p >= 401 {
                    w.varint(if self.p >= 751 {
                        slot
                    } else {
                        i32::from(slot == 40)
                    });
                }
            }
            _ => w.bytes(r.rest()),
        }
        Ok(number(self.profile.outgoing, name).map(|id| body(id, &w.data)))
    }
}

//! Recipes, book actions and advancement displays before 1.20.2. Keep the
//! server's recipe keys so the inner adapter can resolve clicks in both directions.
use super::*;

const LIMIT: usize = 65_536;

fn strings(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let n = r.count(LIMIT)?;
    w.varint(n as i32);
    for _ in 0..n {
        w.string(&r.string(32767)?);
    }
    Ok(())
}

impl Bridge {
    fn ingredient(&self, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
        let n = r.count(LIMIT)?;
        w.varint(n as i32);
        for _ in 0..n {
            self.slot(r, w)?;
        }
        Ok(())
    }

    pub(super) fn recipes(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let mut data = Writer::new();
        let mut count = 0;
        for _ in 0..r.count(LIMIT)? {
            let (a, b) = (r.string(32767)?, r.string(32767)?);
            let (name, key) = if p < 477 { (b, a) } else { (a, b) };
            let kind = name.strip_prefix("minecraft:").unwrap_or(&name);
            // This special serializer has no payload or modern equivalent.
            if kind == "crafting_special_banneraddpattern" && p < 761 {
                continue;
            }
            let target = if kind == "smithing" {
                "smithing_transform"
            } else {
                kind
            };
            let serializer = format!("minecraft:{target}");
            if !super::super::v1_20_2_ids::RECIPE_SERIALIZER_NAMES.contains(&serializer.as_str()) {
                // Serializers have no length prefix; decoding the following
                // entries without the custom serializer would be ambiguous.
                return Err(fail("unsupported custom recipe serializer"));
            }
            data.string(&serializer);
            data.string(&key);
            match kind {
                "crafting_shaped" | "crafting_shapeless" => {
                    let shaped = kind == "crafting_shaped";
                    let mut n = 0;
                    if shaped {
                        let (width, height) = (r.count(3)?, r.count(3)?);
                        if width == 0 || height == 0 {
                            return Err(fail("invalid recipe dimensions"));
                        }
                        data.varint(width as i32);
                        data.varint(height as i32);
                        n = width * height;
                    }
                    data.string(&r.string(32767)?);
                    data.varint(if p >= 761 { r.varint()? } else { 3 });
                    if !shaped {
                        n = r.count(9)?;
                        data.varint(n as i32);
                    }
                    for _ in 0..n {
                        self.ingredient(r, &mut data)?;
                    }
                    self.slot(r, &mut data)?;
                    if shaped {
                        data.bool(p < 762 || r.bool()?);
                    }
                }
                "smelting" | "blasting" | "smoking" | "campfire_cooking" | "stonecutting" => {
                    data.string(&r.string(32767)?);
                    let cooking = kind != "stonecutting";
                    if cooking {
                        data.varint(if p >= 761 { r.varint()? } else { 2 });
                    }
                    self.ingredient(r, &mut data)?;
                    self.slot(r, &mut data)?;
                    if cooking {
                        data.f32(r.f32()?);
                        data.varint(r.varint()?);
                    }
                }
                "smithing" | "smithing_transform" | "smithing_trim" => {
                    // 1.16–1.19 upgrades need no template.
                    if kind == "smithing" {
                        data.varint(0);
                    } else {
                        self.ingredient(r, &mut data)?;
                    }
                    self.ingredient(r, &mut data)?;
                    self.ingredient(r, &mut data)?;
                    if kind != "smithing_trim" {
                        self.slot(r, &mut data)?;
                    }
                }
                _ => data.varint(if p >= 761 { r.varint()? } else { 3 }),
            }
            count += 1;
        }
        if !r.rest().is_empty() {
            return Err(fail("trailing recipe data"));
        }
        let mut w = Writer::new();
        w.varint(count);
        w.bytes(&data.data);
        Ok(one("declare_recipes", w))
    }

    pub(super) fn recipe_book(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let action = r.varint()?;
        if !(0..=2).contains(&action) {
            return Err(fail("invalid recipe book action"));
        }
        let len = match self.p {
            ..=340 => 2,
            ..=736 => 4,
            _ => 8,
        };
        self.recipe_settings[..len].copy_from_slice(r.bytes(len)?);
        // 1.12 uses internal numeric indexes and has no recipe declaration
        // stream. Preserve settings without guessing a server recipe id.
        let mut w = Writer::new();
        w.varint(action);
        w.bytes(&self.recipe_settings);
        for _ in 0..if action == 0 { 2 } else { 1 } {
            if self.p < 393 {
                for _ in 0..r.count(LIMIT)? {
                    r.varint()?;
                }
                w.varint(0);
            } else {
                strings(r, &mut w)?;
            }
        }
        Ok(one("unlock_recipes", w))
    }

    pub(super) fn old_book(&mut self, name: &str, r: &mut Reader<'_>) -> Result<Option<Vec<u8>>> {
        let Some(id) = number(self.profile.outgoing, "crafting_book_data") else {
            return Ok(None);
        };
        let mut w = Writer::new();
        if name == "displayed_recipe" {
            if self.p < 393 {
                return Ok(None);
            }
            w.varint(0);
            w.string(&r.string(32767)?);
        } else {
            let len = match self.p {
                ..=340 => 2,
                ..=404 => 4,
                _ => 8,
            };
            let book = r.varint()?;
            if !(0..(len / 2) as i32).contains(&book) {
                return Ok(None);
            }
            let slot = book as usize * 2;
            self.recipe_settings[slot..slot + 2].copy_from_slice(r.bytes(2)?);
            w.varint(1);
            w.bytes(&self.recipe_settings[..len]);
        }
        Ok(Some(body(id, &w.data)))
    }

    pub(super) fn advancements(&self, r: &mut Reader<'_>) -> Result<Packets> {
        let mut w = Writer::new();
        w.bool(r.bool()?);
        let n = r.count(LIMIT)?;
        w.varint(n as i32);
        for _ in 0..n {
            w.string(&r.string(32767)?);
            let parent = r.bool()?;
            w.bool(parent);
            if parent {
                w.string(&r.string(32767)?);
            }
            let display = r.bool()?;
            w.bool(display);
            if display {
                for _ in 0..2 {
                    w.string(&r.string(262144)?);
                }
                self.slot(r, &mut w)?;
                w.varint(r.varint()?);
                let flags = r.i32()?;
                w.i32(flags);
                if flags & 1 != 0 {
                    w.string(&r.string(32767)?);
                }
                w.bytes(r.bytes(8)?);
            }
            // Since 1.20.2 the set of criterion names is derived from the requirements.
            for _ in 0..r.count(LIMIT)? {
                r.string(32767)?;
            }
            let groups = r.count(LIMIT)?;
            w.varint(groups as i32);
            for _ in 0..groups {
                strings(r, &mut w)?;
            }
            w.bool(self.p >= 763 && r.bool()?);
        }
        w.bytes(r.rest());
        Ok(one("advancements", w))
    }
}

//! Execute the locally proven subset of screen declarations. Construct the
//! selection and its hit targets from the very same bounded, server-owned rows.
use super::super::semantic::{Plan, Style};
use super::menu::{Draw, Layout};
use horizon_core::nbt::{Limits, Tag};
use horizon_protocol::{
    adapter::{ServerVersion, ids},
    buf::{Codec, Reader, unpack_block_pos},
    item::Slot,
    packets::configuration::CustomPayload,
    text,
};
use hzr_export_models::semantic::{ChoiceList, Scalar};
use hzr_java_runtime::{Error, Result};
use std::collections::BTreeSet;

const PAGE: usize = 7;
const TOP: i32 = 20;
const HEIGHT: i32 = 21;
const NAV: i32 = 171;
const MAX_ROWS: usize = 4096;
const MAX_FIELD_BYTES: usize = 256 * 1024;

fn error(e: impl std::fmt::Display) -> Error {
    Error::new(e.to_string())
}
pub(super) fn clean(s: &str, limit: usize) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(c,'§'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(limit)
        .collect()
}
#[derive(Debug)]
struct Row {
    key: u128,
    primary: String,
    detail: String,
}

pub(super) fn read_display(r: &mut Reader<'_>, format: &Scalar) -> Result<String> {
    Ok(match *format {
        Scalar::Uuid => {
            r.uuid().map_err(error)?;
            String::new()
        }
        Scalar::Identifier => {
            let s = r.string(256).map_err(error)?;
            if !s.split_once(':').is_some_and(|(ns, path)| {
                super::super::registry::valid_part(ns, false)
                    && super::super::registry::valid_part(path, true)
            }) {
                return Err("invalid row identifier".into());
            }
            clean(&s, 64)
        }
        Scalar::Text => {
            let tag = r
                .nbt_accounted(
                    Limits {
                        max_depth: 12,
                        max_nodes: 128,
                        max_bytes: 4096,
                    },
                    16384,
                )
                .map_err(error)?;
            if !matches!(tag, Tag::String(_) | Tag::Compound(_) | Tag::List(_)) {
                return Err("invalid row label".into());
            }
            text::plain(&tag, &Default::default())
        }
        Scalar::Position => {
            let [x, y, z] = unpack_block_pos(r.i64().map_err(error)?);
            format!("{x}, {y}, {z}")
        }
        Scalar::String(limit) => r.string(usize::from(limit.min(2048))).map_err(error)?,
        Scalar::Boolean => {
            r.bool().map_err(error)?;
            String::new()
        }
        Scalar::VarInt => {
            r.varint().map_err(error)?;
            String::new()
        }
        Scalar::Byte => {
            r.i8().map_err(error)?;
            String::new()
        }
        Scalar::Int => {
            r.i32().map_err(error)?;
            String::new()
        }
        Scalar::Long => {
            r.i64().map_err(error)?;
            String::new()
        }
    })
}
fn read_row(
    r: &mut Reader<'_>,
    spec: &ChoiceList,
    primary: usize,
    secondary: Option<usize>,
    left: &mut usize,
) -> Result<Row> {
    let mut key = None;
    let mut title = String::new();
    let mut detail = String::new();
    for (i, f) in spec.fields.iter().enumerate() {
        let value = if spec.key == i && f.format == Scalar::Uuid {
            key = Some(r.uuid().map_err(error)?);
            String::new()
        } else {
            clean(&read_display(r, &f.format)?, 96)
        };
        *left = left
            .checked_sub(value.len())
            .ok_or("oversized row labels")?;
        if i == primary {
            title = value
        } else if secondary == Some(i) {
            detail = value
        }
    }
    let key = key.ok_or("row key missing")?;
    if title.trim().is_empty() {
        title = format!("#{:08x}", key as u32);
    }
    Ok(Row {
        key,
        primary: title,
        detail,
    })
}

#[derive(Debug)]
pub(super) struct Selection {
    entries: Vec<Row>,
    page: usize,
    channel: String,
    origin: Option<u128>,
    submitted: bool,
}
impl Selection {
    pub(super) fn decode(plan: &Plan, extra: &[u8], session: &super::Session) -> Result<Self> {
        let spec = plan.menu.list.as_ref().ok_or("unknown list")?;
        let columns = &spec.fields;
        if extra.len() > 1024 * 1024 || columns.is_empty() || columns.len() > 24 {
            return Err("invalid list dimensions".into());
        }
        let (primary, secondary, sorted) = plan.columns.unwrap_or_else(|| {
            let first = columns
                .iter()
                .position(|c| matches!(c.format, Scalar::Text | Scalar::String(_)))
                .unwrap_or(usize::MAX);
            let detail = columns
                .iter()
                .position(|c| matches!(c.format, Scalar::Position));
            (first, detail, false)
        });
        let mut r = Reader::new(extra).with_fabric(&session.codecs);
        let mut left = MAX_FIELD_BYTES;
        let origin = if spec.prefix_record {
            Some(read_row(&mut r, spec, primary, secondary, &mut left)?.key)
        } else {
            None
        };
        let count = r.count(MAX_ROWS).map_err(error)?;
        if count > r.remaining() / 16 {
            return Err("truncated list".into());
        }
        let mut entries = Vec::with_capacity(count);
        let mut seen = BTreeSet::new();
        for _ in 0..count {
            let row = read_row(&mut r, spec, primary, secondary, &mut left)?;
            if !seen.insert(row.key) {
                return Err("duplicate row key".into());
            }
            entries.push(row);
        }
        if spec.suffix_item {
            // The recognized intermediary ItemStack codec belongs to 1.21.1.
            let ids = ServerVersion::V1_21_1.ids().ok_or("no stack adapter")?;
            let stack = session
                .counts
                .with_payload_codecs(&session.codecs, || {
                    let _scope = ids::renumbering(ids, ids::Way::Up);
                    Slot::read(&mut r)
                })
                .map_err(error)?
                .ok_or("missing source item")?;
            if stack.item <= 0 {
                return Err("unregistered source item".into());
            }
        }
        if r.remaining() != 0 {
            return Err("trailing list data".into());
        }
        if sorted {
            entries.sort_by_cached_key(|r| r.primary.to_lowercase());
        }
        Ok(Self {
            entries,
            page: 0,
            channel: spec.channel.clone(),
            origin,
            submitted: false,
        })
    }

    fn pages(&self) -> usize {
        self.entries.len().div_ceil(PAGE).max(1)
    }
    pub(super) fn render(&self, available: bool, draws: &mut Vec<Draw>, labels: &mut Vec<Label>) {
        draws.clear();
        labels.clear();
        let mut fill = |x, y, w, h, color| draws.push(Draw::Fill { x, y, w, h, color });
        fill(0, 0, 230, 196, 0xff21232b);
        fill(1, 1, 228, 194, 0xffd9dce2);
        if self.entries.is_empty() {
            labels.push(Label::new(9, 26, 210, "暂无可选项目".into(), 0x44444a));
        }
        for (i, row) in self
            .entries
            .iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .enumerate()
        {
            let y = TOP + i as i32 * HEIGHT;
            let disabled = Some(row.key) == self.origin || !available || self.submitted;
            fill(
                6,
                y,
                218,
                19,
                if disabled { 0xffb0b2b8 } else { 0xff414b60 },
            );
            fill(
                7,
                y + 1,
                216,
                17,
                if disabled { 0xffc6c8ce } else { 0xfff7f8fa },
            );
            let ink = if disabled { 0x626671 } else { 0x172135 };
            let detail = if Some(row.key) == self.origin {
                "当前".to_owned()
            } else {
                row.detail.clone()
            };
            labels.push(Label::new(
                11,
                y + 6,
                if detail.is_empty() { 208 } else { 109 },
                row.primary.clone(),
                ink,
            ));
            if !detail.is_empty() {
                labels.push(Label::new(123, y + 6, 96, detail, 0x4c596d));
            }
        }
        for (x, action, enabled) in [
            (6, "上一页", self.page > 0),
            (167, "下一页", self.page + 1 < self.pages()),
        ] {
            fill(
                x,
                NAV,
                57,
                19,
                if enabled { 0xff3e577e } else { 0xffabb0b8 },
            );
            labels.push(Label::new(x + 9, NAV + 6, 44, action.into(), 0xffffff));
        }
        let counter = if self.submitted {
            "已发送".into()
        } else if !available {
            "通道未就绪".into()
        } else {
            format!(
                "{}/{} · {}",
                self.page + 1,
                self.pages(),
                self.entries.len()
            )
        };
        labels.push(Label::new(72, NAV + 6, 92, counter, 0x303846));
    }
    pub(super) fn press(
        &mut self,
        x: i32,
        y: i32,
        right: bool,
        available: bool,
    ) -> Option<CustomPayload> {
        if right || self.submitted {
            return None;
        }
        if (NAV..NAV + 19).contains(&y) {
            if (6..63).contains(&x) {
                self.page = self.page.saturating_sub(1);
            }
            if (167..224).contains(&x) {
                self.page = (self.page + 1).min(self.pages() - 1);
            }
            return None;
        }
        if !available || !(6..224).contains(&x) || y < TOP || (y - TOP) % HEIGHT >= 19 {
            return None;
        }
        let i = ((y - TOP) / HEIGHT) as usize;
        if i >= PAGE {
            return None;
        }
        let row = self.entries.get(self.page * PAGE + i)?;
        if self.origin == Some(row.key) {
            return None;
        }
        self.submitted = true;
        Some(CustomPayload {
            channel: self.channel.clone(),
            data: row.key.to_be_bytes().to_vec(),
        })
    }
    pub(super) fn channel(&self) -> &str {
        &self.channel
    }
}

#[derive(Debug)]
pub struct Label {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub text: String,
    pub color: u32,
}
impl Label {
    pub(super) fn new(x: i32, y: i32, width: i32, text: String, color: u32) -> Self {
        Self {
            x,
            y,
            width,
            text,
            color,
        }
    }
}
impl Layout {
    pub(super) fn refresh_controls(&mut self, allowed: &BTreeSet<String>) {
        if let Some(form) = &self.form {
            form.render(
                allowed.contains(&form.channel),
                &mut self.draws,
                &mut self.labels,
            );
        }
        if let Some(list) = &self.selection {
            list.render(
                allowed.contains(list.channel()),
                &mut self.draws,
                &mut self.labels,
            );
        }
    }
    pub fn is_selection(&self) -> bool {
        self.selection.is_some() || self.form.is_some()
    }
    pub fn update_data(&mut self, values: &[i32]) {
        let Some(plan) = &self.plan else { return };
        if self.is_selection() {
            return;
        }
        self.draws.clear();
        self.labels.clear();
        for (index, meter) in plan.menu.meters.iter().enumerate() {
            let [n, d] = meter.read.map(usize::from);
            let (Some(&value), Some(&max)) = (values.get(n), values.get(d)) else {
                continue;
            };
            if max <= 0 || value < 0 {
                continue;
            }
            let amount = i64::from(value.min(max));
            let scale = amount * i64::from(meter.scale) / i64::from(max);
            let mut painted = false;
            if let (Some([x, y, u, v, h, inc]), Some(id)) = (meter.sprite, &self.panel.texture) {
                let w = scale as i32 + i32::from(inc);
                if w > 0 {
                    let [tw, th] = self.panel.sheet.map(i32::from);
                    self.draws.push(Draw::Blit {
                        id: id.clone(),
                        x: x.into(),
                        y: y.into(),
                        w,
                        h: h.into(),
                        u: u.into(),
                        v: v.into(),
                        tw,
                        th,
                    });
                    painted = true;
                }
            }
            let chosen = plan.meter.filter(|(i, _, _)| *i == index);
            if let Some((_, role, style)) = chosen {
                let number = match style {
                    Style::Percent => format!("{}%", amount * 100 / i64::from(max)),
                    Style::Ratio => format!("{value}/{max}"),
                };
                self.labels.push(Label::new(
                    i32::from(self.panel.size[0]) - 82,
                    6,
                    77,
                    format!("{} {number}", role.label()),
                    0x364755,
                ));
            } else if !painted && plan.meter.is_none() && self.labels.is_empty() {
                self.labels.push(Label::new(
                    i32::from(self.panel.size[0]) - 45,
                    6,
                    40,
                    format!("{}%", amount * 100 / i64::from(max)),
                    0x364755,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric_items::runtime::Programs;
    use horizon_protocol::{adapter::ids::FabricRegistry, buf::Writer};
    use hzr_export_models::{
        screens::StaticScreen,
        semantic::{Column, Menu},
    };

    fn plan() -> Plan {
        Plan {
            menu: Menu {
                class: "example/Select".into(),
                panel: StaticScreen::selection(),
                meters: vec![],
                textures: vec![],
                form: None,
                list: Some(ChoiceList {
                    fields: vec![
                        Column {
                            getter: "key".into(),
                            format: Scalar::Uuid,
                        },
                        Column {
                            getter: "text".into(),
                            format: Scalar::String(40),
                        },
                    ],
                    key: 0,
                    prefix_record: true,
                    suffix_item: true,
                    channel: "example:select".into(),
                    callback: "choose".into(),
                }),
                extended: true,
                steps: 1,
            },
            form_style: Default::default(),
            columns: None,
            meter: None,
        }
    }

    fn wire(keys: &[u128], item: i32, component: bool) -> Vec<u8> {
        let mut w = Writer::new();
        w.uuid(15);
        w.string("Current");
        w.varint(keys.len() as i32);
        for &k in keys {
            w.uuid(k);
            w.string("Label");
        }
        w.varint(1);
        w.varint(item);
        w.varint(i32::from(component));
        w.varint(0);
        if component {
            w.varint(FabricRegistry::Component.bases().0);
            w.bool(true);
        }
        w.data
    }

    #[test]
    fn stack_in_payload_uses_only_current_normalized_registries_and_codecs() {
        let (item, local) = FabricRegistry::Item.bases();
        let mut items = vec![String::new(); local as usize];
        items.push("example:source".into());
        let mut components = vec![String::new(); FabricRegistry::Component.bases().1 as usize];
        components.push("example:toggle".into());
        let mut programs = Programs::default();
        let tables = vec![
            ("minecraft:item".into(), items),
            ("minecraft:data_component_type".into(), components),
        ];
        let raw = wire(&[21], item, true);
        let p = plan();
        let no_codec = programs.connect(&tables);
        assert!(Selection::decode(&p, &raw, &no_codec).is_err());
        programs
            .passive
            .insert("example:toggle".into(), "BOOL".into());
        let current = programs.connect(&tables);
        Selection::decode(&p, &raw, &current).unwrap();
        assert!(Selection::decode(&p, &wire(&[21], item + 1, false), &current).is_err());
        let other = programs.connect(&[]);
        assert!(Selection::decode(&p, &wire(&[21], item, false), &other).is_err());
        assert!(Selection::decode(&p, &raw, &no_codec).is_err());
    }

    #[test]
    fn pagination_uses_the_displayed_key_and_never_sends_origin_or_duplicates() {
        let s = super::super::Session::default();
        let p = plan();
        let bytes = wire(&[15, 14, 13, 12, 11, 10, 9, 8], 1, false);
        let mut list = Selection::decode(&p, &bytes, &s).unwrap();
        assert!(list.press(9, TOP, false, true).is_none());
        assert!(list.press(9, TOP + 19, false, true).is_none());
        assert!(list.press(180, NAV, false, true).is_none());
        assert!(list.press(9, TOP, false, false).is_none());
        assert!(list.press(9, TOP, true, true).is_none());
        assert_eq!(
            list.press(9, TOP, false, true).unwrap().data,
            8u128.to_be_bytes()
        );
        assert!(list.press(9, TOP, false, true).is_none());
        assert!(Selection::decode(&p, &wire(&[5, 5], 1, false), &s).is_err());
        assert!(Selection::decode(&p, &bytes[..bytes.len() - 1], &s).is_err());
        let mut extra = bytes;
        extra.push(0);
        assert!(Selection::decode(&p, &extra, &s).is_err());
    }
}

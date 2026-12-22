//! Reconcile a local Java state definition with a model's selectors. A server
//! only numbers blocks. State IDs are the concatenation of their state spaces.
use super::{Catalog, StateOrders, registry, states};
use crate::mod_content::ContentMod;
use horizon_mod_package::content::Block;
use horizon_protocol::adapter::ids::FabricCounts;
use hzr_export_models::block_states::Scan;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const VANILLA: &str = include_str!("vanilla-states-1.21.1.txt");
pub(super) const REPORT: &str = "/nclr/state_report.json";
pub(super) type Domains = BTreeMap<String, Vec<String>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    protocol: u32,
    blocks: BTreeMap<String, Domains>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Mapping {
    // Only the unmodified version adapter knows how to translate a vanilla
    // state. Supply its input ordinal even for blocks changed by mixins.
    vanilla: Vec<i32>,
    expected: BTreeSet<String>,
    // Wire ordinal -> rendered ordinal for model-independent axes.
    projection: BTreeMap<String, Vec<u16>>,
}

impl Mapping {
    pub(super) fn verify(&self, names: &[String], counts: &mut FabricCounts) -> Result<(), String> {
        if self.vanilla.is_empty() {
            return Ok(());
        }
        if names.len() != self.expected.len() || names.iter().any(|b| !self.expected.contains(b)) {
            let detail = names
                .iter()
                .find(|b| !self.expected.contains(*b))
                .or_else(|| self.expected.iter().find(|b| !names.contains(b)));
            return Err(format!(
                "方块状态报告与服务器不符，请更新或停用报告 ({})",
                detail.map_or("数量不同", String::as_str)
            ));
        }
        if !counts.state_prefix(&self.vanilla) {
            return Err("原版方块状态映射无效".into());
        }
        Ok(())
    }

    pub(super) fn append(&self, id: &str, local: &[u32], out: &mut Vec<u32>) -> Result<(), String> {
        let projection = self.projection.get(id);
        let n = projection.map_or(local.len(), Vec::len);
        if n == 0
            || n > states::MAX_STATES_PER_BLOCK
            || out.len() + n > crate::mod_content::MAX_STATES as usize
        {
            return Err(format!("方块 {id} 的状态数量超限"));
        }
        if let Some(indices) = projection {
            let mut seen = vec![false; local.len()];
            for &i in indices {
                let i = usize::from(i);
                out.push(
                    *local
                        .get(i)
                        .ok_or_else(|| format!("方块 {id} 的状态投影越界"))?,
                );
                seen[i] = true;
            }
            if seen.contains(&false) {
                return Err(format!("方块 {id} 的状态投影不完整"));
            }
        } else {
            out.extend_from_slice(local);
        }
        Ok(())
    }
}

fn size(domains: &Domains) -> Option<usize> {
    if domains.len() > states::MAX_PROPERTIES {
        return None;
    }
    let mut count = 1usize;
    for (key, values) in domains {
        if !states::token(key)
            || !(2..=states::MAX_VALUES).contains(&values.len())
            || values.iter().any(|v| !states::token(v))
            || values.iter().collect::<BTreeSet<_>>().len() != values.len()
        {
            return None;
        }
        count = count.checked_mul(values.len())?;
        if count > states::MAX_STATES_PER_BLOCK {
            return None;
        }
    }
    Some(count)
}

// The inputs are ordered by property name. Dropping an axis does not drop
// its wire stride. A mod can also extend a vanilla integer interval. Values
// beyond its endpoints use the endpoint model, never a neighbouring block.
fn project(wire: &Domains, model: &Domains) -> Option<Vec<u16>> {
    let count = size(wire)?;
    let local_count = size(model)?;
    if model.keys().any(|k| !wire.contains_key(k)) {
        return None;
    }
    let mut indices = vec![0usize; count];
    let mut stride = count;
    for (key, values) in wire {
        stride /= values.len();
        let Some(local) = model.get(key) else {
            continue;
        };
        if !local.iter().all(|v| values.contains(v)) {
            return None;
        }
        let digits: Vec<_> = values
            .iter()
            .map(|v| {
                local.iter().position(|s| s == v).or_else(|| {
                    let i = v.parse::<u32>().ok()?;
                    let lo = local.first()?.parse::<u32>().ok()?;
                    let hi = local.last()?.parse::<u32>().ok()?;
                    if i < lo {
                        Some(0)
                    } else if i > hi {
                        Some(local.len() - 1)
                    } else {
                        None
                    }
                })
            })
            .collect::<Option<_>>()?;
        for (n, index) in indices.iter_mut().enumerate() {
            *index = *index * local.len() + digits[n / stride % values.len()];
        }
    }
    (indices.iter().all(|&n| n < local_count))
        .then(|| indices.into_iter().map(|n| n as u16).collect())
}

fn vanilla_property(token: &str) -> (String, Vec<String>) {
    let (key, values) = token.split_once('=').unwrap();
    (
        key.to_owned(),
        values.split(',').map(str::to_owned).collect(),
    )
}

impl Report {
    fn mapping(&self) -> Result<Mapping, String> {
        let mut mapping = Mapping::default();
        if self.protocol != 767 || self.blocks.len() > 65536 {
            return Err("无效的 1.21.1 方块状态报告".into());
        }
        let mut total = 0usize;
        for (id, props) in &self.blocks {
            let Some((ns, path)) = id.split_once(':') else {
                return Err("无效的方块标识".into());
            };
            if !registry::valid_part(ns, false) || !registry::valid_part(path, true) {
                return Err("无效的方块标识".into());
            }
            total += size(props).ok_or_else(|| format!("无效的方块状态声明 {id}"))?;
            if ns != "minecraft" {
                mapping.expected.insert(id.clone());
            }
        }
        if total > crate::mod_content::MAX_STATES as usize {
            return Err("方块状态报告过大".into());
        }
        let mut start = 0;
        let rows = VANILLA.split_once("\n\n").unwrap().1;
        if rows.lines().count() + mapping.expected.len() != self.blocks.len() {
            return Err("方块状态报告的原版条目数量无效".into());
        }
        for row in rows.lines() {
            let mut fields = row.split_ascii_whitespace();
            let name = fields.next().unwrap();
            let base: Domains = fields.map(vanilla_property).collect();
            let map = self
                .blocks
                .get(name)
                .and_then(|wire| project(wire, &base))
                .ok_or_else(|| format!("方块状态报告与原版 {name} 不兼容"))?;
            mapping
                .vanilla
                .extend(map.into_iter().map(|i| start + i32::from(i)));
            start += size(&base).unwrap() as i32;
        }
        Ok(mapping)
    }
}

#[derive(Default)]
pub(crate) struct Layouts {
    blocks: BTreeMap<String, Block>,
    orders: BTreeMap<String, Domains>,
    mapping: Mapping,
}

impl Layouts {
    pub(crate) fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.get(id)
    }

    pub(crate) fn apply(&self, catalog: &mut Catalog, orders: &mut StateOrders) {
        orders.declared.clone_from(&self.orders);
        catalog.layout = self.mapping.clone();
    }

    pub(crate) fn read(mods: &[ContentMod]) -> Result<Self, String> {
        use horizon_mod_package::mod_list::{JavaProfile, java_native_profile};
        let mut result = Self::default();
        if java_native_profile() != Some(JavaProfile::V1_21_1) {
            return Ok(result);
        }
        let jars = || mods.iter().filter(|m| m.content.jar_assets_only);
        let mut report = None;
        for m in jars() {
            let file = format!("assets/{}{REPORT}", m.id);
            if m.content.files.binary_search(&file).is_err() {
                continue;
            }
            if report.is_some() {
                return Err("只能启用一份 Fabric 方块状态报告".into());
            }
            let data = m.content.file(&file)?;
            if data.len() > 1 << 20 {
                return Err("方块状态报告过大".into());
            }
            let hash = format!("{:x}", Sha256::digest(&data));
            if m.id != format!("state_report_{}", &hash[..12])
                || m.content.files.len() != 1
                || !m.content.blocks.is_empty()
                || !m.content.items.is_empty()
            {
                return Err("方块状态报告的包标识或内容不符".into());
            }
            let parsed: Report = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            result.mapping = parsed.mapping()?;
            report = Some(parsed);
        }
        let fields = VANILLA
            .split_once("\n\n")
            .unwrap()
            .0
            .lines()
            .map(|line| {
                let (name, values) = line.split_once(' ').unwrap();
                (name.to_owned(), vanilla_property(values))
            })
            .collect();
        let mut scan = Scan::new(fields);
        if report.is_none() {
            let mut left = super::runtime::TOTAL_LIMIT;
            for m in jars() {
                let metadata = super::mod_protocol::read_import(m);
                let Some(root) = metadata.first() else {
                    continue;
                };
                let mut part = Scan::default();
                let read = super::runtime::visit_classes(m, &root.id, &mut left, |name, bytes| {
                    part.scan(&m.id, name, bytes)
                });
                if read.is_ok() {
                    scan.merge(part);
                }
            }
        }
        for m in jars().filter(|m| !m.content.blocks.is_empty()) {
            let mut reader = m.content.reader()?;
            let mut domains = BTreeMap::new();
            let mut full = 0;
            for b in &m.content.blocks {
                let layout = if let Some(report) = &report {
                    report.blocks.get(&b.id).cloned()
                } else {
                    scan.layout(&m.id, &b.id)
                };
                if let Some(layout) = layout {
                    full += size(&layout)
                        .ok_or_else(|| format!("Invalid Fabric state space for {}", b.id))?;
                    domains.insert(&b.id, layout);
                } else {
                    full += b
                        .state_properties
                        .values()
                        .map(|p| p.values().len())
                        .product::<usize>();
                }
            }
            let mut budget = states::MAX_STATES_PER_JAR;
            for b in &m.content.blocks {
                let Some(mut layout) = domains.remove(&b.id) else {
                    let count = b
                        .state_properties
                        .values()
                        .map(|p| p.values().len())
                        .product::<usize>();
                    budget = budget
                        .checked_sub(count)
                        .ok_or("Fabric JAR exceeds the block state limit")?;
                    continue;
                };
                if full > states::MAX_STATES_PER_JAR && report.is_some() {
                    // Keep the fluid flag and every tested selector. Collapse
                    // only unobserved axes, with an explicit ordinal per state.
                    let wire = layout.clone();
                    layout.retain(|k, _| k == "waterlogged" || b.state_properties.contains_key(k));
                    if wire.len() != layout.len() {
                        let indices = project(&wire, &layout).ok_or("Invalid state projection")?;
                        result.mapping.projection.insert(b.id.clone(), indices);
                    }
                }
                let (ns, path) = b.id.split_once(':').ok_or("Invalid Fabric block name")?;
                let data = reader.read(&format!("assets/{ns}/blockstates/{path}.json"))?;
                let (props, n) = states::infer_declared(&data, Some(&layout))
                    .ok_or_else(|| format!("方块 {} 的模型与状态声明不符", b.id))?;
                budget = budget
                    .checked_sub(n)
                    .ok_or("Fabric JAR exceeds the block state limit")?;
                let mut block = b.clone();
                block.state_properties = props;
                result.blocks.insert(b.id.clone(), block);
                result.orders.insert(b.id.clone(), layout);
            }
        }
        log::info!(
            "Fabric state layouts: {} blocks, {} vanilla states, {} projections",
            result.blocks.len(),
            result.mapping.vanilla.len(),
            result.mapping.projection.len()
        );
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domains(keys: &[&str]) -> Domains {
        keys.iter().map(|key| vanilla_property(key)).collect()
    }

    #[test]
    fn projection_preserves_the_next_block_and_rejects_missing_states() {
        let wire = domains(&["extra=true,false", "mode=c,b,a"]);
        let model = domains(&["mode=a,b,c"]);
        let indices = project(&wire, &model).unwrap();
        assert_eq!(indices, [2, 1, 0, 2, 1, 0]);
        let mut mapping = Mapping::default();
        mapping.projection.insert("a:b".into(), indices);
        let mut out = vec![];
        mapping.append("a:b", &[11, 12, 13], &mut out).unwrap();
        mapping.append("c:d", &[20], &mut out).unwrap();
        assert_eq!(out, [13, 12, 11, 13, 12, 11, 20]);
        assert!(mapping.append("a:b", &[0, 1], &mut vec![]).is_err());
        assert!(mapping.append("a:b", &[0, 1, 2, 3], &mut vec![]).is_err());
        assert!(project(&wire, &domains(&["mode=a,x"])).is_none());
        assert!(project(&domains(&["mode=a,a"]), &model).is_none());
        assert!(project(&domains(&["x=1,2"]), &model).is_none());
        assert_eq!(
            project(&domains(&["n=0,1,2,3"]), &domains(&["n=1,2"])).unwrap(),
            [0, 0, 1, 1]
        );
    }

    #[test]
    fn reported_prefix_is_total_and_server_controls_extension_order() {
        let mut blocks: BTreeMap<_, _> = VANILLA
            .split_once("\n\n")
            .unwrap()
            .1
            .lines()
            .map(|line| {
                let mut fields = line.split_ascii_whitespace();
                (
                    fields.next().unwrap().to_owned(),
                    fields.map(vanilla_property).collect(),
                )
            })
            .collect();
        blocks.insert("minecraft:stone".into(), domains(&["hidden=true,false"]));
        for id in ["demo:x", "sample:y"] {
            blocks.insert(id.into(), Domains::new());
        }
        let mut report = Report {
            protocol: 767,
            blocks,
        };
        let m = report.mapping().unwrap();
        assert_eq!(m.vanilla.len(), 26685);
        assert_eq!(&m.vanilla[..4], &[0, 1, 1, 2]);
        let mut counts = FabricCounts::default();
        assert!(
            m.verify(&["sample:y".to_string(), "demo:x".to_string()], &mut counts)
                .is_ok()
        );
        assert!(
            m.verify(
                &["different:y".to_string(), "demo:x".to_string()],
                &mut counts
            )
            .is_err()
        );
        assert!(m.verify(&["demo:x".to_string()], &mut counts).is_err());
        report.blocks.remove("minecraft:air");
        assert!(report.mapping().is_err());
        report.protocol = 0;
        assert!(report.mapping().is_err());
    }
}

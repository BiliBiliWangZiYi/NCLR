//! Reconcile a local Java state definition with a model's selectors. A server
//! only numbers blocks. State IDs are the concatenation of their state spaces.
use super::{Catalog, StateOrders, behavior, registry, states};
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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    blocks: BTreeMap<String, Domains>,
    protocol: u32,
}

// A user may supply the trusted Java client's StateReport TSV directly.
// Preserve only its validated identifiers and ordered domains in the HMOD.
// Never load code, class paths, or file names from this input.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn package_report(bytes: &[u8]) -> Result<(String, Vec<u8>), String> {
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};
    if bytes.len() > 2 << 20 {
        return Err("状态表文件不能超过 2 MiB".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "状态表需要 UTF-8 编码")?;
    let mut blocks = BTreeMap::new();
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let bad = || format!("第 {} 行的状态声明无效，请检查客户端导出文件", n + 1);
        let mut parts = line.split('\t');
        let id = parts.next().ok_or_else(bad)?;
        let _class = parts.next().ok_or_else(bad)?;
        let count: usize = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let fields = parts.next().ok_or_else(bad)?;
        if n >= 65536 || id.len() > 321 || fields.len() > 32768 || parts.next().is_some() {
            return Err(bad());
        }
        let mut props = Domains::new();
        for item in fields.split_ascii_whitespace() {
            let (key, values) = item.split_once('=').ok_or_else(bad)?;
            if props.len() >= states::MAX_PROPERTIES
                || props
                    .last_key_value()
                    .is_some_and(|(k, _)| k.as_str() >= key)
            {
                return Err(bad());
            }
            props.insert(
                key.to_owned(),
                values
                    .split(',')
                    .take(states::MAX_VALUES + 1)
                    .map(str::to_owned)
                    .collect(),
            );
        }
        if size(&props) != Some(count) || blocks.insert(id.to_owned(), props).is_some() {
            return Err(bad());
        }
    }
    let report = Report {
        blocks,
        protocol: 767,
    };
    report.mapping()?;
    let data = serde_json::to_vec(&report).map_err(|e| e.to_string())?;
    if data.len() > 1 << 20 {
        return Err("状态声明超过 1 MiB".into());
    }
    let hash = format!("{:x}", Sha256::digest(&data));
    let id = format!("state_report_{}", &hash[..12]);
    let mut package = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let manifest = format!(
        r#"id = "{id}"
name = "Block state report (Fabric JAR)"
version = "1.0.0"
description = "Imported from a Fabric JAR state report (1.21.1)"
api = "0.2"
side = "both"
capabilities = ["registries"]
"#
    );
    package
        .start_file("horizon-mod.toml", opts)
        .map_err(|e| e.to_string())?;
    package
        .write_all(manifest.as_bytes())
        .map_err(|e| e.to_string())?;
    package
        .start_file(format!("assets/{id}{REPORT}"), opts)
        .map_err(|e| e.to_string())?;
    package.write_all(&data).map_err(|e| e.to_string())?;
    let output = package.finish().map_err(|e| e.to_string())?.into_inner();
    horizon_mod_package::Package::read_stream(Cursor::new(&output))?;
    Ok((id, output))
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
    pub(super) behavior: behavior::Tables,
}

impl Layouts {
    pub(super) fn has_report(&self) -> bool {
        !self.mapping.vanilla.is_empty()
    }

    pub(super) fn declared(&self, id: &str) -> bool {
        self.orders.contains_key(id)
    }
    pub(crate) fn extra(&self, id: &str) -> Option<&behavior::Extra> {
        self.behavior.extras.get(id)
    }
    pub(crate) fn lights(&self) -> &BTreeMap<String, Option<(u8, bool)>> {
        &self.behavior.lights
    }

    pub(crate) fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.get(id)
    }

    pub(crate) fn apply(&self, catalog: &mut Catalog, orders: &mut StateOrders) {
        orders.declared.clone_from(&self.orders);
        catalog.layout = self.mapping.clone();
    }

    pub(crate) fn read(mods: &[ContentMod]) -> Result<Self, String> {
        let Some(profile) = horizon_mod_package::mod_list::java_native_profile() else {
            return Ok(Self::default());
        };
        Self::read_for(mods, profile)
    }

    pub(super) fn read_for(
        mods: &[ContentMod],
        profile: horizon_mod_package::mod_list::JavaProfile,
    ) -> Result<Self, String> {
        use horizon_mod_package::mod_list::JavaProfile;
        let mut result = Self::default();
        if profile != JavaProfile::V1_21_1 {
            result.behavior.items(mods, &BTreeMap::new());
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
        // An exported state report contains no geometry or light values.
        // Always analyze local code, but never replace its wire order.
        {
            let mut left = super::runtime::TOTAL_LIMIT;
            let mut supplement = 8 * 1024 * 1024;
            let mut originals = super::runtime::Originals::default();
            let mut libraries = Vec::new();
            for m in jars()
                .filter(|m| !m.content.blocks.is_empty())
                .chain(jars().filter(|m| m.content.blocks.is_empty()))
            {
                let Some(root) = super::mod_protocol::read_import(m).into_iter().next() else {
                    continue;
                };
                if m.content.blocks.is_empty() && m.content.items.is_empty() {
                    libraries.push((m, root.id));
                    continue;
                }
                let n = behavior::scan_jar(
                    m,
                    &root.id,
                    &mut scan,
                    &mut left,
                    &mut originals,
                    &mut supplement,
                );
                if n > 0 {
                    result.behavior.recovered.insert(m.id.clone(), n);
                }
            }
            // Do not spend the class budget on unrelated code from libraries
            // that sort earlier in the directory. Follow only referenced types.
            let mut tried = BTreeSet::new();
            for _ in 0..8 {
                let mut need = scan.dependencies();
                need.retain(|name| tried.insert(name.clone()));
                if need.is_empty() || left == 0 || libraries.is_empty() {
                    break;
                }
                for (m, owner) in &libraries {
                    let mut part = Scan::default();
                    let read = super::runtime::visit_analysis(
                        m,
                        owner,
                        &mut left,
                        Some(&need),
                        |name, bytes| {
                            let _ = part.scan_dependency(name, bytes);
                            Ok(())
                        },
                    );
                    if read.is_ok() {
                        scan.merge(part);
                    }
                }
            }
        }
        scan.resolve();
        let choices = super::semantic::behavior_choices(mods, profile);
        let mut fuel = 12_000_000;
        let mut refinement = 4_000_000;
        let mut state_budget = crate::mod_content::MAX_STATES as usize;
        for m in jars().filter(|m| !m.content.blocks.is_empty()) {
            let metadata = super::mod_protocol::read_import(m);
            let namespace = metadata.first().map_or(&m.id, |entry| &entry.id);
            let mut reader = m.content.reader()?;
            let mut domains = BTreeMap::new();
            let mut full = 0;
            for b in &m.content.blocks {
                let layout = if let Some(report) = &report {
                    report.blocks.get(&b.id).cloned()
                } else {
                    scan.layout(namespace, &b.id)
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
            // Source models still have the original per-JAR limit. A confirmed
            // Java domain may include many additional behavior-only states.
            let mut budget = states::MAX_STATES_PER_JAR * 4;
            for b in &m.content.blocks {
                let declared = domains.remove(&b.id);
                let exact = declared.is_some();
                let wire = declared.unwrap_or_else(|| {
                    b.state_properties
                        .iter()
                        .map(|(k, p)| {
                            (
                                k.clone(),
                                p.values().into_iter().map(str::to_owned).collect(),
                            )
                        })
                        .collect()
                });
                let data = scan.behavior(&b.id, &wire, &mut fuel).unwrap_or_default();
                let refined = if data.ambiguous && !data.incomplete && refinement > 0 {
                    scan.refine_behavior(&b.id, &wire, &mut refinement)
                } else {
                    None
                };
                let mut layout = wire.clone();
                let mut block = b.clone();
                if exact {
                    if full > states::MAX_STATES_PER_JAR {
                        layout.retain(|k, _| {
                            k == "waterlogged"
                                || b.state_properties.contains_key(k)
                                || !behavior::invariant(&data, &wire, k)
                        });
                        if wire.len() != layout.len() {
                            let indices =
                                project(&wire, &layout).ok_or("Invalid state projection")?;
                            result.mapping.projection.insert(b.id.clone(), indices);
                        }
                    }
                    let (ns, path) = b.id.split_once(':').ok_or("Invalid Fabric block name")?;
                    let bytes = reader.read(&format!("assets/{ns}/blockstates/{path}.json"))?;
                    block.state_properties = states::infer_declared(&bytes, Some(&layout))
                        .ok_or_else(|| format!("方块 {} 的模型与状态声明不符", b.id))?
                        .0;
                    result.orders.insert(b.id.clone(), layout.clone());
                }
                let n = layout.values().map(Vec::len).product::<usize>();
                state_budget = state_budget
                    .checked_sub(n)
                    .ok_or("Fabric 方块状态总数超限")?;
                budget = budget.checked_sub(n).ok_or_else(|| {
                    format!(
                        "方块 {} 的状态数量超限，无法安全合并行为不同或未知的状态",
                        b.id
                    )
                })?;
                result
                    .behavior
                    .install(&mut block, &wire, &layout, exact, data, refined, &choices);
                result.blocks.insert(b.id.clone(), block);
            }
        }
        result.behavior.items(mods, &scan.item_bindings());
        log::info!(
            "Fabric state layouts: {} blocks, {} vanilla states, {} projections",
            result.orders.len(),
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
    fn table_import_checks_structure_order_sizes_and_version_before_packaging() {
        let mut input = String::new();
        for line in VANILLA.split_once("\n\n").unwrap().1.lines() {
            let mut fields = line.split_ascii_whitespace();
            let id = fields.next().unwrap();
            let count = size(&fields.clone().map(vanilla_property).collect()).unwrap();
            input.push_str(&format!(
                "{id}\tX\t{count}\t{}\r\n",
                fields.collect::<Vec<_>>().join(" ")
            ));
        }
        let (id, package) = package_report(input.as_bytes()).unwrap();
        assert!(id.starts_with("state_report_"));
        assert!(package.len() < input.len());
        for row in [
            "demo:ok\tX\t4\tb=true,false a=x,y",
            "demo:ok\tX\t2\tflag=on,on",
            "demo:ok\tX\t1\tflag=true,false",
            "minecraft:air\tX\t1\t",
            "test:../x\tX\t1\t",
            "other:x\tX\t1\t\toverflow",
        ] {
            assert!(package_report(format!("{input}{row}").as_bytes()).is_err());
        }
        assert!(package_report(b"demo:t\tX\t1\t").is_err());
        assert!(package_report(&vec![0; (2 << 20) + 1]).is_err());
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

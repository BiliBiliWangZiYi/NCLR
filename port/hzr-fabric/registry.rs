//! Fabric registry sync v8, Java 26.3. Decode a complete configuration into
//! temporary tables. Never modify registries.json, numeric codec tables or any
//! shared registry, even when several clients are connected in one process.
use super::{
    Builtin, COMPLETE, Catalog, DUCK_ITEMS, Error, Reader, Result, SOUNDS, SYNC, TRACKED,
    duck_names, mod_protocol,
};
use horizon_protocol::{
    item::{FabricCodec, component, custom},
    packets::configuration::CustomPayload,
    registry::{Dynamic, MAX_REGISTRIES, MAX_REGISTRY_ENTRIES},
};
use std::collections::{BTreeMap, HashSet};

const ITEMS: &str = "minecraft:item";
const BLOCKS: &str = "minecraft:block";
const COMPONENTS: &str = "minecraft:data_component_type";

fn invalid(detail: impl std::fmt::Display) -> Error {
    Error::new(format!("Fabric 26.3 注册表同步失败：{detail}"))
}

pub(super) fn valid_part(s: &str, path: bool) -> bool {
    !s.is_empty()
        && s.len() <= if path { 256 } else { 64 }
        && s.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || b"_.-".contains(&b)
                || (path && b == b'/')
        })
        && s.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

fn namespace(input: &mut Reader) -> Result<String> {
    let s = input.string(64)?;
    if s.is_empty() {
        return Ok("minecraft".into());
    }
    valid_part(&s, false)
        .then_some(s)
        .ok_or_else(|| invalid("无效命名空间"))
}

fn name(input: &mut Reader, ns: &str) -> Result<String> {
    let path = input.string(256)?;
    if !valid_part(&path, true) {
        return Err(invalid("无效资源名"));
    }
    Ok(format!("{ns}:{path}"))
}

fn count(input: &mut Reader, max: usize) -> Result<usize> {
    let n = input.count(max)?;
    if n == 0 {
        return Err(invalid("空分组"));
    }
    Ok(n)
}

struct Table {
    optional: bool,
    names: Vec<String>,
}

fn decode(data: &[u8]) -> Result<BTreeMap<String, Table>> {
    if data.len() > 1 << 20 {
        return Err(invalid("同步包过大"));
    }
    let mut r = Reader::new(data);
    let mut tables = BTreeMap::new();
    let mut remaining = MAX_REGISTRY_ENTRIES;
    let mut groups = HashSet::new();
    for _ in 0..count(&mut r, MAX_REGISTRIES)? {
        let ns = namespace(&mut r)?;
        if !groups.insert(ns.clone()) {
            return Err(invalid("重复的注册表分组"));
        }
        for _ in 0..count(&mut r, MAX_REGISTRIES - tables.len())? {
            let key = name(&mut r, &ns)?;
            let optional = match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(invalid("未知属性标志")),
            };
            let mut names = BTreeMap::new();
            let mut namespaces = HashSet::new();
            let mut last = 0i32;
            for _ in 0..count(&mut r, remaining)? {
                let namespace = namespace(&mut r)?;
                if !namespaces.insert(namespace.clone()) {
                    return Err(invalid("重复的条目分组"));
                }
                for _ in 0..count(&mut r, remaining)? {
                    // The delta is signed and relative to the last ID, even
                    // across namespaces. Do not size a vector from a raw ID.
                    let start = last
                        .checked_add(r.varint()?)
                        .ok_or_else(|| invalid("ID 溢出"))?;
                    let n = count(&mut r, remaining)?;
                    if start < 0 || start as usize + n > MAX_REGISTRY_ENTRIES {
                        return Err(invalid("ID 超出范围"));
                    }
                    remaining -= n;
                    for offset in 0..n {
                        last = start + offset as i32;
                        if names.insert(last, name(&mut r, &namespace)?).is_some() {
                            return Err(invalid(format!("{key} 重复 ID {last}")));
                        }
                    }
                }
            }
            if names.last_key_value().map(|(&k, _)| k as usize + 1) != Some(names.len())
                || names.values().collect::<HashSet<_>>().len() != names.len()
            {
                return Err(invalid(format!("{key} 缺少 ID 或条目重名")));
            }
            if tables
                .insert(
                    key,
                    Table {
                        optional,
                        names: names.into_values().collect(),
                    },
                )
                .is_some()
            {
                return Err(invalid("重复注册表"));
            }
        }
    }
    if r.remaining() != 0 {
        return Err(invalid("多余同步数据"));
    }
    Ok(tables)
}

#[derive(Default)]
pub(crate) struct Mapping {
    tables: Vec<(String, Vec<String>)>,
    states: Option<(u32, Vec<u32>)>,
    duck: bool,
    codecs: Vec<Option<FabricCodec>>,
}

fn resolve(data: &[u8], local: &Builtin, catalog: &Catalog) -> Result<Mapping> {
    let tables = decode(data)?;
    let mut map = Mapping::default();
    let mut seen_states = HashSet::new();
    for (key, table) in &tables {
        let ids = local.get(key);
        if matches!(key.as_str(), ITEMS | BLOCKS | COMPONENTS) && ids.is_none() {
            return Err(invalid(format!("缺少原版注册表 {key}")));
        }
        // Built-in codecs and vanilla states depend on pinned vanilla IDs.
        // Additional local content may be absent or in a different order.
        if let Some(ids) = ids {
            for (id, entry) in ids.names.iter().enumerate() {
                if entry.starts_with("minecraft:") && table.names.get(id) != Some(entry) {
                    return Err(invalid(format!("{key} 原版 ID {id} 应为 {entry}")));
                }
            }
        }
        for (id, entry) in table.names.iter().enumerate() {
            let Some((ns, _)) = entry.split_once(':') else {
                return Err(invalid("无效条目"));
            };
            if ns == "minecraft" {
                if ids.is_some_and(|i| i.name(id as i32) != Some(entry)) {
                    return Err(invalid(format!("{key} 未知原版条目 {entry}")));
                }
                continue;
            }
            if key == BLOCKS {
                // The server orders blocks by registry ID. Each contributes
                // a complete run of state IDs, in Java property order.
                let states = catalog.blocks.get(entry).ok_or_else(|| {
                    if catalog.namespaces.contains(ns) {
                        invalid(format!("已加载 {ns}，但未能从资源解析方块 {entry} 的状态"))
                    } else {
                        invalid(format!("缺少方块 {entry}，请核对已启用的 JAR"))
                    }
                })?;
                if states.is_empty() {
                    return Err(invalid(format!(
                        "无法确定方块 {entry} 的状态组合或枚举顺序"
                    )));
                }
                if states.len() > super::states::MAX_STATES_PER_BLOCK
                    || states.iter().any(|&id| {
                        id < catalog.vanilla_states
                            || id >= crate::mod_content::MAX_STATES
                            || !seen_states.insert(id)
                    })
                {
                    return Err(invalid(format!("方块 {entry} 的本地状态映射无效")));
                }
                map.states
                    .get_or_insert_with(|| (catalog.vanilla_states, Vec::new()))
                    .1
                    .extend_from_slice(states);
            } else if key == ITEMS {
                if !catalog.items.contains(entry) && ids.and_then(|i| i.id(entry)).is_none() {
                    return Err(invalid(format!(
                        "找不到物品 {entry}，请导入并启用对应版本的 JAR"
                    )));
                }
            } else if !table.optional
                && !catalog.namespaces.contains(ns)
                && !matches!(ns, "fabric" | "fabric-api")
                && ids.and_then(|i| i.id(entry)).is_none()
                && !(ns == "duckmod" && (key == COMPONENTS || key == TRACKED))
            {
                return Err(invalid(format!("{key} 缺少 {entry} 对应的 JAR")));
            }
        }
    }
    if let Some(types) = tables.get(COMPONENTS) {
        for (id, entry) in types.names.iter().enumerate().skip(component::NAMES.len()) {
            if custom::name(id as i32).is_some() {
                return Err(invalid(format!("原生组件与 {entry} 的 ID 冲突")));
            }
            map.codecs.push(
                catalog
                    .codecs
                    .get(entry)
                    .and_then(|s| FabricCodec::from_name(s)),
            );
        }
    }
    // The duck metadata decoder needs exactly the audited tracked-data
    // layout. Other registry IDs remain free to move, including duck items.
    if let Some(tracked) = tables
        .get(TRACKED)
        .filter(|t| t.names.iter().any(|n| n.starts_with("duckmod:")))
    {
        let contains = |key: &str, expected: Vec<String>| {
            tables
                .get(key)
                .is_some_and(|t| expected.iter().all(|n| t.names.contains(n)))
        };
        if !local
            .get("minecraft:entity_type")
            .is_some_and(|t| t.id(super::DUCK).is_some())
            || tracked.names != duck_names(["duck_variant", "duck_sound_variant"])
            || !contains(ITEMS, duck_names(DUCK_ITEMS.map(|(p, _)| p)))
            || !contains("minecraft:entity_type", duck_names(["duck", "white_egg"]))
            || !contains("minecraft:sound_event", duck_names(SOUNDS))
            || !contains(
                COMPONENTS,
                duck_names(["duck/variant", "duck/sound_variant"]),
            )
        {
            return Err(invalid("实体数据跟踪表不匹配"));
        }
        map.duck = true;
    }
    map.tables = tables.into_iter().map(|(k, v)| (k, v.names)).collect();
    Ok(map)
}

#[derive(Default)]
enum RegistrySync {
    #[default]
    Idle,
    Offered,
    Verified(Mapping),
}

#[derive(Default)]
enum ProtocolSync {
    #[default]
    Idle,
    Offered,
    Responded,
}

#[derive(Default)]
pub(crate) struct Handshake {
    programs: Option<std::sync::Arc<super::runtime::Programs>>,
    configs: Vec<(String, Vec<u8>)>,
    config_receiver: bool,
    registry: RegistrySync,
    protocol: ProtocolSync,
    catalog: Option<Catalog>,
}

pub(super) const CONFIG_FILE: &str = "forgeconfigapiport:config_file";
impl Handshake {
    pub(crate) fn bind(&mut self, programs: Option<std::sync::Arc<super::runtime::Programs>>) {
        self.programs = programs;
    }
    pub(super) fn config(data: &[u8]) -> Result<(String, Vec<u8>)> {
        let mut r = Reader::new(data);
        let name = r.string(255)?;
        let bytes = r.byte_array(256 * 1024)?;
        if r.remaining() != 0 || name.contains(['/', '\\', '\0']) || !name.ends_with(".toml") {
            return Err(invalid("无效的配置数据"));
        }
        Ok((name, bytes))
    }
    // Fabric resumes configuration on the FIRST registration response.
    // Advertise both receivers in the same packet, before the pending Pong.
    fn register(&mut self, data: &[u8]) -> Option<CustomPayload> {
        let offered = |channel: &str| data.split(|b| *b == 0).any(|id| id == channel.as_bytes());
        let mut receivers = Vec::new();
        if matches!(self.registry, RegistrySync::Idle) && offered(COMPLETE) {
            self.registry = RegistrySync::Offered;
            receivers.push(SYNC);
        }
        if matches!(self.protocol, ProtocolSync::Idle) && offered(mod_protocol::RESPONSE) {
            self.protocol = ProtocolSync::Offered;
            receivers.push(mod_protocol::REQUEST);
        }
        if !self.config_receiver && self.programs.as_ref().is_some_and(|p| p.has_server_specs()) {
            self.config_receiver = true;
            receivers.push(CONFIG_FILE);
        }
        (!receivers.is_empty()).then(|| CustomPayload {
            channel: "minecraft:register".into(),
            data: receivers.join("\0").into_bytes(),
        })
    }

    fn catalog(&mut self, root: &std::path::Path) -> Result<&mut Catalog> {
        if self.catalog.is_none() {
            self.catalog = Some(match std::fs::read(root.join(Catalog::FILE)) {
                Ok(bytes) => {
                    serde_json::from_slice(&bytes).map_err(|_| invalid("本地 JAR 清单损坏"))?
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Catalog::default(),
                Err(e) => return Err(invalid(e)),
            });
        }
        Ok(self.catalog.as_mut().unwrap())
    }

    // Fabric checks REQUIRED_ON_SERVER before answering SelectKnownPacks.
    // FinishConfiguration also covers peers that omit known packs entirely.
    pub(crate) fn check_server(&mut self, root: &std::path::Path) -> Result<()> {
        if !matches!(self.protocol, ProtocolSync::Responded) {
            let catalog = self.catalog(root)?;
            if catalog.has_mods() {
                mod_protocol::check_absent_server(std::mem::take(&mut catalog.mods))?;
            }
        }
        Ok(())
    }

    pub(crate) fn receive(
        &mut self,
        channel: &str,
        data: &[u8],
        resources: &horizon_world::item_defaults::ItemData,
    ) -> Result<Option<CustomPayload>> {
        if channel == "minecraft:register" {
            return Ok(self.register(data));
        }
        if channel == CONFIG_FILE && self.config_receiver {
            let (name, contents) = Self::config(data)?;
            if self
                .programs
                .as_ref()
                .is_some_and(|p| p.accepts_config(&name))
            {
                if self.configs.len() >= 64
                    || self.configs.iter().map(|(_, b)| b.len()).sum::<usize>() + contents.len()
                        > 1024 * 1024
                    || self.configs.iter().any(|(k, _)| *k == name)
                {
                    return Err(invalid("重复或过大的配置数据"));
                }
                self.configs.push((name, contents));
            }
            return Ok(None);
        }
        if channel == mod_protocol::REQUEST {
            if !matches!(self.protocol, ProtocolSync::Offered) {
                return Err(Error::new("未协商或重复的 Fabric 模组协议请求"));
            }
            let mods = std::mem::take(&mut self.catalog(resources.root())?.mods);
            let response = mod_protocol::respond(data, mods)?;
            self.protocol = ProtocolSync::Responded;
            return Ok(Some(CustomPayload {
                channel: mod_protocol::RESPONSE.into(),
                data: response,
            }));
        }
        if channel != SYNC {
            return Ok(None);
        }
        if !matches!(self.registry, RegistrySync::Offered) {
            return Err(invalid("未协商或重复的同步包"));
        }
        let local = Builtin::load(&resources.root().join("registries.json"))?;
        let map = resolve(data, &local, self.catalog(resources.root())?)?;
        for (key, names) in &map.tables {
            log::info!("Fabric 26.3: mapped {} entries in {key}", names.len());
        }
        self.registry = RegistrySync::Verified(map);
        Ok(Some(CustomPayload {
            channel: COMPLETE.into(),
            data: Vec::new(),
        }))
    }

    pub(crate) fn finish(self, dynamic: &mut Dynamic) -> (bool, Vec<Option<FabricCodec>>) {
        let mut mapping = match self.registry {
            RegistrySync::Verified(mapping) => mapping,
            RegistrySync::Idle | RegistrySync::Offered => Mapping::default(),
        };
        if let Some(programs) = self.programs {
            programs.install_codecs(&mapping.tables, &mut mapping.codecs);
        }
        dynamic.fabric_configs = self.configs;
        dynamic.fabric_registries = mapping.tables;
        dynamic.fabric_states = mapping.states;
        (mapping.duck, mapping.codecs)
    }
}

#[cfg(test)]
pub(super) fn verify(data: &[u8], local: Builtin, duck: bool) -> Result<()> {
    let mapping = resolve(data, &local, &Catalog::default())?;
    if mapping.duck != duck {
        return Err(invalid("实体配置不匹配"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::{buf::Writer, registry::Ids};

    fn table(w: &mut Writer, key: &str, entries: &[(&str, &[(i32, &str)])]) {
        w.string(key);
        w.u8(0);
        w.varint(entries.len() as i32);
        let mut last = 0;
        for (namespace, parts) in entries {
            w.string(namespace);
            w.varint(parts.len() as i32);
            for &(id, name) in *parts {
                w.varint(id - last);
                w.varint(1);
                w.string(name);
                last = id;
            }
        }
    }

    fn fixture(reversed: bool) -> (Vec<u8>, Builtin, Catalog) {
        let mut w = Writer::new();
        w.varint(1);
        w.string("");
        w.varint(3);
        let (first, last) = if reversed {
            ("blue", "red")
        } else {
            ("red", "blue")
        };
        table(
            &mut w,
            "item",
            &[
                ("", &[(0, "air")]),
                ("one", &[(1, first), (3, last)]),
                ("two", &[(2, "other")]),
            ],
        );
        table(
            &mut w,
            "block",
            &[("", &[(0, "air")]), ("one", &[(1, first), (2, last)])],
        );
        table(
            &mut w,
            "data_component_type",
            &[("", &[(0, "test")]), ("two", &[(1, "flag")])],
        );
        let mut local = Builtin::default();
        for (key, id) in [(ITEMS, "air"), (BLOCKS, "air"), (COMPONENTS, "test")] {
            local
                .registries
                .insert(key.into(), Ids::from_names(vec![format!("minecraft:{id}")]));
        }
        let catalog = Catalog {
            namespaces: ["one", "two"].map(str::to_owned).into(),
            items: ["one:red", "one:blue", "two:other"]
                .map(str::to_owned)
                .into(),
            blocks: [
                ("one:red".to_owned(), vec![601]),
                ("one:blue".to_owned(), vec![600]),
            ]
            .into(),
            vanilla_states: 600,
            ..Catalog::default()
        };
        (w.data, local, catalog)
    }

    #[test]
    fn two_servers_can_number_the_same_mods_differently() {
        for (reversed, first, states) in [
            (false, "one:red", vec![601, 600]),
            (true, "one:blue", vec![600, 601]),
        ] {
            let (wire, local, catalog) = fixture(reversed);
            let mapping = resolve(&wire, &local, &catalog).unwrap();
            let mut remote = Dynamic::default();
            assert!(
                !Handshake {
                    registry: RegistrySync::Verified(mapping),
                    ..Default::default()
                }
                .finish(&mut remote)
                .0
            );
            let names = &remote
                .fabric_registries
                .iter()
                .find(|(key, _)| key == ITEMS)
                .unwrap()
                .1;
            assert_eq!(names[1], first);
            assert_eq!(names[2], "two:other");
            assert_eq!(remote.fabric_states, Some((600, states)));
            assert_eq!(local.get(ITEMS).unwrap().names.len(), 1);
            assert!(remote.fresh_owned_heap_bytes() > 0);
        }
    }

    #[test]
    fn remote_block_order_concatenates_complete_local_state_runs() {
        for (reversed, expected) in [
            (false, vec![603, 604, 602, 601, 600]),
            (true, vec![600, 603, 604, 602, 601]),
        ] {
            let (wire, local, mut catalog) = fixture(reversed);
            catalog
                .blocks
                .insert("one:red".into(), vec![603, 604, 602, 601]);
            let serialized = serde_json::to_vec(&catalog).unwrap();
            let restored = serde_json::from_slice(&serialized).unwrap();
            assert_eq!(
                resolve(&wire, &local, &restored).unwrap().states,
                Some((600, expected))
            );
            for invalid in [vec![], vec![599], vec![600], vec![601, 601], vec![u32::MAX]] {
                catalog.blocks.insert("one:red".into(), invalid);
                assert!(resolve(&wire, &local, &catalog).is_err());
            }
        }
    }

    #[test]
    fn new_configuration_resets_the_session_tables() {
        let (wire, local, catalog) = fixture(false);
        let mut dynamic = Dynamic::default();
        let mut mapping = resolve(&wire, &local, &catalog).unwrap();
        mapping.codecs.push(Some(FabricCodec::Bool));
        let (_, codecs) = Handshake {
            registry: RegistrySync::Verified(mapping),
            ..Default::default()
        }
        .finish(&mut dynamic);
        assert_eq!(codecs, [Some(FabricCodec::Bool)]);
        assert!(dynamic.fabric_states.is_some());
        assert!(!dynamic.fabric_registries.is_empty());
        assert_eq!(Handshake::default().finish(&mut dynamic), (false, vec![]));
        assert!(dynamic.fabric_states.is_none());
        assert!(dynamic.fabric_registries.is_empty());
    }

    #[test]
    fn passive_component_readers_are_session_local_and_bounded() {
        use horizon_protocol::{
            buf::Codec,
            item::{Component, DelimitedSlot, Slot},
        };
        let base = component::NAMES.len() as i32;
        let mut types = Writer::new();
        types.varint(1);
        types.string("");
        types.varint(1);
        let vanilla: Vec<_> = component::NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| (i as i32, name.strip_prefix("minecraft:").unwrap_or(name)))
            .collect();
        table(
            &mut types,
            "data_component_type",
            &[
                ("", &vanilla),
                (
                    "demo",
                    &[
                        (base, "flag"),
                        (base + 1, "count"),
                        (base + 2, "text"),
                        (base + 3, "positions"),
                        (base + 4, "unknown"),
                    ],
                ),
            ],
        );
        let catalog = Catalog {
            namespaces: ["demo".to_owned()].into(),
            codecs: [
                ("flag", "BOOL"),
                ("count", "VAR_INT"),
                ("text", "STRING_UTF8"),
                ("positions", "BLOCK_POS_LIST"),
                ("unknown", "CUSTOM_STREAM"),
            ]
            .map(|(k, v)| (format!("demo:{k}"), v.to_string()))
            .into(),
            ..Default::default()
        };
        let mut local = Builtin::default();
        local.registries.insert(
            COMPONENTS.into(),
            Ids::from_names(component::NAMES.iter().map(|s| s.to_string()).collect()),
        );
        let resolved = resolve(&types.data, &local, &catalog).unwrap();
        let codecs = &resolved.codecs;
        assert_eq!(codecs.len(), 5);
        assert!(codecs[4].is_none());
        let mut w = Writer::new();
        w.varint(1);
        w.varint(2);
        w.varint(5);
        w.varint(0);
        w.varint(base);
        w.bool(true);
        w.varint(base + 1);
        w.varint(-291);
        w.varint(base + 2);
        w.string("demo:entry");
        w.varint(base + 3);
        w.varint(2);
        w.i64(9);
        w.i64(-3);
        w.varint(component::DAMAGE);
        w.varint(7);
        assert!(Slot::read(&mut Reader::new(&w.data)).is_err());
        for end in 0..w.data.len() {
            assert!(Slot::read(&mut Reader::new(&w.data[..end]).with_fabric(codecs)).is_err());
        }
        let mut r = Reader::new(&w.data).with_fabric(codecs);
        let stack = Slot::read(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(
            stack.as_ref().unwrap().added[4],
            (component::DAMAGE, Component::Int(7))
        );
        let saved = stack.as_ref().unwrap();
        let (cached, removed) =
            horizon_protocol::item::WirePatch::decode(saved.wire.0.as_deref().unwrap()).unwrap();
        assert_eq!(cached, saved.added);
        assert_eq!(removed, saved.removed);
        let mut out = Writer::new();
        DelimitedSlot::write(&stack, &mut out);
        let mut r = Reader::new(&out.data).with_fabric(codecs);
        assert_eq!(DelimitedSlot::read(&mut r).unwrap(), stack);
        assert_eq!(r.remaining(), 0);
        let mut huge = Writer::new();
        for n in [1, 2, 1, 0, base + 3, 4097] {
            huge.varint(n);
        }
        assert!(Slot::read(&mut Reader::new(&huge.data).with_fabric(codecs)).is_err());
    }

    #[test]
    fn no_partial_install_on_missing_assets_truncation_or_invalid_ids() {
        let (wire, local, mut catalog) = fixture(false);
        for i in 0..wire.len() {
            assert!(resolve(&wire[..i], &local, &catalog).is_err());
        }
        let mut extra = wire.clone();
        extra.push(0);
        assert!(resolve(&extra, &local, &catalog).is_err());
        catalog.items.remove("two:other");
        assert!(resolve(&wire, &local, &catalog).is_err());
        let (_, _, mut catalog) = fixture(false);
        catalog.blocks.remove("one:blue");
        assert!(resolve(&wire, &local, &catalog).is_err());
        for pair in [
            [(0, "x"), (0, "y")],
            [(0, "x"), (1, "x")],
            [(0, "x"), (2, "y")],
            [(0, "x"), (-1, "y")],
            [(0, "x"), (i32::MAX, "y")],
            [(0, "x"), (1, "../bad")],
        ] {
            let mut w = Writer::new();
            w.varint(1);
            w.string("");
            w.varint(1);
            table(&mut w, "item", &[("one", &pair)]);
            assert!(decode(&w.data).is_err(), "{pair:?}");
        }
    }

    #[test]
    fn flags_names_and_total_budget_are_checked() {
        let mut w = Writer::new();
        w.varint(1);
        w.string("addon");
        w.varint(1);
        w.string("sounds");
        let flag = w.data.len();
        w.u8(1);
        w.varint(1);
        w.string("other");
        w.varint(1);
        w.varint(0);
        w.varint(1);
        w.string("a/b");
        assert!(resolve(&w.data, &Builtin::default(), &Catalog::default()).is_ok());
        w.data[flag] = 0;
        assert!(resolve(&w.data, &Builtin::default(), &Catalog::default()).is_err());
        w.data[flag] = 2;
        assert!(decode(&w.data).is_err());
        assert!(decode(&vec![0; (1 << 20) + 1]).is_err());
    }
}

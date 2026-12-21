//! ConfigSpec values are actual guest objects. A file can only update
//! definitions registered for the current mod. No host path is opened.
use super::*;
use bindings::class;
const SPEC: &str = "net/neoforged/neoforge/common/ModConfigSpec";
const BUILDER: &str = "net/neoforged/neoforge/common/ModConfigSpec$Builder";
const CONFIG_TYPE: &str = "net/neoforged/fml/config/ModConfig$Type";
const PAIR: &str = "org/apache/commons/lang3/tuple/Pair";
const REGISTRY: &str = "fuzs/forgeconfigapiport/fabric/api/v5/ConfigRegistry";
const SCREEN: &str = "fuzs/forgeconfigapiport/fabric/api/v5/client/ConfigScreenFactoryRegistry";
const EVENTS: &str = "fuzs/forgeconfigapiport/fabric/api/v5/ModConfigEvents";

#[derive(Default, Clone)]
pub struct Config {
    pub files: BTreeMap<String, Value>,
    pub screens: BTreeMap<String, Value>,
}
impl Config {
    pub fn roots(&self) -> Vec<Value> {
        self.files
            .values()
            .chain(self.screens.values())
            .copied()
            .collect()
    }
    pub fn apply(&self, vm: &mut Vm, file: &str, bytes: &[u8]) -> Result<usize> {
        let spec = *self.files.get(file).ok_or("unregistered config")?;
        let kind = vm.obj(spec)?.get("#type").ok_or("config scope")?;
        if vm.kind(kind)? != CONFIG_TYPE || vm.text(kind)? != "SERVER" {
            return Err("remote config scope".into());
        }
        if bytes.len() > 256 * 1024 {
            return Err("config length".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "config encoding")?;
        let table = toml::from_str::<toml::Table>(text).map_err(|_| "invalid config")?;
        let mut changes = Vec::new();
        for &handle in &vm.obj(spec)?.elements.clone() {
            let property = vm.obj(handle)?;
            let mut it = property.text.split('.');
            let Some(mut v) = it.next().and_then(|s| table.get(s)) else {
                continue;
            };
            let mut found = true;
            for part in it {
                if let Some(n) = v.get(part) {
                    v = n;
                } else {
                    found = false;
                    break;
                }
            }
            if !found {
                continue;
            }
            // The commit below only replaces existing entries, so it cannot
            // exhaust the heap halfway through applying the file.
            property
                .get("#current")
                .ok_or("undefined config property")?;
            let default = property.get("#default").ok_or("missing default")?;
            let new = match (v, vm.kind(default)?) {
                (toml::Value::Boolean(b), "java/lang/Boolean") => I(*b as i32),
                (toml::Value::Integer(i), "java/lang/Integer") => {
                    I(i32::try_from(*i).map_err(|_| "config integer")?)
                }
                (toml::Value::Integer(i), "java/lang/Long") => J(*i),
                (toml::Value::Float(x), "java/lang/Double") if x.is_finite() => D(*x),
                (toml::Value::String(s), "java/lang/String") => {
                    changes.push((handle, vm.string(s)?));
                    continue;
                }
                (
                    _,
                    "java/lang/Boolean" | "java/lang/Integer" | "java/lang/Long"
                    | "java/lang/Double" | "java/lang/String",
                ) => return Err("config type mismatch".into()),
                _ => continue,
            };
            for (key, lo) in [("#min", true), ("#max", false)] {
                if let Some(edge) = property.get(key) {
                    let valid = match (new, edge) {
                        (I(a), I(b)) => {
                            if lo {
                                a >= b
                            } else {
                                a <= b
                            }
                        }
                        (J(a), J(b)) => {
                            if lo {
                                a >= b
                            } else {
                                a <= b
                            }
                        }
                        (D(a), D(b)) => {
                            if lo {
                                a >= b
                            } else {
                                a <= b
                            }
                        }
                        _ => false,
                    };
                    if !valid {
                        return Err("out of range config".into());
                    }
                }
            }
            let next = if vm.kind(default)? == "java/lang/Boolean" {
                let v = vm.alloc("java/lang/Boolean")?;
                vm.set(v, "#value", new)?;
                v
            } else {
                boxed(vm, new)?
            };
            changes.push((handle, next));
        }
        let count = changes.len();
        for (handle, new) in changes {
            vm.set(handle, "#current", new)?;
        }
        Ok(count)
    }
}
fn boxed(vm: &mut Vm, v: Value) -> Result<Value> {
    let kind = match v {
        I(_) => "java/lang/Integer",
        J(_) => "java/lang/Long",
        D(_) => "java/lang/Double",
        F(_) => "java/lang/Float",
        _ => return Ok(v),
    };
    let o = vm.alloc(kind)?;
    vm.set(o, "#value", v)?;
    Ok(o)
}
pub fn field(h: &Host, vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    let kind = m.owner.as_str();
    match (kind, m.name.as_str()) {
        (CONFIG_TYPE, "SERVER" | "COMMON" | "CLIENT") => vm.intern(kind, &m.name).map(Some),
        (REGISTRY | SCREEN, "INSTANCE") if h.enabled.contains("forgeconfigapiport") => {
            vm.intern(kind, &m.name).map(Some)
        }
        _ => Ok(None),
    }
}
pub fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let value = match (c, n, a) {
        (BUILDER, "<init>", []) => Void,
        (BUILDER, "comment" | "translation" | "worldRestart" | "gameRestart", _) => o,
        (BUILDER, "push", [key]) => {
            let segment = vm.text(*key)?;
            if segment.len() > 256 || vm.obj(o)?.text.len() + segment.len() > 1024 {
                return Err("config path".into());
            }
            let path = format!("{}{}.", vm.obj(o)?.text, segment);
            vm.obj_mut(o)?.text = path;
            o
        }
        (BUILDER, "pop", args) => {
            let count = match args {
                [] => 1,
                [I(n)] if *n > 0 && *n < 128 => *n,
                _ => return Err("pop count".into()),
            };
            let s = &mut vm.obj_mut(o)?.text;
            for _ in 0..count {
                if s.pop() != Some('.') {
                    return Err("config path underflow".into());
                }
                s.truncate(s.rfind('.').map_or(0, |i| i + 1));
            }
            o
        }
        (
            BUILDER,
            "define" | "defineEnum" | "defineInRange" | "defineList" | "defineListAllowEmpty",
            [key, default, ..],
        ) => {
            let ty = class(m.signature()?.ret)?;
            let path = format!("{}{}", vm.text(o)?, vm.text(*key)?);
            if path.len() > 1280 || vm.obj(o)?.elements.len() >= 4096 {
                return Err("config definition limit".into());
            }
            let val = if ty.ends_with("$BooleanValue") {
                let v = vm.alloc("java/lang/Boolean")?;
                vm.set(v, "#value", I(default.boolean()? as i32))?;
                v
            } else if matches!(default, Ref(_)) && vm.obj(*default)?.lambda.is_some() {
                let v = vm.apply(h, *default, &[])?;
                boxed(vm, v)?
            } else {
                boxed(vm, *default)?
            };
            let result = vm.named(ty, &path)?;
            vm.set(result, "#default", val)?;
            vm.set(result, "#current", val)?;
            if n == "defineInRange" && a.len() >= 4 {
                vm.set(result, "#min", a[2])?;
                vm.set(result, "#max", a[3])?;
            }
            vm.reserve(32)?;
            vm.obj_mut(o)?.elements.push(result);
            result
        }
        (BUILDER, "configure", [factory]) => {
            let options = vm.apply(h, *factory, &[o])?;
            let spec = vm.sequence(SPEC, &vm.obj(o)?.elements.clone())?;
            vm.sequence(PAIR, &[options, spec])?
        }
        (BUILDER, "build", []) => vm.sequence(SPEC, &vm.obj(o)?.elements.clone())?,
        (PAIR, "getLeft" | "getRight", []) => *vm
            .obj(o)?
            .elements
            .get((n == "getRight") as usize)
            .ok_or("invalid pair")?,
        ("net/neoforged/fml/config/ModConfig", "getSpec", []) => {
            vm.obj(o)?.get("#spec").ok_or("config spec")?
        }
        ("net/neoforged/fml/config/ModConfig", "getType", []) => {
            vm.obj(o)?.get("#type").ok_or("config type")?
        }
        ("net/neoforged/fml/config/ModConfig", "getFileName", []) => {
            vm.string(&vm.text(o)?.to_owned())?
        }
        (SPEC, "isLoaded", []) => I(h.config.files.values().any(|v| *v == o) as i32),
        (name, "get" | "getDefault", [])
            if name.starts_with("net/neoforged/neoforge/common/ModConfigSpec$") =>
        {
            let v = vm
                .obj(o)?
                .get(if n == "get" { "#current" } else { "#default" })
                .ok_or("config value")?;
            if m.signature()?.ret.starts_with('L') {
                v
            } else {
                vm.obj(v)?.get("#value").ok_or("primitive config")?
            }
        }
        (REGISTRY, "register", [owner, kind, spec, ..]) => {
            if !h.owns_namespace(vm.text(*owner)?)
                || vm.kind(*spec)? != SPEC
                || vm.kind(*kind)? != CONFIG_TYPE
            {
                return Err("config owner".into());
            }
            let file = if let Some(v) = a.get(3) {
                vm.text(*v)?.to_owned()
            } else {
                format!(
                    "{}-{}.toml",
                    vm.text(*owner)?,
                    vm.text(*kind)?.to_ascii_lowercase()
                )
            };
            if file.contains(['/', '\\', '\0'])
                || file.len() > 255
                || !file.ends_with(".toml")
                || h.config.files.len() >= 32
                || h.config.files.contains_key(&file)
                || vm.obj(*spec)?.get("#type").is_some()
            {
                return Err("config name".into());
            }
            vm.set(*spec, "#type", *kind)?;
            h.config.files.insert(file, *spec);
            Void
        }
        (SCREEN, "register", [owner, factory]) if h.owns_namespace(vm.text(*owner)?) => {
            h.config
                .screens
                .insert(vm.text(*owner)?.to_owned(), *factory);
            Void
        }
        (EVENTS, "loading" | "reloading" | "unloading", [owner])
            if h.owns_namespace(vm.text(*owner)?) =>
        {
            vm.intern("net/fabricmc/fabric/api/event/Event", &format!("{c}.{n}"))?
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

impl Runtime {
    pub fn accepts_config(&self, file: &str) -> bool {
        self.host
            .config
            .files
            .get(file)
            .and_then(|v| self.vm.obj(*v).ok()?.get("#type"))
            .and_then(|v| self.vm.text(v).ok())
            == Some("SERVER")
    }
    // A remote configuration can touch just a declared SERVER spec. Dispatch
    // its callbacks only in a session, after the entire file has parsed.
    pub fn configure(&mut self, files: &[(String, Vec<u8>)], reload: bool) -> Result<()> {
        if self.host.config.files.is_empty() {
            return Ok(());
        }
        self.vm.begin_callback()?;
        let phase = if reload { "reloading" } else { "loading" };
        let handlers = self
            .host
            .events
            .get(&format!("{EVENTS}.{phase}"))
            .cloned()
            .unwrap_or_default();
        let mut seen = BTreeSet::new();
        for (name, _) in files {
            if self.host.config.files.contains_key(name)
                && (!self.accepts_config(name) || !seen.insert(name))
            {
                return Err("ambiguous or non-server configuration".into());
            }
        }
        for (name, spec) in self.host.config.files.clone() {
            let file = files.iter().find(|(k, _)| k == &name);
            if let Some((_, bytes)) = file {
                self.host.config.apply(&mut self.vm, &name, bytes)?;
            } else if reload {
                continue;
            }
            let kind = self.vm.obj(spec)?.get("#type").ok_or("config scope")?;
            let config = self.vm.named("net/neoforged/fml/config/ModConfig", &name)?;
            self.vm.set(config, "#spec", spec)?;
            self.vm.set(config, "#type", kind)?;
            for &handler in &handlers {
                self.vm.apply(&mut self.host, handler, &[config])?;
            }
        }
        self.collect(&[])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILE: &str = "demo-server.toml";
    fn setup() -> (Runtime, [Value; 2]) {
        let mut vm = Vm::new(Default::default(), Default::default());
        let mut host = Host::default();
        let values = ["size.rows", "size.cols"].map(|key| {
            let value = vm.named("property", key).unwrap();
            let before = boxed(&mut vm, I(3)).unwrap();
            for (k, v) in [
                ("#default", before),
                ("#current", before),
                ("#min", I(1)),
                ("#max", I(12)),
            ] {
                vm.set(value, k, v).unwrap();
            }
            value
        });
        for scope in ["SERVER", "CLIENT", "COMMON"] {
            let spec = vm.sequence(SPEC, &values).unwrap();
            let kind = vm.intern(CONFIG_TYPE, scope).unwrap();
            vm.set(spec, "#type", kind).unwrap();
            host.config
                .files
                .insert(format!("demo-{}.toml", scope.to_ascii_lowercase()), spec);
        }
        (Runtime { vm, host }, values)
    }
    fn current(rt: &Runtime, v: Value, key: &str) -> Value {
        let vm = &rt.vm;
        vm.obj(vm.obj(v).unwrap().get(key).unwrap())
            .unwrap()
            .get("#value")
            .unwrap()
    }
    #[test]
    fn server_spec_applies_after_full_validation() {
        let (mut rt, values) = setup();
        rt.configure(&[(FILE.into(), b"[size]\nrows=1\ncols=12".to_vec())], false)
            .unwrap();
        assert_eq!(values.map(|v| current(&rt, v, "#current")), [I(1), I(12)]);
        assert_eq!(values.map(|v| current(&rt, v, "#default")), [I(3), I(3)]);
        for invalid in ["0", "13", "4294967295", "false", "'7'", "["] {
            let bytes = format!("[size]\nrows=6\ncols={invalid}").into_bytes();
            assert!(rt.configure(&[(FILE.into(), bytes)], true).is_err());
            assert_eq!(values.map(|v| current(&rt, v, "#current")), [I(1), I(12)]);
        }
        rt.configure(&[(FILE.into(), b"[size]\ncols=8".to_vec())], true)
            .unwrap();
        assert_eq!(values.map(|v| current(&rt, v, "#current")), [I(1), I(8)]);
    }
    #[test]
    fn remote_config_is_scoped_and_bounded() {
        let (mut rt, values) = setup();
        let valid = (FILE.to_owned(), b"[size]\nrows=6".to_vec());
        assert!(rt.accepts_config(FILE));
        for name in [
            "demo-client.toml",
            "demo-common.toml",
            "other-server.toml",
            "../demo-server.toml",
        ] {
            assert!(!rt.accepts_config(name));
            assert!(rt.host.config.apply(&mut rt.vm, name, &valid.1).is_err());
        }
        assert!(rt.configure(&[valid.clone(), valid.clone()], true).is_err());
        assert!(
            rt.configure(&[valid, ("demo-client.toml".into(), vec![])], true)
                .is_err()
        );
        for bytes in [vec![b' '; 256 * 1024 + 1], vec![255, 255]] {
            assert!(rt.configure(&[(FILE.into(), bytes)], true).is_err());
        }
        assert_eq!(values.map(|v| current(&rt, v, "#current")), [I(3), I(3)]);
    }
}

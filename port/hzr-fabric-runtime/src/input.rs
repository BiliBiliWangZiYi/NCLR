//! Translation keys are the public identifiers of mod key mappings. Only
//! dispatch client ticks in response to a real input event.
use super::*;
use game::at;
const KEY: &str = "net/minecraft/client/KeyMapping";
const CATEGORY: &str = "net/minecraft/client/KeyMapping$Category";
const TYPE: &str = "com/mojang/blaze3d/platform/InputConstants$Type";
const BIND: &str = "com/mojang/blaze3d/platform/InputConstants$Key";
const INPUT: &str = "com/mojang/blaze3d/platform/InputConstants";
const HELPER: &str = "net/fabricmc/fabric/api/client/keymapping/v1/KeyMappingHelper";
const EVENTS: &str = "net/fabricmc/fabric/api/client/event/lifecycle/v1/ClientTickEvents";
pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    Ok(Some(match (m.owner.as_str(), m.name.as_str()) {
        (TYPE, _) => vm.intern(TYPE, &m.name)?,
        (INPUT, "UNKNOWN") => {
            let key = vm.intern(BIND, "unknown")?;
            let ty = vm.intern(TYPE, "KEYBOARD")?;
            vm.set(key, "#type", ty)?;
            vm.set(key, "#code", I(-1))?;
            key
        }
        ("net/fabricmc/fabric/api/event/Event", "DEFAULT_PHASE") => {
            vm.intern("net/minecraft/resources/Identifier", "fabric:default")?
        }
        ("net/minecraft/sounds/SoundSource", _) => vm.intern(&m.owner, &m.name)?,
        ("net/minecraft/sounds/SoundEvents", _) => {
            let value = vm.intern("net/minecraft/sounds/SoundEvent", &m.name)?;
            if m.desc.ends_with("Reference;") {
                let holder = vm.alloc(bindings::class(&m.desc)?)?;
                vm.set(holder, "#value", value)?;
                holder
            } else {
                value
            }
        }
        _ => return Ok(None),
    }))
}
pub(super) fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let (c, n) = (m.owner.as_str(), m.name.as_str());
    let value = match (c, n, a) {
        (CATEGORY, "<init>", [id]) => {
            vm.set(o, "#id", *id)?;
            Void
        }
        (CATEGORY, "register", [id]) => vm.sequence(CATEGORY, &[*id])?,
        (KEY, "<init>", [name, .., I(code), cat]) => {
            let ty = if a.len() == 4 {
                a[1]
            } else {
                vm.intern(TYPE, "KEYBOARD")?
            };
            let key = if *code < 0 {
                vm.intern(BIND, "unknown")?
            } else {
                vm.alloc(BIND)?
            };
            vm.set(key, "#type", ty)?;
            vm.set(key, "#code", I(*code))?;
            vm.set(o, "key", key)?;
            vm.set(o, "#name", *name)?;
            vm.set(o, "#category", *cat)?;
            Void
        }
        (KEY, "getName", []) => at(vm, o, "#name")?,
        (KEY, "isUnbound", []) => I((at(vm, at(vm, o, "key")?, "#code")?.int()? < 0) as i32),
        (KEY, "matchesMouse", [e]) => {
            let key = at(vm, o, "key")?;
            I((vm.text(at(vm, key, "#type")?)? == "MOUSE"
                && at(vm, key, "#code")? == at(vm, *e, "button")?) as i32)
        }
        (KEY, "isDown", []) => I((o == h.game.pressed) as i32),
        (KEY, "consumeClick", []) => {
            let down = o == h.game.pressed && h.game.edge;
            if down {
                h.game.edge = false;
            }
            I(down as i32)
        }
        (TYPE, "values", []) => {
            let mut keys = Vec::new();
            for name in ["KEYBOARD", "SCANCODE", "MOUSE"] {
                keys.push(vm.intern(TYPE, name)?);
            }
            vm.sequence("[Lcom/mojang/blaze3d/platform/InputConstants$Type;", &keys)?
        }
        (TYPE, "ordinal", []) => I(match vm.text(o)? {
            "KEYBOARD" => 0,
            "SCANCODE" => 1,
            "MOUSE" => 2,
            _ => return Err("input category".into()),
        }),
        (BIND, "getValue", []) => at(vm, o, "#code")?,
        (BIND, "getType", []) => at(vm, o, "#type")?,
        (INPUT, "isKeyDown", [I(code)]) => I((h.game.pressed != Null
            && at(vm, at(vm, h.game.pressed, "key")?, "#code")? == I(*code))
            as i32),
        (HELPER, "registerKeyMapping", [key]) => {
            let name = vm.text(at(vm, *key, "#name")?)?;
            if h.game.keys.len() >= 128 || name.len() > 256 || name.is_empty() {
                return Err("key mapping limit".into());
            }
            h.game.keys.insert(name.to_owned(), *key);
            *key
        }
        ("net/minecraft/core/Holder$Reference" | "net/minecraft/core/Holder", "value", []) => {
            at(vm, o, "#value")?
        }
        (
            "net/minecraft/world/level/Level" | "net/minecraft/client/multiplayer/ClientLevel",
            "playSound",
            _,
        ) => Void,
        _ => return Ok(None),
    };
    Ok(Some(value))
}
impl Runtime {
    pub fn key(&mut self, name: &str, player: &Player, wire: &dyn NativeWire) -> Result<()> {
        self.vm.begin_callback()?;
        self.update_player(player, wire)?;
        let (vm, h) = (&mut self.vm, &mut self.host);
        let key = *h.game.keys.get(name).ok_or("unknown input")?;
        let queued = h.game.sent.len();
        h.game.pressed = key;
        h.game.edge = true;
        let result = (|| -> Result<()> {
            for phase in ["START_CLIENT_TICK", "END_CLIENT_TICK"] {
                if let Some(handlers) = h.events.get(&format!("{EVENTS}.{phase}")).cloned() {
                    let mc = h.game.client;
                    for handler in handlers {
                        vm.apply(h, handler, &[mc])?;
                    }
                }
            }
            Ok(())
        })();
        h.game.pressed = Null;
        h.game.edge = false;
        if result.is_err() {
            h.game.sent.truncate(queued);
        }
        self.collect(&[])?;
        result
    }
}

impl Runtime {
    pub fn bound_key(&self, code: i32) -> Option<&str> {
        if code < 0 {
            return None;
        }
        self.host.game.keys.iter().find_map(|(name, &binding)| {
            let key = at(&self.vm, binding, "key").ok()?;
            let ty = self.vm.text(at(&self.vm, key, "#type").ok()?).ok()?;
            (ty == "KEYBOARD" && at(&self.vm, key, "#code").ok()? == I(code))
                .then_some(name.as_str())
        })
    }
}

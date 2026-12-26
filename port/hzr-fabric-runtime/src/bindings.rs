use super::*;
const ID: &str = "net/minecraft/resources/Identifier";
const MENU: &str = "net/fabricmc/fabric/api/menu/v1/ExtendedMenuType";
const TYPE: &str = "net/minecraft/network/protocol/common/custom/CustomPacketPayload$Type";
const PAYLOADS: &str = "net/fabricmc/fabric/api/networking/v1/PayloadTypeRegistry";
const CLIENT: &str = "net/fabricmc/fabric/api/client/networking/v1/ClientPlayNetworking";
const BUILTINS: &str = "net/minecraft/core/registries/BuiltInRegistries";
const LOADER: &str = "net/fabricmc/loader/api/FabricLoader";
const EVENT: &str = "net/fabricmc/fabric/api/event/Event";

pub(super) fn class(desc: &str) -> Result<&str> {
    desc.strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "expected class descriptor".into())
}
fn put(map: &mut BTreeMap<String, Value>, key: &str, v: Value) -> Result<()> {
    if map.len() >= 256 {
        return Err("registration count".into());
    }
    if let Some(old) = map.get(key)
        && *old != v
    {
        return Err(Error::new(format!("duplicate registration {key}")));
    }
    map.insert(key.to_owned(), v);
    Ok(())
}
impl Bindings for Host {
    fn is_a(&self, name: &str, parent: &str) -> bool {
        matches!(
            (name, parent),
            (
                "net/minecraft/network/chat/MutableComponent",
                "net/minecraft/network/chat/Component"
            ) | (
                "net/minecraft/world/level/block/BedBlock",
                "net/minecraft/world/level/block/Block"
            ) | (
                "net/minecraft/client/multiplayer/ClientLevel",
                "net/minecraft/world/level/Level"
            ) | (
                "net/minecraft/world/item/BlockItem",
                "net/minecraft/world/item/Item"
            ) | (
                "net/minecraft/world/SimpleContainer"
                    | "net/minecraft/world/entity/player/Inventory",
                "net/minecraft/world/Container"
            ) | (
                "net/minecraft/world/entity/player/Player",
                "net/minecraft/world/entity/Entity" | "net/minecraft/world/entity/LivingEntity"
            ) | (MENU, "net/minecraft/world/inventory/MenuType")
                | (
                    "net/neoforged/neoforge/common/ModConfigSpec",
                    "net/neoforged/fml/config/IConfigSpec"
                )
        )
    }
    fn get_static(&mut self, vm: &mut Vm, f: &Method) -> Result<Option<Value>> {
        if let Some(v) = components::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = input::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = screen::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = registry::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = game::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = codec::field(vm, f)? {
            return Ok(Some(v));
        }
        if let Some(v) = config::field(self, vm, f)? {
            return Ok(Some(v));
        }
        let v = match (f.owner.as_str(), f.name.as_str()) {
            (BUILTINS, _) => vm.intern(class(&f.desc)?, &f.name)?,
            (owner, _)
                if owner.starts_with("net/fabricmc/fabric/api/")
                    && f.desc == "Lnet/fabricmc/fabric/api/event/Event;" =>
            {
                vm.intern(EVENT, &format!("{owner}.{}", f.name))?
            }
            _ => return Ok(None),
        };
        Ok(Some(v))
    }
    fn call(
        &mut self,
        vm: &mut Vm,
        m: &Method,
        r: Option<Value>,
        a: &[Value],
    ) -> Result<Option<Value>> {
        let c = m.owner.as_str();
        let n = m.name.as_str();
        let o = r.unwrap_or(Null);
        if let Some(v) = block::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = components::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = input::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = screen::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = tag::binding(vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = registry::binding(vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = game::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = codec::binding(vm, m, o, a)? {
            return Ok(Some(v));
        }
        if let Some(v) = config::binding(self, vm, m, o, a)? {
            return Ok(Some(v));
        }
        let result = match (c, n, a) {
            ("net/minecraft/class_2960", "method_60655", [ns, path]) => {
                vm.intern(c, &format!("{}:{}", vm.text(*ns)?, vm.text(*path)?))?
            }
            (ID, "fromNamespaceAndPath", [ns, path]) => {
                vm.intern(ID, &format!("{}:{}", vm.text(*ns)?, vm.text(*path)?))?
            }
            (ID, "parse" | "tryParse" | "withDefaultNamespace", [path]) => {
                let s = vm.text(*path)?;
                let id = if s.contains(':') {
                    s.into()
                } else {
                    format!("minecraft:{s}")
                };
                vm.intern(ID, &id)?
            }
            (ID, "getNamespace" | "getPath", []) => {
                let (ns, path) = vm.text(o)?.split_once(':').ok_or("identifier")?;
                vm.string(&if n == "getPath" { path } else { ns }.to_owned())?
            }
            (LOADER, "getInstance", []) => vm.intern(LOADER, "client")?,
            (LOADER, "isModLoaded", [k]) => I(self.enabled.contains(vm.text(*k)?) as i32),
            (LOADER, "isDevelopmentEnvironment", []) => I(0),
            ("org/apache/logging/log4j/LogManager" | "org/slf4j/LoggerFactory", "getLogger", _) => {
                vm.intern(class(m.signature()?.ret)?, "logger")?
            }
            (MENU, "<init>", [factory, codec]) => {
                if vm.obj(*factory)?.lambda.is_none() {
                    return Err("menu factory".into());
                }
                vm.set(o, "#factory", *factory)?;
                vm.set(o, "#codec", *codec)?;
                Void
            }
            (
                "net/minecraft/core/Registry" | "net/minecraft/core/DefaultedRegistry",
                "get" | "getValue" | "containsKey",
                [id],
            ) => {
                let registry = vm.text(o)?.to_owned();
                let key = vm.text(*id)?.to_owned();
                let local = match registry.as_str() {
                    "ITEM" => self.game.items.get(&key),
                    "BLOCK" => self.game.blocks.get(&key),
                    "DATA_COMPONENT_TYPE" => self.game.components.get(&key),
                    _ => self.game.registered.get(&format!("{registry}/{key}")),
                }
                .copied();
                let known = local.is_some()
                    || self
                        .game
                        .registry
                        .get(&registry)
                        .is_some_and(|s| s.contains(&key));
                if n == "containsKey" {
                    I(known as i32)
                } else {
                    let value = if let Some(x) = local {
                        x
                    } else if known {
                        let class = match registry.as_str() {
                            "ITEM" => "net/minecraft/world/item/Item",
                            "BLOCK" => "net/minecraft/world/level/block/Block",
                            "FLUID" => "net/minecraft/world/level/material/Fluid",
                            "ENTITY_TYPE" => "net/minecraft/world/entity/EntityType",
                            _ => "java/lang/Object",
                        };
                        vm.intern(class, &key)?
                    } else {
                        Null
                    };
                    if n == "getValue" {
                        value
                    } else {
                        let opt = vm.alloc("java/util/Optional")?;
                        if known {
                            let holder = vm.alloc("net/minecraft/core/Holder$Reference")?;
                            vm.set(holder, "#value", value)?;
                            vm.set(opt, "#some", holder)?;
                        }
                        opt
                    }
                }
            }
            ("net/minecraft/core/Registry", "register", [registry, key, value]) => {
                let id = vm.text(*key)?.to_owned();
                if !self.owns_id(&id) {
                    return Err("foreign registration".into());
                }
                let registry = vm.text(*registry)?.to_owned();
                match registry.as_str() {
                    "ITEM" | "DATA_COMPONENT_TYPE" | "BLOCK" => {
                        let map = match registry.as_str() {
                            "ITEM" => &mut self.game.items,
                            "BLOCK" => &mut self.game.blocks,
                            _ => &mut self.game.components,
                        };
                        if map.len() >= 4096 {
                            return Err("registry limit".into());
                        }
                        vm.set(*value, "#id", *key)?;
                        map.insert(id, *value);
                    }
                    "ENTITY_TYPE" | "CREATIVE_MODE_TAB" | "SOUND_EVENT" | "BLOCK_ENTITY_TYPE" => {
                        vm.set(*value, "#id", *key)?;
                        put(
                            &mut self.game.registered,
                            &format!("{registry}/{id}"),
                            *value,
                        )?;
                    }
                    "MENU" if vm.kind(*value)? == MENU => {
                        vm.set(*value, "#id", *key)?;
                        put(&mut self.menus, &id, *value)?;
                    }
                    _ => return Ok(None),
                }
                *value
            }
            ("net/minecraft/client/gui/screens/MenuScreens", "register", [menu, factory]) => {
                let id = vm.text(vm.obj(*menu)?.get("#id").ok_or("menu is unregistered")?)?;
                if !self.owns_id(id) {
                    return Err("foreign menu".into());
                }
                put(&mut self.screens, id, *factory)?;
                Void
            }
            (TYPE, "<init>", [id]) => {
                vm.set(o, "#id", *id)?;
                Void
            }
            (TYPE, "id", []) => vm.obj(o)?.get("#id").ok_or("missing type id")?,
            (PAYLOADS, "clientboundPlay" | "serverboundPlay", []) => vm.intern(PAYLOADS, n)?,
            (PAYLOADS, "register", [ty, codec]) => {
                let id = vm.text(vm.obj(*ty)?.get("#id").ok_or("payload type")?)?;
                if !self.owns_id(id) {
                    return Err("foreign payload".into());
                }
                let map = match vm.text(o)? {
                    "clientboundPlay" => &mut self.incoming,
                    "serverboundPlay" => &mut self.outgoing,
                    _ => return Err("payload phase".into()),
                };
                put(map, id, *codec)?;
                vm.sequence(class(m.signature()?.ret)?, a)?
            }
            (CLIENT, "registerGlobalReceiver", [ty, handler]) => {
                let id = vm.text(vm.obj(*ty)?.get("#id").ok_or("payload type")?)?;
                if !self.owns_id(id) {
                    return Err("foreign receiver".into());
                }
                put(&mut self.receivers, id, *handler)?;
                I(1)
            }
            (
                "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking",
                "registerGlobalReceiver",
                [_, _],
            ) => I(0),
            (EVENT, "addPhaseOrdering", [_, _]) => Void,
            (EVENT, "register", [handler] | [_, handler]) => {
                let key = vm.text(o)?;
                if self.events.len() >= 128 {
                    return Err("event limit".into());
                }
                let list = self.events.entry(key.to_owned()).or_default();
                if list.len() >= 128 {
                    return Err("event limit".into());
                }
                list.push(*handler);
                Void
            }
            ("net/fabricmc/fabric/api/client/model/loading/v1/ExtraModelKey", "create", [id]) => {
                vm.sequence(c, &[*id])?
            }
            (
                "net/minecraft/client/resources/model/sprite/Material"
                | "net/minecraft/client/renderer/block/FluidModel$Unbaked",
                "<init>",
                _,
            ) => {
                vm.reserve(16 * a.len())?;
                vm.obj_mut(o)?.elements = a.to_vec();
                Void
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}

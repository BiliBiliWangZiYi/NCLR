//! Local registration objects. Persistent codecs are descriptors only. Stream
//! codecs remain executable and are bound to the negotiated registry by name.
use super::*;
use bindings::class;
const RC: &str = "net/minecraft/resources/ResourceKey";
const PROP: &str = "net/minecraft/world/item/Item$Properties";
const ITEM: &str = "net/minecraft/world/item/Item";
const BLOCK_ITEM: &str = "net/minecraft/world/item/BlockItem";
const COMPONENT: &str = "net/minecraft/core/component/DataComponentType";
const BUILDER: &str = "net/minecraft/core/component/DataComponentType$Builder";
const CODEC: &str = "com/mojang/serialization/Codec";
const MAP: &str = "com/mojang/serialization/MapCodec";
const PRIM: &str = "com/mojang/serialization/codecs/PrimitiveCodec";
const RECORD: &str = "com/mojang/serialization/codecs/RecordCodecBuilder";
const BPROPS: &str = "net/minecraft/world/level/block/state/BlockBehaviour$Properties";
const BLOCK: &str = "net/minecraft/world/level/block/Block";
const STATE: &str = "net/minecraft/world/level/block/state/BlockState";
const DEF: &str = "net/minecraft/world/level/block/state/StateDefinition";
const DIR: &str = "net/minecraft/core/Direction";
const BLOCK_ENTITY_BUILDER: &str =
    "net/fabricmc/fabric/api/object/builder/v1/block/entity/FabricBlockEntityTypeBuilder";
const BLOCK_ENTITY_TYPE: &str = "net/minecraft/world/level/block/entity/BlockEntityType";
const STREAM: &str = "net/minecraft/network/codec/StreamCodec";

pub fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let v = match (c, m.name.as_str()) {
        ("net/minecraft/class_2741", _) if m.desc.starts_with("Lnet/minecraft/class_") => {
            vm.intern(class(&m.desc)?, &m.name)?
        }
        (CODEC, _) if m.desc.ends_with("/PrimitiveCodec;") => vm.intern(PRIM, &m.name)?,
        (_, "CODEC" | "OPTIONAL_CODEC")
            if c.starts_with("net/minecraft/") && m.desc == "Lcom/mojang/serialization/Codec;" =>
        {
            vm.intern(CODEC, &format!("{c}.{}", m.name))?
        }
        ("net/minecraft/world/item/component/ItemContainerContents", "STREAM_CODEC") => {
            vm.intern(STREAM, "ITEM_CONTAINER_CONTENTS")?
        }
        ("net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant", "PACKET_CODEC") => {
            vm.intern(STREAM, "FLUID_VARIANT")?
        }
        (
            DIR
            | "net/minecraft/world/entity/ai/attributes/AttributeModifier$Operation"
            | "net/minecraft/world/entity/MobCategory"
            | "net/minecraft/ChatFormatting"
            | "net/minecraft/world/level/block/state/properties/BedPart"
            | "net/minecraft/world/phys/shapes/BooleanOp"
            | "net/minecraft/world/level/block/state/properties/BlockStateProperties"
            | "net/minecraft/world/level/material/MapColor"
            | "net/minecraft/world/level/block/SoundType"
            | "net/minecraft/world/level/material/PushReaction"
            | "net/minecraft/world/item/Rarity"
            | "net/minecraft/world/item/DyeColor",
            _,
        ) => vm.intern(class(&m.desc)?, &m.name)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}
pub fn binding(vm: &mut Vm, m: &Method, o: Value, a: &[Value]) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let v = match (c, m.name.as_str(), a) {
        (
            "net/minecraft/world/entity/ai/targeting/TargetingConditions",
            "forCombat" | "forNonCombat",
            [],
        ) => vm.named(c, &m.name)?,
        ("net/minecraft/world/entity/ai/targeting/TargetingConditions", "range", [dist]) => {
            vm.set(o, "range", *dist)?;
            o
        }
        (
            "net/minecraft/world/entity/ai/attributes/AttributeModifier",
            "<init>",
            [id, amount, op],
        ) => {
            vm.set(o, "id", *id)?;
            vm.set(o, "amount", *amount)?;
            vm.set(o, "operation", *op)?;
            Void
        }
        (RC, "create", [r, id]) => {
            let key = vm.named(RC, &vm.text(*id)?.to_owned())?;
            vm.set(key, "#id", *id)?;
            vm.set(key, "#registry", *r)?;
            key
        }
        (RC, "identifier" | "location", []) => vm.obj(o)?.get("#id").ok_or("missing key")?,
        (COMPONENT, "builder", []) => vm.alloc(BUILDER)?,
        (BUILDER, "networkSynchronized", [codec]) => {
            vm.set(o, "#codec", *codec)?;
            o
        }
        (BUILDER, "persistent", [codec]) => {
            vm.set(o, "#persistent", *codec)?;
            o
        }
        (BUILDER, "cacheEncoding", []) => o,
        (BUILDER, "build", []) => {
            let val = vm.alloc(COMPONENT)?;
            for key in ["#codec", "#persistent"] {
                if let Some(x) = vm.obj(o)?.get(key) {
                    vm.set(val, key, x)?;
                }
            }
            val
        }
        // An intermediary block codec retains the constructor, without
        // invoking it during class initialization or interpreting network data.
        (owner, "method_54094" | "simpleCodec", [factory])
            if owner.starts_with("net/minecraft/")
                && m.desc
                    == "(Ljava/util/function/Function;)Lcom/mojang/serialization/MapCodec;" =>
        {
            vm.sequence(MAP, &[*factory])?
        }
        ("net/minecraft/class_2248", "method_9541", [_, _, _, _, _, _])
            if m.desc == "(DDDDDD)Lnet/minecraft/class_265;" =>
        {
            vm.sequence("net/minecraft/class_265", a)?
        }
        (RECORD, "create" | "mapCodec", [_])
        | (
            CODEC | MAP | PRIM,
            "fieldOf" | "listOf" | "mapPair" | "unit" | "codec" | "xmap" | "optionalFieldOf"
            | "intRange",
            _,
        ) => {
            let obj = vm.sequence(class(m.signature()?.ret)?, a)?;
            if o != Null {
                vm.set(obj, "#parent", o)?;
            }
            obj
        }
        (
            "net/minecraft/network/codec/ByteBufCodecs",
            "fromCodec" | "fromCodecWithRegistries",
            [codec],
        ) => {
            let kind = match vm.text(*codec)? {
                "net/minecraft/nbt/CompoundTag.CODEC" => "COMPOUND_TAG",
                _ => "NBT",
            };
            vm.intern(STREAM, kind)?
        }
        ("net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant", "blank", []) => {
            vm.intern(c, "minecraft:empty")?
        }
        (
            "net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant"
            | "net/fabricmc/fabric/api/transfer/v1/storage/TransferVariant",
            "isBlank",
            [],
        ) => I((vm.text(o)? == "minecraft:empty") as i32),
        ("net/fabricmc/fabric/api/creativetab/v1/FabricCreativeModeTab", "builder", []) => {
            vm.alloc("net/minecraft/world/item/CreativeModeTab$Builder")?
        }
        (
            "net/minecraft/world/item/CreativeModeTab$Builder",
            method @ ("icon" | "title" | "displayItems"),
            [v],
        ) => {
            vm.set(o, method, *v)?;
            o
        }
        ("net/minecraft/world/item/CreativeModeTab$Builder", "build", []) => {
            vm.sequence("net/minecraft/world/item/CreativeModeTab", &[o])?
        }
        (
            "net/fabricmc/fabric/api/creativetab/v1/CreativeModeTabEvents",
            "modifyOutputEvent",
            [id],
        ) => vm.intern(
            "net/fabricmc/fabric/api/event/Event",
            &format!("{c}.{}", vm.text(*id)?),
        )?,
        (PROP, "<init>", []) => Void,
        (PROP, "component", [ty, val]) => {
            vm.set(o, &format!("#component/{}", ty.id()?), *val)?;
            o
        }
        (PROP | BPROPS, "setId", [id]) => {
            vm.set(o, "#id", *id)?;
            o
        }
        (PROP, "stacksTo", [I(count)]) if *count > 0 && *count <= 99 => {
            vm.set(o, "#max", I(*count))?;
            o
        }
        (
            PROP,
            "useBlockDescriptionPrefix"
            | "useItemDescriptionPrefix"
            | "fireResistant"
            | "durability"
            | "rarity"
            | "craftRemainder"
            | "repairable"
            | "food"
            | "enchantable"
            | "requiredFeatures",
            _,
        ) => o,
        (BLOCK_ITEM, "<init>", [block, props]) => {
            vm.set(o, "#block", *block)?;
            vm.set(o, "#props", *props)?;
            Void
        }
        (ITEM, "<init>", [props]) => {
            vm.set(o, "#props", *props)?;
            Void
        }
        (BLOCK_ITEM, "getBlock", []) => vm.obj(o)?.get("#block").unwrap_or(Null),
        (BLOCK_ENTITY_BUILDER, "create", [factory, blocks]) => {
            if vm.obj(*blocks)?.elements.len() > 1024 {
                return Err("too many block variants".into());
            }
            let builder = vm.alloc(BLOCK_ENTITY_BUILDER)?;
            vm.set(builder, "#factory", *factory)?;
            vm.set(builder, "#blocks", *blocks)?;
            builder
        }
        (BLOCK_ENTITY_BUILDER, "build", [] | [_]) => {
            let ty = vm.alloc(BLOCK_ENTITY_TYPE)?;
            for key in ["#factory", "#blocks"] {
                vm.set(ty, key, game::at(vm, o, key)?)?;
            }
            ty
        }
        (BPROPS, "of" | "ofFullCopy", _) => vm.alloc(BPROPS)?,
        (
            BPROPS,
            "mapColor"
            | "sound"
            | "strength"
            | "forceSolidOn"
            | "pushReaction"
            | "noOcclusion"
            | "noCollision"
            | "instabreak"
            | "requiresCorrectToolForDrops"
            | "lightLevel"
            | "ignitedByLava"
            | "isRedstoneConductor"
            | "bounceRestitution"
            | "fallDistanceReduction",
            _,
        ) => o,
        (BLOCK, "<init>", [props])
        | ("net/minecraft/world/level/block/BedBlock", "<init>", [_, props]) => {
            vm.set(o, "#props", *props)?;
            let def = vm.alloc(DEF)?;
            vm.set(o, "stateDefinition", def)?;
            Void
        }
        ("net/minecraft/world/entity/EntityType$Builder", "of", [_, _]) => vm.sequence(c, a)?,
        (
            "net/minecraft/world/entity/EntityType$Builder",
            "sized" | "clientTrackingRange" | "updateInterval",
            _,
        ) => o,
        ("net/minecraft/world/entity/EntityType$Builder", "build", [key]) => {
            vm.sequence("net/minecraft/world/entity/EntityType", &[o, *key])?
        }
        (BLOCK | "net/minecraft/world/level/block/BedBlock", "registerDefaultState", [state]) => {
            vm.set(o, "#state", *state)?;
            Void
        }
        (DEF, "any", []) => vm.alloc(STATE)?,
        (STATE, "setValue", [key, val]) => {
            vm.set(o, &format!("#p{}", key.id()?), *val)?;
            o
        }
        ("net/minecraft/world/item/DyeColor", "getId" | "ordinal", []) => {
            let colors = [
                "WHITE",
                "ORANGE",
                "MAGENTA",
                "LIGHT_BLUE",
                "YELLOW",
                "LIME",
                "PINK",
                "GRAY",
                "LIGHT_GRAY",
                "CYAN",
                "PURPLE",
                "BLUE",
                "BROWN",
                "GREEN",
                "RED",
                "BLACK",
            ];
            let name = vm.text(o)?;
            I(colors.iter().position(|s| *s == name).ok_or("dye color")? as i32)
        }
        (DIR, "values", []) => {
            let mut entries = Vec::new();
            for s in ["DOWN", "UP", "NORTH", "SOUTH", "WEST", "EAST"] {
                entries.push(vm.intern(DIR, s)?);
            }
            vm.sequence("[Lnet/minecraft/core/Direction;", &entries)?
        }
        (BLOCK, "box", [D(_), D(_), D(_), D(_), D(_), D(_)])
        | ("net/minecraft/world/phys/shapes/Shapes", "or" | "join", _) => {
            vm.sequence("net/minecraft/world/phys/shapes/VoxelShape", a)?
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intermediary_static_block_declarations_are_descriptors() -> Result<()> {
        let mut vm = Vm::new(Default::default(), Limits::default());
        let mut host = Host::default();
        let ns = vm.string("example")?;
        let path = vm.string("tile")?;
        let identifier = Method::new(
            "net/minecraft/class_2960",
            "method_60655",
            "(Ljava/lang/String;Ljava/lang/String;)Lnet/minecraft/class_2960;",
        );
        let id = host.call(&mut vm, &identifier, None, &[ns, path])?.unwrap();
        assert_eq!(vm.text(id)?, "example:tile");
        let factory = vm.alloc("java/util/function/Function")?;
        let codec = Method::new(
            "net/minecraft/class_2248",
            "method_54094",
            "(Ljava/util/function/Function;)Lcom/mojang/serialization/MapCodec;",
        );
        let desc = host.call(&mut vm, &codec, None, &[factory])?.unwrap();
        assert_eq!(vm.kind(desc)?, MAP);
        let prop = Method::new(
            "net/minecraft/class_2741",
            "field_12508",
            "Lnet/minecraft/class_2746;",
        );
        let value = host.get_static(&mut vm, &prop)?.unwrap();
        assert_eq!(vm.kind(value)?, "net/minecraft/class_2746");
        let shape = Method::new(
            "net/minecraft/class_2248",
            "method_9541",
            "(DDDDDD)Lnet/minecraft/class_265;",
        );
        let coords = [0., 0., 0., 16., 4., 16.].map(D);
        let bounds = host.call(&mut vm, &shape, None, &coords)?.unwrap();
        assert_eq!(vm.kind(bounds)?, "net/minecraft/class_265");
        Ok(())
    }
}

use hzr_fabric_runtime::{Entrypoints, Runtime};
use hzr_java_runtime::{
    Bindings, Classes, Method, Value::{self, *}, VirtualFs,
};
use std::collections::BTreeMap;

fn runtime() -> Runtime {
    let mut resources = BTreeMap::new();
    resources.insert("assets/test/data.txt".into(), b"hello".to_vec());
    resources.insert(
        "data/test/tags/item/ruby.json".into(),
        br#"{"values":["test:gem"]}"#.to_vec(),
    );
    let mut item_tags = BTreeMap::new();
    item_tags.insert(
        "test:ruby".into(),
        ["test:gem".to_string()].into_iter().collect(),
    );
    let entries = Entrypoints {
        namespace: "test".into(),
        namespaces: ["test".to_string()].into_iter().collect(),
        main: Vec::new(),
        client: Vec::new(),
    };
    Runtime::load_with_resources(
        Classes::default(),
        &entries,
        ["test".to_string()].into_iter().collect(),
        VirtualFs::default(),
        resources,
        item_tags,
        |_| {},
    )
    .unwrap()
}

fn read_all(rt: &mut Runtime, stream: Value) -> Vec<u8> {
    let bytes = rt
        .vm
        .call(
            &mut rt.host,
            stream,
            &Method::new("java/io/InputStream", "readAllBytes", "()[B"),
            &[],
        )
        .unwrap();
    rt.vm
        .obj(bytes)
        .unwrap()
        .elements
        .iter()
        .map(|v| v.int().unwrap() as u8)
        .collect()
}

#[test]
fn class_resource_stream_reads_host_resources() {
    let mut rt = runtime();
    let class = rt.vm.intern("java/lang/Class", "test/Test").unwrap();
    let name = rt.vm.string("/assets/test/data.txt").unwrap();
    let stream = rt
        .vm
        .call(
            &mut rt.host,
            class,
            &Method::new(
                "java/lang/Class",
                "getResourceAsStream",
                "(Ljava/lang/String;)Ljava/io/InputStream;",
            ),
            &[name],
        )
        .unwrap();
    assert_ne!(stream, Null);
    assert_eq!(read_all(&mut rt, stream), b"hello");
    let missing = rt.vm.string("/assets/test/missing.txt").unwrap();
    let none = rt
        .vm
        .call(
            &mut rt.host,
            class,
            &Method::new(
                "java/lang/Class",
                "getResourceAsStream",
                "(Ljava/lang/String;)Ljava/io/InputStream;",
            ),
            &[missing],
        )
        .unwrap();
    assert_eq!(none, Null);
}

#[test]
fn resource_loader_exposes_host_resources() {
    let mut rt = runtime();
    let pack_type = rt
        .host
        .get_static(
            &mut rt.vm,
            &Method::new(
                "net/minecraft/server/packs/PackType",
                "CLIENT_RESOURCES",
                "Lnet/minecraft/server/packs/PackType;",
            ),
        )
        .unwrap()
        .unwrap();
    let loader = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "get",
                "(Lnet/minecraft/server/packs/PackType;)Lnet/fabricmc/fabric/api/resource/v1/ResourceLoader;",
            ),
            &[pack_type],
        )
        .unwrap();
    let id = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:data.txt")
        .unwrap();
    let opt = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResource",
                "(Lnet/minecraft/resources/Identifier;)Ljava/util/Optional;",
            ),
            &[id],
        )
        .unwrap();
    let resource = rt.vm.obj(opt).unwrap().get("#some").unwrap();
    let stream = rt
        .vm
        .call(
            &mut rt.host,
            resource,
            &Method::new(
                "net/minecraft/server/packs/resources/Resource",
                "open",
                "()Ljava/io/InputStream;",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(read_all(&mut rt, stream), b"hello");
    let location = rt
        .vm
        .call(
            &mut rt.host,
            resource,
            &Method::new(
                "net/minecraft/server/packs/resources/Resource",
                "getLocation",
                "()Lnet/minecraft/resources/Identifier;",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(rt.vm.text(location).unwrap(), "test:data.txt");
    let stream2 = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResourceAsStream",
                "(Lnet/minecraft/resources/Identifier;)Ljava/io/InputStream;",
            ),
            &[id],
        )
        .unwrap();
    assert_eq!(read_all(&mut rt, stream2), b"hello");
    let stack = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResourceStack",
                "(Lnet/minecraft/resources/Identifier;)Ljava/util/List;",
            ),
            &[id],
        )
        .unwrap();
    assert_eq!(rt.vm.obj(stack).unwrap().elements.len(), 1);
    let ns_arg = rt.vm.string("test").unwrap();
    let path_arg = rt.vm.string("").unwrap();
    let type_arg = rt.vm.string(".txt").unwrap();
    let listed = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "listResources",
                "(Ljava/lang/String;Ljava/lang/String;Lnet/fabricmc/fabric/api/resource/v1/ResourceType;)Ljava/util/stream/Stream;",
            ),
            &[ns_arg, path_arg, type_arg],
        )
        .unwrap();
    let ids = rt.vm.obj(listed).unwrap().elements.clone();
    assert_eq!(ids.len(), 1);
    assert_eq!(rt.vm.text(ids[0]).unwrap(), "test:data");
    let all = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getAllResources",
                "(Lnet/minecraft/resources/Identifier;)Ljava/util/List;",
            ),
            &[id],
        )
        .unwrap();
    assert_eq!(rt.vm.obj(all).unwrap().elements.len(), 1);
    let thrown = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResourceOrThrow",
                "(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/server/packs/resources/Resource;",
            ),
            &[id],
        )
        .unwrap();
    assert_ne!(thrown, Null);
    let missing = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:missing.txt")
        .unwrap();
    let empty = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResource",
                "(Lnet/minecraft/resources/Identifier;)Ljava/util/Optional;",
            ),
            &[missing],
        )
        .unwrap();
    assert!(rt.vm.obj(empty).unwrap().get("#some").is_none());
    assert!(
        rt.vm
            .call(
                &mut rt.host,
                loader,
                &Method::new(
                    "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                    "getResourceOrThrow",
                    "(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/server/packs/resources/Resource;",
                ),
                &[missing],
            )
            .is_err()
    );
    let missing_stream = rt
        .vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResourceAsStream",
                "(Lnet/minecraft/resources/Identifier;)Ljava/io/InputStream;",
            ),
            &[missing],
        )
        .unwrap();
    assert_eq!(missing_stream, Null);
    rt.vm
        .call(
            &mut rt.host,
            loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "registerReloadListener",
                "(Lnet/minecraft/resources/Identifier;Lnet/minecraft/server/packs/resources/PreparableReloadListener;)V",
            ),
            &[id, Null],
        )
        .unwrap();
    let server_type = rt
        .host
        .get_static(
            &mut rt.vm,
            &Method::new(
                "net/minecraft/server/packs/PackType",
                "SERVER_DATA",
                "Lnet/minecraft/server/packs/PackType;",
            ),
        )
        .unwrap()
        .unwrap();
    let server_loader = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "get",
                "(Lnet/minecraft/server/packs/PackType;)Lnet/fabricmc/fabric/api/resource/v1/ResourceLoader;",
            ),
            &[server_type],
        )
        .unwrap();
    let tag_id = rt
        .vm
        .intern(
            "net/minecraft/resources/Identifier",
            "test:tags/item/ruby.json",
        )
        .unwrap();
    let tag_opt = rt
        .vm
        .call(
            &mut rt.host,
            server_loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "getResource",
                "(Lnet/minecraft/resources/Identifier;)Ljava/util/Optional;",
            ),
            &[tag_id],
        )
        .unwrap();
    assert!(rt.vm.obj(tag_opt).unwrap().get("#some").is_some());
    let tag_ns = rt.vm.string("test").unwrap();
    let tag_path = rt.vm.string("tags/item").unwrap();
    let tag_suffix = rt.vm.string(".json").unwrap();
    let tag_list = rt
        .vm
        .call(
            &mut rt.host,
            server_loader,
            &Method::new(
                "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                "listResources",
                "(Ljava/lang/String;Ljava/lang/String;Lnet/fabricmc/fabric/api/resource/v1/ResourceType;)Ljava/util/stream/Stream;",
            ),
            &[tag_ns, tag_path, tag_suffix],
        )
        .unwrap();
    let tag_ids = rt.vm.obj(tag_list).unwrap().elements.clone();
    assert_eq!(tag_ids.len(), 1);
    assert_eq!(rt.vm.text(tag_ids[0]).unwrap(), "test:tags/item/ruby");
}

#[test]
fn item_stack_checks_host_item_tags() {
    let mut rt = runtime();
    let item = rt
        .vm
        .intern("net/minecraft/world/item/Item", "test:gem")
        .unwrap();
    let stack = rt
        .vm
        .alloc("net/minecraft/world/item/ItemStack")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            stack,
            &Method::new(
                "net/minecraft/world/item/ItemStack",
                "<init>",
                "(Lnet/minecraft/core/Holder;)V",
            ),
            &[item],
        )
        .unwrap();
    let tag = rt.vm.alloc("net/minecraft/tags/TagKey").unwrap();
    let tag_id = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:ruby")
        .unwrap();
    rt.vm.set(tag, "#id", tag_id).unwrap();
    rt.vm.set(tag, "#registry", Null).unwrap();
    let matched = rt
        .vm
        .call(
            &mut rt.host,
            stack,
            &Method::new(
                "net/minecraft/world/item/ItemStack",
                "is",
                "(Lnet/minecraft/tags/TagKey;)Z",
            ),
            &[tag],
        )
        .unwrap();
    assert_eq!(matched, I(1));
    let other = rt.vm.alloc("net/minecraft/tags/TagKey").unwrap();
    let other_id = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:other")
        .unwrap();
    rt.vm.set(other, "#id", other_id).unwrap();
    rt.vm.set(other, "#registry", Null).unwrap();
    let unmatched = rt
        .vm
        .call(
            &mut rt.host,
            stack,
            &Method::new(
                "net/minecraft/world/item/ItemStack",
                "is",
                "(Lnet/minecraft/tags/TagKey;)Z",
            ),
            &[other],
        )
        .unwrap();
    assert_eq!(unmatched, I(0));
}

#[test]
fn flammable_registry_tracks_entries() {
    let mut rt = runtime();
    let registry = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "getDefaultInstance",
                "()Lnet/fabricmc/fabric/api/registry/FlammableBlockRegistry;",
            ),
            &[],
        )
        .unwrap();
    let block = rt
        .vm
        .intern("net/minecraft/world/level/block/Block", "test:block")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "add",
                "(Lnet/minecraft/world/level/block/Block;II)V",
            ),
            &[block, I(5), I(10)],
        )
        .unwrap();
    let contains = rt
        .vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "contains",
                "(Lnet/minecraft/world/level/block/Block;)Z",
            ),
            &[block],
        )
        .unwrap();
    assert_eq!(contains, I(1));
    let entry = rt
        .vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "get",
                "(Lnet/minecraft/world/level/block/Block;)Lnet/fabricmc/fabric/api/registry/FlammableBlockRegistry$Entry;",
            ),
            &[block],
        )
        .unwrap();
    let burn = rt
        .vm
        .call(
            &mut rt.host,
            entry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry$Entry",
                "getBurnChance",
                "()I",
            ),
            &[],
        )
        .unwrap();
    let spread = rt
        .vm
        .call(
            &mut rt.host,
            entry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry$Entry",
                "getSpreadChance",
                "()I",
            ),
            &[],
        )
        .unwrap();
    assert_eq!((burn, spread), (I(5), I(10)));
    rt.vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "remove",
                "(Lnet/minecraft/world/level/block/Block;)V",
            ),
            &[block],
        )
        .unwrap();
    let contains = rt
        .vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "contains",
                "(Lnet/minecraft/world/level/block/Block;)Z",
            ),
            &[block],
        )
        .unwrap();
    assert_eq!(contains, I(0));
    let tag = rt.vm.alloc("net/minecraft/tags/TagKey").unwrap();
    let tag_id = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:flammable")
        .unwrap();
    rt.vm.set(tag, "#id", tag_id).unwrap();
    rt.vm.set(tag, "#registry", Null).unwrap();
    let tagged_block = rt
        .vm
        .alloc("net/minecraft/world/level/block/Block")
        .unwrap();
    let tagged_id = rt
        .vm
        .intern("net/minecraft/resources/Identifier", "test:tagged_block")
        .unwrap();
    rt.vm.set(tagged_block, "#id", tagged_id).unwrap();
    let tags = rt.vm.sequence("java/util/List", &[tag]).unwrap();
    rt.vm.set(tagged_block, "#tags", tags).unwrap();
    rt.vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "add",
                "(Lnet/minecraft/tags/TagKey;II)V",
            ),
            &[tag, I(3), I(7)],
        )
        .unwrap();
    let tagged_entry = rt
        .vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "get",
                "(Lnet/minecraft/world/level/block/Block;)Lnet/fabricmc/fabric/api/registry/FlammableBlockRegistry$Entry;",
            ),
            &[tagged_block],
        )
        .unwrap();
    assert_ne!(tagged_entry, Null);
    let tagged_burn = rt
        .vm
        .call(
            &mut rt.host,
            tagged_entry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry$Entry",
                "getBurnChance",
                "()I",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(tagged_burn, I(3));
    rt.vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "remove",
                "(Lnet/minecraft/tags/TagKey;)V",
            ),
            &[tag],
        )
        .unwrap();
    let tagged_contains = rt
        .vm
        .call(
            &mut rt.host,
            registry,
            &Method::new(
                "net/fabricmc/fabric/api/registry/FlammableBlockRegistry",
                "contains",
                "(Lnet/minecraft/world/level/block/Block;)Z",
            ),
            &[tagged_block],
        )
        .unwrap();
    assert_eq!(tagged_contains, I(0));
    let heightmap = rt
        .vm
        .intern("net/minecraft/world/level/levelgen/Heightmap$Types", "WORLD_SURFACE")
        .unwrap();
    let opaque = rt
        .vm
        .call(
            &mut rt.host,
            heightmap,
            &Method::new(
                "net/minecraft/world/level/levelgen/Heightmap$Types",
                "isOpaque",
                "()Z",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(opaque, I(0));
}

#[test]
fn empty_and_full_item_fluid_storages_transfer() {
    let mut rt = runtime();
    let water = rt
        .vm
        .intern("net/minecraft/world/level/material/Fluid", "minecraft:water")
        .unwrap();
    let variant = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant",
                "of",
                "(Lnet/minecraft/world/level/material/Fluid;)Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;",
            ),
            &[water],
        )
        .unwrap();
    let item = rt
        .vm
        .intern("net/minecraft/world/item/Item", "minecraft:bucket")
        .unwrap();
    let empty = rt
        .vm
        .alloc("net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "<init>",
                "(Lnet/fabricmc/fabric/api/transfer/v1/context/ContainerItemContext;Lnet/minecraft/world/item/Item;Lnet/minecraft/world/level/material/Fluid;J)V",
            ),
            &[Null, item, water, J(1000)],
        )
        .unwrap();
    let inserted = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "insert",
                "(Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            ),
            &[variant, J(1000), Null],
        )
        .unwrap();
    assert_eq!(inserted, J(1000));
    let extracted = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "extract",
                "(Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            ),
            &[variant, J(100), Null],
        )
        .unwrap();
    assert_eq!(extracted, J(0));
    let amount = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "getAmount",
                "()J",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(amount, J(1000));
    let empty_resource = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "getResource",
                "()Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(rt.vm.text(empty_resource).unwrap(), "minecraft:water");
    let empty_capacity = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "getCapacity",
                "()J",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(empty_capacity, J(1000));
    let empty_blank = rt
        .vm
        .call(
            &mut rt.host,
            empty,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage",
                "isResourceBlank",
                "()Z",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(empty_blank, I(0));

    let full = rt
        .vm
        .alloc("net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "<init>",
                "(Lnet/fabricmc/fabric/api/transfer/v1/context/ContainerItemContext;Lnet/minecraft/world/item/Item;Lnet/minecraft/world/level/material/Fluid;J)V",
            ),
            &[Null, item, water, J(1000)],
        )
        .unwrap();
    let extracted = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "extract",
                "(Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            ),
            &[variant, J(400), Null],
        )
        .unwrap();
    assert_eq!(extracted, J(400));
    let amount = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "getAmount",
                "()J",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(amount, J(600));
    let inserted = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "insert",
                "(Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            ),
            &[variant, J(100), Null],
        )
        .unwrap();
    assert_eq!(inserted, J(0));
    let full_resource = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "getResource",
                "()Lnet/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant;",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(rt.vm.text(full_resource).unwrap(), "minecraft:water");
    let full_capacity = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "getCapacity",
                "()J",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(full_capacity, J(1000));
    let full_blank = rt
        .vm
        .call(
            &mut rt.host,
            full,
            &Method::new(
                "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage",
                "isResourceBlank",
                "()Z",
            ),
            &[],
        )
        .unwrap();
    assert_eq!(full_blank, I(0));
}

#[test]
fn advancement_progress_first_date_and_recipe_codecs() {
    let mut rt = runtime();
    let progress = rt
        .vm
        .alloc("net/minecraft/advancements/AdvancementProgress")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "<init>",
                "()V",
            ),
            &[],
        )
        .unwrap();
    let requirements = rt
        .vm
        .alloc("net/minecraft/advancements/AdvancementRequirements")
        .unwrap();
    let crit = rt.vm.string("crit").unwrap();
    let group = rt.vm.sequence("java/util/List", &[crit]).unwrap();
    let groups = rt.vm.sequence("java/util/List", &[group]).unwrap();
    rt.vm.set(requirements, "#requirements", groups).unwrap();
    rt.vm
        .call(
            &mut rt.host,
            progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "update",
                "(Lnet/minecraft/advancements/AdvancementRequirements;)V",
            ),
            &[requirements],
        )
        .unwrap();
    let granted = rt
        .vm
        .call(
            &mut rt.host,
            progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "grantProgress",
                "(Ljava/lang/String;)Z",
            ),
            &[crit],
        )
        .unwrap();
    assert_eq!(granted, I(1));
    let first = rt
        .vm
        .call(
            &mut rt.host,
            progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "getFirstProgressDate",
                "()Ljava/util/Optional;",
            ),
            &[],
        )
        .unwrap();
    let instant = rt.vm.obj(first).unwrap().get("#some").unwrap();
    assert_ne!(instant, Null);
    assert!(rt.vm.obj(instant).unwrap().get("#seconds").is_some());
    let empty_progress = rt
        .vm
        .alloc("net/minecraft/advancements/AdvancementProgress")
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            empty_progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "<init>",
                "()V",
            ),
            &[],
        )
        .unwrap();
    let empty_first = rt
        .vm
        .call(
            &mut rt.host,
            empty_progress,
            &Method::new(
                "net/minecraft/advancements/AdvancementProgress",
                "getFirstProgressDate",
                "()Ljava/util/Optional;",
            ),
            &[],
        )
        .unwrap();
    assert!(rt.vm.obj(empty_first).unwrap().get("#some").is_none());

    let codec = rt
        .host
        .get_static(
            &mut rt.vm,
            &Method::new(
                "net/minecraft/world/item/crafting/Recipe",
                "CODEC",
                "Lcom/mojang/serialization/Codec;",
            ),
        )
        .unwrap()
        .unwrap();
    assert_ne!(codec, Null);
    let stream_codec = rt
        .host
        .get_static(
            &mut rt.vm,
            &Method::new(
                "net/minecraft/world/item/crafting/Recipe",
                "STREAM_CODEC",
                "Lnet/minecraft/network/codec/StreamCodec;",
            ),
        )
        .unwrap()
        .unwrap();
    assert_ne!(stream_codec, Null);
    let conditional = rt
        .host
        .get_static(
            &mut rt.vm,
            &Method::new(
                "net/minecraft/world/item/crafting/Recipe",
                "CONDITIONAL_CODEC",
                "Lcom/mojang/serialization/Codec;",
            ),
        )
        .unwrap()
        .unwrap();
    assert_ne!(conditional, Null);
}

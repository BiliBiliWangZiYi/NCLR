use hzr_fabric_runtime::{Entrypoints, Runtime};
use hzr_java_runtime::{
    Classes, Method, Value::{self, *}, VirtualFs,
};
use std::collections::BTreeMap;

fn runtime_with_resources(resources: BTreeMap<String, Vec<u8>>) -> Runtime {
    let entries = Entrypoints {
        namespace: "test".into(),
        namespaces: ["test".to_string()].into_iter().collect(),
        main: Vec::new(),
        client: Vec::new(),
        server: Vec::new(),
        environment: None,
    };
    Runtime::load_with_resources(
        Classes::default(),
        &entries,
        ["test".to_string()].into_iter().collect(),
        VirtualFs::default(),
        resources,
        BTreeMap::new(),
        |_| {},
    )
    .unwrap()
}

fn call(rt: &mut Runtime, o: Value, owner: &str, name: &str, desc: &str, args: &[Value]) -> Value {
    rt.vm
        .call(&mut rt.host, o, &Method::new(owner, name, desc), args)
        .unwrap()
}

fn ident(rt: &mut Runtime, id: &str) -> Value {
    rt.vm
        .intern("net/minecraft/resources/Identifier", id)
        .unwrap()
}

fn resource_key(rt: &mut Runtime, id: &str) -> Value {
    let key = rt
        .vm
        .named("net/minecraft/resources/ResourceKey", id)
        .unwrap();
    let id_value = ident(rt, id);
    rt.vm.set(key, "#id", id_value).unwrap();
    key
}

fn stack(rt: &mut Runtime, item: &str, count: i32) -> Value {
    let item = rt
        .vm
        .intern("net/minecraft/world/item/Item", item)
        .unwrap();
    let stack = rt.vm.alloc("net/minecraft/world/item/ItemStack").unwrap();
    rt.vm.set(stack, "#item", item).unwrap();
    rt.vm.set(stack, "#count", I(count)).unwrap();
    stack
}

#[test]
fn data_pack_recipes_loot_worldgen_and_registry_access() {
    let mut resources = BTreeMap::new();
    resources.insert(
        "data/test/recipe/gem_from_block.json".into(),
        br#"{"type":"minecraft:crafting_shapeless","ingredients":[{"item":"test:gem_block"}],"result":{"id":"test:gem","count":2}}"#.to_vec(),
    );
    resources.insert(
        "data/test/recipes/shaped.json".into(),
        br##"{"type":"minecraft:crafting_shaped","pattern":["#"],"key":{"#":{"item":"test:gem"}},"result":{"id":"test:gem_block","count":1}}"##.to_vec(),
    );
    resources.insert(
        "data/test/loot_table/chest.json".into(),
        br#"{"pools":[{"rolls":2,"entries":[{"type":"minecraft:item","name":"test:gem","weight":1,"functions":[{"function":"minecraft:set_count","count":{"min":2,"max":2}}]},{"type":"minecraft:empty","weight":0}]}]}"#.to_vec(),
    );
    resources.insert(
        "data/test/worldgen/biome/test_biome.json".into(),
        br#"{"type":"minecraft:overworld","temperature":0.8}"#.to_vec(),
    );
    resources.insert(
        "data/test/worldgen/feature/test_feature.json".into(),
        br#"{"type":"minecraft:ore"}"#.to_vec(),
    );
    resources.insert(
        "data/test/worldgen/configured_feature/test_configured.json".into(),
        br#"{"type":"minecraft:tree"}"#.to_vec(),
    );
    resources.insert(
        "data/test/worldgen/placed_feature/test_placed.json".into(),
        br#"{"feature":"test:test_feature","placement":[]}"#.to_vec(),
    );
    resources.insert(
        "data/test/worldgen/structure/test_tower.json".into(),
        br#"{"type":"minecraft:jigsaw"}"#.to_vec(),
    );
    let mut rt = runtime_with_resources(resources);
    rt.server_data_reload(&BTreeMap::new(), true).unwrap();

    assert_eq!(rt.host.recipes.len(), 2, "recipes were not loaded");
    let mut by_id = BTreeMap::new();
    for holder in rt.host.recipes.clone() {
        let id = call(&mut rt, holder, "net/minecraft/world/item/crafting/RecipeHolder", "id", "()Lnet/minecraft/resources/Identifier;", &[]);
        let value = call(&mut rt, holder, "net/minecraft/world/item/crafting/RecipeHolder", "value", "()Lnet/minecraft/world/item/crafting/Recipe;", &[]);
        by_id.insert(rt.vm.text(id).unwrap().to_owned(), value);
    }
    let shapeless = by_id["test:gem_from_block"];
    let shaped = by_id["test:shaped"];
    let result = call(&mut rt, shapeless, "net/minecraft/world/item/crafting/Recipe", "assemble", "(Lnet/minecraft/world/item/crafting/RecipeInput;Lnet/minecraft/core/RegistryAccess;)Lnet/minecraft/world/item/ItemStack;", &[Null, Null]);
    assert_eq!(rt.vm.text(rt.vm.obj(result).unwrap().get("#item").unwrap()).unwrap(), "test:gem");
    assert_eq!(rt.vm.obj(result).unwrap().get("#count").unwrap(), I(2));
    let result = call(&mut rt, shaped, "net/minecraft/world/item/crafting/Recipe", "assemble", "(Lnet/minecraft/world/item/crafting/RecipeInput;Lnet/minecraft/core/RegistryAccess;)Lnet/minecraft/world/item/ItemStack;", &[Null, Null]);
    assert_eq!(rt.vm.text(rt.vm.obj(result).unwrap().get("#item").unwrap()).unwrap(), "test:gem_block");

    let gem_block = stack(&mut rt, "test:gem_block", 1);
    let air = stack(&mut rt, "minecraft:air", 0);
    let input = rt.vm.alloc("net/minecraft/world/item/crafting/CraftingInput").unwrap();
    let items = rt.vm.sequence("java/util/List", &[gem_block, air]).unwrap();
    rt.vm.set(input, "#items", items).unwrap();
    let matched = call(&mut rt, shapeless, "net/minecraft/world/item/crafting/Recipe", "matches", "(Lnet/minecraft/world/item/crafting/RecipeInput;Lnet/minecraft/world/level/Level;)Z", &[input, Null]);
    assert_eq!(matched, I(1));
    let wrong = stack(&mut rt, "test:gem", 1);
    let input = rt.vm.alloc("net/minecraft/world/item/crafting/CraftingInput").unwrap();
    let items = rt.vm.sequence("java/util/List", &[wrong]).unwrap();
    rt.vm.set(input, "#items", items).unwrap();
    let matched = call(&mut rt, shapeless, "net/minecraft/world/item/crafting/Recipe", "matches", "(Lnet/minecraft/world/item/crafting/RecipeInput;Lnet/minecraft/world/level/Level;)Z", &[input, Null]);
    assert_eq!(matched, I(0));

    let table = *rt.host.game.registered.get("LOOT_TABLE/test:chest").expect("loot table");
    let pools = call(&mut rt, table, "net/minecraft/world/level/storage/loot/LootTable", "getPools", "()Ljava/util/List;", &[]);
    assert_eq!(rt.vm.obj(pools).unwrap().elements.len(), 1);
    let rolled = call(&mut rt, table, "net/minecraft/world/level/storage/loot/LootTable", "getRandomItems", "(Lnet/minecraft/world/level/storage/loot/LootParams;)Ljava/util/List;", &[Null]);
    let stacks = rt.vm.obj(rolled).unwrap().elements.clone();
    assert_eq!(stacks.len(), 2, "{stacks:?}");
    for stack in stacks {
        assert_eq!(rt.vm.text(rt.vm.obj(stack).unwrap().get("#item").unwrap()).unwrap(), "test:gem");
        assert_eq!(rt.vm.obj(stack).unwrap().get("#count").unwrap(), I(2));
    }

    for (key, id) in [
        ("BIOME/test:test_biome", "test:test_biome"),
        ("FEATURE/test:test_feature", "test:test_feature"),
        ("CONFIGURED_FEATURE/test:test_feature", "test:test_feature"),
        ("FEATURE/test:test_configured", "test:test_configured"),
        ("CONFIGURED_FEATURE/test:test_configured", "test:test_configured"),
        ("PLACED_FEATURE/test:test_placed", "test:test_placed"),
        ("STRUCTURE/test:test_tower", "test:test_tower"),
    ] {
        let value = *rt.host.game.registered.get(key).unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(rt.vm.text(value).unwrap(), id);
        assert!(rt.vm.obj(value).unwrap().get("#json").is_some());
    }
    let biome = *rt.host.game.registered.get("BIOME/test:test_biome").unwrap();
    assert_eq!(rt.vm.text(rt.vm.obj(biome).unwrap().get("#type").unwrap()).unwrap(), "minecraft:overworld");

    let access = rt.vm.alloc("net/minecraft/core/RegistryAccess").unwrap();
    let biome_key = resource_key(&mut rt, "minecraft:worldgen/biome");
    let registry = call(&mut rt, access, "net/minecraft/core/RegistryAccess", "lookupOrThrow", "(Lnet/minecraft/resources/ResourceKey;)Lnet/minecraft/core/Registry;", &[biome_key]);
    assert_eq!(rt.vm.text(registry).unwrap(), "BIOME");
    let biome_id = ident(&mut rt, "test:test_biome");
    let found = call(&mut rt, registry, "net/minecraft/core/Registry", "get", "(Lnet/minecraft/resources/Identifier;)Ljava/util/Optional;", &[biome_id]);
    let holder = rt.vm.obj(found).unwrap().get("#some").expect("biome holder");
    let value = rt.vm.obj(holder).unwrap().get("#value").expect("biome value");
    assert_eq!(rt.vm.text(value).unwrap(), "test:test_biome");
    let keys = call(&mut rt, registry, "net/minecraft/core/Registry", "keySet", "()Ljava/util/Set;", &[]);
    let key_elements = rt.vm.obj(keys).unwrap().elements.clone();
    assert_eq!(key_elements, vec![ident(&mut rt, "test:test_biome")]);
    let stream = call(&mut rt, registry, "net/minecraft/core/Registry", "stream", "()Ljava/util/stream/Stream;", &[]);
    let stream_elements = rt.vm.obj(stream).unwrap().elements.clone();
    assert_eq!(stream_elements, vec![value]);
    let lookup = call(&mut rt, access, "net/minecraft/core/RegistryAccess", "lookup", "(Lnet/minecraft/resources/ResourceKey;)Ljava/util/Optional;", &[biome_key]);
    assert!(rt.vm.obj(lookup).unwrap().get("#some").is_some());
    let missing_key = resource_key(&mut rt, "minecraft:worldgen/does_not_exist");
    let lookup = call(&mut rt, access, "net/minecraft/core/RegistryAccess", "lookup", "(Lnet/minecraft/resources/ResourceKey;)Ljava/util/Optional;", &[missing_key]);
    assert!(rt.vm.obj(lookup).unwrap().get("#some").is_none());
    let all = call(&mut rt, access, "net/minecraft/core/RegistryAccess", "allRegistriesAccess", "()Ljava/util/stream/Stream;", &[]);
    let entries = rt.vm.obj(all).unwrap().elements.clone();
    assert!(entries.iter().any(|entry| {
        rt.vm.obj(*entry).ok().and_then(|o| o.get("#key")).and_then(|key| rt.vm.text(key).ok()) == Some("minecraft:worldgen/biome")
    }), "{entries:?}");
    let listed = call(&mut rt, access, "net/minecraft/core/RegistryAccess", "listRegistryKeys", "()Ljava/util/stream/Stream;", &[]);
    let keys = rt.vm.obj(listed).unwrap().elements.clone();
    let names: Vec<String> = keys.iter().filter_map(|key| rt.vm.text(*key).ok().map(str::to_owned)).collect();
    assert!(names.contains(&"minecraft:worldgen/biome".to_owned()), "{names:?}");
    assert!(names.contains(&"minecraft:worldgen/placed_feature".to_owned()), "{names:?}");
    assert!(names.contains(&"minecraft:worldgen/structure".to_owned()), "{names:?}");
}

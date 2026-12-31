use hzr_fabric_runtime::{
    Entrypoints, Runtime, ServerCommandArg, ServerCommandSource, ServerEntityInfo,
    ServerInteractionResult, ServerPlayerInfo, ServerStack, ServerValue, ServerDamage,
};
use hzr_java_runtime::{Classes, Method, VirtualFs};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::PathBuf};

fn guest_classes() -> Option<Classes> {
    let dir = PathBuf::from(std::env::var("NCLR_SERVER_GUEST_CLASSES").ok()?);
    let mut classes = Classes::default();
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "class") {
            classes.insert(&fs::read(&path).ok()?).ok()?;
        }
    }
    (!classes.is_empty()).then_some(classes)
}

fn string_bytes(text: &str) -> Vec<u8> {
    let mut out = vec![text.len() as u8];
    out.extend_from_slice(text.as_bytes());
    out
}

#[test]
fn server_guest_lifecycle_hooks_commands_and_payloads() {
    let Some(classes) = guest_classes() else {
        eprintln!("skipping server guest test: NCLR_SERVER_GUEST_CLASSES unavailable");
        return;
    };
    let mut classes = classes;
    let mut mixin = hzr_java_runtime::mixin::ClassFile::new(
        "test/ServerTickMixin",
        "java/lang/Object",
        0x0421,
    )
    .unwrap();
    mixin
        .annotate_class(
            hzr_java_runtime::mixin::Annotation::new("org/spongepowered/asm/mixin/Mixin").value(
                "value",
                hzr_java_runtime::mixin::AnnotationValue::Array(vec![
                    hzr_java_runtime::mixin::AnnotationValue::Class(
                        "Lnet/minecraft/server/MinecraftServer;".into(),
                    ),
                ]),
            ),
        )
        .unwrap();
    let mixin_tick = mixin
        .methodref("ServerGuest", "mixinTick", "()V", false)
        .unwrap();
    let handler_desc = "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V";
    mixin.add_method(
        0x0009,
        "onTick",
        handler_desc,
        Some(hzr_java_runtime::mixin::Code {
            max_stack: 0,
            max_locals: 1,
            code: vec![
                0xb8,
                (mixin_tick >> 8) as u8,
                mixin_tick as u8,
                0xb1,
            ],
            handlers: Vec::new(),
            attributes: Vec::new(),
        }),
    );
    mixin
        .annotate_method(
            "onTick",
            handler_desc,
            hzr_java_runtime::mixin::Annotation::new(
                "org/spongepowered/asm/mixin/injection/Inject",
            )
            .value(
                "method",
                hzr_java_runtime::mixin::AnnotationValue::String("tickServer".into()),
            )
            .value(
                "at",
                hzr_java_runtime::mixin::AnnotationValue::Annotation(
                    hzr_java_runtime::mixin::Annotation::new(
                        "org/spongepowered/asm/mixin/injection/At",
                    )
                    .value(
                        "value",
                        hzr_java_runtime::mixin::AnnotationValue::String("HEAD".into()),
                    ),
                ),
            ),
        )
        .unwrap();
    classes.insert(&mixin.to_bytes().unwrap()).unwrap();
    let mut resources = BTreeMap::new();
    resources.insert(
        "assets/serverguest/nclr/fabric_runtime/server_mixins.json".into(),
        serde_json::to_vec(&serde_json::json!([{
            "class": "test/ServerTickMixin",
            "handler": "onTick",
            "descriptor": handler_desc,
            "target": "net/minecraft/server/MinecraftServer",
            "method": "tickServer",
            "point": "HEAD",
            "static": true
        }]))
        .unwrap(),
    );
    let entries = Entrypoints {
        namespace: "serverguest".into(),
        namespaces: ["serverguest".to_owned()].into_iter().collect(),
        main: vec!["ServerGuest".into()],
        client: Vec::new(),
        server: vec!["ServerGuest".into()],
        environment: None,
    };
    let mut rt = Runtime::load_server_with_resources(
        classes,
        &entries,
        ["serverguest".to_owned()].into_iter().collect::<BTreeSet<_>>(),
        VirtualFs::default(),
        resources,
        BTreeMap::new(),
        |warning| eprintln!("warning: {warning}"),
    )
    .expect("load server guest");

    let report = |rt: &mut Runtime| -> String {
        let value = rt
            .vm
            .call_static(
                &mut rt.host,
                &Method::new("ServerGuest", "report", "()Ljava/lang/String;"),
                &[],
            )
            .unwrap();
        rt.vm.text(value).unwrap().to_owned()
    };
    assert!(report(&mut rt).contains("serverInit=1"));

    rt.server_lifecycle("starting", false).unwrap();
    rt.server_lifecycle("started", false).unwrap();
    rt.server_tick(true).unwrap();
    rt.server_tick(false).unwrap();
    rt.server_level_tick(true, "minecraft:overworld").unwrap();
    rt.server_level_tick(false, "minecraft:overworld").unwrap();

    let player = ServerPlayerInfo {
        uuid: 0x1234,
        name: "Alex".into(),
        entity_id: 77,
        dimension: "minecraft:overworld".into(),
    };
    rt.server_player_join(&player).unwrap();
    let outgoing = rt.take_server_outgoing(&()).unwrap();
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].channel, "serverguest:pong");
    assert_eq!(outgoing[0].player, player.uuid);
    assert!(outgoing[0].data.windows(12).any(|w| w == b"welcome:Alex"));

    let ping = string_bytes("hello");
    rt.server_receive("serverguest:ping", &ping, &player, &()).unwrap();
    let outgoing = rt.take_server_outgoing(&()).unwrap();
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].channel, "serverguest:pong");
    assert_eq!(outgoing[0].player, player.uuid);
    assert!(outgoing[0].data.windows(10).any(|w| w == b"echo:hello"));

    assert_eq!(
        rt.server_use_block(
            &player,
            "MAIN_HAND",
            [1337, 64, 0],
            "UP",
            [1337.5, 65.0, 0.5],
            false,
            Some(("minecraft:stone", "minecraft:stone")),
        )
        .unwrap(),
        ServerInteractionResult::Fail
    );
    assert_eq!(
        rt.server_use_block(
            &player,
            "OFF_HAND",
            [1, 64, 0],
            "NORTH",
            [1.5, 65.0, 0.0],
            false,
            Some(("minecraft:stone", "minecraft:stone")),
        )
        .unwrap(),
        ServerInteractionResult::Pass
    );
    assert_eq!(
        rt.server_attack_block(&player, "MAIN_HAND", [0, 1337, 0], "UP", None)
            .unwrap(),
        ServerInteractionResult::Fail
    );
    assert_eq!(
        rt.server_use_item(&player, "MAIN_HAND", Some(&ServerStack {
            item: "minecraft:diamond".into(),
            count: 1,
        }))
        .unwrap(),
        ServerInteractionResult::Pass
    );
    assert_eq!(
        rt.server_use_entity(
            &player,
            "MAIN_HAND",
            &ServerEntityInfo { id: 9, kind: "minecraft:pig".into() },
            None,
        )
        .unwrap(),
        ServerInteractionResult::Pass
    );
    assert!(!rt
        .server_block_break_before(&player, [0, 1337, 0], Some(("minecraft:stone", "minecraft:stone")))
        .unwrap());
    assert!(rt
        .server_block_break_before(&player, [0, 64, 0], Some(("minecraft:stone", "minecraft:stone")))
        .unwrap());
    rt.server_block_break_after(&player, [0, 64, 0], Some(("minecraft:stone", "minecraft:stone")), true)
        .unwrap();
    rt.server_block_break_after(&player, [0, 64, 0], Some(("minecraft:stone", "minecraft:stone")), false)
        .unwrap();
    rt.server_block_entity_event(true, "minecraft:overworld", [1, 2, 3], Some(("minecraft:chest", "minecraft:chest")))
        .unwrap();
    rt.server_block_entity_event(false, "minecraft:overworld", [1, 2, 3], Some(("minecraft:chest", "minecraft:chest")))
        .unwrap();

    assert!(report(&mut rt).contains("commands=false"));
    let commands = rt.server_register_commands(false).unwrap();
    assert!(report(&mut rt).contains("commands=true"));
    let usages: Vec<&str> = commands.iter().map(|c| c.usage.as_str()).collect();
    assert!(usages.contains(&"fabricping"), "{usages:?}");
    assert!(usages.contains(&"fabricping <name:word>"), "{usages:?}");
    assert!(usages.contains(&"fabricping <n:integer>"), "{usages:?}");

    let source = ServerCommandSource {
        player: Some(player.clone()),
        dimension: "minecraft:overworld".into(),
        position: [0.0, 64.0, 0.0],
        rotation: [0.0, 0.0],
        permission: 0,
    };
    assert!(rt
        .server_command(
            &["fabricping".into()],
            &[],
            &source,
        )
        .unwrap());
    assert!(rt
        .server_command(
            &["fabricping".into()],
            &[ServerCommandArg { name: "name".into(), value: ServerValue::String("Alex".into()) }],
            &source,
        )
        .unwrap());
    assert!(rt
        .server_command(
            &["fabricping".into()],
            &[ServerCommandArg { name: "n".into(), value: ServerValue::Integer(7) }],
            &source,
        )
        .unwrap());
    let feedback: Vec<String> = rt.take_server_feedback().into_iter().map(|f| f.text).collect();
    assert_eq!(feedback, ["pong", "pong:Alex", "n=7"]);

    let mob = ServerEntityInfo { id: 9, kind: "minecraft:pig".into() };
    let legacy = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new("ServerGuest", "legacyWorldHandler", "()Ljava/lang/Object;"),
            &[],
        )
        .unwrap();
    rt.host
        .events
        .entry("net/fabricmc/fabric/api/event/lifecycle/v1/ServerWorldEvents.LOAD".into())
        .or_default()
        .push(legacy);
    rt.server_level_load("minecraft:overworld").unwrap();
    assert!(rt
        .server_entity_allow_load(&mob, "minecraft:overworld", false)
        .unwrap());
    rt.server_entity_load(&mob, "minecraft:overworld").unwrap();
    rt.server_entity_equipment_change(
        &mob,
        "minecraft:overworld",
        "mainhand",
        Some(&ServerStack { item: "minecraft:diamond".into(), count: 1 }),
        None,
    )
    .unwrap();
    let damage = ServerDamage {
        source: "minecraft:mob_attack".into(),
        attacker: Some(mob.clone()),
    };
    assert!(rt
        .server_living_allow_damage(&mob, "minecraft:overworld", &damage, 4.0)
        .unwrap());
    rt.server_living_after_damage(&mob, "minecraft:overworld", &damage, 4.0, 3.0, false)
        .unwrap();
    assert!(rt
        .server_living_allow_death(&mob, "minecraft:overworld", &damage, 4.0)
        .unwrap());
    rt.server_living_after_death(&mob, "minecraft:overworld", &damage)
        .unwrap();
    let player_entity = ServerEntityInfo { id: player.entity_id, kind: "minecraft:player".into() };
    assert!(rt
        .server_living_allow_death(&player_entity, "minecraft:overworld", &damage, 2.0)
        .unwrap());
    let old_player = ServerPlayerInfo { entity_id: 78, ..player.clone() };
    rt.server_player_clone(&player, &old_player, false).unwrap();
    rt.server_player_respawned(&player, Some(&old_player), false).unwrap();
    rt.server_chunk_load("minecraft:overworld", [1, 2], true).unwrap();
    rt.server_chunk_status_change("minecraft:overworld", [1, 2], "FULL", "BLOCK_TICKING")
        .unwrap();
    rt.server_chunk_unload("minecraft:overworld", [1, 2]).unwrap();
    assert_eq!(
        rt.server_attack_entity(&player, "MAIN_HAND", &mob).unwrap(),
        ServerInteractionResult::Pass
    );
    let mut pack = BTreeMap::new();
    pack.insert("loot_table/serverguest:test".into(), b"{}".to_vec());
    pack.insert(
        "tags/serverguest:block/test".into(),
        br#"{"values":[]}"#.to_vec(),
    );
    rt.server_data_reload(&pack, true).unwrap();
    rt.server_entity_unload(&mob, "minecraft:overworld").unwrap();
    rt.server_level_unload("minecraft:overworld").unwrap();

    rt.server_player_leave(&player).unwrap();
    rt.server_lifecycle("stopping", false).unwrap();
    rt.server_lifecycle("stopped", false).unwrap();
    let state = report(&mut rt);
    assert!(state.contains("lifecycle=1,1,1,1"), "{state}");
    assert!(state.contains("ticks=1,1,1,1"), "{state}");
    assert!(state.contains("players=1,1,Alex"), "{state}");
    assert!(state.contains("hooks=2,1,1,1"), "{state}");
    assert!(state.contains("break=2,1,1"), "{state}");
    assert!(state.contains("be=1,1"), "{state}");
    assert!(state.contains("payload=1,hello"), "{state}");
    assert!(state.contains("mixinTicks=1"), "{state}");
    assert!(state.contains("commandRuns=3"), "{state}");
    assert!(state.contains("entity=1,1,1,1"), "{state}");
    assert!(state.contains("damage=1,1,2,1"), "{state}");
    assert!(state.contains("playerEvents=1,1,1,1,1"), "{state}");
    assert!(state.contains("chunks=1,1,1,1"), "{state}");
    assert!(state.contains("levels=1,1"), "{state}");
    assert!(state.contains("attackEntity=1"), "{state}");
    assert!(state.contains("reload=1,1,1,1,1,1,1,1,1,1"), "{state}");
    assert!(state.contains("legacyWorld=1"), "{state}");
}

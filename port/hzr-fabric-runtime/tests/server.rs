use hzr_fabric_runtime::{
    Entrypoints, Runtime, ServerCommandArg, ServerCommandSource, ServerDamage, ServerEntityInfo,
    ServerHost, ServerInteractionResult, ServerPlayerInfo, ServerStack, ServerValue,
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

#[derive(Default)]
struct TestHost {
    blocks: BTreeMap<(String, [i32; 3]), (String, String)>,
    nbt: BTreeMap<(String, [i32; 3]), String>,
    changed: Vec<(String, [i32; 3])>,
    inventory: Vec<Option<ServerStack>>,
    position: Option<([f64; 3], [f32; 2], String)>,
    messages: Vec<(u128, String, bool)>,
    broadcasts: Vec<String>,
    teleports: Vec<(u128, String, [f64; 3], [f32; 2])>,
    modes: Vec<(u128, String)>,
    permission: Option<u8>,
    effects: std::collections::BTreeSet<String>,
    entities: Vec<ServerEntityInfo>,
    removed: Vec<i32>,
    sounds: Vec<(String, String, [f64; 3], String, f32, f32)>,
    particles: Vec<(String, String, [f64; 3], [f64; 3], f64, i32)>,
    time: Option<i64>,
    rules: BTreeMap<String, String>,
    spawned: Vec<(String, String, [f64; 3])>,
    next_id: i32,
}

impl ServerHost for TestHost {
    fn block_state(&mut self, dimension: &str, pos: [i32; 3]) -> Option<(String, String)> {
        self.blocks.get(&(dimension.to_owned(), pos)).cloned()
    }
    fn set_block_state(&mut self, dimension: &str, pos: [i32; 3], state: &str, _flags: i32) -> bool {
        let id = state.split('[').next().unwrap_or(state).to_owned();
        self.blocks
            .insert((dimension.to_owned(), pos), (id.clone(), id));
        true
    }
    fn block_entity_nbt(&mut self, dimension: &str, pos: [i32; 3]) -> Option<String> {
        self.nbt
            .get(&(dimension.to_owned(), pos))
            .cloned()
            .or_else(|| Some("{\"id\":\"minecraft:chest\"}".into()))
    }
    fn set_block_entity_nbt(&mut self, dimension: &str, pos: [i32; 3], nbt: &str) -> bool {
        self.nbt.insert((dimension.to_owned(), pos), nbt.to_owned());
        true
    }
    fn mark_block_entity_changed(&mut self, dimension: &str, pos: [i32; 3]) -> bool {
        self.changed.push((dimension.to_owned(), pos));
        true
    }
    fn player_position(&mut self, _player: &ServerPlayerInfo) -> Option<([f64; 3], [f32; 2], String)> {
        self.position.clone()
    }
    fn player_inventory(&mut self, _player: &ServerPlayerInfo) -> Option<Vec<Option<ServerStack>>> {
        if self.inventory.is_empty() {
            None
        } else {
            Some(self.inventory.clone())
        }
    }
    fn set_player_slot(&mut self, _player: &ServerPlayerInfo, slot: usize, stack: Option<&ServerStack>) -> bool {
        if self.inventory.len() <= slot {
            self.inventory.resize(slot + 1, None);
        }
        self.inventory[slot] = stack.cloned();
        true
    }
    fn player_selected_slot(&mut self, _player: &ServerPlayerInfo) -> Option<usize> {
        Some(0)
    }
    fn set_player_selected_slot(&mut self, _player: &ServerPlayerInfo, _slot: usize) -> bool {
        true
    }
    fn player_message(&mut self, player: &ServerPlayerInfo, text: &str, overlay: bool) -> bool {
        self.messages.push((player.uuid, text.to_owned(), overlay));
        true
    }
    fn broadcast_message(&mut self, text: &str, _overlay: bool) -> bool {
        self.broadcasts.push(text.to_owned());
        true
    }
    fn player_teleport(
        &mut self,
        player: &ServerPlayerInfo,
        dimension: &str,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> bool {
        self.teleports.push((player.uuid, dimension.to_owned(), position, rotation));
        self.position = Some((position, rotation, dimension.to_owned()));
        true
    }
    fn player_set_game_mode(&mut self, player: &ServerPlayerInfo, mode: &str) -> bool {
        self.modes.push((player.uuid, mode.to_owned()));
        true
    }
    fn player_permission(&mut self, _player: &ServerPlayerInfo) -> Option<u8> {
        self.permission
    }
    fn player_add_effect(
        &mut self,
        _player: &ServerPlayerInfo,
        effect: &str,
        _duration: i32,
        _amplifier: i32,
        _ambient: bool,
        _show_particles: bool,
        _show_icon: bool,
    ) -> bool {
        self.effects.insert(effect.to_owned());
        true
    }
    fn player_remove_effect(&mut self, _player: &ServerPlayerInfo, effect: &str) -> bool {
        self.effects.remove(effect)
    }
    fn player_has_effect(&mut self, _player: &ServerPlayerInfo, effect: &str) -> bool {
        self.effects.contains(effect)
    }
    fn entities_in_range(
        &mut self,
        _dimension: &str,
        _position: [f64; 3],
        _radius: f64,
        _limit: usize,
    ) -> Vec<ServerEntityInfo> {
        self.entities.clone()
    }
    fn entity_position(&mut self, _entity: i32) -> Option<([f64; 3], [f32; 2], String)> {
        Some(([5.0, 65.0, 5.0], [0.0, 0.0], "minecraft:overworld".into()))
    }
    fn spawn_entity(
        &mut self,
        dimension: &str,
        kind: &str,
        position: [f64; 3],
    ) -> Option<ServerEntityInfo> {
        self.next_id += 1;
        let id = 500 + self.next_id;
        self.spawned.push((dimension.to_owned(), kind.to_owned(), position));
        Some(ServerEntityInfo { id, kind: kind.to_owned() })
    }
    fn add_entity(
        &mut self,
        dimension: &str,
        kind: &str,
        position: [f64; 3],
    ) -> Option<ServerEntityInfo> {
        self.next_id += 1;
        let id = 600 + self.next_id;
        self.spawned.push((dimension.to_owned(), kind.to_owned(), position));
        Some(ServerEntityInfo { id, kind: kind.to_owned() })
    }
    fn remove_entity(&mut self, entity: i32) -> bool {
        self.removed.push(entity);
        true
    }
    fn play_sound(
        &mut self,
        dimension: &str,
        sound: &str,
        position: [f64; 3],
        source: &str,
        volume: f32,
        pitch: f32,
    ) -> bool {
        self.sounds.push((dimension.to_owned(), sound.to_owned(), position, source.to_owned(), volume, pitch));
        true
    }
    fn send_particles(
        &mut self,
        dimension: &str,
        particle: &str,
        position: [f64; 3],
        spread: [f64; 3],
        speed: f64,
        count: i32,
    ) -> bool {
        self.particles.push((dimension.to_owned(), particle.to_owned(), position, spread, speed, count));
        true
    }
    fn level_time(&mut self, _dimension: &str) -> Option<i64> {
        self.time
    }
    fn set_level_time(&mut self, _dimension: &str, time: i64) -> bool {
        self.time = Some(time);
        true
    }
    fn game_rule(&mut self, rule: &str) -> Option<String> {
        self.rules.get(&rule.to_ascii_lowercase()).cloned()
    }
    fn set_game_rule(&mut self, rule: &str, value: &str) -> bool {
        self.rules.insert(rule.to_ascii_lowercase(), value.to_owned());
        true
    }
    fn level_players(&mut self, _dimension: &str) -> Vec<ServerPlayerInfo> {
        Vec::new()
    }
}

fn mixin_class(
    name: &str,
    target: &str,
    handler: &str,
    handler_desc: &str,
    call: &str,
    call_desc: &str,
    method: &str,
    point: &str,
    cancellable: bool,
) -> Vec<u8> {
    let mut mixin = hzr_java_runtime::mixin::ClassFile::new(name, "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            hzr_java_runtime::mixin::Annotation::new("org/spongepowered/asm/mixin/Mixin").value(
                "value",
                hzr_java_runtime::mixin::AnnotationValue::Array(vec![
                    hzr_java_runtime::mixin::AnnotationValue::Class(format!("L{target};")),
                ]),
            ),
        )
        .unwrap();
    let call_ref = mixin.methodref("ServerGuest", call, call_desc, false).unwrap();
    mixin.add_method(
        0x0009,
        handler,
        handler_desc,
        Some(hzr_java_runtime::mixin::Code {
            max_stack: 1,
            max_locals: 2,
            code: vec![0x2b, 0xb8, (call_ref >> 8) as u8, call_ref as u8, 0xb1],
            handlers: Vec::new(),
            attributes: Vec::new(),
        }),
    );
    let mut inject = hzr_java_runtime::mixin::Annotation::new(
        "org/spongepowered/asm/mixin/injection/Inject",
    )
    .value(
        "method",
        hzr_java_runtime::mixin::AnnotationValue::String(method.into()),
    )
    .value(
        "at",
        hzr_java_runtime::mixin::AnnotationValue::Annotation(
            hzr_java_runtime::mixin::Annotation::new(
                "org/spongepowered/asm/mixin/injection/At",
            )
            .value(
                "value",
                hzr_java_runtime::mixin::AnnotationValue::String(point.into()),
            ),
        ),
    );
    if cancellable {
        inject = inject.value(
            "cancellable",
            hzr_java_runtime::mixin::AnnotationValue::Boolean(true),
        );
    }
    mixin.annotate_method(handler, handler_desc, inject).unwrap();
    mixin.to_bytes().unwrap()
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
    let message_desc = "(Lnet/minecraft/server/level/ServerPlayer;Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V";
    classes
        .insert(&mixin_class(
            "test/MessageMixin",
            "net/minecraft/server/level/ServerPlayer",
            "onMessage",
            message_desc,
            "cancelCi",
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V",
            "sendSystemMessage",
            "HEAD",
            true,
        ))
        .unwrap();
    let effect_desc = "(Lnet/minecraft/server/level/ServerPlayer;Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    classes
        .insert(&mixin_class(
            "test/EffectMixin",
            "net/minecraft/server/level/ServerPlayer",
            "onEffect",
            effect_desc,
            "overrideEffect",
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V",
            "hasEffect",
            "RETURN",
            true,
        ))
        .unwrap();
    let mut resources = BTreeMap::new();
    resources.insert(
        "assets/serverguest/nclr/fabric_runtime/server_mixins.json".into(),
        serde_json::to_vec(&serde_json::json!([
            {
                "class": "test/ServerTickMixin",
                "handler": "onTick",
                "descriptor": handler_desc,
                "target": "net/minecraft/server/MinecraftServer",
                "method": "tickServer",
                "point": "HEAD",
                "static": true
            },
            {
                "class": "test/MessageMixin",
                "handler": "onMessage",
                "descriptor": message_desc,
                "target": "net/minecraft/server/level/ServerPlayer",
                "method": "sendSystemMessage",
                "point": "HEAD",
                "static": true,
                "injector": "inject",
                "cancellable": true
            },
            {
                "class": "test/EffectMixin",
                "handler": "onEffect",
                "descriptor": effect_desc,
                "target": "net/minecraft/server/level/ServerPlayer",
                "method": "hasEffect",
                "point": "RETURN",
                "static": true,
                "injector": "inject",
                "cancellable": true
            }
        ]))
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
    let guest_block = Some(("serverguest:guest_block", "serverguest:guest_block"));
    assert_eq!(
        rt.server_use_block(
            &player,
            "MAIN_HAND",
            [2, 64, 0],
            "UP",
            [2.5, 65.0, 0.5],
            false,
            guest_block,
        )
        .unwrap(),
        ServerInteractionResult::Success
    );
    assert_eq!(
        rt.server_use_block(
            &player,
            "MAIN_HAND",
            [2, 64, 0],
            "UP",
            [2.5, 65.0, 0.5],
            false,
            Some(("serverguest:guest_no_item_block", "serverguest:guest_no_item_block")),
        )
        .unwrap(),
        ServerInteractionResult::Success
    );
    assert_eq!(
        rt.server_attack_block(&player, "MAIN_HAND", [2, 64, 0], "UP", guest_block)
            .unwrap(),
        ServerInteractionResult::Pass
    );
    assert!(rt
        .server_block_break_before(&player, [2, 64, 0], guest_block)
        .unwrap());
    rt.server_block_break_after(&player, [2, 64, 0], guest_block, false)
        .unwrap();
    let guest_item = ServerStack { item: "serverguest:guest_item".into(), count: 1 };
    rt.server_block_placed(
        Some(&player),
        "minecraft:overworld",
        [2, 64, 0],
        guest_block,
        Some(("minecraft:stone", "minecraft:stone")),
        Some(&guest_item),
    )
    .unwrap();
    assert!(rt
        .server_block_tick("minecraft:overworld", [2, 64, 0], guest_block, false)
        .unwrap());
    assert!(rt
        .server_block_tick("minecraft:overworld", [2, 64, 0], guest_block, true)
        .unwrap());
    assert_eq!(
        rt.server_use_item(&player, "MAIN_HAND", Some(&guest_item)).unwrap(),
        ServerInteractionResult::Success
    );
    assert_eq!(
        rt.server_use_item_on_block(
            &player,
            "MAIN_HAND",
            Some(&guest_item),
            [2, 64, 0],
            "UP",
            [2.5, 65.0, 0.5],
            false,
            guest_block,
        )
        .unwrap(),
        ServerInteractionResult::Success
    );
    let guest_entity = ServerEntityInfo { id: 555, kind: "serverguest:guest_entity".into() };
    assert_eq!(
        rt.server_use_entity(&player, "MAIN_HAND", &guest_entity, Some(&guest_item))
            .unwrap(),
        ServerInteractionResult::Success
    );
    assert_eq!(
        rt.server_use_entity(
            &player,
            "MAIN_HAND",
            &ServerEntityInfo { id: 9, kind: "minecraft:pig".into() },
            Some(&guest_item),
        )
        .unwrap(),
        ServerInteractionResult::Success
    );
    assert!(rt
        .server_entity_tick(&guest_entity, "minecraft:overworld")
        .unwrap());
    let guest_damage = ServerDamage { source: "minecraft:mob_attack".into(), attacker: None };
    assert_eq!(
        rt.server_entity_hurt(&guest_entity, "minecraft:overworld", &guest_damage, 4.0)
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        rt.server_entity_hurt(&guest_entity, "minecraft:overworld", &guest_damage, 60.0)
            .unwrap(),
        Some(false)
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

    let mut host = TestHost::default();
    host.rules.insert("keep_inventory".into(), "false".into());
    host.entities.push(ServerEntityInfo { id: 9, kind: "minecraft:pig".into() });
    host.permission = Some(2);
    host.time = Some(1234);
    let commands = rt.server_register_commands_with_host(false, &mut host).unwrap();
    let usages: Vec<&str> = commands.iter().map(|c| c.usage.as_str()).collect();
    assert!(usages.contains(&"fabricprobe"), "{usages:?}");
    assert!(usages.contains(&"fabricpick <mode:word>"), "{usages:?}");
    let suggestions = rt.server_suggest("fabricpick ", &source).unwrap();
    assert_eq!(suggestions, ["alpha", "beta"]);
    let suggestions = rt.server_suggest("fabricpick al", &source).unwrap();
    assert_eq!(suggestions, ["alpha", "beta"]);
    let ran = rt
        .server_command_result_with_host(&["fabricprobe".into()], &[], &source, &mut host)
        .unwrap();
    assert_eq!(ran, Some(1));
    let state = report(&mut rt);
    eprintln!("probe state: {state}");
    assert!(
        state.contains("probe=true,minecraft:air,minecraft:stone,false,1,true,true,false,1,true,true,1234,1,1,minecraft:chest"),
        "{state}"
    );
    assert_eq!(host.teleports.len(), 1);
    assert_eq!(host.teleports[0].2, [8.0, 66.0, 8.0]);
    assert_eq!(host.modes.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["SURVIVAL", "CREATIVE"]);
    assert!(host.effects.contains("minecraft:speed"));
    assert_eq!(host.inventory[0].as_ref().map(|s| (s.item.as_str(), s.count)), Some(("minecraft:diamond", 2)));
    assert!(host.messages.is_empty());
    assert_eq!(host.sounds[0].1, "minecraft:note_block_pling");
    assert_eq!(host.particles[0].1, "minecraft:smoke");
    assert_eq!(host.particles[0].5, 3);
    assert_eq!(host.rules.get("keep_inventory").map(String::as_str), Some("true"));
    assert_eq!(host.changed.len(), 1);
    assert_eq!(host.spawned.len(), 2);

    rt.server_login_event("init", 42, false).unwrap();
    rt.server_login_event("query_start", 42, false).unwrap();
    let login_out = rt.take_server_login_outgoing();
    assert_eq!(login_out.len(), 1, "{login_out:?}");
    assert_eq!(login_out[0].player, 42);
    assert_eq!(login_out[0].channel, "serverguest:login_query");
    assert_eq!(login_out[0].data, string_bytes("query"));
    assert!(rt
        .server_login_receive("serverguest:login_query", &string_bytes("login-ok"), true, 42, false)
        .unwrap());
    rt.server_login_event("disconnect", 42, false).unwrap();
    rt.server_config_event("before_configure", 42, false).unwrap();
    rt.server_config_event("configure", 42, false).unwrap();
    assert!(rt
        .server_config_receive("serverguest:config_ping", &string_bytes("cfg"), 42, false, &())
        .unwrap());
    let config_out = rt.take_server_config_outgoing(&()).unwrap();
    assert_eq!(config_out.len(), 1, "{config_out:?}");
    assert_eq!(config_out[0].player, 42);
    assert_eq!(config_out[0].channel, "serverguest:config_pong");
    assert!(config_out[0].data.windows(10).any(|w| w == b"config:cfg"));
    rt.server_config_event("disconnect", 42, false).unwrap();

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
    assert!(state.contains("hooks=4,2,2,3"), "{state}");
    assert!(state.contains("break=3,2,1"), "{state}");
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
    assert!(state.contains("config=1,1,1,1,cfg,1"), "{state}");
    assert!(state.contains("login=1,1,1,1,login-ok"), "{state}");
    assert!(
        state.contains("custom=1,1,1,1,1,1,1,1,1,1,1,1,1,2,1,"),
        "{state}"
    );
}

#[test]
fn server_mixin_extended_injectors_apply_to_bound_methods() {
    let Some(classes) = guest_classes() else {
        eprintln!("skipping server guest test: NCLR_SERVER_GUEST_CLASSES unavailable");
        return;
    };
    let mut classes = classes;
    let receiver_desc = "(Lnet/minecraft/server/level/ServerPlayer;)Lnet/minecraft/server/level/ServerPlayer;";
    let mut receiver = hzr_java_runtime::mixin::ClassFile::new(
        "test/ReceiverMixin",
        "java/lang/Object",
        0x0421,
    )
    .unwrap();
    let mixin_tick = receiver
        .methodref("ServerGuest", "mixinTick", "()V", false)
        .unwrap();
    receiver.add_method(
        0x0009,
        "onReceiver",
        receiver_desc,
        Some(hzr_java_runtime::mixin::Code {
            max_stack: 1,
            max_locals: 1,
            code: vec![
                0xb8,
                (mixin_tick >> 8) as u8,
                mixin_tick as u8,
                0x2a,
                0xb0,
            ],
            handlers: Vec::new(),
            attributes: Vec::new(),
        }),
    );
    classes.insert(&receiver.to_bytes().unwrap()).unwrap();

    let mut wrap = hzr_java_runtime::mixin::ClassFile::new(
        "test/WrapConditionMixin",
        "java/lang/Object",
        0x0421,
    )
    .unwrap();
    wrap.add_method(
        0x0009,
        "onWrap",
        "(I)Z",
        Some(hzr_java_runtime::mixin::Code {
            max_stack: 1,
            max_locals: 1,
            code: vec![0x03, 0xac],
            handlers: Vec::new(),
            attributes: Vec::new(),
        }),
    );
    classes.insert(&wrap.to_bytes().unwrap()).unwrap();

    let mut expression = hzr_java_runtime::mixin::ClassFile::new(
        "test/ExpressionMixin",
        "java/lang/Object",
        0x0421,
    )
    .unwrap();
    expression.add_method(
        0x0009,
        "onExpression",
        "(I)I",
        Some(hzr_java_runtime::mixin::Code {
            max_stack: 1,
            max_locals: 1,
            code: vec![0x10, 0x07, 0xac],
            handlers: Vec::new(),
            attributes: Vec::new(),
        }),
    );
    classes.insert(&expression.to_bytes().unwrap()).unwrap();

    let mut resources = BTreeMap::new();
    resources.insert(
        "assets/serverguest/nclr/fabric_runtime/server_mixins.json".into(),
        serde_json::to_vec(&serde_json::json!([
            {
                "class": "test/ReceiverMixin",
                "handler": "onReceiver",
                "descriptor": receiver_desc,
                "target": "net/minecraft/server/level/ServerPlayer",
                "method": "getGameMode",
                "point": "INVOKE",
                "static": true,
                "injector": "modify_receiver"
            },
            {
                "class": "test/WrapConditionMixin",
                "handler": "onWrap",
                "descriptor": "(I)Z",
                "target": "net/minecraft/server/level/ServerPlayer",
                "method": "hasPermissions",
                "point": "INVOKE",
                "static": true,
                "injector": "wrap_with_condition"
            },
            {
                "class": "test/ExpressionMixin",
                "handler": "onExpression",
                "descriptor": "(I)I",
                "target": "net/minecraft/server/level/ServerPlayer",
                "method": "getPermissionLevel",
                "point": "RETURN",
                "static": true,
                "injector": "modify_expression"
            }
        ]))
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

    let player = ServerPlayerInfo {
        uuid: 0x4321,
        name: "Alex".into(),
        entity_id: 88,
        dimension: "minecraft:overworld".into(),
    };
    let mut host = TestHost::default();
    host.permission = Some(2);
    rt.server_player_join_with_host(&player, &mut host).unwrap();
    let player_object = *rt.host.server.players.get(&player.uuid).unwrap();
    use hzr_java_runtime::Value::I;
    let player_owner = "net/minecraft/server/level/ServerPlayer";
    let mode = rt
        .vm
        .call(
            &mut rt.host,
            player_object,
            &Method::new(player_owner, "getGameMode", "()Lnet/minecraft/world/level/GameType;"),
            &[],
        )
        .unwrap();
    assert_eq!(rt.vm.text(mode).unwrap(), "SURVIVAL");
    let permission = rt
        .vm
        .call(
            &mut rt.host,
            player_object,
            &Method::new(player_owner, "getPermissionLevel", "()I"),
            &[],
        )
        .unwrap();
    assert_eq!(permission.int().unwrap(), 7);
    let allowed = rt
        .vm
        .call(
            &mut rt.host,
            player_object,
            &Method::new(player_owner, "hasPermissions", "(I)Z"),
            &[I(0)],
        )
        .unwrap();
    assert_eq!(allowed.int().unwrap(), 0);
    let state = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new("ServerGuest", "report", "()Ljava/lang/String;"),
            &[],
        )
        .unwrap();
    let state = rt.vm.text(state).unwrap().to_owned();
    assert!(state.contains("mixinTicks=1"), "{state}");
}

#[test]
fn server_mixin_new_event_targets_and_messaging_bindings() {
    let Some(classes) = guest_classes() else {
        eprintln!("skipping server guest test: NCLR_SERVER_GUEST_CLASSES unavailable");
        return;
    };
    let mut classes = classes;
    let mut mixin = hzr_java_runtime::mixin::ClassFile::new(
        "test/ServerEventTargetsMixin",
        "java/lang/Object",
        0x0421,
    )
    .unwrap();
    let mixin_tick = mixin
        .methodref("ServerGuest", "mixinTick", "()V", false)
        .unwrap();
    let handlers = [
        "onCustomPayloadStart",
        "onCustomPayloadEnd",
        "onLoginQueryStart",
        "onLevelPlayerAdd",
        "onLevelPlayerRemove",
        "onGameModeTick",
        "onLevelEntityTick",
        "onBroadcast",
        "onServerMessage",
    ];
    for handler in handlers {
        mixin.add_method(
            0x0009,
            handler,
            "()V",
            Some(hzr_java_runtime::mixin::Code {
                max_stack: 0,
                max_locals: 0,
                code: vec![0xb8, (mixin_tick >> 8) as u8, mixin_tick as u8, 0xb1],
                handlers: Vec::new(),
                attributes: Vec::new(),
            }),
        );
    }
    classes.insert(&mixin.to_bytes().unwrap()).unwrap();
    let entry = |handler: &str, target: &str, method: &str, point: &str| {
        serde_json::json!({
            "class": "test/ServerEventTargetsMixin",
            "handler": handler,
            "descriptor": "()V",
            "target": target,
            "method": method,
            "point": point,
            "static": true
        })
    };
    let mut resources = BTreeMap::new();
    resources.insert(
        "assets/serverguest/nclr/fabric_runtime/server_mixins.json".into(),
        serde_json::to_vec(&serde_json::json!([
            entry("onCustomPayloadStart", "net/minecraft/server/network/ServerCommonPacketListenerImpl", "handleCustomPayload", "HEAD"),
            entry("onCustomPayloadEnd", "net/minecraft/server/network/ServerGamePacketListenerImpl", "handleCustomPayload", "RETURN"),
            entry("onLoginQueryStart", "net/minecraft/server/network/ServerLoginPacketListenerImpl", "handleCustomQueryPacket", "HEAD"),
            entry("onLevelPlayerAdd", "net/minecraft/server/level/ServerLevel", "addPlayer", "HEAD"),
            entry("onLevelPlayerRemove", "net/minecraft/server/level/ServerLevel", "removePlayer", "HEAD"),
            entry("onGameModeTick", "net/minecraft/server/level/ServerPlayerGameMode", "tick", "HEAD"),
            entry("onLevelEntityTick", "net/minecraft/server/level/ServerLevel", "tickNonPassenger", "HEAD"),
            entry("onBroadcast", "net/minecraft/server/players/PlayerList", "broadcastSystemMessage", "HEAD"),
            entry("onServerMessage", "net/minecraft/server/MinecraftServer", "sendSystemMessage", "HEAD")
        ]))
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
    let player = ServerPlayerInfo {
        uuid: 0x8765,
        name: "Alex".into(),
        entity_id: 99,
        dimension: "minecraft:overworld".into(),
    };
    rt.server_player_join(&player).unwrap();
    rt.server_player_tick(&player, true).unwrap();
    rt.server_receive(
        "serverguest:ping",
        &string_bytes("hello"),
        &player,
        &(),
    )
    .unwrap();
    rt.server_config_receive(
        "serverguest:config_ping",
        &string_bytes("cfg"),
        42,
        false,
        &(),
    )
    .unwrap();
    rt.server_login_receive(
        "serverguest:login_query",
        &string_bytes("login-ok"),
        true,
        42,
        false,
    )
    .unwrap();
    rt.server_entity_tick(
        &ServerEntityInfo { id: 9, kind: "minecraft:pig".into() },
        "minecraft:overworld",
    )
    .unwrap();
    use hzr_java_runtime::Value::{I, Null};
    let server = rt.host.server.server;
    let list = rt
        .vm
        .call(
            &mut rt.host,
            server,
            &Method::new(
                "net/minecraft/server/MinecraftServer",
                "getPlayerList",
                "()Lnet/minecraft/server/players/PlayerList;",
            ),
            &[],
        )
        .unwrap();
    let message = rt.vm.string("hello broadcast").unwrap();
    rt.vm
        .call(
            &mut rt.host,
            list,
            &Method::new(
                "net/minecraft/server/players/PlayerList",
                "broadcastSystemMessage",
                "(Lnet/minecraft/network/chat/Component;Ljava/util/function/Function;Z)V",
            ),
            &[message, Null, I(0)],
        )
        .unwrap();
    rt.vm
        .call(
            &mut rt.host,
            server,
            &Method::new(
                "net/minecraft/server/MinecraftServer",
                "sendSystemMessage",
                "(Lnet/minecraft/network/chat/Component;)V",
            ),
            &[message],
        )
        .unwrap();
    rt.server_player_leave(&player).unwrap();
    let state = rt
        .vm
        .call_static(
            &mut rt.host,
            &Method::new("ServerGuest", "report", "()Ljava/lang/String;"),
            &[],
        )
        .unwrap();
    let state = rt.vm.text(state).unwrap().to_owned();
    assert!(state.contains("mixinTicks=11"), "{state}");
    let feedback = rt.take_server_feedback();
    assert!(feedback.iter().any(|item| item.text == "hello broadcast"), "{feedback:?}");
}

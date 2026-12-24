use super::super::{COMPLETE, Catalog, Handshake, SYNC, convert};
use super::*;
use crate::mod_content::{ContentMod, accept_mod};
use horizon_world::native_load_context::DataLoadOrigin;
use serde_json::json;
use std::{fs, io::Cursor, path::Path};

fn metadata(value: Value) -> Metadata {
    Metadata::parse(&value, false).unwrap()
}

fn payload(entries: &[[&str; 4]], disconnect: bool) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.varint(entries.len() as i32);
    for entry in entries {
        for field in entry {
            writer.string(field);
        }
    }
    writer.bool(disconnect);
    writer.data
}

fn add_jar(root: &Path, jar: &[u8], mods: &mut Vec<ContentMod>) {
    let (id, data) = convert(jar).unwrap();
    let manifest = horizon_mod_package::Package::read_stream(Cursor::new(&data))
        .unwrap()
        .manifest;
    let path = root.join(format!("{id}.hmod"));
    fs::write(&path, &data).unwrap();
    // Preserve all pre-existing compressed members of both the passive
    // package and the protocol-only generation when adding callbacks.
    let mut new = Archive::new(Cursor::new(data.as_slice())).unwrap();
    let old_path = root.join("legacy").join(format!("{id}.hmod"));
    fs::create_dir_all(old_path.parent().unwrap()).unwrap();
    for passive in [true, false] {
        let mut changed = false;
        let mut old = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..new.len() {
            let file = new.by_index(i).unwrap();
            let name = file.name().unwrap();
            if name.contains("/nclr/fabric_runtime/") || (passive && name.ends_with(SUFFIX)) {
                changed = true;
            } else {
                old.raw_copy_file(file).unwrap();
            }
        }
        fs::write(&old_path, old.finish().unwrap().into_inner()).unwrap();
        assert_eq!(super::super::is_codec_upgrade(&old_path, &path), changed);
    }
    let content = horizon_mod_package::Content::read(&path, &manifest).unwrap();
    assert!(content.jar_assets_only);
    accept_mod(
        mods,
        ContentMod {
            id,
            content,
            jars: Vec::new(),
        },
        &BTreeSet::new(),
    )
    .unwrap();
}

fn exchange(root: &Path, mods: &[ContentMod], request: &[u8]) -> Result<Vec<u8>> {
    let catalog = Catalog::new(mods, 0);
    assert!(!catalog.namespaces.is_empty());
    fs::write(
        root.join(Catalog::FILE),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .unwrap();
    fs::write(root.join("items.json"), "{}").unwrap();
    negotiate(root, request)
}

fn negotiate(root: &Path, request: &[u8]) -> Result<Vec<u8>> {
    let resources = crate::test_resources::item_data(root, DataLoadOrigin::ClientPreload).unwrap();
    let mut h = Handshake::default();
    let register = format!("{RESPONSE}\0other:test\0{COMPLETE}");
    let reply = h
        .receive("minecraft:register", register.as_bytes(), &resources)?
        .unwrap();
    assert_eq!(reply.channel, "minecraft:register");
    assert_eq!(reply.data, format!("{SYNC}\0{REQUEST}").as_bytes());
    assert!(
        h.receive("minecraft:register", register.as_bytes(), &resources)?
            .is_none()
    );
    let response = h.receive(REQUEST, request, &resources)?.unwrap();
    assert_eq!(response.channel, RESPONSE);
    h.check_server(root)?;
    assert!(h.receive(REQUEST, request, &resources).is_err());
    Ok(response.data)
}

#[test]
fn versions_compare_all_components_and_prereleases() {
    for (rule, version, expected) in [
        ("1.2", "1.2.3", false),
        ("2.0.0", "2+metadata", true),
        ("~7.2-", "7.2-rc.1", true),
        ("~7.2", "7.3", false),
        (">=1.2.0", "1.2.0-rc.1", false),
        ("<2-beta.12", "2-beta.3", true),
        ("1.2.x", "1.2.37", true),
        ("^0.8", "0.9", true),
        (">=1 <2", "2", false),
        (">=1 <2", "1.4", true),
        ("snapshot", "snapshot", true),
        ("=snapshot", "release", false),
        ("2.1.*", "2.0", false),
        (">=", "9", false),
    ] {
        assert_eq!(matches_version(rule, version), expected, "{rule} {version}");
    }
}

#[test]
fn transitive_alias_optional_and_breaks() {
    let run = |version: &str| {
        resolve(vec![
            metadata(json!({"id":"app","version":"1","depends":{"bridge":"*"},
            "recommends":{"bonus":"*"},"conflicts":{"bridge":"*"},
            "custom":{"fabric:mod_protocol_v1":"1"}})),
            metadata(json!({"id":"bridge","version":"1","depends":{"alias":["2.x",">=4"]}})),
            metadata(json!({"id":"provider","provides":["alias"],"version":version})),
            metadata(
                json!({"id":"broken","version":"3","breaks":{"provider":"*"},
            "custom":{"fabric:mod_protocol_v1":"3"}}),
            ),
        ])
    };
    assert!(check_absent_server(vec![metadata(json!({"id":"only","version":"1","custom":{"fabric:mod_protocol_v1":{"require_client":"*"}}}))]).is_ok());
    assert!(
        check_absent_server(vec![metadata(
            json!({"id":"both","version":"1","custom":{"fabric:mod_protocol_v1":"*"}})
        )])
        .is_err()
    );
    assert!(run("1").protocols.is_empty());
    assert!(run("3").protocols.is_empty());
    for v in ["2.5", "4"] {
        let inventory = run(v);
        assert!(inventory.protocols.contains_key("mod:app"));
        assert_eq!(inventory.protocols.len(), 1);
    }
}

#[test]
fn explicit_library_version_precedes_the_platform_default() {
    let app = || {
        metadata(
            json!({"id":"addon","version":"1","depends":{"fabric-api":">=0.100"},
        "custom":{"fabric:mod_protocol_v1":"1"}}),
        )
    };
    assert!(resolve(vec![app()]).protocols.contains_key("mod:addon"));
    let old = metadata(json!({"id":"fabric-api","version":"0.90"}));
    let inventory = resolve(vec![app(), old]);
    assert!(inventory.protocols.is_empty());
    assert!(inventory.excluded["mod:addon"].contains("0.90"));
}

#[test]
fn single_channel_and_unnegotiated_requests_are_isolated() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("items.json"), "{}").unwrap();
    let data =
        crate::test_resources::item_data(root.path(), DataLoadOrigin::ClientPreload).unwrap();
    let mut h = Handshake::default();
    assert!(h.receive(REQUEST, &[0, 1], &data).is_err());
    assert!(
        h.receive("minecraft:register", b"other:channel", &data)
            .unwrap()
            .is_none()
    );
    let register = h
        .receive("minecraft:register", RESPONSE.as_bytes(), &data)
        .unwrap()
        .unwrap();
    assert_eq!(register.data, REQUEST.as_bytes());
    assert_eq!(
        h.receive(REQUEST, &[0, 1], &data).unwrap().unwrap().data,
        [0, 0]
    );
    let reply = h
        .receive("minecraft:register", COMPLETE.as_bytes(), &data)
        .unwrap()
        .unwrap();
    assert_eq!(reply.data, SYNC.as_bytes());
}

#[test]
fn strict_and_advisory_protocol_validation_are_bidirectional() {
    let mods = || {
        vec![metadata(
            json!({"id":"widgets","name":"Widgets","version":"8",
            "custom":{"fabric:mod_protocol_v1":[
                {"id":"features:render","name":"Render","version":"3.7","require":"3.x","require_server":">=4"},
                {"id":"features:stats","name":"Stats","version":"1","require_server":"*"}
            ]}}),
        )]
    };
    let entries = [
        ["features:render", "Render", "3.9", "3.x"],
        ["mod:unknown", "Unknown", "1", ""],
    ];
    assert!(respond(&payload(&entries, true), mods()).is_err());
    let bytes = respond(&payload(&entries, false), mods()).unwrap();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.varint().unwrap(), 1);
    assert_eq!(r.string(256).unwrap(), "features:render");
    assert_eq!(r.string(256).unwrap(), "3.7");
    assert_eq!(r.varint().unwrap(), 2);
    assert_eq!(r.string(256).unwrap(), "features:render");
    assert_eq!(r.string(256).unwrap(), "features:stats");
    assert_eq!(r.remaining(), 0);
    let missing = [["mod:missing", "Missing", "1", "*"]];
    assert!(respond(&payload(&missing, true), vec![]).is_err());
    assert_eq!(respond(&payload(&missing, false), vec![]).unwrap(), [0, 0]);
}

#[test]
fn malformed_packets_and_duplicate_protocols_are_rejected() {
    let entry = ["mod:two", "Two", "1", "*"];
    let mut trailing = payload(&[entry], true);
    trailing.push(7);
    for data in [
        trailing,
        payload(&[entry, entry], true),
        vec![0x81, 0x10],
        vec![1, 3, b'a'],
        vec![0],
    ] {
        assert!(request(&data).is_err());
    }
    let mods = ["one", "two", "three"]
        .into_iter()
        .map(|id| {
            metadata(
                json!({"id":id,"version":"1","custom":{"fabric:mod_protocol_v1":{"id":"mod:two"}}}),
            )
        })
        .collect();
    assert!(respond(&payload(&[entry], true), mods).is_err());
    assert!(
        Metadata::parse(
            &json!({"id":"dedicated","version":"1","environment":"server"}),
            false
        )
        .is_none()
    );
    assert!(Metadata::parse(&json!({"id":"bad","version":"1","custom":{"fabric:mod_protocol_v1":[{"id":"bad:ref"}]}}),false).is_none());
}

#[test]
fn import_then_negotiate_uses_original_ids_and_only_declared_embedded_libraries() {
    use super::super::tests::make_jar;
    let root = tempfile::tempdir().unwrap();
    let lib = make_jar(&[("fabric.mod.json", br#"{"id":"base-lib","version":"2.0"}"#)]);
    let mut mods = Vec::new();
    let main = make_jar(&[("fabric.mod.json",br#"{"id":"test-app","version":"5.1","depends":{"base-lib":">=2"},"custom":{"fabric:mod_protocol_v1":{"require":"5.x","require_client":"*"}}}"#)]);
    add_jar(root.path(), &main, &mut mods);
    let packet = payload(&[["mod:test-app", "App", "5.2", "5.x"]], true);
    assert!(
        exchange(root.path(), &mods, &packet)
            .unwrap_err()
            .to_string()
            .contains("base-lib")
    );
    let wrapper = make_jar(&[
        (
            "fabric.mod.json",
            br#"{"id":"bundle","version":"1","jars":[{"file":"lib.jar"}]}"#,
        ),
        ("lib.jar", &lib),
        ("extra.jar", &main),
    ]);
    add_jar(root.path(), &wrapper, &mut mods);
    let bytes = exchange(root.path(), &mods, &packet).unwrap();
    assert_eq!(bytes, b"\x01\x0cmod:test-app\x035.1\x00");
}

// Exercise real configuration framing and the network thread on a
// memory pipe. Run only in the isolated, opt-in external JAR fixture:
// selecting the Java Native Server profile is a process-wide operation.
fn verify_wire(root: &Path, packet: &[u8], expected: &[u8]) {
    use horizon_mod_package::mod_list;
    use horizon_protocol::{
        connection::{Connection, Pipe},
        packets::{Empty, configuration as cfg, login},
        text::Language,
    };
    use std::{sync::Arc, time::Duration};
    struct ResetProfile(bool);
    impl Drop for ResetProfile {
        fn drop(&mut self) {
            mod_list::set_java_native_server(self.0);
        }
    }
    let _restore = ResetProfile(mod_list::java_native_server());
    mod_list::set_java_native_server(true);
    let (client, server) = Pipe::pair();
    let data = crate::test_resources::item_data(root, DataLoadOrigin::ClientPreload).unwrap();
    let _session = crate::net::Session::connect_local(
        client,
        "Probe",
        None,
        cfg::ClientInformation::new(4),
        Arc::new(Language::new()),
        data,
    );
    let (mut rx, mut tx) = Connection::local(server).split();
    rx.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    rx.recv().unwrap(); // handshake
    rx.recv().unwrap(); // login hello
    tx.send(
        &login::Clientbound::LoginFinished(login::LoginFinished {
            profile: login::GameProfile {
                uuid: 1,
                name: "Probe".into(),
                properties: vec![],
            },
            session: 1,
        })
        .encode(),
    )
    .unwrap();
    rx.recv().unwrap(); // login acknowledged
    let mut receive = || {
        let (id, data) = rx.recv().unwrap();
        cfg::Serverbound::decode(id, &data).unwrap()
    };
    assert!(matches!(receive(), cfg::Serverbound::CustomPayload(_)));
    assert!(matches!(receive(), cfg::Serverbound::ClientInformation(_)));
    let custom = |channel: &str, data| {
        cfg::Clientbound::CustomPayload(cfg::CustomPayload {
            channel: channel.to_owned(),
            data,
        })
        .encode()
    };
    tx.send(&custom(
        "minecraft:register",
        format!("{COMPLETE}\0{RESPONSE}").into_bytes(),
    ))
    .unwrap();
    tx.send(&cfg::Clientbound::Ping(cfg::Ping { id: 0xfab71c }).encode())
        .unwrap();
    assert_eq!(
        receive(),
        cfg::Serverbound::CustomPayload(cfg::CustomPayload {
            channel: "minecraft:register".into(),
            data: format!("{SYNC}\0{REQUEST}").into_bytes(),
        })
    );
    assert_eq!(
        receive(),
        cfg::Serverbound::Pong(cfg::Ping { id: 0xfab71c })
    );
    tx.send(&custom(REQUEST, packet.to_vec())).unwrap();
    assert_eq!(
        receive(),
        cfg::Serverbound::CustomPayload(cfg::CustomPayload {
            channel: RESPONSE.into(),
            data: expected.to_vec(),
        })
    );
    tx.send(&cfg::Clientbound::SelectKnownPacks(cfg::SelectKnownPacks { packs: vec![] }).encode())
        .unwrap();
    assert!(matches!(receive(), cfg::Serverbound::SelectKnownPacks(_)));
    tx.send(&cfg::Clientbound::FinishConfiguration(Empty).encode())
        .unwrap();
    assert!(matches!(
        receive(),
        cfg::Serverbound::FinishConfiguration(_)
    ));
    eprintln!(
        "network thread completed login, registration before Pong, v1, known packs and configuration"
    );
}

#[test]
#[ignore = "NCLR_TEST_JARS lists a mod with a string protocol followed by its required library JARs"]
fn external_jar_dependency_roundtrip() {
    let root = tempfile::tempdir().unwrap();
    let mut mods = vec![];
    let paths = std::env::var_os("NCLR_TEST_JARS").unwrap();
    let mut inputs = std::env::split_paths(&paths);
    let jar = fs::read(inputs.next().unwrap()).unwrap();
    let mut source = Archive::new(Cursor::new(jar.as_slice())).unwrap();
    let (_, desc) = read_manifest(&mut source).unwrap().unwrap();
    let id = format!("mod:{}", desc["id"].as_str().unwrap());
    let version = desc["version"].as_str().unwrap();
    let condition = desc["custom"]["fabric:mod_protocol_v1"].as_str().unwrap();
    let packet = payload(&[[&id, "Server", version, condition]], true);
    add_jar(root.path(), &jar, &mut mods);
    let reason = exchange(root.path(), &mods, &packet)
        .unwrap_err()
        .to_string();
    eprintln!("without dependencies: {reason}");
    for path in inputs {
        add_jar(root.path(), &fs::read(path).unwrap(), &mut mods);
    }
    assert!(mods.len() >= 2);
    let catalog = Catalog::new(&mods, 0);
    assert!(reason.contains(&catalog.mods[1].id));
    for m in &catalog.mods {
        eprintln!(
            "imported {} {} protocols={}",
            m.id,
            m.version,
            m.protocols.len()
        );
    }
    let bytes = exchange(root.path(), &mods, &packet).unwrap();
    if let Some(base) = std::env::var_os("HORIZON_TEST_RESOURCES") {
        let enabled = horizon_mod_package::enabled::EnabledMods::new(
            mods.iter().map(|m| (m.id.clone(), mod_api::Side::Both)),
        );
        let prepared = crate::mod_content::resource_root(
            Path::new(&base),
            &root.path().join("jars"),
            &mods,
            &root.path().join("cache"),
            &enabled,
        )
        .unwrap();
        assert_eq!(negotiate(&prepared, &packet).unwrap(), bytes);
        assert!(Handshake::default().check_server(&prepared).is_err());
        eprintln!("verified prepared resource root and missing-server check");
        verify_wire(&prepared, &packet, &bytes);
    }
    let mut r = Reader::new(&bytes);
    assert_eq!(r.varint().unwrap(), 1);
    assert_eq!(r.string(MAX_STRING).unwrap(), id);
    assert_eq!(r.string(MAX_STRING).unwrap(), version);
    assert_eq!(r.varint().unwrap(), 0);
    assert_eq!(r.remaining(), 0);
    eprintln!("negotiated {id} {version}");
}

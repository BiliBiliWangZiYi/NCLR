//! Local fixtures are opt-in. No game or mod data is part of this test suite.
use hzr_export_models::{scan_static_layers, static_layers};
use serde_json::Value;
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::PathBuf,
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn fixture(relative: &str) -> Vec<u8> {
    let root = PathBuf::from(std::env::var_os("NCLR_MODEL_FIXTURES").unwrap());
    fs::read(root.join(relative)).unwrap()
}

fn archive(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(name, SimpleFileOptions::default()).unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap().into_inner()
}

fn vector(value: &Value, n: usize) {
    let values = value.as_array().unwrap();
    assert_eq!(values.len(), n);
    assert!(values.iter().all(|v| v.as_f64().unwrap().is_finite()));
}

// Includes this part. Count all emitted polygons independently of the renderer.
fn geometry(part: &Value) -> (usize, usize) {
    vector(&part["pose"], 9);
    let faces = part["polygons"].as_array().unwrap();
    let normals = part["normals"].as_array().unwrap();
    assert_eq!(normals.len(), faces.len());
    for (face, normal) in faces.iter().zip(normals) {
        vector(normal, 3);
        let vertices = face.as_array().unwrap();
        assert_eq!(vertices.len(), 4);
        for xyzuv in vertices {
            vector(xyzuv, 5);
        }
    }
    part["children"]
        .as_object()
        .unwrap()
        .values()
        .map(geometry)
        .fold((1, faces.len()), |(p, f), (a, b)| (p + a, f + b))
}

#[test]
fn rejects_invalid_empty_and_oversize_inputs() {
    assert!(static_layers(b"not a ZIP").is_err());
    assert!(static_layers(&archive("textures/entity.png", b""))
        .unwrap_err()
        .contains("no supported"));
    assert!(
        static_layers(&archive("TooLarge.class", &vec![0; 1024 * 1024 + 1]))
            .unwrap_err()
            .contains("class limit")
    );
}

#[test]
#[ignore = "local 26.3 reference and Duck Mod, see tools/fabric"]
fn model_names_come_from_class_constants() {
    let bytes = fixture("fauna/mcduckmod.jar");
    let original = static_layers(&bytes).unwrap();
    let vanilla: Value = serde_json::from_slice(&fixture("resources/entity-models.json")).unwrap();
    assert_eq!(original.len(), 3);
    for (class, base, counts) in [
        ("AdultDuckModel", "chicken", (9, 48)),
        ("ColdDuckModel", "cold_chicken", (9, 60)),
        ("BabyDuckModel", "chicken_baby", (6, 48)),
    ] {
        let row = &original[&format!("duck/modid/client/entity/{class}.createBodyLayer")];
        assert_eq!(geometry(row), counts);
        // Compare after serialization, just as the resource loader sees them.
        let exported: Value = serde_json::from_slice(&serde_json::to_vec(row).unwrap()).unwrap();
        assert_eq!(exported, vanilla[format!("minecraft:{base}#main")]);
    }
    // Rename one part in memory. This test only calls the isolated model
    // reader. The production importer still requires the exact archive hash.
    let name = "duck/modid/client/entity/AdultDuckModel.class";
    let mut class = Vec::new();
    ZipArchive::new(Cursor::new(bytes))
        .unwrap()
        .by_name(name)
        .unwrap()
        .read_to_end(&mut class)
        .unwrap();
    let at = class.windows(9).position(|w| w == b"left_wing").unwrap();
    class[at..at + 9].copy_from_slice(b"test_wing");
    let changed = static_layers(&archive(name, &class)).unwrap();
    let key = "duck/modid/client/entity/AdultDuckModel.createBodyLayer";
    let parts = &changed[key]["children"];
    assert!(parts.get("left_wing").is_none());
    assert_eq!(parts["test_wing"], original[key]["children"]["left_wing"]);
}

#[test]
#[ignore = "local mod samples, see tools/fabric"]
fn unfamiliar_models_and_partial_failures() {
    for (path, successes, failures, prefix, counts, chain) in [
        (
            "fauna/Nxu5cwsq.jar",
            1,
            0,
            "DeerModel.",
            (19, 198),
            "neck/head/antlers/antlers_l",
        ),
        (
            "rig/additional/fish-of-thieves.jar",
            11,
            0,
            "WreckerModel.",
            (17, 102),
            "main/head/mouth/mouth_r4",
        ),
        (
            "rig/additional/living-things.jar",
            21,
            2,
            "ElephantModel.",
            (27, 216),
            "Body/Head/TrunkTop/TrunkMiddle/TrunkBottom",
        ),
        (
            "rig/additional/snuffles-fabric.jar",
            1,
            1,
            "SnufflesModelLayers.",
            (13, 60),
            "body",
        ),
    ] {
        let bytes = fixture(path);
        let rows = scan_static_layers(&bytes).unwrap();
        let good: Vec<_> = rows
            .iter()
            .filter_map(|(k, r)| r.as_ref().ok().map(|v| (k, v)))
            .collect();
        assert_eq!(
            (good.len(), rows.len() - good.len()),
            (successes, failures),
            "{path}"
        );
        for (_, row) in &good {
            assert!(geometry(row).1 > 0);
        }
        let (_, row) = good
            .into_iter()
            .find(|(k, _)| k.rsplit('/').next().unwrap().starts_with(prefix))
            .unwrap();
        assert_eq!(geometry(row), counts);
        let mut part = row;
        for key in chain.split('/') {
            part = part["children"].get(key).unwrap();
        }
        if failures > 0 {
            assert!(static_layers(&bytes).is_err());
        }
        println!("{path} {successes} layers, {failures} unsupported, verified {chain}");
    }
    for path in [
        "fauna/untitled-duck-mod.jar",
        "fauna/creeper-rebirth.jar",
        "rig/additional/cosy-critters.jar",
    ] {
        assert!(static_layers(&fixture(path))
            .unwrap_err()
            .contains("no supported"));
    }
}

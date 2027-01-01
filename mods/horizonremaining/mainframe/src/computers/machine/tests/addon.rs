// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! What another mod adds through `addon`: files in the ROM, a device Lua can call, and a program at boot.

use std::sync::Arc;

use super::common::{Rig, TempDir};
use crate::computers::addon::{self, Addon, Value};
use crate::computers::machine::{rom, Devices, Host, Machine, MachineConfig, NoWorld};

struct Doubler;

impl Addon for Doubler {
    fn device(&self) -> &str {
        "doubler"
    }
    fn rom(&self) -> Vec<(String, Vec<u8>)> {
        vec![
            ("rom/autorun/doubler.lua".into(), b"print('autorun ' .. addon.call('doubler', 'double', 21))".to_vec()),
            ("rom/bios.lua".into(), b"error('replaced')".to_vec()),
            ("elsewhere.lua".into(), b"".to_vec()),
        ]
    }
    fn call(&self, computer: u32, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        match (method, args.first()) {
            ("double", Some(Value::Number(n))) => Ok(vec![Value::from(*n as i32 * 2)]),
            ("computer", _) => Ok(vec![Value::from(computer)]),
            ("scan", _) => Ok(vec![everything_around()]),
            _ => Err(format!("No such method {method}")),
        }
    }
}

/// The longest answer there is: a scan of 33 blocks each way, every block with the tags of its kind.
fn everything_around() -> Value {
    let kinds: Vec<Value> = (0..10).map(|kind| Value::Shared(Arc::new(Value::list((0..35).map(|n| Value::from(format!("minecraft:block/tag_{kind}_{n}"))))))).collect();
    let block = |n: usize| Value::Table(vec![("name".into(), "minecraft:stone".into()), ("tags".into(), kinds[n % 10].clone()), ("x".into(), n.into()), ("y".into(), n.into()), ("z".into(), n.into())]);
    Value::list((0..33 * 33 * 33).map(block))
}

struct Addons;

impl Devices for Addons {
    fn call(&self, computer: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        addon::call(computer, device, method, args)
    }
}

#[test]
fn an_addon_brings_files_and_a_device() {
    addon::register(Arc::new(Doubler));
    let files = rom::with_addons();
    assert!(files.iter().any(|(p, _)| *p == "rom/autorun/doubler.lua"));
    assert!(!files.iter().any(|(p, _)| *p == "elsewhere.lua"));
    assert_eq!(files.iter().filter(|(p, _)| *p == "rom/bios.lua").count(), 1);

    let host = Host::new(rom::lua_os(), files).unwrap();
    let dir = TempDir::new();
    let machine = Machine::new(&host, MachineConfig::new(7, dir.path()));
    machine.set_devices(Arc::new(Addons));
    let mut rig = Rig { host, machine, dir, world: Box::new(NoWorld) };
    rig.file("startup.lua", "print('computer ' .. addon.call('doubler', 'computer'))\nprint(pcall(addon.call, 'doubler', 'nope'))
local all = addon.call('doubler', 'scan')
print('scanned ' .. #all .. ' ' .. all[35937].x .. ' ' .. all[12].tags[35] .. ' ' .. tostring(all[1].tags == all[11].tags))
print('all of it')");
    rig.boot();
    let s = rig.wait_for("No such method nope", 20);
    assert!(s.contains("autorun 42") && s.contains("computer 7"), "{s}");
    let s = rig.wait_for("all of it", 20);
    assert!(["scanned 35937 35936", "minecraft:block/tag_1_34", "true"].iter().all(|part| s.contains(part)), "{s}");
}

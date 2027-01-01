// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Hibernation: a computer saved mid-program and carried on by a new machine, as when its chunk unloads
//! and loads again (or the server restarts).
use std::time::Duration;

use super::common::Rig;
use crate::computers::machine::machine::Hibernate;
use crate::computers::machine::{Machine, MachineConfig, Status};

const WAIT: Duration = Duration::from_secs(5);

/// The rig's computer saved and stopped, then carried on by a new machine on the same drive.
pub(super) fn freeze_and_resume(rig: &mut Rig) {
    let snapshot = rig.machine.hibernate(Hibernate::Freeze, WAIT).expect("a snapshot");
    rig.machine.join();
    assert_eq!(rig.machine.status(), Status::Off);
    // Through the file format, as the game saves it.
    let snapshot = crate::computers::machine::Snapshot::decode(&snapshot.encode()).expect("decodes");
    let machine = Machine::new(&rig.host, MachineConfig::new(1, rig.dir.path()));
    machine.set_resume(snapshot);
    rig.machine = machine;
    rig.machine.turn_on();
}

#[test]
fn a_program_carries_on_where_it_was() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
local secret = math.random(1, 1000000)
print("secret " .. secret)
local n = 0
while true do
  n = n + 1
  print("n=" .. n .. " secret " .. secret)
  sleep(0.2)
end
"#,
    );
    rig.boot();
    let before = rig.wait_for("n=3 ", 30);
    let secret = before.lines().find_map(|l| l.strip_prefix("secret ")).unwrap().trim().to_string();
    freeze_and_resume(&mut rig);
    // The screen comes back as it was, and the loop counts on with its locals intact.
    let after = rig.wait_for("n=5 ", 30);
    assert!(after.contains(&format!("n=3 secret {secret}")), "{after}");
    assert!(after.contains(&format!("n=5 secret {secret}")), "{after}");
    // One "secret" line: the program never started over.
    assert_eq!(after.matches("secret ").count() - after.matches(" secret ").count(), 1, "{after}");
    assert_eq!(rig.machine.boots(), 0, "a resume isn't a boot");
}

#[test]
fn a_resumed_computer_hears_how_long_it_slept() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
print("waiting")
local _, slept = os.pullEvent("wake")
print("woke after " .. (slept >= 0 and "some" or "negative") .. " time")
"#,
    );
    rig.boot();
    rig.wait_for("waiting", 30);
    freeze_and_resume(&mut rig);
    rig.wait_for("woke after some time", 30);
}

#[test]
fn timers_keep_their_remaining_time() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
local t0 = os.clock()
local id = os.startTimer(2)
print("started")
repeat local _, got = os.pullEvent("timer") until got == id
print(string.format("fired at %.1f", os.clock() - t0))
"#,
    );
    rig.boot();
    rig.wait_for("started", 30);
    rig.ticks(10);
    freeze_and_resume(&mut rig);
    // The computer's clock stood still while it slept, so the timer still fires 2 seconds in.
    let s = rig.wait_for("fired at", 30);
    assert!(s.contains("fired at 2.0"), "{s}");
}

#[test]
fn the_hibernate_setting_turns_it_off() {
    let mut rig = Rig::new();
    rig.file(".settings", r#"{ hibernate = "off" }"#);
    rig.file("startup.lua", r#"print("ready")"#);
    rig.boot();
    rig.wait_for("ready", 30);
    rig.ticks(5);
    assert!(rig.machine.hibernate(Hibernate::Freeze, WAIT).is_none());
    assert_eq!(rig.machine.status(), Status::Running);
}

#[test]
fn a_checkpoint_leaves_the_computer_running() {
    let mut rig = Rig::new();
    rig.file("startup.lua", "local n = 0 while true do n = n + 1 print('tick ' .. n) sleep(0.1) end");
    rig.boot();
    rig.wait_for("tick 2", 30);
    assert!(rig.machine.hibernate(Hibernate::Checkpoint, WAIT).is_some());
    rig.wait_for("tick 4", 30);
    assert_eq!(rig.machine.status(), Status::Running);
}

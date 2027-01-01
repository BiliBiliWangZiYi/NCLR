// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! WebAssembly programs beside the OS (`machine/programs.rs`), started from Lua.

use super::common::Rig;

/// A module whose `wc_main` is `body`.
fn module(body: &[u8]) -> Vec<u8> {
    let mut m = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x03\x02\x01\0\x05\x03\x01\0\x01\x07\x14\x02\x07wc_main\0\0\x06memory\x02\0".to_vec();
    m.extend([0x0a, body.len() as u8 + 3, 1, body.len() as u8 + 1, 0]);
    m.extend(body);
    m
}
/// `loop br 0 end`: never waits for an event.
fn spin() -> Vec<u8> {
    module(&[3, 0x40, 0x0c, 0, 0x0b, 0x0b])
}

/// Two halves of the screen, each a window with its own program.
const HALVES: &str = "
local a = window.create(term.native(), 1, 1, 25, 10)
local b = window.create(term.native(), 27, 1, 25, 10)
local function on(w, f) return function()
  local co = coroutine.create(f)
  local ev, filter = {}, nil
  while coroutine.status(co) ~= 'dead' do
    if not filter or filter == ev[1] or ev[1] == 'terminate' then
      local old = term.redirect(w)
      local ok, r = coroutine.resume(co, unpack(ev))
      term.redirect(old)
      if not ok then error(r, 0) end
      filter = r
    end
    if coroutine.status(co) ~= 'dead' then ev = { os.pullEventRaw() } end
  end
end end
";

#[test]
fn programs_run_side_by_side_with_the_os() {
    let mut rig = Rig::new();
    rig.file("startup.lua", &format!("{HALVES}
local hello = '/rom/examples/hello.wasm'
parallel.waitForAll(
  on(a, function() print('left') print('L', wasm.run(hello)) end),
  on(b, function() print('right') print('R', wasm.run(hello)) end),
  function() for i = 1, 5 do sleep(0.2) end term.setCursorPos(1, 12) term.write('lua too') end)
term.setCursorPos(1, 14) print('all done')"));
    rig.boot();
    rig.wait_for("lua too", 20);
    let s = rig.wait_until(|s| s.matches("Press any key.").count() == 2, 20);
    let first = s.lines().next().unwrap();
    assert!(first.starts_with("left") && first.contains("right"), "each keeps what was in its window:\n{s}");
    rig.type_text("x");
    let s = rig.wait_for("all done", 20);
    assert_eq!(s.matches("You pressed x. Bye!").count(), 2, "{s}");
    assert_eq!(rig.machine.starts(), 1, "the OS was never replaced");
}

#[test]
fn a_program_that_never_waits_is_paused_stopped_and_timed_out() {
    let mut rig = Rig::new();
    std::fs::write(rig.dir.path().join("spin.wasm"), spin()).unwrap();
    rig.file("startup.lua", "
local call = addon.call
local id = call('program', 'start', 'spin.wasm', 10, 5)
sleep(0.5) wasm.pause(id, true) sleep(0.2)
local a = wasm.busy(id) sleep(0.5)
print('ran', a > 0, 'held', wasm.busy(id) - a < 0.001)
wasm.pause(id, false) sleep(0.5) print('again', wasm.busy(id) > a)
wasm.stop(id) print('gone', wasm.busy(id))
print(pcall(wasm.run, 'spin.wasm'))
for i = 1, 4 do call('program', 'start', 'spin.wasm', 10, 5) end
print(pcall(wasm.run, 'spin.wasm'))
print(pcall(wasm.run, 'startup.lua'))
sleep(1) print('rebooting') sleep(1) os.reboot()");
    rig.boot();
    rig.wait_for("ran\ttrue\theld\ttrue".replace('\t', " ").as_str(), 20);
    let s = rig.wait_for("rebooting", 40);
    assert!(s.contains("again true") && s.contains("gone nil") && s.contains("Too long without yielding"), "{s}");
    // The reboot ends the four that spin, and they don't keep the new boot from starting its own.
    let start = std::time::Instant::now();
    while rig.machine.boots() < 2 {
        assert!(start.elapsed().as_secs() < 20);
        rig.tick();
    }
    rig.wait_for("ran true", 20);
}

#[test]
fn a_program_ends_when_its_computer_sleeps_and_its_window_hears_of_it() {
    use crate::computers::machine::machine::Hibernate;
    let mut rig = Rig::new();
    rig.file("startup.lua", "print(wasm.run('/rom/examples/hello.wasm'))");
    rig.boot();
    rig.wait_for("Press any key.", 20);
    let snapshot = rig.machine.hibernate(Hibernate::Freeze, std::time::Duration::from_secs(5)).expect("saved");
    rig.machine.join();
    rig.machine.set_resume(snapshot);
    rig.boot();
    rig.wait_for("went to sleep", 20);
}

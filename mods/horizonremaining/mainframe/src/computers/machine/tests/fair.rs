// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! `coroutine.resumeFor`: programs that never wait, beside programs that do.

use super::common::Rig;

/// A small scheduler: a turn for every program that can run, then the rest of the tick for the others.
const SCHEDULER: &str = r#"
local programs = {}
local function start(f) programs[#programs + 1] = { co = coroutine.create(f), ready = true, args = {} } end
local function turn(p, slice)
  local r = { coroutine.resumeFor(p.co, slice, unpack(p.args)) }
  p.args = {}
  if r[1] == "paused" then p.ready = true return end
  p.ready = false
  if not r[1] then p.err = r[2] end
  p.filter, p.dead = r[2], coroutine.status(p.co) == "dead"
end
local function run(slice)
  local tick
  while true do
    local busy = false
    for _, p in ipairs(programs) do
      if p.ready and not p.dead then turn(p, slice) busy = busy or p.ready end
    end
    if busy and not tick then tick = os.startTimer(0) end
    local ev = { os.pullEvent() }
    if ev[1] == "timer" and ev[2] == tick then tick = nil
    else
      for _, p in ipairs(programs) do
        if not p.dead and not p.ready and (p.filter == nil or p.filter == ev[1]) then p.args, p.ready = ev, true end
      end
    end
  end
end
"#;

#[test]
fn endless_loops_do_not_stop_the_other_programs() {
    let mut rig = Rig::new();
    let program = r#"
local a, b = 0, 0
start(function() while true do a = a + 1 end end)
start(function() while true do pcall(function() for i = 1, 1e9 do b = b + 1 end end) end end)
start(function()
  for i = 1, 200 do sleep(0.05) end
  print("clock done at " .. os.clock())
  print("both ran " .. tostring(a > 1000 and b > 1000))
end)
start(function() while true do local _, c = os.pullEvent("char") print("typed " .. c) end end)
run(50000)
"#;
    rig.file("startup.lua", &format!("{SCHEDULER}{program}"));
    rig.boot();
    // 10 seconds of game time, past the 7 a program may run without waiting.
    rig.ticks(60);
    rig.type_text("x");
    rig.wait_for("typed x", 20);
    let s = rig.wait_for("both ran true", 60);
    assert!(s.contains("clock done"), "{s}");
}

#[test]
fn how_fast_a_slice_runs() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
local n = 0
local co = coroutine.create(function() while true do n = n + 1 end end)
local t = os.epoch("utc")
local turns = 0
while os.epoch("utc") - t < 100 do coroutine.resumeFor(co, 20000) turns = turns + 1 end
print("instructions per second " .. turns * 200000)
print("bad " .. tostring(select(2, pcall(coroutine.resumeFor, 5, 10))))
"#,
    );
    rig.boot();
    // The whole message, which wraps: "bad " alone can be on the screen before the rest is printed.
    let s = rig.wait_for("expected, got number", 30);
    println!("{s}");
    assert!(s.contains("(coroutine"), "{s}");
}

#[test]
fn a_computer_saved_while_a_loop_is_paused_carries_it_on() {
    let mut rig = Rig::new();
    let program = r#"
local n = 0
start(function() while true do pcall(function() for i = 1, 1e6 do n = n + 1 end end) end end)
start(function()
  local last = 0
  for i = 1, 1e9 do
    sleep(0.5)
    print("step " .. i .. (n > last and " more" or " stuck"))
    last = n
  end
end)
run(20000)
"#;
    rig.file("startup.lua", &format!("{SCHEDULER}{program}"));
    rig.boot();
    rig.wait_for("step 2 more", 30);
    super::hibernate::freeze_and_resume(&mut rig);
    rig.wait_for("step 5 more", 30);
    assert_eq!(rig.machine.boots(), 0, "a resume isn't a boot");
}

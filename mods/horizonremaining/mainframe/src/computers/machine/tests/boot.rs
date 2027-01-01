// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
use super::common::Rig;

#[test]
fn boots_to_the_shell_prompt() {
    let mut rig = Rig::new();
    rig.boot();
    let screen = rig.wait_for("OS 0.1\n>", 20);
    assert!(screen.contains("Mainframe OS 0.1"), "{screen}");
}

#[test]
fn runs_startup_and_core_apis() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
print("id " .. os.getComputerID())
print(textutils.serialize({1, 2, x = "y"}, { compact = true }))
local h = fs.open("notes.txt", "w")
h.writeLine("first")
h.write("second")
h.close()
local r = fs.open("notes.txt", "r")
print("read " .. r.readLine() .. "+" .. r.readAll())
r.close()
print("list " .. table.concat(fs.list(""), ","))
print("combine " .. fs.combine("a/b", "../c"))
local t0 = os.clock()
sleep(0.5)
print("slept " .. (os.clock() - t0 >= 0.45 and "ok" or "short"))
local order = {}
parallel.waitForAll(
  function() sleep(0.1) order[#order + 1] = "a" end,
  function() order[#order + 1] = "b" end
)
print("parallel " .. table.concat(order))
print("colors " .. colors.combine(colors.red, colors.blue) .. " " .. colors.toBlit(colors.red))
print(string.format("fmt %5.2f %s", math.pi, "pi"))
print("done")
"#,
    );
    rig.boot();
    let s = rig.wait_for("done", 30);
    for want in [
        "id 1",
        "{1,2,x=\"y\",}",
        "read first+second",
        "list notes.txt,rom,startup.lua",
        "combine a/c",
        "slept ok",
        "parallel ba",
        "colors 18432 e",
        "fmt  3.14 pi",
    ] {
        assert!(s.contains(want), "missing {want:?} in:\n{s}");
    }
}

#[test]
fn runs_a_rust_program_and_returns_to_the_os() {
    let mut rig = Rig::new();
    rig.boot();
    rig.wait_for("OS 0.1\n>", 20);
    assert_eq!((rig.machine.starts(), rig.machine.boots()), (1, 1));
    rig.type_text("wasm /rom/examples/hello.wasm\n");
    rig.wait_for("Press any key.", 20);
    assert_eq!((rig.machine.starts(), rig.machine.boots()), (2, 1), "add-ons must hear that the OS is gone");
    rig.type_text("x");
    rig.wait_for("You pressed x. Bye!", 20);
    rig.wait_for("Program finished", 20);
    rig.key(257);
    rig.wait_until(|s| s.contains("OS 0.1\n>") && !s.contains("Hello from Rust"), 20);
}

#[test]
fn shell_runs_typed_commands() {
    let mut rig = Rig::new();
    rig.boot();
    rig.wait_for("OS 0.1\n>", 20);
    rig.type_text("mkdir stuff\n");
    rig.type_text("cd stuff\n");
    rig.wait_for("/stuff>", 20);
    rig.type_text("echo hi there\n");
    rig.wait_for("hi there", 20);
    rig.type_text("cd ..\n");
    rig.type_text("ls\n");
    // "stuff" is already on screen in the commands typed; the listing is the line with "rom".
    rig.wait_until(|s| s.lines().any(|l| l.contains("rom") && l.contains("stuff")), 20);
    rig.type_text("lua\n");
    rig.wait_for("lua>", 20);
    rig.type_text("1 + 2 * 3\n");
    rig.wait_for("7", 20);
    rig.type_text("exit()\n");
    rig.type_text("label set Bob\n");
    rig.wait_for("Computer label set to \"Bob\"", 20);
    assert_eq!(rig.machine.label().as_deref(), Some("Bob"));
}

#[test]
fn shuts_down_a_busy_guest_without_more_world_ticks() {
    let mut rig = Rig::new();
    rig.file("startup.lua", "print('busy')\nwhile true do end\n");
    rig.boot();
    rig.wait_for("busy", 20);
    rig.machine.shutdown();
    rig.machine.join();
    assert!(!rig.machine.is_on());
}

#[test]
fn reports_running_out_of_memory_and_reboots() {
    let mut rig = Rig::with_config(Box::new(crate::computers::machine::NoWorld), |c| c.memory_limit = 16 << 20);
    rig.file("hog.lua", "local t = {} for i = 1, 1e8 do t[i] = i end");
    rig.boot();
    rig.wait_for("OS 0.1\n>", 20);
    rig.type_text("hog\n");
    let screen = rig.wait_for("Hold Ctrl+R to reboot", 60);
    assert!(screen.contains("Out of memory (the limit is 16 MiB)"), "{screen}");
    rig.machine.reboot();
    rig.wait_until(|s| s.contains("OS 0.1\n>") && !s.contains("Out of memory"), 20);
}

#[test]
fn redstone_answers_at_once_and_resets_on_boot() {
    let mut rig = Rig::new();
    // Front at 7; the order is crate::computers::machine::SIDES.
    rig.machine.set_redstone_inputs([0, 0, 0, 0, 7, 0]);
    rig.file("startup.lua", r#"
if fs.exists("booted") then print("rebooted") return end
fs.open("booted", "w").close()
print("in " .. rs.getAnalogInput("front") .. " " .. tostring(rs.getInput("back")))
rs.setAnalogOutput("left", 9)
rs.setOutput("top", true)
print("out " .. rs.getAnalogOutput("left") .. " " .. tostring(rs.getOutput("top")))
print(select(2, pcall(rs.getInput, "middle")))
os.pullEvent("redstone")
print("changed " .. rs.getAnalogInput("front"))
"#);
    rig.boot();
    let s = rig.wait_for("unknown side", 30);
    assert!(s.contains("in 7 false"), "{s}");
    assert!(s.contains("out 9 true"), "{s}");
    assert_eq!(rig.machine.redstone_outputs(), [15, 0, 9, 0, 0, 0]);
    rig.machine.set_redstone_inputs([0, 0, 0, 0, 3, 0]);
    rig.machine.queue_event("redstone", []);
    rig.wait_for("changed 3", 30);
    rig.machine.reboot();
    rig.wait_for("rebooted", 30);
    assert_eq!(rig.machine.redstone_outputs(), [0; 6], "a computer starting up gives no redstone");
}

/// A file keeps what it had until the new text is there, as the computer may go off in between.
#[test]
fn a_file_opened_to_be_written_keeps_its_text_until_then() {
    let mut rig = Rig::new();
    rig.file(
        "startup.lua",
        r#"
local function put(t) local h = fs.open("a", "w") h.write(t) h.close() end
local function get() local h = fs.open("a", "r") local t = h.readAll() h.close() return t end
put("old")
local h = fs.open("a", "w")
h.write("ne")
local before = get()
h.flush() h.write("w") h.close()
local after = get()
fs.open("a", "w").close()
local a = fs.attributes("a")
print("[" .. before .. " " .. after .. " " .. get() .. "] " .. tostring(math.abs(a.modified - os.epoch("utc")) < 60000))
"#,
    );
    rig.boot().wait_for("[old new ] true", 30);
}

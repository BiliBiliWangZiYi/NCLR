// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The Lua environment programs written for CC expect: 5.2 library behaviour on the 5.1 interpreter,
//! and the standard APIs (io, os.date, bit32, utf8, vector, settings, window, paintutils, JSON).

use super::common::Rig;
use crate::computers::machine::{Value, World};

/// Each check that fails writes a line to failures.txt; the test shows them all at once.
const PRELUDE: &str = r##"
local failures = {}
local function check(name, got, want)
  if got ~= want then
    failures[#failures + 1] = name .. ": got " .. textutils.serialize(got, { compact = true }) ..
      ", want " .. textutils.serialize(want, { compact = true })
  end
end
local function errors(name, f, ...)
  local ok = pcall(f, ...)
  if ok then failures[#failures + 1] = name .. ": did not error" end
end
local function finish()
  local h = fs.open("failures.txt", "w")
  h.write(table.concat(failures, "\n"))
  h.close()
  print("compat done")
end
"##;

fn run(script: &str) {
    let mut rig = Rig::new();
    let program = format!("{PRELUDE}\nlocal ok, err = pcall(function()\n{script}\nend)\nif not ok then failures[#failures + 1] = 'error: ' .. tostring(err) end\nfinish()");
    rig.file("startup.lua", &program);
    rig.boot();
    rig.wait_for("compat done", 60);
    let failures = std::fs::read_to_string(rig.dir.path().join("failures.txt")).unwrap();
    assert!(failures.is_empty(), "compat failures:\n{failures}\nscreen:\n{}", rig.screen());
}

#[test]
fn lua_52_library_behaviour() {
    run(r##"
check("table.unpack", select("#", table.unpack({ 1, 2, 3 })), 3)
check("hex literal", 0xFF + 0X1a, 281)
check("hex in source", load("return 0x10")(), 16)
check("hex tonumber", tonumber("0x1F"), 31)
check("hex malformed", load("return 0x"), nil)
local p = table.pack(1, nil, 3)
check("table.pack n", p.n, 3)
check("table.pack 3", p[3], 3)
check("load string", load("return 1 + 1")(), 2)
check("load env", load("return y", "chunk", "t", { y = 5 })(), 5)
local parts = { "return ", "7" }
check("load function", load(function() return table.remove(parts, 1) end)(), 7)
local f, err = load("return 1", "c", "b")
check("load mode b", f, nil)
check("load syntax error", (select(2, load("return +"))) ~= nil, true)
check("string.rep sep", ("a"):rep(3, ","), "a,a,a")
check("string.rep one", ("a"):rep(1, ","), "a")
check("math.log base", math.log(8, 2), 3)
check("math.log10", math.log(100, 10), 2)
check("rawlen", rawlen({ 1, 2 }), 2)
check("require io", require("io"), io)
check("require bit32", require("bit32"), bit32)
"##);
}

#[test]
fn os_date_and_time() {
    run(r##"
local t = os.time({ year = 2026, month = 11, day = 28, hour = 21, min = 5, sec = 9 })
check("os.time table", t, 1795899909)
check("date default hour", os.time({ year = 1970, month = 1, day = 1 }), 12 * 3600)
check("date %c", os.date("%c", t), "Sat Nov 28 21:05:09 2026")
check("date %F %T", os.date("!%F %T", t), "2026-11-28 21:05:09")
check("date %j %U %W %V", os.date("%j %U %W %V", t), "332 47 47 48")
check("date %I %p", os.date("%I:%M %p", t), "09:05 PM")
check("date %a %A %b %B", os.date("%a %A %b %B", t), "Sat Saturday Nov November")
check("date %y %e %%", os.date("%y|%e|%%", 0), "70| 1|%")
local d = os.date("*t", t)
check("*t year", d.year, 2026)
check("*t wday", d.wday, 7)
check("*t yday", d.yday, 332)
check("round trip", os.time(d), t)
check("month overflow", os.time({ year = 2026, month = 13, day = 1, hour = 0 }), os.time({ year = 2027, month = 1, day = 1, hour = 0 }))
check("leap day", os.date("%F", os.time({ year = 2024, month = 2, day = 29 })), "2024-02-29")
check("iso week year", os.date("%G-W%V", os.time({ year = 2021, month = 1, day = 3 })), "2020-W53")
errors("bad specifier", os.date, "%Q")
check("utc seconds", math.abs(os.time("utc") - os.epoch("utc") / 1000) < 2, true)
local ingame = os.time()
check("ingame default", type(ingame) == "number" and ingame >= 0 and ingame < 24, true)
errors("bad clock", os.time, "mars")
check("alarm id", type(os.setAlarm(6)), "number")
errors("alarm range", os.setAlarm, 24)
"##);
}

#[test]
fn bit32_and_bit() {
    run(r##"
check("band", bit32.band(0xFF00, 0x0FF0), 0x0F00)
check("band many", bit32.band(0xFF, 0xF0, 0x30), 0x30)
check("band none", bit32.band(), 0xFFFFFFFF)
check("bor", bit32.bor(1, 2, 4), 7)
check("bxor", bit32.bxor(0xFF, 0x0F), 0xF0)
check("bnot", bit32.bnot(0), 0xFFFFFFFF)
check("negative", bit32.band(-1, 0xFF), 0xFF)
check("lshift", bit32.lshift(1, 31), 0x80000000)
check("lshift wraps", bit32.lshift(0xFFFFFFFF, 4), 0xFFFFFFF0)
check("rshift", bit32.rshift(0x80000000, 31), 1)
check("arshift", bit32.arshift(0x80000000, 4), 0xF8000000)
check("arshift positive", bit32.arshift(0x40, 2), 0x10)
check("lrotate", bit32.lrotate(0x80000001, 1), 3)
check("rrotate", bit32.rrotate(3, 1), 0x80000001)
check("extract", bit32.extract(0xABCD, 4, 8), 0xBC)
check("replace", bit32.replace(0xABCD, 0x5, 4, 4), 0xAB5D)
check("btest", bit32.btest(2, 3), true)
errors("extract range", bit32.extract, 1, 30, 4)
check("bit.blshift", bit.blshift(1, 4), 16)
check("bit.brshift", bit.brshift(0x80000000, 1), 0xC0000000)
check("bit.blogic_rshift", bit.blogic_rshift(0x80000000, 1), 0x40000000)
"##);
}

#[test]
fn utf8_library() {
    run(r##"
local s = utf8.char(72, 233, 8364, 128512)
check("char", s, "H\195\169\226\130\172\240\159\152\128")
check("len", utf8.len(s), 4)
check("len invalid", select(2, utf8.len("a\255b")), 2)
check("codepoint", select("#", utf8.codepoint(s, 1, -1)), 4)
check("codepoint euro", (select(3, utf8.codepoint(s, 1, -1))), 8364)
check("offset 3", utf8.offset(s, 3), 4)
check("offset -1", utf8.offset(s, -1), 7)
check("offset 0", utf8.offset(s, 0, 3), 2)
local cps = {}
for _, c in utf8.codes(s) do cps[#cps + 1] = c end
check("codes", table.concat(cps, ","), "72,233,8364,128512")
local n = 0
for _ in s:gmatch(utf8.charpattern) do n = n + 1 end
check("charpattern", n, 4)
errors("codepoint invalid", utf8.codepoint, "\255")
"##);
}

#[test]
fn io_library() {
    run(r##"
local f = assert(io.open("data.txt", "w"))
check("io.type", io.type(f), "file")
f:write("first line\n", 42, " ", 3.5, "\nlast")
f:close()
check("io.type closed", io.type(f), "closed file")
errors("closed write", f.write, f, "x")
f = assert(io.open("data.txt"))
check("read l", f:read(), "first line")
check("read n", f:read("n"), 42)
check("read n float", f:read("*n"), 3.5)
check("read L", f:read("L"), "\n")
check("read count", f:read(2), "la")
check("read a", f:read("a"), "st")
check("read a at end", f:read("a"), "")
check("read l at end", f:read("l"), nil)
f:close()
local lines = {}
for line in io.lines("data.txt") do lines[#lines + 1] = line end
check("io.lines", table.concat(lines, "|"), "first line|42 3.5|last")
local h = assert(io.open("data.txt", "a"))
h:write("\nappended")
h:close()
local all = io.open("data.txt"):read("a")
check("append", all:sub(-8), "appended")
check("open missing", io.open("nope.txt"), nil)
errors("bad mode", io.open, "data.txt", "q")
check("stdout chaining", io.write("") == io.stdout, true)
check("io.type other", io.type({}), nil)
check("stderr", io.type(io.stderr), "file")
"##);
}

#[test]
fn textutils_json() {
    run(r##"
local j = textutils.serialiseJSON
check("empty object", j({}), "{}")
check("empty array", j(textutils.empty_json_array), "[]")
check("null", j({ a = textutils.json_null }), '{"a":null}')
check("array", j({ 1, "two", true }), '[1,"two",true]')
check("nested", j({ list = { 1, 2 }, name = "x" }), '{"list":[1,2],"name":"x"}')
check("escapes", j("a\"b\\c\n"), '"a\\"b\\\\c\\n"')
check("high bytes", j("\233"), '"\\u00e9"')
check("high bytes unicode", j("\233", true), '"\233"')
check("nbt keys", j({ a = 1 }, { nbt_style = true }), "{a:1}")
local u = textutils.unserialiseJSON
local v = u(' { "a" : [1, 2.5, -3e2], "b": {"c": "d\\u00e9\\n"}, "t": true, "f": false, "n": null } ')
check("parse array", v.a[3], -300)
check("parse float", v.a[2], 2.5)
check("parse nested", v.b.c, "d\233\n")
check("parse true", v.t, true)
check("parse false", v.f, false)
check("parse null", v.n, nil)
check("parse null kept", u('{"n":null}', { parse_null = true }).n, textutils.json_null)
check("parse empty array", u("[]"), textutils.empty_json_array)
check("parse empty array plain", type(u("[]", { parse_empty_array = false })), "table")
check("surrogates", u('"\\ud83d\\ude00"'), "\240\159\152\128")
local bad, err = u('{"a": }')
check("parse error", bad, nil)
check("parse error message", err, "Unexpected character \"}\" at line 1, column 7")
check("trailing junk", (u("1 2")), nil)
local nbt = u("{id:\"minecraft:stone\",Count:3b,tag:{Damage:5s},list:[I;1,2]}", { nbt_style = true })
check("nbt string", nbt.id, "minecraft:stone")
check("nbt byte", nbt.Count, 3)
check("nbt nested", nbt.tag.Damage, 5)
check("nbt typed array", nbt.list[2], 2)
check("round trip", u(j({ x = { 1, { y = "z" } } })).x[2].y, "z")
check("urlEncode", textutils.urlEncode("a b&c=d/é"), "a+b%26c%3Dd%2F%C3%A9")
check("complete global", table.concat(textutils.complete("tex"), ","), "tutils.")
check("complete field", textutils.complete("term.setCursorP")[1], "os(")
check("complete method", textutils.complete("string.up")[1], "per(")
"##);
}

#[test]
fn colors_and_palette() {
    run(r##"
check("packRGB", colors.packRGB(1, 0.5, 0), 0xFF8000)
local r, g, b = colors.unpackRGB(0x336699)
check("unpackRGB", string.format("%.2f %.2f %.2f", r, g, b), "0.20 0.40 0.60")
check("rgb8 pack", colors.rgb8(0, 0, 1), 0x0000FF)
check("colours too", colours.packRGB, colors.packRGB)
local nr, ng, nb = term.nativePaletteColour(colors.red)
term.setPaletteColour(colors.red, 0, 0, 0)
local r2 = term.nativePaletteColour(colors.red)
check("native palette unchanged", r2, nr)
term.setPaletteColour(colors.red, nr, ng, nb)
"##);
}

#[test]
fn vector_settings_and_paintutils() {
    run(r##"
local a, b = vector.new(1, 2, 3), vector.new(4, 5, 6)
check("add", (a + b):tostring(), "5,7,9")
check("sub", tostring(b - a), "3,3,3")
check("mul", tostring(a * 2), "2,4,6")
check("mul left", tostring(2 * a), "2,4,6")
check("div", tostring(b / 2), "2,2.5,3")
check("unm", tostring(-a), "-1,-2,-3")
check("dot", a:dot(b), 32)
check("cross", tostring(a:cross(b)), "-3,6,-3")
check("length", vector.new(3, 4, 0):length(), 5)
check("normalize", tostring(vector.new(0, 0, 9):normalize()), "0,0,1")
check("round", tostring(vector.new(1.4, 1.6, -0.6):round()), "1,2,-1")
check("equals", a == vector.new(1, 2, 3), true)

settings.define("demo.speed", { description = "How fast", default = 3, type = "number" })
check("default", settings.get("demo.speed"), 3)
check("get default arg", settings.get("unknown.thing", "fallback"), "fallback")
settings.set("demo.speed", 5)
check("set", settings.get("demo.speed"), 5)
errors("type mismatch", settings.set, "demo.speed", "fast")
errors("function value", settings.set, "demo.fn", print)
local tbl = { 1, 2 }
settings.set("demo.list", tbl)
tbl[1] = 99
check("copied", settings.get("demo.list")[1], 1)
check("details", settings.getDetails("demo.speed").description, "How fast")
check("names", table.concat(settings.getNames(), ","), "demo.list,demo.speed")
check("save", settings.save("test.settings"), true)
settings.clear()
check("cleared", settings.get("demo.speed"), 3)
check("load", settings.load("test.settings"), true)
check("loaded", settings.get("demo.speed"), 5)
settings.unset("demo.speed")
check("unset", settings.get("demo.speed"), 3)
check("load missing", settings.load("missing"), false)

local img = paintutils.parseImage("e 1\n f\n")
check("image rows", #img, 2)
check("image pixel", img[1][1], colors.red)
check("image transparent", img[1][2], 0)
check("image orange", img[1][3], colors.orange)
term.clear()
paintutils.drawFilledBox(1, 1, 3, 2, colors.blue)
paintutils.drawLine(1, 4, 4, 4, colors.green)
paintutils.drawImage(img, 1, 6)
local _, _, bg1 = term.getLine(1)
check("box", bg1:sub(1, 4), "bbbf")
local _, _, bg4 = term.getLine(4)
check("line", bg4:sub(1, 5), "dddd" .. bg4:sub(5, 5))
local _, _, bg6 = term.getLine(6)
check("image drawn", bg6:sub(1, 1), "e")
term.setBackgroundColour(colors.black)
term.clear()
"##);
}

#[test]
fn windows_draw_into_their_parent() {
    run(r##"
term.clear()
local w = window.create(term.current(), 3, 2, 10, 3)
w.setBackgroundColour(colors.blue)
w.clear()
w.setCursorPos(1, 1)
w.write("Hello, window world")
check("cursor after write", select(1, w.getCursorPos()), 20)
local text = term.getLine(2)
check("clipped", text:sub(1, 13), "  Hello, win ")
local _, _, bg = term.getLine(3)
check("background", bg:sub(3, 12), ("b"):rep(10))
w.setCursorPos(1, 2)
w.blit("abc", "123", "e0e")
local wt, wf, wb = w.getLine(2)
check("blit text", wt:sub(1, 3), "abc")
check("blit fg", wf:sub(1, 3), "123")
check("blit bg", wb:sub(1, 3), "e0e")
errors("blit lengths", w.blit, "ab", "1", "22")
w.scroll(1)
check("scrolled", w.getLine(1):sub(1, 3), "abc")
w.setVisible(false)
w.setCursorPos(1, 1)
w.write("hidden")
check("hidden text", term.getLine(2):sub(3, 8), "abc   ")
w.setVisible(true)
check("redrawn", term.getLine(2):sub(3, 8), "hidden")
w.reposition(1, 1, 4, 2)
check("resized", select(1, w.getSize()), 4)
check("moved", select(1, w.getPosition()), 1)
check("resized line", w.getLine(1), "hidd")
local inner = window.create(w, 2, 2, 2, 1)
inner.write("xy")
check("nested", w.getLine(2):sub(2, 3), "xy")
w.setCursorPos(1, 1)
local old = term.redirect(w)
print("p")
term.redirect(old)
check("print into window", w.getLine(1):sub(1, 1), "p")
check("print moved the cursor", select(2, w.getCursorPos()), 2)
errors("bad colour", w.setTextColour, 3)
term.setBackgroundColour(colors.black)
term.clear()
"##);
}

/// A world whose clock a test moves by hand.
struct Clock(std::rc::Rc<std::cell::Cell<i64>>);
impl World for Clock {
    fn call(&mut self, _: u32, device: &str, _: &str, _: &[Value]) -> Result<Vec<Value>, String> {
        Err(format!("No such device {device}"))
    }
    fn time_of_day(&mut self) -> Option<(f64, u32)> {
        let ticks = self.0.get() + 6000;
        Some(((ticks % 24000) as f64 / 1000.0, (ticks / 24000 + 1) as u32))
    }
}

#[test]
fn in_game_clock_and_alarms() {
    let ticks = std::rc::Rc::new(std::cell::Cell::new(5000)); // 11:00 on day 1
    let mut rig = Rig::with_world(Box::new(Clock(ticks.clone())));
    rig.file("startup.lua", r##"
sleep(0)
print(string.format("time %.2f day %d", os.time(), os.day()))
print("epoch " .. os.epoch())
local noon = os.setAlarm(12)
local cancelled = os.setAlarm(12.5)
os.cancelAlarm(cancelled)
local early = os.setAlarm(3)
local _, id = os.pullEvent("alarm")
print("alarm " .. (id == noon and "noon" or tostring(id)))
local _, id2 = os.pullEvent("alarm")
print("alarm " .. (id2 == early and "early" or tostring(id2)))
print(string.format("now %.2f day %d", os.time(), os.day()))
"##);
    rig.boot();
    let s = rig.wait_for("epoch", 20);
    assert!(s.contains("time 11.00 day 1"), "{s}");
    assert!(s.contains(&format!("epoch {}", (24 + 11) * 3_600_000)), "{s}");
    rig.ticks(5);
    assert!(!rig.screen().contains("alarm"), "{}", rig.screen());
    // Past noon: the noon alarm fires; the cancelled one doesn't.
    ticks.set(7000);
    let s = rig.wait_for("alarm noon", 10);
    assert!(!s.contains("alarm early"), "{s}");
    // Through midnight to 3:00 on day 2.
    ticks.set(21000);
    let s = rig.wait_for("day 2", 10);
    assert!(s.contains("alarm early"), "{s}");
    assert!(s.contains("now 3.00 day 2"), "{s}");
}

#[test]
fn programs_for_settings_and_turtles_are_on_the_path() {
    let mut rig = Rig::new();
    rig.boot();
    rig.wait_for("OS 0.1\n>", 20);
    rig.type_text("set demo.colour blue\n");
    rig.wait_for("demo.colour is \"blue\"", 20);
    rig.type_text("set\n");
    rig.wait_for("demo.colour is \"blue\"\n", 20);
    assert!(std::fs::read_to_string(rig.dir.path().join(".settings")).unwrap().contains("blue"));
    rig.type_text("apis\n");
    rig.wait_for("vector", 20);
    rig.type_text("rename .settings kept\n");
    rig.type_text("drive\n");
    rig.wait_for("remaining)", 20);
    assert!(rig.dir.path().join("kept").exists());
}

#[test]
fn settings_load_at_boot() {
    let mut rig = Rig::new();
    rig.file(".settings", "{ [\"greeting\"] = \"hi there\" }");
    rig.file("startup.lua", "print('setting ' .. tostring(settings.get('greeting')))");
    rig.boot();
    rig.wait_for("setting hi there", 20);
}

#[test]
fn clock_functions_do_not_yield() {
    // A yield can't cross a string.gsub callback or a metamethod, so the clocks must answer at once.
    run(r##"
local out = ("x"):gsub("x", function() return os.date("%Y", 0) .. os.time() * 0 end)
check("no yield in gsub", out, "19700")
"##);
}

#[test]
fn lua_programs_draw_images() {
    let mut rig = Rig::new();
    rig.file("picture.lua", r##"
-- A 64 x 40 gradient through a 64-colour palette, shown at 16:10.
local palette = {}
for i = 0, 63 do palette[#palette + 1] = string.char(i * 4, 255 - i * 4, 128) end
local rows = {}
for y = 0, 39 do
  local row = {}
  for x = 0, 63 do row[#row + 1] = string.char((x + y) % 64) end
  rows[#rows + 1] = table.concat(row)
end
display.present(64, 40, table.concat(rows), { palette = table.concat(palette), aspect = 16 / 10 })
print("ok " .. tostring(pcall(display.present, 64, 40, "short")))
print("shown")
os.pullEvent("key")
"##);
    rig.boot();
    rig.wait_for("OS 0.1\n>", 20);
    rig.type_text("picture\n");
    rig.wait_for("shown", 20);
    assert!(rig.screen().contains("ok false"), "{}", rig.screen());
    let g = rig.machine.terminal().graphics().cloned().expect("an image is shown");
    assert_eq!(g.size(), Some([64, 40]));
    assert_eq!(g.aspect.0, 1600);
    assert_eq!(g.palette.0.len(), 64 * 3);
    rig.key(65);
    rig.wait_until(|_| true, 1);
    let start = std::time::Instant::now();
    while rig.machine.terminal().graphics().is_some() {
        assert!(start.elapsed() < std::time::Duration::from_secs(20), "the image outlived its program");
        rig.tick();
    }
}

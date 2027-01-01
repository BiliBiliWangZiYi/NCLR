// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::common::Rig;
use crate::computers::machine::turtle::{BlockInfo, Facing, Pos, Stack, Turtle, TurtleWorld};
use crate::computers::machine::{Value, World};

/// A world of named blocks with a chest, for running turtle programs.
#[derive(Default)]
struct Grid {
    blocks: HashMap<Pos, String>,
    chest_at: Option<Pos>,
    chest: Vec<Stack>,
}

impl TurtleWorld for Grid {
    fn block(&self, pos: Pos) -> Option<BlockInfo> {
        self.blocks.get(&pos).map(|n| BlockInfo {
            name: n.clone(),
            state: vec![],
            tags: vec![],
            fluid: false,
        })
    }
    fn dig(&mut self, pos: Pos, _: &str) -> Result<Vec<Stack>, String> {
        match self.blocks.get(&pos).map(String::as_str) {
            Some("minecraft:bedrock") | Some("minecraft:chest") => Err("Cannot break unbreakable block".into()),
            Some(_) => {
                let name = self.blocks.remove(&pos).unwrap();
                let item = if name == "minecraft:stone" { "minecraft:cobblestone".to_string() } else { name };
                Ok(vec![Stack::new(item, 1, 64)])
            }
            None => Err("Nothing to dig here".into()),
        }
    }
    fn place(&mut self, pos: Pos, _: Pos, item: &str) -> Result<(), String> {
        self.blocks.insert(pos, item.into());
        Ok(())
    }
    fn move_turtle(&mut self, _: Pos, _: Pos) -> Result<(), String> {
        Ok(())
    }
    fn fuel_value(&self, item: &str) -> Option<u32> {
        (item == "minecraft:coal").then_some(80)
    }
    fn insert(&mut self, pos: Pos, _: Pos, stack: Stack) -> Option<Stack> {
        if Some(pos) == self.chest_at {
            self.chest.push(stack);
            None
        } else {
            Some(stack)
        }
    }
    fn extract(&mut self, _: Pos, _: Pos, _: u32, _: Option<&str>) -> Option<Stack> {
        None
    }
    fn contents(&mut self, _: Pos, _: Pos) -> Option<Vec<(String, u32)>> {
        None
    }
    fn attack(&mut self, _: Pos, _: &str) -> bool {
        false
    }
    fn craft(&mut self, _: &[Option<Stack>; 9]) -> Option<(Stack, [Option<Stack>; 9])> {
        None
    }
}

/// Routes the computer's `turtle` calls to its body in the grid.
struct TurtleRig {
    turtle: Arc<Mutex<Turtle>>,
    grid: Arc<Mutex<Grid>>,
}

impl World for TurtleRig {
    fn call(&mut self, _: u32, device: &str, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        match device {
            "turtle" => self.turtle.lock().unwrap().call(&mut *self.grid.lock().unwrap(), method, args),
            _ => Err(format!("No such device {device}")),
        }
    }
    fn completion_delay(&self, device: &str, _: &str) -> u64 {
        if device == "turtle" { self.turtle.lock().unwrap().busy.saturating_sub(1) } else { 0 }
    }
}

fn rig(grid: Grid, fuel: u32) -> (Rig, Arc<Mutex<Turtle>>, Arc<Mutex<Grid>>) {
    let mut t = Turtle::new([0, 0, 0], Facing::South);
    t.slots[0] = Some(Stack::new("minecraft:coal".into(), fuel, 64));
    t.left = Some(Stack::new("minecraft:diamond_pickaxe".into(), 1, 1));
    let turtle = Arc::new(Mutex::new(t));
    let grid = Arc::new(Mutex::new(grid));
    let rig = Rig::with_config(Box::new(TurtleRig { turtle: Arc::clone(&turtle), grid: Arc::clone(&grid) }), |c| c.turtle = true);
    // As in the game: the computer answers questions about its body itself.
    rig.machine.set_turtle(Some(Arc::clone(&turtle)));
    (rig, turtle, grid)
}

fn solid(grid: &mut Grid, from: Pos, to: Pos, name: &str) {
    for x in from[0]..=to[0] {
        for y in from[1]..=to[1] {
            for z in from[2]..=to[2] {
                grid.blocks.insert([x, y, z], name.into());
            }
        }
    }
}

#[test]
fn turtle_api_appears_and_refuel_works() {
    let (mut rig, turtle, _) = rig(Grid::default(), 3);
    rig.file("startup.lua", "shell.run('refuel 2') print(turtle.getSelectedSlot(), turtle.getItemCount()) print('done')");
    rig.boot();
    let s = rig.wait_for("done", 30);
    assert!(s.contains("Fuel level is 160"), "{s}");
    assert!(s.contains("1\t1") || s.contains("1 1"), "{s}");
    assert_eq!(turtle.lock().unwrap().fuel, 160);
}

#[test]
fn tunnel_digs_three_wide_two_high() {
    let mut g = Grid::default();
    solid(&mut g, [-1, 0, 1], [1, 1, 3], "minecraft:stone");
    let (mut rig, turtle, grid) = rig(g, 10);
    rig.file("startup.lua", "shell.run('tunnel 3') print('done')");
    rig.boot();
    let s = rig.wait_for("done", 60);
    assert!(s.contains("Tunnel complete. Mined 18 items."), "{s}");
    assert!(grid.lock().unwrap().blocks.is_empty(), "{s}");
    let t = turtle.lock().unwrap();
    assert_eq!(t.pos, [0, 0, 3]);
    let cobble: u32 = t.slots.iter().flatten().filter(|s| s.item == "minecraft:cobblestone").map(|s| s.count).sum();
    assert_eq!(cobble, 18);
}

#[test]
fn excavate_digs_down_to_bedrock_and_unloads_into_the_chest() {
    let mut g = Grid::default();
    // A 3x3 shaft of stone three deep under the turtle, bedrock below, a chest behind it.
    solid(&mut g, [0, -3, 0], [2, -1, 2], "minecraft:stone");
    solid(&mut g, [-1, -4, -1], [3, -4, 3], "minecraft:bedrock");
    g.blocks.insert([0, 0, -1], "minecraft:chest".into());
    g.chest_at = Some([0, 0, -1]);
    let (mut rig, turtle, grid) = rig(g, 20);
    rig.file("startup.lua", "shell.run('excavate 3') print('done')");
    rig.boot();
    let s = rig.wait_for("done", 120);
    assert!(s.contains("Mined 27 items total."), "{s}");
    let g = grid.lock().unwrap();
    assert!(!g.blocks.values().any(|b| b == "minecraft:stone"), "{s}");
    let stored: u32 = g.chest.iter().map(|s| s.count).sum();
    assert_eq!(stored, 27);
    let t = turtle.lock().unwrap();
    assert_eq!((t.pos, t.facing), ([0, 0, 0], Facing::South));
}

#[test]
fn a_move_takes_eight_ticks_as_in_cc() {
    let (mut rig, _, _) = rig(Grid::default(), 5);
    rig.file("startup.lua", "turtle.refuel(1) local t = os.clock() turtle.forward() turtle.turnLeft() print(string.format('took %.2f', os.clock() - t)) print('done')");
    rig.boot();
    let s = rig.wait_for("done", 30);
    // Two actions of 8 ticks each (0.8 s), give or take the ticks each call waits to run in.
    let took: f64 = s.split("took ").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse().ok()).unwrap();
    assert!((0.75..=1.0).contains(&took), "{s}");
}

#[test]
fn other_coroutines_run_while_a_turtle_moves() {
    let (mut rig, turtle, _) = rig(Grid::default(), 5);
    rig.file(
        "startup.lua",
        r#"
turtle.refuel(1)
local ticks = 0
parallel.waitForAny(
  function() for _ = 1, 4 do turtle.forward() end end,
  function() while true do sleep(0) ticks = ticks + 1 end end
)
print("ticker ran " .. (ticks > 0 and "yes" or "no"))
local ok, err = pcall(turtle.select, 99)
print("error: " .. tostring(err))
print("done")
"#,
    );
    rig.boot();
    let s = rig.wait_for("done", 30);
    assert!(s.contains("ticker ran yes"), "{s}");
    assert!(s.contains("Slot number 99 out of range"), "{s}");
    assert_eq!(turtle.lock().unwrap().pos, [0, 0, 4]);
}

#[test]
fn a_checkpoint_with_an_unconfirmed_move_does_not_replay_it() {
    let (mut rig, turtle, _) = rig(Grid::default(), 1);
    turtle.lock().unwrap().fuel = 1;
    rig.file("startup.lua", include_str!("checkpoint.lua"))
        .file("checkpoint-demo/moving", "forward");
    rig.boot();
    rig.wait_for("Move outcome unknown", 20);
    assert!(!rig.dir.path().join("checkpoint-demo/finished").exists());
    assert_eq!(turtle.lock().unwrap().pos, [0, 0, 0]);
}

#[test]
fn questions_about_the_turtle_take_no_ticks() {
    let (mut rig, turtle, _) = rig(Grid::default(), 5);
    rig.file("startup.lua", r#"
sleep(0)
print("ready")
local items = 0
for slot = 1, 16 do
  turtle.select(slot)
  items = items + turtle.getItemCount(slot) + turtle.getItemSpace(slot) * 0
  local detail = turtle.getItemDetail(slot)
end
turtle.select(1)
print("items " .. items .. " fuel " .. turtle.getFuelLevel() .. "/" .. turtle.getFuelLimit()
  .. " tool " .. turtle.getEquippedLeft().name .. " slot " .. turtle.getSelectedSlot())
"#);
    rig.boot();
    rig.wait_for("ready", 30);
    // No more ticks: a question that waited for one would never be answered.
    let ticks = rig.machine.clock_ticks();
    let start = std::time::Instant::now();
    while !rig.screen().contains("slot 1") {
        assert!(start.elapsed() < std::time::Duration::from_secs(20), "stalled without ticks:\n{}", rig.screen());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(rig.machine.clock_ticks(), ticks);
    // The turtle's screen is narrow: the line wraps.
    let joined = rig.screen().replace('\n', " ");
    assert!(joined.contains("items 5 fuel 0/20000 tool minecraft:diamond_pickaxe slot 1"), "{}", rig.screen());
    assert_eq!(turtle.lock().unwrap().selected, 0);
}

/// A turtle saved and carried on mid-job, as when its chunk unloads: freeze it every so often while
/// `tunnel` runs, and the job still finishes exactly as it would have.
#[test]
fn a_hibernated_turtle_finishes_its_tunnel() {
    use crate::computers::machine::machine::Hibernate;
    let mut g = Grid::default();
    solid(&mut g, [-1, 0, 1], [1, 1, 6], "minecraft:stone");
    let (mut rig, turtle, grid) = rig(g, 10);
    rig.file("startup.lua", "shell.run('tunnel 6') print('done')");
    rig.boot();
    rig.wait_for("Tunnelling", 30);
    let mut freezes = 0;
    while !rig.screen().contains("done") {
        assert!(freezes < 100, "never finished ({:?}):\n{}", rig.machine.status(), rig.screen());
        rig.ticks(13);
        if let Some(snapshot) = rig.machine.hibernate(Hibernate::Freeze, std::time::Duration::from_secs(5)) {
            rig.machine.join();
            let mut config = crate::computers::machine::MachineConfig::new(1, rig.dir.path());
            config.turtle = true;
            let machine = crate::computers::machine::Machine::new(&rig.host, config);
            machine.set_turtle(Some(Arc::clone(&turtle)));
            machine.set_resume(crate::computers::machine::Snapshot::decode(&snapshot.encode()).unwrap());
            rig.machine = machine;
            rig.machine.turn_on();
            freezes += 1;
        }
    }
    let s = rig.screen();
    assert!(freezes >= 3, "froze only {freezes} times");
    assert!(s.contains("Tunnel complete. Mined 36 items."), "{s}");
    assert!(grid.lock().unwrap().blocks.is_empty(), "{s}");
    assert_eq!(turtle.lock().unwrap().pos, [0, 0, 6]);
}

#[test]
fn a_turtle_knows_where_it_is_and_which_way_it_faces() {
    let (mut rig, turtle, _) = rig(Grid::default(), 3);
    turtle.lock().unwrap().pos = [10, 64, -3];
    rig.file(
        "startup.lua",
        "turtle.refuel(1) print('at', turtle.getPosition()) print('facing', turtle.getFacing()) \
         turtle.turnLeft() turtle.forward() print('at', turtle.getPosition()) print('facing', turtle.getFacing()) print('done')",
    );
    rig.boot();
    let s = rig.wait_for("done", 30);
    assert!(s.contains("at\t10\t64\t-3") || s.contains("at 10 64 -3"), "{s}");
    assert!(s.contains("facing\tsouth") || s.contains("facing south"), "{s}");
    // Left of south is east.
    assert!(s.contains("at\t11\t64\t-3") || s.contains("at 11 64 -3"), "{s}");
    assert!(s.contains("facing\teast") || s.contains("facing east"), "{s}");
}

#[test]
fn a_processor_makes_a_turtle_faster_and_a_failure_does_not_wait() {
    let (mut rig, turtle, _) = rig(Grid::default(), 1);
    {
        let mut t = turtle.lock().unwrap();
        t.fuel = 100;
        t.slots[0] = Some(Stack::new("mainframe:netherite_processor".into(), 2, 16));
        t.slots[1] = Some(Stack::new("minecraft:diamond".into(), 1, 64));
    }
    rig.file(
        "startup.lua",
        r#"
local function took(f) local t = os.clock() f() return os.clock() - t end
print(string.format("usual %.2f", took(function() for _ = 1, 4 do turtle.forward() end end)))
print("before " .. turtle.getSpeed() .. " " .. tostring(turtle.getProcessor()))
print("put in " .. tostring(turtle.equipProcessor()) .. " left " .. turtle.getItemCount(1))
print(string.format("fast %.2f", took(function() for _ = 1, 4 do turtle.forward() end end)))
print("speed " .. turtle.getSpeed() .. " fuel " .. turtle.getFuelLevel() .. " " .. turtle.getProcessor().name)
print(string.format("nothing %.2f", took(function() for _ = 1, 4 do turtle.dig() end end)))
turtle.select(2)
print("bad " .. tostring(turtle.equipProcessor()))
print("done")
"#,
    );
    rig.boot();
    let s = rig.wait_for("done", 30);
    let time = |what: &str| -> f64 { s.split(what).nth(1).and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse().ok()).unwrap() };
    assert!((1.4..=1.8).contains(&time("usual ")), "{s}");
    assert!((0.3..=0.6).contains(&time("fast ")), "{s}");
    assert!(time("nothing ") <= 0.3, "{s}");
    assert!(s.contains("before 1 nil") && s.contains("put in true left 1"), "{s}");
    // A block costs the same whatever its processor.
    assert!(s.contains("speed 4 fuel 92 mainframe:"), "{s}");
    assert!(s.contains("bad false"), "{s}");
}

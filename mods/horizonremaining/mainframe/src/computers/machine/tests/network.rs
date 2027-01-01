// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Several real computers with modems on one network: rednet, host lookup and GPS.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::common::{host, TempDir};
use crate::computers::machine::network::{Hub, ModemKey, Network, Reach, WIRELESS_RANGE};
use crate::computers::machine::{Devices, Host, Machine, MachineConfig, NoWorld, Value};

/// Each computer has a wireless modem on its top, reached from its own thread through the hub, as
/// in the game.
struct ModemDevices {
    hub: Arc<Hub>,
}

impl Devices for ModemDevices {
    fn call(&self, id: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        if device != "peripheral" {
            return None;
        }
        let name = args.first().and_then(Value::as_str);
        Some(match method {
            "getNames" => Ok(vec![Value::list([Value::str("top")])]),
            "getType" if name == Some("top") => Ok(vec![Value::str("modem")]),
            "getMethods" if name == Some("top") => Ok(vec![Value::list(Network::methods())]),
            "call" if name == Some("top") => {
                let m = args.get(1).and_then(Value::as_str).unwrap_or("");
                self.hub.modem_call(&ModemKey { computer: id, side: "top".into() }, m, args.get(2..).unwrap_or_default())
            }
            _ => Err("No peripheral there".into()),
        })
    }
}

struct Cluster {
    host: Host,
    _dirs: Vec<TempDir>,
    machines: Vec<Machine>,
}

impl Cluster {
    /// Computers 0..n at `positions`, each running `programs[i]` as its startup.
    fn new(positions: &[[f64; 3]], programs: &[&str]) -> Self {
        let host = host();
        let hub = Arc::new(Hub::default());
        let devices: Arc<dyn Devices> = Arc::new(ModemDevices { hub: Arc::clone(&hub) });
        let mut dirs = Vec::new();
        let mut machines = Vec::new();
        for (i, (pos, program)) in positions.iter().zip(programs).enumerate() {
            let dir = TempDir::new();
            std::fs::write(dir.path().join("startup.lua"), program).unwrap();
            let id = i as u32;
            hub.with_network(|n| {
                n.attach(ModemKey { computer: id, side: "top".into() }, "overworld", *pos, Reach::Range(WIRELESS_RANGE))
            });
            let mut m = Machine::new(&host, MachineConfig::new(id, dir.path()));
            m.set_devices(Arc::clone(&devices));
            hub.connect(id, m.events());
            m.turn_on();
            machines.push(m);
            dirs.push(dir);
        }
        Cluster { host, _dirs: dirs, machines }
    }

    fn tick(&mut self) {
        self.host.tick();
        for m in &mut self.machines {
            m.tick(&mut NoWorld);
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    fn screen(&self, i: usize) -> String {
        self.machines[i].terminal().text_dump()
    }

    fn wait_for(&mut self, i: usize, text: &str, secs: u64) -> String {
        let start = Instant::now();
        loop {
            let s = self.screen(i);
            if s.contains(text) {
                return s;
            }
            if start.elapsed() > Duration::from_secs(secs) {
                let all: Vec<String> = (0..self.machines.len()).map(|j| format!("--- {j}:\n{}", self.screen(j))).collect();
                panic!("timed out waiting for {text:?} on {i}:\n{}", all.join("\n"));
            }
            self.tick();
        }
    }
}

#[test]
fn rednet_ping_pong_and_lookup() {
    let a = r#"
rednet.open("top")
-- The echoer may still be starting: look until it answers.
local server
for _ = 1, 10 do
  server = rednet.lookup("echo", "echoer")
  if server then break end
end
print("found " .. tostring(server))
rednet.send(server, "ping", "echo")
local from, reply = rednet.receive("echo", 5)
print("reply " .. tostring(reply) .. " from " .. tostring(from))
print("done")
"#;
    let b = r#"
rednet.open("top")
rednet.host("echo", "echoer")
local from, msg = rednet.receive("echo")
rednet.send(from, msg .. "-pong", "echo")
print("echoed " .. msg)
"#;
    let mut c = Cluster::new(&[[0.0, 64.0, 0.0], [20.0, 64.0, 0.0]], &[a, b]);
    let s = c.wait_for(0, "done", 30);
    assert!(s.contains("found 1"), "{s}");
    assert!(s.contains("reply ping-pong from 1"), "{s}");
    c.wait_for(1, "echoed ping", 10);
}

#[test]
fn gps_locates_from_four_hosts() {
    locates(&[[0.0, 64.0, 0.0], [30.0, 64.0, 0.0], [0.0, 64.0, 30.0], [0.0, 90.0, 0.0]], [12.0, 70.0, 7.0]);
}

#[test]
fn gps_locates_from_hosts_that_touch() {
    // Almost in the plane of three of them, and far: the fourth's distance tells the two points apart by little.
    locates(&[[0.0, 64.0, 0.0], [1.0, 64.0, 0.0], [0.0, 64.0, 1.0], [0.0, 65.0, 0.0]], [-40.0, 63.0, 47.0]);
}

#[test]
fn gps_locates_with_more_hosts_than_it_needs() {
    // Five in one plane, and one out of it.
    let hosts = [[0.0, 64.0, 0.0], [9.0, 64.0, 0.0], [0.0, 64.0, 9.0], [9.0, 64.0, 9.0], [5.0, 64.0, 2.0], [0.0, 65.0, 0.0]];
    locates(&hosts, [12.0, 70.0, 7.0]);
}

/// A computer at `at` finds itself by `hosts`.
fn locates(hosts: &[[f64; 3]], at: [f64; 3]) {
    let host_prog: Vec<String> = hosts
        .iter()
        .map(|p| format!("shell.run('gps host {} {} {}')", p[0], p[1], p[2]))
        .collect();
    let locator = r#"
-- The hosts may still be starting: ask until they answer.
local x, y, z
for _ = 1, 10 do
  x, y, z = gps.locate(1)
  if x then break end
end
print("at " .. tostring(x) .. "," .. tostring(y) .. "," .. tostring(z))
print("done")
"#;
    let mut positions = hosts.to_vec();
    positions.push(at);
    let mut programs: Vec<&str> = host_prog.iter().map(String::as_str).collect();
    programs.push(locator);
    let mut c = Cluster::new(&positions, &programs);
    let s = c.wait_for(hosts.len(), "done", 30);
    assert!(s.contains(&format!("at {},{},{}", at[0], at[1], at[2])), "{s}");
}

#[test]
fn a_repeater_carries_rednet_beyond_wireless_range() {
    let sender = r#"
rednet.open("top")
sleep(1)
rednet.send(2, "over the hill", "relay")
print("sent")
"#;
    let repeater = "shell.run('repeat')";
    let receiver = r#"
rednet.open("top")
local from, msg, protocol = rednet.receive("relay", 20)
print("got " .. tostring(msg) .. " from " .. tostring(from) .. " via " .. tostring(protocol))
local again = rednet.receive("relay", 1)
print("duplicates " .. tostring(again))
print("done")
"#;
    // 0 and 2 are 120 blocks apart, out of each other's range; 1 sits between them.
    let mut c = Cluster::new(&[[0.0, 64.0, 0.0], [60.0, 64.0, 0.0], [120.0, 64.0, 0.0]], &[sender, repeater, receiver]);
    let s = c.wait_for(2, "done", 60);
    assert!(s.contains("got over the hill from 0 via relay"), "{s}");
    assert!(s.contains("duplicates nil"), "{s}");
    assert!(c.screen(1).contains("1 message repeated."), "{}", c.screen(1));
}

#[test]
fn modem_and_peripheral_calls_take_no_ticks() {
    // CC answers these at once. Once both computers are ready the test stops ticking: a call that
    // waited for a tick would never finish.
    let sender = r#"
rednet.open("top")
sleep(0.5)
print("ready")
for i = 1, 50 do rednet.send(1, i, "burst") end
for _ = 1, 100 do peripheral.getType("top") end
local m = peripheral.wrap("top")
print("sent " .. tostring(m.isOpen(65535)))
"#;
    let receiver = r#"
rednet.open("top")
print("ready")
local got = 0
while got < 50 do
  local _, n = rednet.receive("burst")
  got = got + 1
end
print("received " .. got)
"#;
    let mut c = Cluster::new(&[[0.0, 64.0, 0.0], [10.0, 64.0, 0.0]], &[sender, receiver]);
    c.wait_for(1, "ready", 30);
    c.wait_for(0, "ready", 30);
    let clocks: Vec<u64> = (0..2).map(|i| c.machines[i].clock_ticks()).collect();
    let start = Instant::now();
    while !(c.screen(0).contains("sent true") && c.screen(1).contains("received 50")) {
        assert!(start.elapsed() < Duration::from_secs(20), "stalled without ticks:\n{}\n---\n{}", c.screen(0), c.screen(1));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(clocks, (0..2).map(|i| c.machines[i].clock_ticks()).collect::<Vec<_>>(), "no ticks ran");
}

// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! WebAssembly programs that run beside the OS, each on a thread of its own with its own screen, events and
//! timers. They share the computer's disks, redstone and peripherals. The OS starts them through the
//! `program` device, shows their screens where it wants and passes them the events they should get.
//!
//! The computer hears of them through two events: `program_screen` when a screen changed and `program_end`.
//! Each comes again every second until the OS asks for the screen or lets the program go.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use wasmtime::Module;

use super::{boot, trap, Guest, Host, MachineConfig, Shared, Status, Terminal, World, STOPPED, TICKS_PER_SECOND};
use crate::computers::abi::Value;

/// The most programs at once: each may use as much memory as the OS.
const MOST: usize = 4;
const LARGEST: [usize; 2] = [200, 100];

pub struct Program {
    id: u32,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Its outcome, once it ended.
    outcome: Arc<Mutex<Option<Result<(), String>>>>,
    /// Its screen as the OS last got it.
    shown: Terminal,
    /// When the computer was last told of a change it hasn't asked about.
    told: Option<u64>,
}

impl Program {
    fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }
    fn ended(&self) -> bool {
        self.outcome.lock().unwrap().is_some()
    }
}

/// `program.<method>` from the OS.
pub fn call(guest: &Guest, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
    if method == "start" {
        return start(guest, args).map(|id| vec![Value::from(id)]);
    }
    let id = args.first().and_then(Value::as_number).ok_or("bad argument #1 (number expected)")? as u32;
    let mut programs = guest.shared.programs.lock().unwrap();
    // One that isn't there any more, as after the computer slept, answers nil.
    let Some(at) = programs.iter().position(|p| p.id == id) else { return Ok(vec![Value::Nil]) };
    let p = &mut programs[at];
    Ok(match method {
        "send" => {
            if args.get(1).and_then(Value::as_str).is_none() {
                return Err("bad argument #2 (string expected)".into());
            }
            p.shared.queue(args[1..].to_vec());
            vec![Value::Bool(true)]
        }
        "resize" => {
            let [width, height] = size(args, 1)?;
            p.shared.term.lock().unwrap().resize(width, height);
            p.shared.queue(vec![Value::str("term_resize")]);
            vec![Value::Bool(true)]
        }
        "screen" => vec![screen(p)],
        "pause" => {
            p.shared.paused.store(args.get(1).is_some_and(Value::truthy), Ordering::SeqCst);
            p.shared.wake.notify_all();
            vec![Value::Bool(true)]
        }
        // How long it ran, in seconds, its waits left out.
        "busy" => vec![Value::from(p.shared.busy.load(Ordering::Relaxed) as f64 / 1e9)],
        "stop" => {
            p.stop();
            programs.remove(at);
            vec![Value::Bool(true)]
        }
        _ => return Err(format!("No such method {method}")),
    })
}

fn size(args: &[Value], at: usize) -> Result<[usize; 2], String> {
    let side = |i: usize| {
        let n = args.get(at + i).and_then(Value::as_number).ok_or(format!("bad argument #{} (number expected)", at + i + 1))?;
        Ok::<_, String>((n.max(1.0) as usize).min(LARGEST[i]))
    };
    Ok([side(0)?, side(1)?])
}

/// start(path, width, height [, screen, cursor x, cursor y]): `screen` is what is on it already, each row its
/// text, text colours and background colours.
fn start(guest: &Guest, args: &[Value]) -> Result<u32, String> {
    let path = args.first().and_then(Value::as_str).ok_or("bad argument #1 (string expected)")?;
    let [width, height] = size(args, 1)?;
    let bytes = guest.fs.read(path)?;
    if !bytes.starts_with(b"\0asm") {
        return Err(format!("{path}: not a WebAssembly program"));
    }
    let computer = &guest.shared;
    let mut programs = computer.programs.lock().unwrap();
    if programs.len() >= MOST {
        programs.retain(|p| !p.ended());
    }
    if programs.len() >= MOST {
        return Err(format!("A computer runs at most {MOST} WebAssembly programs at once"));
    }

    let config = MachineConfig { term_size: (width, height), ..guest.config.clone() };
    let shared = Arc::new(Shared::new(&config, Some(computer)));
    let shown = {
        let mut term = shared.term.lock().unwrap();
        for y in 0..height {
            let row = args.get(3).and_then(|s| index(s, y + 1));
            let part = |i| row.and_then(|r| index(r, i)).and_then(Value::as_bytes);
            if let (Some(text), Some(fg), Some(bg)) = (part(1), part(2), part(3)) {
                term.set_cursor(0, y as i32);
                term.blit(text, fg, bg)?;
            }
        }
        let cursor = |i: usize| args.get(i).and_then(Value::as_number).map_or(0, |n| n as i32 - 1);
        term.set_cursor(cursor(4), cursor(5));
        term.clone()
    };
    // Task IDs go on after a computer slept, so a program's ID never comes back for another.
    let id = {
        let mut n = computer.next_task.lock().unwrap();
        *n += 1;
        *n
    };
    let outcome = Arc::new(Mutex::new(None));
    let thread = {
        let (host, shared, outcome) = (guest.host.clone(), Arc::clone(&shared), Arc::clone(&outcome));
        std::thread::Builder::new()
            .name(format!("mainframe-computer-{}-program-{id}", config.id))
            .spawn(move || {
                *shared.status.lock().unwrap() = Status::Running;
                let result = Module::new(&host.engine, &bytes)
                    .map_err(|e| format!("Not a valid program: {}", e.root_cause()))
                    .and_then(|module| {
                        // Compiling may take longer than a program may go without yielding.
                        shared.last_yield.store(shared.clock.load(Ordering::SeqCst), Ordering::SeqCst);
                        if shared.stop.load(Ordering::SeqCst) {
                            return Err(trap(STOPPED).to_string());
                        }
                        boot(&host, &config, &shared, &module, None)
                    });
                *outcome.lock().unwrap() = Some(result);
            })
            .map_err(|e| e.to_string())?
    };
    programs.push(Program { id, shared, thread: Some(thread), outcome, shown, told: None });
    Ok(id)
}

/// A Lua list's item, from 1.
fn index(list: &Value, i: usize) -> Option<&Value> {
    let Value::Table(pairs) = list else { return None };
    pairs.iter().find(|(k, _)| k.as_number() == Some(i as f64)).map(|(_, v)| v)
}

/// What changed on a program's screen since it was last asked: `{ rows = { { y, text, colours, backgrounds } },
/// x, y, blink, colour, palette = 16 colours if they changed, pictures = it tried to show some }`.
fn screen(p: &mut Program) -> Value {
    let now = p.shared.term.lock().unwrap().clone();
    let hex = |row: &[u8]| Value::String(row.iter().map(|&c| b"0123456789abcdef"[usize::from(c & 15)]).collect());
    let same_size = now.size() == p.shown.size();
    let rows = (0..now.size().1)
        .filter(|&y| {
            !same_size || now.line(y) != p.shown.line(y) || now.line_fg(y) != p.shown.line_fg(y) || now.line_bg(y) != p.shown.line_bg(y)
        })
        .map(|y| Value::list([Value::from(y + 1), Value::String(now.line(y).to_vec()), hex(now.line_fg(y)), hex(now.line_bg(y))]));
    let (x, y) = now.cursor();
    let mut fields = vec![
        (Value::str("rows"), Value::list(rows)),
        (Value::str("x"), Value::from(x + 1)),
        (Value::str("y"), Value::from(y + 1)),
        (Value::str("blink"), Value::Bool(now.blink())),
        (Value::str("colour"), Value::from(1u32 << now.text_colour())),
        (Value::str("pictures"), Value::Bool(p.shared.pictures.load(Ordering::SeqCst))),
    ];
    if now.palette() != p.shown.palette() {
        fields.push((Value::str("palette"), Value::list(now.palette().iter().map(|c| Value::from(*c)))));
    }
    p.shown = now;
    p.told = None;
    Value::Table(fields)
}

/// A game tick for the computer's programs, and the news of them for the computer.
pub fn tick(computer: &Shared, world: &mut dyn World) {
    let running: Vec<Arc<Shared>> = {
        let programs = computer.programs.lock().unwrap();
        programs.iter().filter(|p| !p.ended() && !p.shared.paused.load(Ordering::SeqCst)).map(|p| Arc::clone(&p.shared)).collect()
    };
    // Not while holding the list: a world call may take its time.
    for shared in running {
        shared.tick(world);
    }
    let now = computer.clock.load(Ordering::SeqCst);
    for p in computer.programs.lock().unwrap().iter_mut() {
        let outcome = p.outcome.lock().unwrap().clone();
        let changed = p.shared.term.lock().unwrap().version() != p.shown.version();
        if (outcome.is_none() && !changed) || p.told.is_some_and(|at| now < at + TICKS_PER_SECOND) {
            continue;
        }
        p.told = Some(now);
        computer.queue(match outcome {
            None => vec![Value::str("program_screen"), Value::from(p.id)],
            Some(result) => {
                let error = result.err().map_or(Value::Nil, Value::from);
                vec![Value::str("program_end"), Value::from(p.id), Value::Bool(matches!(error, Value::Nil)), error]
            }
        });
    }
}

/// End every program: the OS that started them is going.
pub fn stop_all(host: &Host, computer: &Shared) {
    let mut programs = std::mem::take(&mut *computer.programs.lock().unwrap());
    programs.iter().for_each(Program::stop);
    // One that never waits stops at the engine's next tick. One still compiling is left to end by itself.
    let start = Instant::now();
    for thread in programs.iter_mut().filter_map(|p| p.thread.take()) {
        while !thread.is_finished() && start.elapsed() < Duration::from_secs(2) {
            host.tick();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

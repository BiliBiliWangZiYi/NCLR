//! Running a script: once for each block, with what it reads and writes.
use super::{Trouble, text};
use crate::noise;
use crate::tuning::script as t;
use crate::world::blocks::Reader;
use crate::world::states::{States, is};
use crate::world::{AIR, P};
use piccolo::{Callback, CallbackReturn, Closure, Context, Executor, Fuel, Lua, StashedClosure, StashedExecutor, StaticError, Table, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A script ready to run, the same for every thread.
#[derive(Clone)]
pub struct Program {
    /// With values for its directives.
    source: Arc<str>,
    marked: Arc<str>,
    pub once: bool,
    /// Texts can double in a few steps: such scripts are watched at every statement.
    texts: bool,
    pub seed: u64,
    pub states: Arc<States>,
}
impl Program {
    pub fn new(source: &str, values: &text::Values, active: u32, seed: u64, states: &Arc<States>) -> Result<Self, Trouble> {
        let (_, once) = text::asks(source, states)?;
        let filled = text::filled(source, values, active, states)?;
        let texts = text::pieces(&filled).iter().any(|p| &filled[p.from..p.to] == "..");
        let marked = text::marked(&filled);
        let p = Self { source: filled.into(), marked: marked.into(), once, texts, seed, states: states.clone() };
        // Mistakes in writing show at once, with their lines.
        Runner::new(&p, false)?;
        Ok(p)
    }
}
type Read = *mut Reader<'static>;
/// What the functions of a script share.
pub(super) struct Shared {
    pub states: Arc<States>,
    /// Only while a script runs: see [`Runner::run`].
    reader: Cell<Read>,
    /// What this run has set; it reads that back.
    written: RefCell<HashMap<P, u32>>,
    set: RefCell<Vec<(P, u32)>>,
    pub random: Cell<u64>,
    pub seed: u64,
    pub line: Cell<usize>,
    pub said: RefCell<Vec<String>>,
    /// Only for custom tools: what they see and do beyond the brush's scripts.
    pub cage: Option<super::kit::Cage>,
}
impl Shared {
    pub fn new(states: &Arc<States>, seed: u64, cage: Option<super::kit::Cage>) -> Rc<Self> {
        Rc::new(Self {
            states: states.clone(),
            reader: Cell::new(std::ptr::null_mut()),
            written: RefCell::default(),
            set: RefCell::default(),
            random: Cell::new(seed),
            seed,
            line: Cell::new(0),
            said: RefCell::default(),
            cage,
        })
    }
    /// Sets a block of this run.
    pub fn put(&self, p: P, state: u32) -> Result<(), String> {
        let state = lasting(&self.states, state);
        let mut most = t::BLOCKS;
        if let Some(c) = &self.cage {
            c.allows(p)?;
            if let Some(sheet) = &mut *c.sheet.borrow_mut() {
                return sheet.put(p, state);
            }
            most = t::BLOCKS_EACH;
        }
        if self.set.borrow().len() >= most {
            return Err(format!("more than {most} blocks set"));
        }
        self.written.borrow_mut().insert(p, state);
        self.set.borrow_mut().push((p, state));
        Ok(())
    }
    /// What the run set, in order.
    pub fn taken(&self) -> Vec<(P, u32)> {
        self.written.borrow_mut().clear();
        self.set.take()
    }
    /// Lends the blocks to the script's functions until `f` is done.
    pub fn lend<T>(&self, blocks: &mut Reader<'_>, f: impl FnOnce() -> T) -> T {
        /// Takes the pointer away however the run ends.
        struct Lent<'a>(&'a Cell<Read>);
        impl Drop for Lent<'_> {
            fn drop(&mut self) {
                self.0.set(std::ptr::null_mut());
            }
        }
        // The lifetime is only forgotten while `lent` lives, and `blocks` lives longer.
        self.reader.set(std::ptr::from_mut(blocks).cast());
        let _lent = Lent(&self.reader);
        f()
    }
    pub fn biome(&self, p: P) -> u16 {
        let r = self.reader.get();
        // SAFETY: as in `get`.
        if r.is_null() { 0 } else { unsafe { (*r).biome(p) } }
    }
    /// A tool mask lets this block change.
    pub fn masked(&self, mask: &dyn crate::api::BlockMask, p: P) -> bool {
        let r = self.reader.get();
        // SAFETY: as in `get`; a mask has the reader for the length of the call.
        r.is_null() || unsafe { mask.test(&mut *r, &self.states, p) }
    }
    pub fn get(&self, p: P) -> u32 {
        if let Some(s) = self.cage.as_ref().and_then(|c| c.sheet.borrow().as_ref()?.get(p)) {
            return s;
        }
        if let Some(s) = self.written.borrow().get(&p) {
            return *s;
        }
        let r = self.reader.get();
        // SAFETY: `run` sets the pointer to a reader it holds for as long as the script runs, and
        // takes it away before it returns; nothing else uses the reader meanwhile.
        if r.is_null() { AIR } else { unsafe { (*r).get(p) } }
    }
    pub fn top(&self, x: i32, z: i32) -> Option<i32> {
        let r = self.reader.get();
        // SAFETY: as in `get`.
        let top = if r.is_null() { None } else { unsafe { (*r).top(x, z) } }?;
        // Plants do not count.
        Some((top - 24..=top).rev().find(|y| self.states.is(self.get([x, *y, z]), is::SOLID | is::FLUID | is::WATERLOGGED)).unwrap_or(top))
    }
    /// 0 to 1.
    pub fn chance(&self) -> f64 {
        let mut z = self.random.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.random.set(z);
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
    }
}
pub struct Runner {
    lua: Lua,
    closure: StashedClosure,
    executor: StashedExecutor,
    shared: Rc<Shared>,
    program: Program,
    marked: bool,
}

pub(super) fn number(v: Value<'_>) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(i as f64),
        Value::Number(n) => Some(n),
        Value::String(s) => s.to_str().ok()?.trim().parse().ok(),
        _ => None,
    }
}
pub(super) fn show(v: Value<'_>) -> String {
    match v {
        // Whole numbers without a point, as older versions of Lua write them.
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", n as i64),
        v => v.to_string(),
    }
}
/// An error for the script's writer.
pub(super) fn wrong<'gc>(ctx: Context<'gc>, text: String) -> piccolo::Error<'gc> {
    Value::String(ctx.intern(text.as_bytes())).into()
}
/// Arguments of one call.
pub(super) struct Args<'gc> {
    pub name: &'static str,
    pub ctx: Context<'gc>,
    pub all: Vec<Value<'gc>>,
}
impl<'gc> Args<'gc> {
    pub fn get(&self, i: usize) -> Value<'gc> {
        self.all.get(i).copied().unwrap_or(Value::Nil)
    }
    pub fn number(&self, i: usize) -> Result<f64, piccolo::Error<'gc>> {
        match number(self.get(i)) {
            Some(n) if n.is_nan() => Err(wrong(self.ctx, format!("{}: argument {} is no real number (0/0)", self.name, i + 1))),
            Some(n) => Ok(n),
            None => Err(wrong(self.ctx, format!("{}: argument {} should be a number, not {}", self.name, i + 1, self.get(i).type_name()))),
        }
    }
    pub fn whole(&self, i: usize) -> Result<i32, piccolo::Error<'gc>> {
        // Far beyond any world, and sums with it still fit.
        Ok(self.number(i)?.floor().clamp(-1e9, 1e9) as i32)
    }
    pub fn at(&self) -> Result<P, piccolo::Error<'gc>> {
        Ok([self.whole(0)?, self.whole(1)?, self.whole(2)?])
    }
    pub fn point(&self) -> Result<[f64; 3], piccolo::Error<'gc>> {
        Ok([self.number(0)?, self.number(1)?, self.number(2)?])
    }
    /// A block; one of a list of blocks by their shares.
    pub fn state(&self, i: usize, of: &Shared) -> Result<u32, piccolo::Error<'gc>> {
        if let Value::Table(list) = self.get(i) {
            return super::kit::pick(list, self.ctx, of.chance()).ok_or_else(|| wrong(self.ctx, format!("{}: argument {} is an empty list of blocks", self.name, i + 1)));
        }
        if let Value::String(s) = self.get(i)
            && let Some(s) = s.to_str().ok().and_then(|s| text::block(&of.states, s))
        {
            return Ok(s);
        }
        let n = self.number(i).map_err(|_| wrong(self.ctx, format!("{}: argument {} should be a block, not {}", self.name, i + 1, self.get(i).type_name())))?;
        if n >= 0.0 && n < of.states.states.len() as f64 { Ok(n as u32) } else { Err(wrong(self.ctx, format!("{}: no block has the number {n}", self.name))) }
    }
    pub fn text(&self, i: usize) -> String {
        match self.get(i) {
            Value::String(s) => s.to_str_lossy().into_owned(),
            v => show(v),
        }
    }
    /// The noise seed: none is the stroke's own, one that is no number is 0.
    pub fn seed(&self, i: usize, own: u64) -> u64 {
        match self.get(i) {
            Value::Nil => own,
            v => number(v).map_or(0, |n| (n.floor() as i64 as u64).wrapping_mul(0x9E37_79B9) ^ 0x51),
        }
    }
}
pub(super) type Answer<'gc> = Result<Value<'gc>, piccolo::Error<'gc>>;
pub(super) fn define<'gc>(ctx: Context<'gc>, to: Table<'gc>, name: &'static str, of: &Rc<Shared>, f: impl for<'a> Fn(&Args<'a>, &Shared) -> Answer<'a> + 'static) {
    let of = of.clone();
    let c = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
        let args = Args { name, ctx, all: if super::kit::PLACES.contains(&name) { super::kit::flat(ctx, stack.drain(..)) } else { stack.drain(..).collect() } };
        let v = f(&args, &of)?;
        stack.replace(ctx, v);
        Ok(CallbackReturn::Return)
    });
    let _ = to.set(ctx, name, c);
}
/// A block state as scripts know it.
pub(super) fn id<'gc>(s: u32) -> Value<'gc> {
    Value::Integer(i64::from(s))
}
pub(super) fn functions<'gc>(ctx: Context<'gc>, of: &Rc<Shared>) {
    let g = ctx.globals();
    // ---- blocks
    define(ctx, g, "getBlockState", of, move |a, s| Ok(id(s.get(a.at()?))));
    define(ctx, g, "getBlock", of, move |a, s| {
        let state = s.get(a.at()?);
        Ok(id(s.states.of(state).map_or(state, |b| b.default)))
    });
    define(ctx, g, "setBlock", of, |a, s| {
        // Scripts leave gaps in their lists of blocks: nothing is set for one.
        if a.all.len() > 3 && a.get(3).is_nil() {
            return Ok(Value::Nil);
        }
        s.put(a.at()?, a.state(3, s)?).map_err(|e| wrong(a.ctx, e))?;
        Ok(Value::Nil)
    });
    define(ctx, g, "isSolid", of, |a, s| Ok(Value::Boolean(s.states.is(a.state(0, s)?, is::SOLID))));
    define(ctx, g, "isBlockTagged", of, |a, s| {
        let (block, tag) = (s.states.states.get(a.state(0, s)? as usize).map(|b| b.block), a.text(1));
        let tag = tag.trim_start_matches('#');
        let tag = s.states.tags.get(tag).or_else(|| s.states.tags.get(&format!("minecraft:{tag}")));
        Ok(Value::Boolean(tag.is_some_and(|t| block.is_some_and(|b| t.contains(&b)))))
    });
    define(ctx, g, "getHighestBlockYAt", of, |a, s| Ok(s.top(a.whole(0)?, a.whole(1)?).map_or(Value::Integer(-64), |y| Value::Integer(i64::from(y)))));
    define(ctx, g, "withBlockProperty", of, move |a, s| {
        let mut state = a.state(0, s)?;
        for i in 1..a.all.len() {
            let text = a.text(i);
            let Some((k, v)) = text.split_once('=') else { return Err(wrong(a.ctx, format!("withBlockProperty: {text} should be name=value"))) };
            // `age=3.0` is `age=3`. A value the block does not have changes nothing.
            let v = v.trim();
            state = s.states.with(state, k.trim(), v.strip_suffix(".0").unwrap_or(v)).unwrap_or(state);
        }
        Ok(id(state))
    });
    define(ctx, g, "getBlockProperty", of, |a, s| {
        let state = a.state(0, s)?;
        Ok(s.states.get(state, a.text(1).trim()).map_or(Value::Nil, |v| Value::String(a.ctx.intern(v.as_bytes()))))
    });
    define(ctx, g, "getFluidBlockStateOrAir", of, move |a, s| {
        let state = a.state(0, s)?;
        let water = || s.states.block("water").map_or(AIR, |b| b.default);
        Ok(id(if s.states.is(state, is::FLUID) { state } else if s.states.is(state, is::WATERLOGGED) { water() } else { AIR }))
    });
    define(ctx, g, "getBlockRGB", of, |a, s| Ok(rgb(&s.states, a.state(0, s)?).map_or(Value::Nil, |c| Value::Integer(i64::from(c)))));
    define(ctx, g, "findClosestBlockToRGB", of, move |a, s| {
        let flags = if a.all.len() > 1 { a.whole(1)? as u32 } else { 0 };
        let index = if a.all.len() > 2 { a.whole(2)?.max(0) as usize } else { 0 };
        Ok(closest(&s.states, a.whole(0)? as u32, flags, index).map_or(Value::Nil, id))
    });
    // ---- noise and chance
    define(ctx, g, "getSimplexNoise", of, |a, s| Ok(Value::Number(f64::from(noise::simplex(a.point()?, a.seed(3, s.seed))))));
    for name in ["getVoroniEdgeNoise", "getVoronoiEdgeNoise"] {
        define(ctx, g, name, of, |a, s| Ok(Value::Number(f64::from(noise::edge(a.point()?, a.seed(3, s.seed), 1.0)))));
    }
    if let Value::Table(math) = g.get(ctx, "math") {
        define(ctx, math, "random", of, |a, s| {
            let c = s.chance();
            // Three numbers: scripts write random(x,y,z) for a chance of 0 to 1.
            let (from, to) = match a.all.len() {
                1 => (1, i64::from(a.whole(0)?)),
                2 => (i64::from(a.whole(0)?), i64::from(a.whole(1)?)),
                _ => return Ok(Value::Number(c)),
            };
            if from > to {
                return Err(wrong(a.ctx, format!("math.random: nothing between {from} and {to}")));
            }
            Ok(Value::Integer(from + ((to - from + 1) as f64 * c) as i64))
        });
        define(ctx, math, "randomseed", of, |a, s| {
            s.random.set(a.number(0).map_or(0, |n| n.to_bits()));
            Ok(Value::Nil)
        });
        define(ctx, math, "pow", of, |a, _| Ok(Value::Number(a.number(0)?.powf(a.number(1)?))));
        define(ctx, math, "atan2", of, |a, _| Ok(Value::Number(a.number(0)?.atan2(a.number(1)?))));
    }
    // ---- what the interpreter lacks
    define(ctx, g, "print", of, |a, s| {
        let line: Vec<String> = (0..a.all.len()).map(|i| a.text(i)).collect();
        let mut said = s.said.borrow_mut();
        if said.len() < t::LINES {
            said.push(line.join("  ").chars().take(500).collect());
        }
        Ok(Value::Nil)
    });
    define(ctx, g, "tonumber", of, |a, _| {
        Ok(match a.get(0) {
            Value::String(_) if a.all.len() > 1 => u32::try_from(a.whole(1)?).ok().filter(|b| (2..=36).contains(b)).and_then(|b| i64::from_str_radix(a.text(0).trim(), b).ok()).map_or(Value::Nil, Value::Integer),
            v @ Value::String(_) => a.text(0).trim().parse::<i64>().map(Value::Integer).ok().or(number(v).map(Value::Number)).unwrap_or(Value::Nil),
            v => number(v).map_or(Value::Nil, |_| v),
        })
    });
    if let Value::Table(table) = g.get(ctx, "table") {
        define(ctx, table, "insert", of, |a, _| {
            let Value::Table(t) = a.get(0) else { return Err(wrong(a.ctx, "table.insert: no table".into())) };
            let n = t.length();
            let set = |i: i64, v| t.set_value(&a.ctx, Value::Integer(i), v).map(drop).map_err(|e| wrong(a.ctx, format!("table.insert: {e}")));
            if a.all.len() < 3 {
                set(n + 1, a.get(1))?;
            } else {
                let at = i64::from(a.whole(1)?).clamp(1, n + 1);
                for i in (at..=n).rev() {
                    set(i + 1, t.get_value(Value::Integer(i)))?;
                }
                set(at, a.get(2))?;
            }
            Ok(Value::Nil)
        });
        define(ctx, table, "remove", of, |a, _| {
            let Value::Table(t) = a.get(0) else { return Err(wrong(a.ctx, "table.remove: no table".into())) };
            let n = t.length();
            let at = if a.all.len() > 1 { i64::from(a.whole(1)?) } else { n };
            if at < 1 || at > n {
                return Ok(Value::Nil);
            }
            let out = t.get_value(Value::Integer(at));
            for i in at..=n {
                let next = if i < n { t.get_value(Value::Integer(i + 1)) } else { Value::Nil };
                let _ = t.set_value(&a.ctx, Value::Integer(i), next);
            }
            Ok(out)
        });
        define(ctx, table, "concat", of, |a, _| {
            let Value::Table(t) = a.get(0) else { return Err(wrong(a.ctx, "table.concat: no table".into())) };
            let (between, mut out) = (if a.all.len() > 1 { a.text(1) } else { String::new() }, String::new());
            for i in 1..=t.length() {
                if i > 1 {
                    out.push_str(&between);
                }
                match t.get_value(Value::Integer(i)) {
                    Value::String(s) => out.push_str(&s.to_str_lossy()),
                    v => out.push_str(&show(v)),
                }
                if out.len() > t::TEXT {
                    return Err(wrong(a.ctx, "table.concat: the text gets too long".into()));
                }
            }
            Ok(Value::String(a.ctx.intern(out.as_bytes())))
        });
        let _ = g.set(ctx, "unpack", table.get(ctx, "unpack"));
    }
    if let Value::Table(string) = g.get(ctx, "string") {
        define(ctx, string, "rep", of, |a, _| {
            let (text, n) = (a.text(0), a.whole(1)?.max(0) as usize);
            if text.len().saturating_mul(n) > t::TEXT {
                return Err(wrong(a.ctx, "string.rep: the text gets too long".into()));
            }
            Ok(Value::String(a.ctx.intern(text.repeat(n).as_bytes())))
        });
        define(ctx, string, "format", of, |a, _| Ok(Value::String(a.ctx.intern(format(a)?.as_bytes()))));
        // Only plain text, no patterns.
        define(ctx, string, "find", of, |a, _| Ok(a.text(0).find(&a.text(1)).map_or(Value::Nil, |i| Value::Integer(i as i64 + 1))));
        define(ctx, string, "byte", of, |a, _| {
            let at = if a.all.len() > 1 { a.whole(1)? } else { 1 };
            Ok(a.text(0).as_bytes().get((at - 1).max(0) as usize).map_or(Value::Nil, |b| Value::Integer(i64::from(*b))))
        });
    }
    // ---- blocks.<name>
    let (blocks, names) = (Table::new(&ctx), Table::new(&ctx));
    let (states, strict) = (of.states.clone(), of.cage.is_some());
    let _ = names.set(
        ctx,
        "__index",
        Callback::from_fn(&ctx, move |ctx, _, mut stack| {
            let (blocks, name): (Value<'_>, Value<'_>) = stack.consume(ctx)?;
            let found = if let Value::String(s) = name { s.to_str().ok().and_then(|s| text::block(&states, s)) } else { None };
            // Old scripts ask for blocks that may not be there; a custom tool should hear about it.
            if strict && found.is_none() {
                return Err(wrong(ctx, format!("there is no block {}", show(name))));
            }
            let v = found.map_or(Value::Nil, |s| Value::Integer(i64::from(s)));
            if let (Value::Table(b), Some(_)) = (blocks, found) {
                // Not asked again.
                let _ = b.set(ctx, name, v);
            }
            stack.replace(ctx, v);
            Ok(CallbackReturn::Return)
        }),
    );
    blocks.set_metatable(&ctx, Some(names));
    let _ = g.set(ctx, "blocks", blocks);
    // ---- where it is
    let of = of.clone();
    let _ = g.set(
        ctx,
        "__at",
        Callback::from_fn(&ctx, move |ctx, _, mut stack| {
            of.line.set(number(stack.consume::<Value<'_>>(ctx)?).unwrap_or(0.0) as usize);
            if ctx.metrics().total_gc_allocation() + ctx.metrics().total_external_allocation() > t::MEMORY {
                return Err(wrong(ctx, "it uses too much memory".into()));
            }
            Ok(CallbackReturn::Return)
        }),
    );
    // Only what a script needs is left.
    for name in ["collectgarbage", "load", "loadstring", "dofile", "loadfile", "require", "io", "os", "debug", "package"] {
        let _ = g.set(ctx, name, Value::Nil);
    }
}
/// Leaves set by a script do not wither.
pub(super) fn lasting(states: &States, s: u32) -> u32 {
    if states.get(s, "persistent") == Some("false") { states.with(s, "persistent", "true").unwrap_or(s) } else { s }
}
fn format<'gc>(a: &Args<'gc>) -> Result<String, piccolo::Error<'gc>> {
    let pattern = a.text(0);
    let (mut out, mut c, mut arg) = (String::new(), pattern.chars().peekable(), 0);
    while let Some(p) = c.next() {
        if p != '%' {
            out.push(p);
            continue;
        }
        let mut spec = String::new();
        while let Some(n) = c.next_if(|n| "-+ #0123456789.".contains(*n)) {
            spec.push(n);
        }
        let (wide, exact) = spec.split_once('.').map_or((spec.as_str(), None), |(w, e)| (w, Some(e.parse::<usize>().unwrap_or(0).min(60))));
        let zero = wide.starts_with('0');
        let left = wide.starts_with('-');
        let width = wide.trim_start_matches(['-', '+', ' ', '#', '0']).parse::<usize>().unwrap_or(0).min(200);
        let kind = c.next().unwrap_or('%');
        if kind == '%' {
            out.push('%');
            continue;
        }
        arg += 1;
        let text = match kind {
            'd' | 'i' => format!("{}", a.number(arg)?.floor() as i64),
            'x' => format!("{:x}", a.number(arg)? as i64),
            'X' => format!("{:X}", a.number(arg)? as i64),
            'f' | 'F' | 'e' => format!("{:.*}", exact.unwrap_or(6), a.number(arg)?),
            'g' => show(Value::Number(a.number(arg)?)),
            's' => a.text(arg).chars().take(exact.unwrap_or(usize::MAX)).collect(),
            k => return Err(wrong(a.ctx, format!("string.format: %{k} is not known"))),
        };
        out.push_str(&if left { format!("{text:<width$}") } else if zero { format!("{text:0>width$}") } else { format!("{text:>width$}") });
        if out.len() > t::TEXT {
            return Err(wrong(a.ctx, "string.format: the text gets too long".into()));
        }
    }
    Ok(out)
}
impl Runner {
    pub fn new(program: &Program, marked: bool) -> Result<Self, Trouble> {
        let marked = marked || program.texts;
        let shared = Shared::new(&program.states, program.seed, None);
        let mut lua = Lua::core();
        lua.enter(|ctx| functions(ctx, &shared));
        let source = if marked { &program.marked } else { &program.source };
        let made = lua.try_enter(|ctx| {
            let c = Closure::load(ctx, Some("script"), source.as_bytes())?;
            Ok((ctx.stash(c), ctx.stash(Executor::new(ctx))))
        });
        let (closure, executor) = made.map_err(|e| trouble(&e, None))?;
        Ok(Self { lua, closure, executor, shared, program: program.clone(), marked })
    }
    /// The script for the block `p`: what it sets, in order, and its answer.
    fn one(&mut self, blocks: &mut Reader<'_>, p: P, limit: Duration) -> Result<(Vec<(P, u32)>, Answered), Trouble> {
        let shared = self.shared.clone();
        shared.taken();
        shared.random.set(seed_at(self.program.seed, p));
        shared.lend(blocks, || {
            let start = self.lua.try_enter(|ctx| {
                for (name, v) in ["x", "y", "z"].into_iter().zip(p) {
                    let _ = ctx.set_global(name, i64::from(v));
                }
                ctx.fetch(&self.executor).restart(ctx, ctx.fetch(&self.closure).into(), ());
                Ok(())
            });
            start.map_err(|e| trouble(&e, None))?;
            let answer = watch(&mut self.lua, &self.executor, &shared, self.marked, limit)?;
            Ok((shared.taken(), answer))
        })
    }
    /// As [`Runner::one`]; a mistake comes back with its line.
    pub fn run(&mut self, blocks: &mut Reader<'_>, p: P, limit: Duration) -> Result<(Vec<(P, u32)>, Answered), Trouble> {
        let r = self.one(blocks, p, limit);
        if self.marked || r.as_ref().err().is_none_or(|e| e.line.is_some()) {
            return r;
        }
        // The same block once more, noting where it is.
        let again = Runner::new(&self.program, true).and_then(|mut m| m.one(blocks, p, limit.min(Duration::from_secs(1))));
        match again {
            Err(e) => Err(e),
            Ok(_) => r,
        }
    }
    /// What `print` said since the last call.
    pub fn said(&mut self) -> Vec<String> {
        self.shared.said.take()
    }
}
/// Chance is the same for a block however the stroke came to it.
pub(super) fn seed_at(seed: u64, p: P) -> u64 {
    seed ^ p.iter().fold(0u64, |h, v| (h ^ *v as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23))
}
/// Lets a script that was started run to its end, but not past its limits.
pub(super) fn watch(lua: &mut Lua, executor: &StashedExecutor, shared: &Shared, marked: bool, limit: Duration) -> Result<Answered, Trouble> {
    let began = Instant::now();
    let line = || marked.then(|| shared.line.get()).filter(|l| *l > 0);
    if let Some(c) = &shared.cage {
        c.until.set(began + limit);
    }
    loop {
        let (done, much) = lua.enter(|ctx| {
            let done = ctx.fetch(executor).step(ctx, &mut Fuel::with(t::SLICE));
            (done, ctx.metrics().total_gc_allocation() + ctx.metrics().total_external_allocation() > t::MEMORY)
        });
        // Asked even when it is done: a script may catch the error it was stopped with.
        let stopped = shared.cage.as_ref().is_some_and(super::kit::Cage::stopped);
        let why = if stopped {
            "it was stopped"
        } else if done {
            break;
        } else if much {
            "it uses too much memory"
        } else if began.elapsed() > limit {
            "it runs too long and was stopped"
        } else {
            continue;
        };
        // What it was doing cannot go on.
        return Err(Trouble::new(line(), why));
    }
    let mut answer = Answered::Nothing;
    lua.try_enter(|ctx| {
        let v = ctx.fetch(executor).take_result::<Value<'_>>(ctx)??;
        answer = match v {
            Value::Nil => Answered::Nothing,
            Value::Boolean(b) => Answered::Truth(b),
            Value::Table(list) => match super::kit::pick(list, ctx, shared.chance()) {
                Some(s) => Answered::State(lasting(&shared.states, s)),
                None => return Err(wrong(ctx, "the script gave back a table that is no list of blocks".into())),
            },
            v => match number(v).filter(|n| *n >= 0.0 && *n < shared.states.states.len() as f64) {
                Some(n) => Answered::State(lasting(&shared.states, n as u32)),
                None => return Err(wrong(ctx, format!("the script gave back {}, which is no block", show(v)))),
            },
        };
        Ok(())
    })
    .map_err(|e| trouble(&e, line()))?;
    Ok(answer)
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answered {
    Nothing,
    State(u32),
    Truth(bool),
}
pub(super) fn trouble(e: &StaticError, line: Option<usize>) -> Trouble {
    let text = e.to_string();
    let mut text = text.trim_start_matches("lua error: ").trim_start_matches("runtime error: ").to_owned();
    if text == "nil" || ["<table ", "<function ", "<thread "].iter().any(|t| text.starts_with(t)) {
        text = "error() was called without a text".into();
    }
    let mut line = line.filter(|l| *l > 0);
    // "... at line 3: ..." of the compiler.
    if let Some((_, rest)) = text.split_once("line ")
        && let Some(n) = rest.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<usize>().ok())
        && line.is_none()
    {
        line = Some(n);
        if let Some((_, what)) = rest.split_once(": ") {
            text = readable(what);
        }
    }
    Trouble::new(line, text)
}
/// The compiler's `found "Name(\"y\")", expected "RightParen"` as the player wrote it.
fn readable(text: &str) -> String {
    const SIGNS: &[(&str, &str)] = &[
        ("LeftParen", "("), ("RightParen", ")"), ("LeftBracket", "["), ("RightBracket", "]"), ("LeftBrace", "{"), ("RightBrace", "}"),
        ("Assign", "="), ("Equal", "=="), ("NotEqual", "~="), ("LessThan", "<"), ("LessEqual", "<="), ("GreaterThan", ">"), ("GreaterEqual", ">="),
        ("Comma", ","), ("SemiColon", ";"), ("Colon", ":"), ("DoubleColon", "::"), ("Dot", "."), ("Dots", "..."), ("Concat", ".."),
        ("Add", "+"), ("Minus", "-"), ("Mul", "*"), ("Div", "/"), ("IDiv", "//"), ("Mod", "%"), ("Pow", "^"), ("Len", "#"),
    ];
    let sign = |quoted: &str| {
        let word = quoted.trim_matches('"').replace("\\\"", "\"");
        if let Some((_, s)) = SIGNS.iter().find(|s| s.0 == word) {
            return format!("'{s}'");
        }
        match word.split_once('(') {
            Some(("Name" | "Integer" | "Float", v)) => format!("'{}'", v.trim_end_matches(')').trim_matches('"')),
            Some(("String", v)) => v.trim_end_matches(')').to_owned(),
            _ if !word.contains(' ') => word.to_lowercase(),
            _ => word,
        }
    };
    if let Some((found, expected)) = text.strip_prefix("found ").and_then(|t| t.rsplit_once(", expected ")) {
        return format!("{} is expected here, not {}", sign(expected), sign(found));
    }
    match text.strip_prefix("unexpected end of token stream") {
        Some(rest) => match rest.strip_prefix(", expected ") {
            Some(e) => format!("the file ends before {}", sign(e)),
            None => "the file ends too soon; is an \"end\" missing?".into(),
        },
        None => text.to_owned(),
    }
}

// ---- colours ----

static COLORS: std::sync::RwLock<Vec<Option<u32>>> = std::sync::RwLock::new(Vec::new());
/// The mean colour of every state, from the editor, which can ask the game.
pub fn colors(all: Vec<Option<u32>>) {
    *COLORS.write().unwrap_or_else(|e| e.into_inner()) = all;
}
pub fn has_colors() -> bool {
    !COLORS.read().unwrap_or_else(|e| e.into_inner()).is_empty()
}
fn rgb(_: &States, s: u32) -> Option<u32> {
    COLORS.read().unwrap_or_else(|e| e.into_inner()).get(s as usize).copied().flatten()
}
/// The `index`-th best block for a colour. Flags as documented: 1 solid, 2 opaque, 4 full cube,
/// 8 all sides alike, 16 no ores, 32 no glazed terracotta, 64 no block entities.
fn closest(states: &States, want: u32, flags: u32, index: usize) -> Option<u32> {
    let colors = COLORS.read().unwrap_or_else(|e| e.into_inner());
    let part = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as i32);
    let w = part(want);
    let mut all: Vec<(i32, u32)> = states
        .blocks
        .iter()
        .filter(|b| b.item)
        .filter_map(|b| {
            let (s, id) = (b.default, b.id.as_str());
            let not = |f: u32, no: bool| flags & f != 0 && no;
            let turns = ["axis", "facing"].iter().any(|k| states.get(s, k).is_some());
            if not(1, !states.is(s, is::SOLID)) || not(2, !states.is(s, is::OPAQUE)) || not(4, !states.is(s, is::FULL)) || not(8, turns || id.ends_with("grass_block")) || not(16, id.ends_with("_ore")) || not(32, id.ends_with("glazed_terracotta")) || not(64, states.is(s, is::DATA)) {
                return None;
            }
            let c = part(colors.get(s as usize).copied().flatten()?);
            // Weighted as the eye sees it.
            let mean = (c[0] + w[0]) / 2;
            let d = [0, 1, 2].map(|i| (c[i] - w[i]) * (c[i] - w[i]));
            Some((((512 + mean) * d[0] >> 8) + 4 * d[1] + ((767 - mean) * d[2] >> 8), s))
        })
        .collect();
    all.sort_unstable();
    all.get(index).map(|c| c.1)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::script::text::Values;
    use crate::world::blocks::Blocks;
    use crate::world::states::{Block, State, sample};
    use crate::world::{S, block_at};

    /// Stone below 0.
    struct Flat;
    impl Blocks for Flat {
        fn get(&self, p: P) -> u32 {
            u32::from(p[1] < 0)
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = self.get(block_at(s, i)));
            s[1].abs() < 8
        }
    }
    fn run(source: &str, p: P) -> Result<(Vec<(P, u32)>, Answered), Trouble> {
        let states = Arc::new(sample());
        let program = Program::new(source, &Values::new(), 1, 7, &states)?;
        Runner::new(&program, false)?.run(&mut Reader::new(&Flat), p, Duration::from_millis(300))
    }
    #[test]
    fn scripts_read_and_write() {
        assert_eq!(run("if getBlock(x,y-1,z)==blocks.stone and getBlock(x,y,z)==blocks.air then return blocks.oak_stairs end", [3, 0, 4]).unwrap().1, Answered::State(3));
        assert_eq!(run("return getHighestBlockYAt(x,z)==-1 and isSolid(blocks.stone) and not isSolid(blocks.air)", [3, 0, 4]).unwrap().1, Answered::Truth(true));
        assert_eq!(run("return getBlockState(x,y,z)", [0, 5, 0]).unwrap().1, Answered::State(0));
        let (set, a) = run("setBlock(x,y+1,z,blocks.stone) if getBlock(x,y+1,z)==blocks.stone then setBlock(x,y+2.0,z,withBlockProperty(blocks.oak_stairs,'half=top','facing=south')) end", [1, 1, 1]).unwrap();
        assert_eq!((set, a), (vec![([1, 2, 1], 1), ([1, 3, 1], 4)], Answered::Nothing));
        // Whole numbers from sums with fractions still name a property.
        assert_eq!(run("local t={} table.insert(t,2) table.insert(t,1,1) return t[1]==1 and #t==2 and table.concat(t,',')=='1,2' and string.format('%d %.2f %5s',3.7,1.5,'a')=='3 1.50     a'", [0; 3]).unwrap().1, Answered::Truth(true));
        assert_eq!(run("local v=math.random(x,y,z) local n=math.random(2,4.9) return v>=0 and v<1 and n>=2 and n<=4 and getBlockProperty(blocks.oak_stairs,'half')=='bottom'", [900, 3, 4]).unwrap().1, Answered::Truth(true));
        assert_eq!(run("return blocks.no_such_thing==nil and io==nil and os==nil and require==nil and load==nil and dofile==nil", [0; 3]).unwrap().1, Answered::Truth(true));
    }
    #[test]
    fn mistakes_have_their_line() {
        let line = |s: &str| {
            let e = run(s, [0; 3]).unwrap_err();
            (e.line, e.text)
        };
        assert_eq!(line("local a = 1\nlocal b = (2\nlocal c").0.is_some(), true);
        assert_eq!(line("local a\n\nlocal b = a.x\nreturn b").0, Some(3));
        assert_eq!(line("local a = 1\nfoo(a)").0, Some(2));
        assert_eq!(line("local a = 1\nsetBlock(1,2)").0, Some(2));
        assert_eq!(line("\nreturn 'x'").0, Some(2));
        assert!(line("$int(A,$").1.contains("not understood"));
    }
    #[test]
    fn bad_scripts_are_stopped() {
        let began = Instant::now();
        assert!(run("while true do end", [0; 3]).unwrap_err().text.contains("too long"));
        assert!(run("local s='x' while true do s=s..s end", [0; 3]).unwrap_err().text.contains("memory"));
        assert!(run("local t={} while true do t[#t+1]={1,2,3} end", [0; 3]).is_err());
        assert!(run("function f() return 1+f() end f()", [0; 3]).is_err());
        assert!(run("while true do pcall(function() error('x') end) end", [0; 3]).is_err());
        assert!(run("return string.rep('x',1e9)", [0; 3]).is_err());
        assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
    }

    /// The states of the real game, from exported data.
    pub fn real(folder: &str) -> States {
        let json = |f: &str| serde_json::from_slice::<serde_json::Value>(&std::fs::read(format!("{folder}/{f}")).unwrap()).unwrap();
        let facts = json("facts.json");
        let soft = ["air", "water", "lava", "grass", "fern", "flower", "kelp", "vine", "vines_plant", "roots", "fungus", "sprouts", "dandelion", "poppy", "orchid", "allium", "tulip", "daisy", "bluet", "bush", "petals", "seagrass", "pickle", "lily_pad", "carrots", "wheat", "potatoes", "beetroots", "stem", "lichen", "cornflower", "lily_of_the_valley", "rose", "lilac", "peony", "torchflower", "sapling", "mushroom", "wart", "sugar_cane", "eyeblossom", "snow", "carpet"];
        let mut names: Vec<String> = Vec::new();
        let mut states = Vec::new();
        for s in facts["states"].as_array().unwrap() {
            let name = s[0].as_str().unwrap();
            if names.last().is_none_or(|n| n != name) {
                names.push(name.into());
            }
            let id = name.trim_start_matches("minecraft:");
            let solid = !soft.iter().any(|t| id == *t || id.ends_with(&format!("_{t}")));
            let bits = if s[1] == true { is::AIR } else if ["water", "lava"].contains(&id) { is::FLUID } else if solid { is::SOLID | is::FULL } else { 0 };
            let wet = s[3].as_str().unwrap().contains("waterlogged=true") || ["kelp", "kelp_plant", "seagrass", "tall_seagrass"].contains(&id);
            let properties = s[3].as_str().unwrap().split_once("[").map(|p| p.1.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()).unwrap_or_default();
            states.push(State { block: names.len() as u32 - 1, properties, is: bits | if wet { is::WATERLOGGED } else { 0 } });
        }
        let blocks = names.iter().map(|n| Block { id: n.clone(), name: n.clone(), default: facts["defaults"][n].as_u64().unwrap() as u32, states: vec![], item: true }).collect();
        let raw = json("block-tags.json");
        let tags: HashMap<String, Vec<String>> = raw.as_object().unwrap().iter().map(|(k, v)| (k.clone(), serde_json::from_str::<serde_json::Value>(v.as_str().unwrap()).unwrap()["values"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())).collect();
        States::new(states, blocks).with_tags(tags.iter().map(|(k, v)| (k, v.iter())))
    }
    /// Hills with trees, a pool, a cliff, a cave roof.
    pub struct Land(pub HashMap<&'static str, u32>);
    impl Blocks for Land {
        fn get(&self, [x, y, z]: P) -> u32 {
            let b = |n| self.0[n];
            let top = 66 + ((f64::from(x) / 9.0).sin() * 4.0 + (f64::from(z) / 7.0).cos() * 4.0) as i32;
            if (y == 90 || y == 91) && x < 12 {
                return b("stone");
            }
            if y > top {
                if y <= 64 {
                    return b("water");
                }
                if x.rem_euclid(9) == 4 && z.rem_euclid(9) == 4 && y < top + 6 {
                    return b("oak_log");
                }
                if x.rem_euclid(9).abs_diff(4) < 3 && z.rem_euclid(9).abs_diff(4) < 3 && (top + 4..top + 8).contains(&y) {
                    return b("oak_leaves");
                }
                return if y == top + 1 && (x * 7 + z * 3) % 5 == 0 { b("short_grass") } else { 0 };
            }
            if y == top && y > 64 {
                b(if x > 28 { "farmland" } else { "grass_block" })
            } else if y > top - 3 {
                b(if y <= 64 { "sand" } else { "dirt" })
            } else {
                b("stone")
            }
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = self.get(block_at(s, i)));
            (0..8).contains(&s[1])
        }
    }
    /// `SCRIPTS=folder with .lua files RESOURCES=exported data test/check.sh own_scripts -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn own_scripts() {
        let states = Arc::new(real(&std::env::var("RESOURCES").unwrap()));
        let land = Land(["stone", "water", "oak_log", "oak_leaves", "short_grass", "grass_block", "sand", "dirt", "farmland"].map(|n| (n, states.block(n).unwrap().default)).into());
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("SCRIPTS").unwrap()).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        let mut good = 0;
        for f in &files {
            let source = std::fs::read_to_string(f).unwrap();
            let name = f.file_stem().unwrap().to_string_lossy().into_owned();
            let program = match Program::new(&source, &Values::new(), 1, 7, &states) {
                Ok(p) => p,
                Err(e) => { println!("{name}: {e}"); continue }
            };
            let (mut runner, mut reader) = (Runner::new(&program, false).unwrap(), Reader::new(&land));
            let mut all = Vec::new();
            for y in 58..92 { for z in 0..24 { for x in 8..32 { all.push([x, y, z]); } } }
            if program.once { all = vec![[10, land_top(&land, 10, 10), 10]]; }
            let (began, mut kinds) = (Instant::now(), std::collections::BTreeMap::<String, u32>::new());
            let mut wrong = None;
            for p in &all {
                match runner.run(&mut reader, *p, Duration::from_secs(20)) {
                    Ok((set, a)) => {
                        let own = if let Answered::State(s) = a { Some((*p, s)) } else { None };
                        for (q, s) in set.into_iter().chain(own).filter(|(q, s)| land.get(*q) != *s) {
                            let _ = q;
                            *kinds.entry(states.of(s).unwrap().id.trim_start_matches("minecraft:").into()).or_default() += 1;
                        }
                    }
                    Err(e) => { wrong = Some(e); break }
                }
            }
            good += u32::from(wrong.is_none());
            println!("{name}: {} us/block {:?} {}", began.elapsed().as_micros() as usize / all.len(), kinds.iter().map(|(k, v)| format!("{k} {v}")).take(9).collect::<Vec<_>>(), wrong.map_or(String::new(), |e| format!("ERROR {e}")));
        }
        println!("{good} of {}", files.len());
    }
    fn land_top(l: &Land, x: i32, z: i32) -> i32 {
        (0..90).rev().find(|y| l.get([x, *y, z]) != 0).unwrap()
    }
}

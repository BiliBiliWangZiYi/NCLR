//! What custom tools can do beyond the functions of the script brush (`lua.rs`), and the cage
//! they run in. Each function is explained in `docs/CUSTOM-TOOLS.md`.
use super::lua::{Answer, Args, Shared, define, id, number, wrong};
use crate::api::BlockMask;
use crate::noise;
use crate::tuning::script as t;
use crate::world::edit::Builder;
use crate::world::mask::Selection;
use crate::world::states::is;
use crate::world::{AIR, Bounds, P, S, section_of};
use piccolo::{Context, Table, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// What a run works with; shared by its threads.
#[derive(Clone)]
pub struct Work {
    pub seed: u64,
    pub active: u32,
    pub selection: Option<Arc<Selection>>,
    pub mask: Option<Arc<dyn BlockMask>>,
    pub biomes: Arc<Vec<String>>,
    /// Where blocks may be set; None while the file is only read.
    pub area: Option<Bounds>,
    /// Set by "Stop".
    pub stop: Arc<AtomicBool>,
}
impl Work {
    /// For reading a file: nothing can be set.
    pub fn idle() -> Self {
        Self { seed: 1, active: AIR, selection: None, mask: None, biomes: Arc::default(), area: None, stop: Arc::default() }
    }
}
/// The blocks of a whole run, with a bound on what they take in memory.
#[derive(Default)]
pub struct Sheet {
    pub blocks: Builder,
    sections: HashSet<S>,
}
impl Sheet {
    pub fn put(&mut self, p: P, state: u32) -> Result<(), String> {
        if self.sections.insert(section_of(p)) && self.sections.len() > t::SECTIONS {
            return Err("it sets blocks in too many places".into());
        }
        self.blocks.set(p, state);
        Ok(())
    }
    pub fn get(&self, p: P) -> Option<u32> {
        self.blocks.get(p)
    }
}
pub struct Cage {
    pub work: Work,
    /// None: blocks are handed over after each call (`paint`).
    pub sheet: RefCell<Option<Sheet>>,
    /// When the run has to be over.
    pub until: Cell<Instant>,
}
impl Cage {
    pub fn new(work: Work, whole: bool) -> Self {
        Self { work, sheet: RefCell::new(whole.then(Sheet::default)), until: Cell::new(Instant::now()) }
    }
    pub fn stopped(&self) -> bool {
        self.work.stop.load(Ordering::Relaxed)
    }
    pub fn allows(&self, p: P) -> Result<(), String> {
        match &self.work.area {
            None => Err("blocks can only be set while the tool runs".into()),
            Some(a) if !a.contains(p) => Err(format!("{} {} {} is too far away: raise `reach` in tool {{ }}, at most {}", p[0], p[1], p[2], t::REACH_MOST)),
            _ => Ok(()),
        }
    }
    /// For functions that work longer than the interpreter counts.
    fn goes_on(&self) -> Result<(), String> {
        if self.stopped() || Instant::now() > self.until.get() { Err("it runs too long and was stopped".into()) } else { Ok(()) }
    }
}

/// Functions that take a place as three numbers or as one vector.
pub const PLACES: &[&str] = &[
    "getBlock", "getBlockState", "setBlock", "getSimplexNoise", "getVoroniEdgeNoise", "getVoronoiEdgeNoise", "fractalNoise", "whiteNoise", "getBiome", "getHeight", "isSelected", "canPlace", "fits", "findGround", "getSlope", "exposure", "skyAbove", "fillBox", "fillSphere",
    "fillCylinder", "fillLine",
];
/// For the colours of the editor; `docs/CUSTOM-TOOLS.md` explains each (a test looks for them).
pub const KNOWN: &[&str] = &[
    "tool", "options", "blockState", "blockName", "copyProperties", "activeBlock", "isAir", "isFluid", "isReplaceable", "isFullBlock", "pick", "getBiome", "getHeight", "findGround", "getSlope", "exposure", "skyAbove", "isSelected", "canPlace", "fits", "random", "chance", "whiteNoise", "fractalNoise",
    "fillBox", "fillSphere", "fillCylinder", "fillLine", "vec", "linePoints", "circlePoints", "curvePoints", "setBlocks", "facing", "facingVec", "turnRight", "opposite",
];
/// Vectors in the arguments become their three numbers.
pub fn flat<'gc>(ctx: Context<'gc>, all: impl Iterator<Item = Value<'gc>>) -> Vec<Value<'gc>> {
    let mut out = Vec::new();
    for v in all {
        match v {
            Value::Table(t) if !t.get(ctx, "x").is_nil() && !t.get(ctx, "z").is_nil() => out.extend(["x", "y", "z"].map(|k| t.get(ctx, k))),
            v => out.push(v),
        }
    }
    out
}
/// One of a list of blocks: `{block=.., share=..}` as options give it, or plain blocks. `at` is
/// 0 to 1 along the list.
pub fn pick<'gc>(list: Table<'gc>, ctx: Context<'gc>, at: f64) -> Option<u32> {
    let n = list.length().min(10_000);
    let each = |i: i64| match list.get_value(Value::Integer(i)) {
        Value::Table(e) => (number(e.get(ctx, "block")), number(e.get(ctx, "share")).unwrap_or(1.0).max(0.0)),
        v => (number(v), 1.0),
    };
    let all: f64 = (1..=n).map(|i| each(i).1).sum();
    let mut left = at.clamp(0.0, 1.0) * all;
    let mut last = None;
    for i in 1..=n {
        let (block, share) = each(i);
        // A share of 0 is never taken, not even at the very start or end.
        if share > 0.0 {
            last = block;
            if left < share {
                break;
            }
        }
        left -= share;
    }
    last.filter(|b| *b >= 0.0).map(|b| b as u32)
}

fn cage(s: &Shared) -> &Cage {
    s.cage.as_ref().expect("only custom tools have these functions")
}
fn solid(s: &Shared, p: P) -> bool {
    s.states.is(s.get(p), is::SOLID)
}
/// The y of the ground nearest to `p`: a solid block with a free one over it.
fn ground(s: &Shared, p: P, reach: i32) -> Option<i32> {
    let at = |y| [p[0], y, p[2]];
    if solid(s, p) { (p[1]..=p[1] + reach).find(|y| !solid(s, at(*y + 1))) } else { (p[1] - reach..p[1]).rev().find(|y| solid(s, at(*y))) }
}
/// Sets every block of `b` that `inside` takes.
fn fill<'gc>(a: &Args<'gc>, s: &Shared, b: Bounds, block: usize, inside: impl Fn(P) -> bool) -> Answer<'gc> {
    let err = |e: String| wrong(a.ctx, format!("{}: {e}", a.name));
    let size = b.size().map(i64::from);
    // Three huge sides must not wrap round to a small product.
    if size.iter().any(|v| *v > t::FILL) || size.iter().try_fold(1i64, |p, v| p.checked_mul(*v)).is_none_or(|v| v > t::FILL) {
        return Err(err(format!("more than {} blocks at once", t::FILL)));
    }
    let list = matches!(a.get(block), Value::Table(_));
    let state = a.state(block, s)?;
    for y in b.min[1]..=b.max[1] {
        for z in b.min[2]..=b.max[2] {
            cage(s).goes_on().map_err(err)?;
            for x in b.min[0]..=b.max[0] {
                if inside([x, y, z]) {
                    s.put([x, y, z], if list { a.state(block, s)? } else { state }).map_err(err)?;
                }
            }
        }
    }
    Ok(Value::Nil)
}
fn around(p: [f64; 3], r: [f64; 3]) -> Bounds {
    let whole = |v: f64| v.clamp(-1e9, 1e9) as i32;
    Bounds { min: std::array::from_fn(|i| whole((p[i] - r[i]).floor())), max: std::array::from_fn(|i| whole((p[i] + r[i]).ceil())) }
}
pub(super) fn functions<'gc>(ctx: Context<'gc>, of: &Rc<Shared>) {
    let g = ctx.globals();
    // ---- blocks
    define(ctx, g, "blockState", of, |a, s| Ok(super::text::block(&s.states, &a.text(0)).or_else(|| s.states.parse(&a.text(0))).map_or(Value::Nil, id)));
    define(ctx, g, "blockName", of, |a, s| {
        let state = a.state(0, s)?;
        Ok(s.states.of(state).map_or(Value::Nil, |b| Value::String(a.ctx.intern(b.id.trim_start_matches("minecraft:").as_bytes()))))
    });
    define(ctx, g, "copyProperties", of, |a, s| Ok(id(s.states.alike(a.state(0, s)?, a.state(1, s)?))));
    define(ctx, g, "activeBlock", of, |_, s| Ok(id(cage(s).work.active)));
    for (name, bit) in [("isAir", is::AIR), ("isFluid", is::FLUID), ("isReplaceable", is::REPLACEABLE | is::AIR), ("isFullBlock", is::FULL)] {
        define(ctx, g, name, of, move |a, s| Ok(Value::Boolean(s.states.is(a.state(0, s)?, bit))));
    }
    define(ctx, g, "pick", of, |a, s| {
        let Value::Table(list) = a.get(0) else { return Err(wrong(a.ctx, "pick: argument 1 should be a list of blocks".into())) };
        let at = if a.all.len() > 1 { a.number(1)? } else { s.chance() };
        Ok(pick(list, a.ctx, at).map_or(Value::Nil, id))
    });
    // ---- the world
    define(ctx, g, "getBiome", of, |a, s| {
        let name = cage(s).work.biomes.get(s.biome(a.at()?) as usize).cloned().unwrap_or_default();
        Ok(Value::String(a.ctx.intern(name.trim_start_matches("minecraft:").as_bytes())))
    });
    define(ctx, g, "getHeight", of, |a, s| {
        let z = if a.all.len() > 2 { 2 } else { 1 };
        Ok(s.top(a.whole(0)?, a.whole(z)?).map_or(Value::Nil, |y| Value::Integer(i64::from(y))))
    });
    define(ctx, g, "findGround", of, |a, s| {
        let reach = if a.all.len() > 3 { a.whole(3)?.clamp(0, 512) } else { 8 };
        Ok(ground(s, a.at()?, reach).map_or(Value::Nil, |y| Value::Integer(i64::from(y))))
    });
    define(ctx, g, "getSlope", of, |a, s| {
        let p = a.at()?;
        let side = |d: P| ground(s, [p[0] + d[0], p[1], p[2] + d[2]], 8).map(f64::from);
        // Two blocks each way: single steps do not count as a cliff.
        let rise = |d: P| Some((side(d)? - side(d.map(|v| -v))?) / 4.0);
        Ok(Value::Number(rise([2, 0, 0]).zip(rise([0, 0, 2])).map_or(90.0, |(x, z)| x.hypot(z).atan().to_degrees())))
    });
    define(ctx, g, "exposure", of, |a, s| {
        let p = a.at()?;
        let mut free = 0;
        for i in 0..27 {
            let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
            free += i32::from(d != [0; 3] && !solid(s, std::array::from_fn(|k| p[k].saturating_add(d[k]))));
        }
        Ok(Value::Number(f64::from(free) / 26.0))
    });
    define(ctx, g, "skyAbove", of, |a, s| {
        let p = a.at()?;
        Ok(Value::Boolean(s.top(p[0], p[2]).is_none_or(|y| y <= p[1])))
    });
    // ---- selection and mask
    define(ctx, g, "isSelected", of, |a, s| {
        let p = a.at()?;
        Ok(Value::Boolean(cage(s).work.selection.as_ref().is_none_or(|c| c.contains(p))))
    });
    define(ctx, g, "canPlace", of, |a, s| {
        let (p, w) = (a.at()?, &cage(s).work);
        Ok(Value::Boolean(w.selection.as_ref().is_none_or(|c| c.contains(p)) && w.mask.as_ref().is_none_or(|m| s.masked(&**m, p))))
    });
    let read: RefCell<std::collections::HashMap<String, Arc<dyn BlockMask>>> = RefCell::default();
    define(ctx, g, "fits", of, move |a, s| {
        let (p, text) = (a.at()?, a.text(3));
        let known = read.borrow().get(&text).cloned();
        let mask = match known {
            Some(m) => m,
            None => {
                let m: Arc<dyn BlockMask> = Arc::new(crate::masks::Node::parse(&text, &s.states).map_err(|e| wrong(a.ctx, format!("fits: {e}")))?.quick());
                let mut all = read.borrow_mut();
                // Texts put together anew for each block would pile up.
                if all.len() > 200 {
                    all.clear();
                }
                all.insert(text, m.clone());
                m
            }
        };
        Ok(Value::Boolean(s.masked(&*mask, p)))
    });
    // ---- chance and noise
    define(ctx, g, "random", of, |a, s| {
        let (from, to) = match a.all.len() {
            0 => (0.0, 1.0),
            1 => (0.0, a.number(0)?),
            _ => (a.number(0)?, a.number(1)?),
        };
        Ok(Value::Number(from + (to - from) * s.chance()))
    });
    define(ctx, g, "chance", of, |a, s| Ok(Value::Boolean(s.chance() < a.number(0)?)));
    define(ctx, g, "whiteNoise", of, |a, s| Ok(Value::Number(f64::from(noise::white(a.at()?, a.seed(3, s.seed))))));
    define(ctx, g, "fractalNoise", of, |a, s| {
        let (p, seed) = (a.point()?, a.seed(4, s.seed));
        let layers = if a.all.len() > 3 { a.whole(3)?.clamp(1, 8) } else { 4 };
        let (mut sum, mut all) = (0.0, 0.0);
        for i in 0..layers {
            let (k, part) = (2f64.powi(i), 0.5f64.powi(i));
            sum += f64::from(noise::simplex(p.map(|v| v * k), seed.wrapping_add(i as u64))) * part;
            all += part;
        }
        Ok(Value::Number(sum / all))
    });
    // ---- shapes
    define(ctx, g, "fillBox", of, |a, s| {
        let b = Bounds::of(a.at()?, [a.whole(3)?, a.whole(4)?, a.whole(5)?]);
        let hollow = a.get(7).to_bool();
        fill(a, s, b, 6, |p| !hollow || (0..3).any(|i| p[i] == b.min[i] || p[i] == b.max[i]))
    });
    define(ctx, g, "fillSphere", of, |a, s| {
        let (c, r, hollow) = (a.point()?, a.number(3)?.clamp(0.0, 1e6), a.get(5).to_bool());
        let far = |p: P| (0..3).map(|i| (f64::from(p[i]) - c[i]).powi(2)).sum::<f64>().sqrt();
        fill(a, s, around(c, [r; 3]), 4, |p| far(p) < r + 0.5 && (!hollow || far(p) >= r - 0.5))
    });
    define(ctx, g, "fillCylinder", of, |a, s| {
        let (c, r, high, hollow) = (a.point()?, a.number(3)?.clamp(0.0, 1e6), a.whole(4)?, a.get(6).to_bool());
        if high < 1 {
            return Ok(Value::Nil);
        }
        let mut b = around(c, [r, 0.0, r]);
        (b.min[1], b.max[1]) = (c[1].floor() as i32, (c[1].floor() as i32).saturating_add(high - 1));
        let far = |p: P| (f64::from(p[0]) - c[0]).hypot(f64::from(p[2]) - c[2]);
        fill(a, s, b, 5, |p| far(p) < r + 0.5 && (!hollow || far(p) >= r - 0.5))
    });
    define(ctx, g, "fillLine", of, |a, s| {
        let (from, to, r) = (a.point()?, [a.number(3)?, a.number(4)?, a.number(5)?], a.number(6)?.clamp(0.0, 1e6));
        let b = around(from, [r; 3]).union(&around(to, [r; 3]));
        let way: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let long: f64 = way.iter().map(|v| v * v).sum::<f64>().max(1e-9);
        fill(a, s, b, 7, |p| {
            let d: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) - from[i]);
            let t = ((0..3).map(|i| d[i] * way[i]).sum::<f64>() / long).clamp(0.0, 1.0);
            (0..3).map(|i| (d[i] - way[i] * t).powi(2)).sum::<f64>().sqrt() < r + 0.5
        })
    });
}
/// Vectors, points along lines and curves, sorting: small enough to be Lua themselves.
pub const PRELUDE: &str = r#"
local V = {}
V.__index = V
__vec = V
function vec(x, y, z) return setmetatable({x = x, y = y, z = z}, V) end
function V.add(a, b) return vec(a.x + b.x, a.y + b.y, a.z + b.z) end
function V.sub(a, b) return vec(a.x - b.x, a.y - b.y, a.z - b.z) end
function V.mul(a, n) return vec(a.x * n, a.y * n, a.z * n) end
function V.dot(a, b) return a.x * b.x + a.y * b.y + a.z * b.z end
function V.cross(a, b) return vec(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x) end
function V.length(a) return math.sqrt(a:dot(a)) end
function V.distance(a, b) return a:sub(b):length() end
function V.unit(a) local l = a:length() if l == 0 then return vec(0, 0, 0) end return a:mul(1 / l) end
function V.lerp(a, b, t) return vec(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t) end
function V.floor(a) return vec(math.floor(a.x), math.floor(a.y), math.floor(a.z)) end
function V.round(a) return a:add(vec(0.5, 0.5, 0.5)):floor() end
function V.__tostring(a) return a.x .. " " .. a.y .. " " .. a.z end
function V.__eq(a, b) return a.x == b.x and a.y == b.y and a.z == b.z end

function linePoints(a, b)
    local d, out = b:sub(a), {}
    local n = math.max(math.abs(d.x), math.abs(d.y), math.abs(d.z), 1)
    n = math.ceil(n)
    for i = 0, n do out[i + 1] = a:lerp(b, i / n):round() end
    return out
end
function circlePoints(center, radius)
    local out, n = {}, math.max(4, math.ceil(radius * 8))
    local last
    for i = 0, n - 1 do
        local w = i / n * 2 * math.pi
        local p = center:add(vec(math.cos(w) * radius, 0, math.sin(w) * radius)):round()
        if p ~= last and not (i > 0 and p == out[1]) then out[#out + 1] = p last = p end
    end
    return out
end
function curvePoints(points)
    if #points < 3 then
        if #points < 2 then return {points[1]} end
        return linePoints(points[1], points[2])
    end
    local out = {}
    for i = 1, #points - 1 do
        local b, c = points[i], points[i + 1]
        local a, d = points[i - 1] or b, points[i + 2] or c
        local n = math.max(1, math.ceil(b:distance(c) * 1.5))
        for k = (i == 1 and 0 or 1), n do
            local t = k / n
            local function mix(p, q, r, s)
                return 0.5 * (2 * q + (r - p) * t + (2 * p - 5 * q + 4 * r - s) * t * t + (3 * q - p - 3 * r + s) * t * t * t)
            end
            local p = vec(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y), mix(a.z, b.z, c.z, d.z)):round()
            if p ~= out[#out] then out[#out + 1] = p end
        end
    end
    return out
end
function setBlocks(list, block)
    for i = 1, #list do setBlock(list[i], block) end
end

local ways = {north = {0, -1}, south = {0, 1}, west = {-1, 0}, east = {1, 0}}
local right = {north = "east", east = "south", south = "west", west = "north"}
function facing(x, z)
    if math.abs(x) > math.abs(z) then return x > 0 and "east" or "west" end
    return z > 0 and "south" or "north"
end
function facingVec(name)
    local w = ways[name]
    return w and vec(w[1], 0, w[2])
end
function turnRight(name) return right[name] end
function opposite(name) return right[right[name]] end

function table.sort(t, less)
    less = less or function(a, b) return a < b end
    local function sort(from, to)
        if from >= to then return end
        local mid = (from + to) // 2
        sort(from, mid)
        sort(mid + 1, to)
        local a, b, out = from, mid + 1, {}
        for i = 1, to - from + 1 do
            if b > to or a <= mid and not less(t[b], t[a]) then
                out[i] = t[a] a = a + 1
            else
                out[i] = t[b] b = b + 1
            end
        end
        for i = 1, #out do t[from + i - 1] = out[i] end
    end
    sort(1, #t)
end
"#;

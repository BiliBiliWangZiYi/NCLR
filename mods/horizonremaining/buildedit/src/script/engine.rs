//! A custom tool's script, read once and then called: `paint`, `touch` or `run`.
use super::declare::{Chosen, Kind, Spec, Val};
use super::kit::{self, Cage, Work};
use super::lua::{self, Answered, Shared, seed_at, trouble, watch, wrong};
use super::{Trouble, text};
use crate::tuning::script as t;
use crate::world::blocks::Reader;
use crate::world::edit::Builder;
use crate::world::states::States;
use crate::world::{Bounds, P};
use piccolo::{Callback, CallbackReturn, Closure, Context, Executor, Function, Lua, StashedExecutor, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// A tool's file, the same for every thread.
#[derive(Clone)]
pub struct Source {
    pub text: Arc<str>,
    marked: Arc<str>,
    /// Texts can double in a few steps: such scripts are watched at every statement.
    texts: bool,
    /// A brush with `touch` instead of `paint`.
    pub touch: bool,
    pub states: Arc<States>,
}
/// What a call gives to the script.
pub enum Give {
    Whole(i32),
    Number(f64),
    At(P),
    Points(Vec<P>),
    /// The box, and its two corners in the order they were clicked.
    Box(Bounds, [P; 2]),
}
pub struct Engine {
    lua: Lua,
    executor: StashedExecutor,
    shared: Rc<Shared>,
    source: Source,
    marked: bool,
    values: Chosen,
}
impl Source {
    /// Reads a file: what it says about itself, or what is wrong with it.
    pub fn new(source: &str, states: &Arc<States>) -> Result<(Self, Spec), Trouble> {
        // Scripts copied from web pages come with other line ends and spaces.
        let text = source.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\u{a0}', " ");
        let texts = text::pieces(&text).iter().any(|p| &text[p.from..p.to] == "..");
        let mut source = Self { touch: false, marked: text::marked(&text).into(), text: text.into(), texts, states: states.clone() };
        let (mut e, spec) = Engine::open(&source, Cage::new(Work::idle(), true), true)?;
        let needs: &[&'static str] = if spec.kind == Kind::Brush { &["paint", "touch"] } else { &["run"] };
        if !needs.iter().any(|n| e.has(n)) {
            return Err(Trouble::new(None, format!("a tool of this kind needs a function {}", needs.join(" or "))));
        }
        source.touch = e.has("touch");
        Ok((source, spec))
    }
}
fn give<'gc>(ctx: Context<'gc>, v: &Give) -> Value<'gc> {
    let vec = |p: P| {
        let of = Table::new(&ctx);
        for (k, v) in ["x", "y", "z"].into_iter().zip(p) {
            let _ = of.set(ctx, k, i64::from(v));
        }
        // The prelude's `vec`, whatever the script has put in its place.
        if let Value::Table(m) = ctx.get_global("__vec") {
            of.set_metatable(&ctx, Some(m));
        }
        Value::Table(of)
    };
    match v {
        Give::Whole(n) => Value::Integer(i64::from(*n)),
        Give::Number(n) => Value::Number(*n),
        Give::At(p) => vec(*p),
        Give::Points(all) => {
            let of = Table::new(&ctx);
            for (i, p) in all.iter().enumerate() {
                let _ = of.set(ctx, i as i64 + 1, vec(*p));
            }
            Value::Table(of)
        }
        Give::Box(b, [first, second]) => {
            let of = Table::new(&ctx);
            for (k, p) in [("min", b.min), ("max", b.max), ("size", b.size()), ("first", *first), ("second", *second)] {
                let _ = of.set(ctx, k, vec(p));
            }
            Value::Table(of)
        }
    }
}
impl Engine {
    fn open(source: &Source, cage: Cage, marked: bool) -> Result<(Self, Spec), Trouble> {
        let marked = marked || source.texts;
        let shared = Shared::new(&source.states, cage.work.seed, Some(cage));
        let said: Rc<RefCell<Option<Spec>>> = Rc::default();
        let mut lua = Lua::core();
        let executor = lua.enter(|ctx| {
            lua::functions(ctx, &shared);
            kit::functions(ctx, &shared);
            let (said, states) = (said.clone(), source.states.clone());
            let tool = Callback::from_fn(&ctx, move |ctx, _, mut stack| {
                let spec = Spec::read(ctx, stack.consume(ctx)?, &states).map_err(|e| wrong(ctx, e))?;
                *said.borrow_mut() = Some(spec);
                Ok(CallbackReturn::Return)
            });
            let _ = ctx.set_global("tool", tool);
            ctx.stash(Executor::new(ctx))
        });
        let mut e = Self { lua, executor, shared, source: source.clone(), marked, values: Chosen::new() };
        // `options` is there while the file is read, but empty.
        e.options(&Chosen::new());
        e.chunk("kit", kit::PRELUDE)?;
        let text = if marked { source.marked.clone() } else { source.text.clone() };
        e.chunk("tool", &text)?;
        let spec = said.take().ok_or_else(|| Trouble::new(None, "the file has no tool { ... }"))?;
        Ok((e, spec))
    }
    fn chunk(&mut self, name: &'static str, text: &str) -> Result<(), Trouble> {
        self.lua
            .try_enter(|ctx| {
                let c = Closure::load(ctx, Some(name), text.as_bytes())?;
                ctx.fetch(&self.executor).restart(ctx, c.into(), ());
                Ok(())
            })
            .map_err(|e| trouble(&e, None))?;
        watch(&mut self.lua, &self.executor, &self.shared, self.marked, t::LOAD).map(drop)
    }
    /// Ready to be called. `whole`: a run whose blocks [`Engine::blocks`] gives in the end; else
    /// each call hands its own over.
    pub fn new(source: &Source, values: &Chosen, work: Work, whole: bool) -> Result<Self, Trouble> {
        Self::with(source, values, work, whole, whole)
    }
    fn with(source: &Source, values: &Chosen, work: Work, whole: bool, marked: bool) -> Result<Self, Trouble> {
        let mut e = Self::open(source, Cage::new(work, whole), marked)?.0;
        e.options(values);
        e.values = values.clone();
        Ok(e)
    }
    fn options(&mut self, values: &Chosen) {
        self.lua.enter(|ctx| {
            let of = Table::new(&ctx);
            for (k, v) in values {
                let v = match v {
                    Val::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => Value::Integer(*n as i64),
                    Val::Number(n) => Value::Number(*n),
                    Val::Switch(b) => Value::Boolean(*b),
                    Val::Text(s) => Value::String(ctx.intern(s.as_bytes())),
                    Val::Block(b) => b.map_or(Value::Nil, lua::id),
                    Val::Blocks(l) => {
                        let list = Table::new(&ctx);
                        for (i, (b, n)) in l.iter().enumerate() {
                            let e = Table::new(&ctx);
                            let _ = e.set(ctx, "block", lua::id(*b));
                            let _ = e.set(ctx, "share", f64::from(*n));
                            let _ = list.set(ctx, i as i64 + 1, e);
                        }
                        Value::Table(list)
                    }
                };
                let _ = of.set(ctx, ctx.intern(k.as_bytes()), v);
            }
            let _ = ctx.set_global("options", of);
        });
    }
    pub fn has(&mut self, name: &'static str) -> bool {
        self.lua.enter(|ctx| matches!(ctx.get_global(name), Value::Function(_)))
    }
    fn go(&mut self, name: &'static str, args: &[Give], blocks: &mut Reader<'_>, limit: Duration) -> Result<Answered, Trouble> {
        let shared = self.shared.clone();
        shared.lend(blocks, || {
            let started = self.lua.try_enter(|ctx| {
                let Value::Function(f) = ctx.get_global(name) else { return Err(wrong(ctx, format!("there is no function {name}"))) };
                let f: Function<'_> = f;
                let args: Vec<Value<'_>> = args.iter().map(|a| give(ctx, a)).collect();
                ctx.fetch(&self.executor).restart(ctx, f, piccolo::Variadic(args));
                Ok(())
            });
            started.map_err(|e| trouble(&e, None))?;
            watch(&mut self.lua, &self.executor, &shared, self.marked, limit)
        })
    }
    /// Calls a function of the script with the chance that belongs to the place `at`.
    pub fn call(&mut self, name: &'static str, at: P, args: &[Give], blocks: &mut Reader<'_>, limit: Duration) -> Result<Answered, Trouble> {
        self.shared.random.set(seed_at(self.shared.seed, at));
        let r = self.go(name, args, blocks, limit);
        if self.marked || r.as_ref().err().is_none_or(|e| e.line.is_some()) {
            return r;
        }
        // The same call once more, noting where it is.
        let Some(cage) = &self.shared.cage else { return r };
        let again = Self::with(&self.source, &self.values, cage.work.clone(), false, true).and_then(|mut m| m.call(name, at, args, blocks, limit.min(Duration::from_secs(1))));
        match again {
            Err(e) => Err(e),
            Ok(_) => r,
        }
    }
    /// What the last call set, for one that is not `whole`.
    pub fn taken(&mut self) -> Vec<(P, u32)> {
        self.shared.taken()
    }
    /// All blocks of a `whole` run.
    pub fn blocks(&mut self) -> Builder {
        self.shared.cage.as_ref().and_then(|c| c.sheet.take()).unwrap_or_default().blocks
    }
    /// What `print` said since the last call.
    pub fn said(&mut self) -> Vec<String> {
        self.shared.said.take()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::script::declare::What;
    use crate::world::blocks::Blocks;
    use crate::world::mask::Selection;
    use crate::world::states::sample;
    use crate::world::{S, block_at};
    use std::time::Instant;

    /// Stone below 0.
    pub struct Flat;
    impl Blocks for Flat {
        fn get(&self, p: P) -> u32 {
            u32::from(p[1] < 0)
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = self.get(block_at(s, i)));
            s[1].abs() < 8
        }
    }
    fn work() -> Work {
        Work { seed: 7, area: Some(Bounds::of([-64; 3], [64; 3])), biomes: Arc::new(vec!["minecraft:plains".into()]), ..Work::idle() }
    }
    const HEAD: &str = "tool { name = 'T', kind = 'points', points = 1 }\n";
    /// Runs a body with `p` as its point: the blocks set, or the mistake.
    fn run_in(body: &str, work: Work, limit: Duration) -> Result<(Builder, Vec<String>), Trouble> {
        let (source, spec) = Source::new(&format!("{HEAD}function run(points) local p = points[1]\n{body}\nend"), &Arc::new(sample()))?;
        let mut e = Engine::new(&source, &spec.values(&Chosen::new(), 1), work, true)?;
        e.call("run", [0; 3], &[Give::Points(vec![[1, 2, 3]])], &mut Reader::new(&Flat), limit)?;
        Ok((e.blocks(), e.said()))
    }
    fn run(body: &str) -> Result<(Builder, Vec<String>), Trouble> {
        run_in(body, work(), Duration::from_millis(400))
    }
    fn says(body: &str) -> String {
        run(body).unwrap_or_else(|e| panic!("{body}: {e}")).1.join("\n")
    }

    #[test]
    fn a_tool_tells_its_options() {
        let states = Arc::new(sample());
        let read = |options: &str| Source::new(&format!("tool {{ name = 'A', kind = 'brush', options = {{\n{options}\n}} }}\nfunction paint() end"), &states).map(|s| s.1);
        let s = read("{ id = 'max_size', type = 'number', min = 1, max = 9, default = 20 }, { id = 'part', type = 'number', max = 1.0 }, { id = 'on', type = 'switch', default = true },\n{ id = 'way', type = 'choice', choices = { 'up', 'down' } }, { id = 'b', type = 'block' }, { id = 'mix', name = 'Mix', type = 'blocks', default = { 'stone', { 'oak_stairs', 3 } } }, { id = 't', type = 'text' }").unwrap();
        assert_eq!((s.options[0].name.as_str(), &s.options[0].first), ("Max size", &Val::Number(9.0)));
        assert_eq!((&s.options[0].what, &s.options[1].what), (&What::Number { min: 1.0, max: 9.0, whole: true }, &What::Number { min: 0.0, max: 1.0, whole: false }));
        assert_eq!(s.options[5].first, Val::Blocks(vec![(1, 1.0), (3, 3.0)]));
        // Presets come back the same; what does not fit is left out.
        let mut chosen = s.values(&Chosen::new(), 1);
        assert_eq!(chosen["b"], Val::Block(Some(1)));
        chosen.insert("way".into(), Val::Text("down".into()));
        let back = super::super::declare::load(&super::super::declare::save(&chosen, &states), &states);
        assert_eq!(s.values(&back, 5), chosen);
        assert_eq!(s.values(&Chosen::from([("way".into(), Val::Text("left".into())), ("on".into(), Val::Number(3.0))]), 1), s.values(&Chosen::new(), 1));
        // Mistakes name themselves, with the line.
        let wrong = |o: &str| read(o).unwrap_err().to_string();
        assert!(wrong("{ id = 'a', type = 'number', mn = 3 }").contains("Line 1: option 1: an option knows no `mn`"), "{}", wrong("{ id = 'a', type = 'number', mn = 3 }"));
        assert!(wrong("{ id = 'a', type = 'block', default = 'ston' }").contains("there is no block ston"));
        assert!(wrong("{ id = 'a', type = 'text' }, { id = 'a', type = 'text' }").contains("two options"));
        assert!(Source::new("tool { name = 'A', kind = 'box' }", &states).err().unwrap().text.contains("needs a function run"));
        assert!(Source::new("local a = 1", &states).err().unwrap().text.contains("no tool"));
        assert_eq!(Source::new("tool { name = 'A', kind = 'box' }\nlocal a = (1", &states).err().unwrap().line.is_some(), true);
    }
    #[test]
    fn functions_do_what_they_say() {
        assert_eq!(says("print(p.x, p.y, p.z, getBlock(p) == blocks.air, getBlock(1, -1, 3) == blocks.stone, blockName(getBlock(p.x, -1, p.z)))"), "1  2  3  true  true  stone");
        assert_eq!(says("local a = vec(3, 0, 4) print(a:length(), a:add(p).x, a:unit().z, a:lerp(p, 0.5).y, a == vec(3, 0, 4), tostring(a:cross(p)))"), "5  4  0.8  1  true  -8 -5 6");
        assert_eq!(says("print(findGround(p), findGround(5, -3, 5), findGround(0, 30, 0, 4), getHeight(p), getHeight(9, 9), getSlope(p), skyAbove(p), exposure(0, 0, 0), getBiome(p))"), "-1  -1  nil  -1  -1  0  true  0.6538461538461539  plains");
        assert_eq!(says("print(#linePoints(p, vec(9, 2, 3)), #circlePoints(p, 3), #curvePoints({p, vec(5, 2, 3)}), facing(3, -1), turnRight('north'), opposite('east'), tostring(facingVec('west')))"), "9  23  5  east  east  west  -1 0 0");
        assert_eq!(says("local l = {3, 1, 2} table.sort(l) print(table.concat(l, ',')) table.sort(l, function(a, b) return a > b end) print(table.concat(l, ','))"), "1,2,3\n3,2,1");
        assert_eq!(says("local l = {} table.insert(l, p) print(#l, l[1].x)"), "1  1");
        assert_eq!(says("print(isAir(blocks.air), isReplaceable(blocks.stone), blockName(blockState('oak_stairs[half=top]')), blockState('no_such_block'), isSelected(p), canPlace(p))"), "true  false  oak_stairs  nil  true  true");
        assert_eq!(says("local n = 0 for i = 1, 1000 do if chance(0.3) then n = n + 1 end local r = random(2, 5) assert(r >= 2 and r < 5) end print(n > 200 and n < 400, pick({{block = 1, share = 0}, {block = 3, share = 1}}, 0))"), "true  3");
        let count = |body: &str| run(body).unwrap().0.finish("").blocks();
        assert_eq!([count("fillBox(p, p:add(vec(2, 2, 2)), blocks.stone)"), count("fillBox(0, 0, 0, 2, 2, 2, blocks.stone, true)"), count("fillSphere(p, 2, blocks.stone)"), count("fillCylinder(p, 1, 5, {blocks.stone, blocks.oak_stairs})"), count("fillLine(p, vec(1, 9, 3), 0, blocks.stone)")], [27, 26, 81, 45, 8]);
        // A run reads what it has set, and chance is the same each time.
        assert_eq!(says("setBlock(p, blocks.stone) print(getBlock(p) == blocks.stone, findGround(p))"), "true  2");
        assert_eq!(says("print(random(), whiteNoise(p), fractalNoise(p))"), says("print(random(), whiteNoise(p), fractalNoise(p))"));
    }
    #[test]
    fn the_selection_is_seen() {
        let selection = Some(Arc::new(Selection::of_box(Bounds::of([0; 3], [1; 3]))));
        let said = run_in("print(isSelected(0, 0, 0), isSelected(p), canPlace(p))", Work { selection, ..work() }, t::RUN).unwrap().1;
        assert_eq!(said, ["true  false  false"]);
    }
    #[test]
    fn scripts_reach_nothing_outside() {
        for name in ["io", "os", "require", "load", "loadstring", "loadfile", "dofile", "debug", "package", "collectgarbage"] {
            assert_eq!(says(&format!("print({name})")), "nil", "{name}");
        }
        assert!(run("setBlock(9999, 0, 0, blocks.stone)").err().unwrap().text.contains("too far away"));
        // Nothing can be set while the file is read.
        let e = Source::new(&format!("{HEAD}setBlock(0, 0, 0, blocks.stone)\nfunction run() end"), &Arc::new(sample())).err().unwrap();
        assert_eq!((e.line, e.text.contains("while the tool runs")), (Some(2), true));
    }
    #[test]
    fn mistakes_have_their_line() {
        for (body, line) in [("local a = nil\nprint(a.x)", 4), ("\n\nerror('no')", 5), ("setBlock(1, 2)", 3), ("if true then\n foo()\nend", 4)] {
            assert_eq!(run(body).err().unwrap().line, Some(line), "{body}");
        }
        for (body, line, text) in [
            ("setBlock(1 2)", 3, "')' is expected here, not '2'"),
            ("local a = 1\nif a then", 5, "the file ends before end"),
            ("local a = blocks.no_such_thing", 3, "there is no block no_such_thing"),
        ] {
            let e = run(body).err().unwrap();
            assert_eq!((e.line, e.text.as_str()), (Some(line), text), "{body}");
        }
        // `paint` finds its line in a second go.
        let (source, spec) = Source::new("tool { name = 'P', kind = 'brush' }\nfunction paint(x, y, z)\n if x > 3 then\n  return foo(x)\n end\n setBlock(x, y + 1, z, 1)\n return { blocks.stone }\nend", &Arc::new(sample())).unwrap();
        let mut e = Engine::new(&source, &spec.values(&Chosen::new(), 1), work(), false).unwrap();
        let mut at = |x| {
            let r = e.call("paint", [x, 0, 0], &[Give::Whole(x), Give::Whole(0), Give::Whole(0), Give::Number(0.5)], &mut Reader::new(&Flat), t::ONE);
            (r, e.taken())
        };
        assert_eq!(at(1), (Ok(Answered::State(1)), vec![([1, 1, 0], 1)]));
        assert_eq!(at(4).0.unwrap_err().line, Some(4));
        assert_eq!(at(2).1.len(), 1);
    }
    #[test]
    fn nothing_runs_away() {
        // Time, however it hides.
        for body in ["while true do end", "while true do pcall(function() while true do end end) end", "while true do fillBox(0, 0, 0, 60, 60, 60, blocks.stone) end", "while true do pcall(fillSphere, 0, 0, 0, 90, blocks.stone) end", "local c = coroutine.create(function() while true do end end) coroutine.resume(c)", "table.sort({3, 2, 1}, function() while true do end end)"] {
            let began = Instant::now();
            let e = run(body).err().unwrap_or_else(|| panic!("{body} went through"));
            assert!(began.elapsed() < Duration::from_secs(3), "{body}: {:?}, {e}", began.elapsed());
        }
        // Memory: tables, texts, functions, blocks.
        // Plenty of time, so that it is the memory that ends them, on a busy machine too.
        let long = Duration::from_secs(60);
        for body in ["local t = {} while true do t[#t + 1] = {1, 2, 3} end", "local s = 'x' while true do s = s .. s end", "local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1000) .. i end", "local f = print while true do local g = f f = function() g() end end", "local function f() return 1 + f() end f()"] {
            let e = run_in(body, work(), long).err().unwrap_or_else(|| panic!("{body} went through"));
            assert!(!e.text.contains("too long"), "{body}: {e}");
        }
        let wide = Work { area: Some(Bounds::of([-300; 3], [300; 3])), ..work() };
        let e = run_in("for x = -300, 300, 16 do for y = -300, 300, 16 do for z = -300, 300, 16 do setBlock(x, y, z, blocks.stone) end end end", wide, long).err().unwrap();
        assert!(e.text.contains("too many places"), "{e}");
        for body in ["fillBox(-1e300, -1e300, -1e300, 1e300, 1e300, 1e300, blocks.stone)", "fillLine(-1e9, 0, 0, 1e9, 1e9, 1e9, 1e300, blocks.stone)", "fillCylinder(0, 0, 0, 5, 1e300, blocks.stone)"] {
            assert!(run(body).err().unwrap().text.contains("more than"), "{body}");
        }
        // Odd numbers do no harm.
        for body in ["getBlock(1e300, -1e300, 0/1)", "exposure(1e300, 1e300, 1e300)", "findGround(0, 1e300, 0, 1e300)", "getHeight(1e300, -1e300)", "fractalNoise(1e300, 1, 1, 1e9)", "fillSphere(p, -5, blocks.stone)", "pick({}, 0)"] {
            run(body).unwrap_or_else(|e| panic!("{body}: {e}"));
        }
        assert!(run("setBlock(p, {})").is_err() && run("getBlock(0/0, 0, 0)").is_err());
    }
    #[test]
    fn loops_can_go_on_by_a_label() {
        assert_eq!(says("for i = 1, 4 do\nif i % 2 == 0 then goto continue end\nprint(i)\n::continue::\nend"), "1\n3");
    }
    /// What the reference says about texts.
    #[test]
    fn texts_as_the_reference_says() {
        assert_eq!(says("print(string.format('%d', 3), string.sub('abcd', 2, 3), string.len('abc'), string.rep('a', 3), string.upper('a'), string.lower('B'), string.byte('a'), string.find('a.b', '.'))"), "3  bc  3  aaa  A  b  97  2");
    }
    /// Scripts by somebody who wants to freeze or crash the game.
    #[test]
    fn hostile_scripts_only_end() {
        let quick = Duration::from_millis(300);
        let deep = |open: &str, mid: &str, close: &str, n: usize| format!("local a = {}{mid}{}", open.repeat(n), close.repeat(n));
        let all: Vec<(&str, String)> = vec![
            ("loop in a callback", "table.sort({3, 1, 2}, function() while true do end end)".into()),
            ("loop in a callback, caught", "while true do pcall(table.sort, {3, 1, 2}, function() while true do end end) end".into()),
            ("loop in metatables", "local t = {} setmetatable(t, {__index = t, __newindex = t}) print(t.x) t.x = 1".into()),
            ("loop of two metatables", "local a, b = {}, {} setmetatable(a, {__index = b}) setmetatable(b, {__index = a}) print(a.x)".into()),
            ("metatable function", "local t = setmetatable({}, {__index = function(t, k) return t[k .. 'x'] end}) print(t.a)".into()),
            ("vectors that never answer", "getmetatable(p).__index = function(t, k) while true do end end setBlock(setmetatable({}, getmetatable(p)), blocks.stone)".into()),
            ("tostring for ever", "print(setmetatable({}, {__tostring = function(t) return tostring(t) end}))".into()),
            ("tostring in an error", "error(setmetatable({}, {__tostring = function() while true do end end}))".into()),
            ("eq and lt and len", "local m = {} m.__eq = function(a, b) return a == b end m.__lt = function(a, b) return a < b end m.__len = function(a) return #a end local a, b = setmetatable({}, m), setmetatable({}, m) print(pcall(function() return a == b end), pcall(function() return a < b end), #a)".into()),
            ("concat for ever", "local m = {} m.__concat = function(a, b) return a .. b end local a = setmetatable({}, m) print(a .. a)".into()),
            ("call for ever", "local t = {} setmetatable(t, {__call = t}) t()".into()),
            ("long string by rep", "local s = string.rep('x', 1e18) print(#s)".into()),
            ("long string by rep of rep", "local s = 'xxxxxxxx' for i = 1, 100 do s = string.rep(s, 1000) end".into()),
            ("long string by format", "local s = 'x' for i = 1, 100 do s = string.format('%s%s%200s', s, s, s) end".into()),
            ("long string by concat", "local t = {} for i = 1, 1000 do t[i] = string.rep('x', 1000000) end table.concat(t)".into()),
            ("deep recursion", "local function f(n) return 1 + f(n + 1) end f(1)".into()),
            ("deep recursion through pcall", "local function f() return pcall(f) end local function g() local ok, e = pcall(g) return ok, e end f() g()".into()),
            ("coroutines in coroutines", "local function f() local c = coroutine.create(f) return coroutine.resume(c) end f()".into()),
            ("slow search", "local s = string.rep('a', 1000000) while true do string.find(s, string.rep('a', 100000) .. 'b') end".into()),
            ("shared tables", "math.floor = nil string.rep = nil for k in pairs(blocks) do blocks[k] = nil end _G.setBlock = nil _ENV = nil setBlock(p, 1)".into()),
            ("every global gone", "for k in pairs(_G) do _G[k] = nil end while true do end".into()),
            ("table of itself", "local t = {} t[1] = t t.block = t t.share = t pick(t) setBlock(p, t)".into()),
            ("answers odd", "return setmetatable({}, {__index = function() while true do end end, __len = function() return 1e18 end})".into()),
            ("nan places", "setBlock(0/0, 0/0, 0/0, blocks.stone)".into()),
            ("huge places", "for _, v in ipairs({1e308, -1e308, math.huge, -math.huge, 2^63, -2^63, 2^31}) do pcall(setBlock, v, v, v, blocks.stone) pcall(getBlock, v, v, v) pcall(fillBox, v, v, v, -v, -v, -v, blocks.stone) pcall(fillSphere, v, v, v, v, blocks.stone) pcall(fillLine, v, v, v, -v, -v, -v, v, blocks.stone) pcall(getVoronoiEdgeNoise, v, v, v) pcall(getSimplexNoise, v, v, v) pcall(findGround, v, v, v, v) pcall(exposure, v, v, v) pcall(getBiome, v, v, v) pcall(random, v, -v) pcall(math.random, v, -v) pcall(math.random, v) pcall(string.rep, 'x', -v) pcall(circlePoints, p, 0/0) end setBlock(1e308, 0, 0, 1)".into()),
            ("huge circle", "circlePoints(p, 1e300)".into()),
            ("huge line", "linePoints(p, vec(1e300, 0, 0))".into()),
            ("odd steps", "for i = 1, 2, 0 do end".into()),
            ("steps too small", "for i = 1e16, 1e16 + 10, 1 do end for i = 1, math.huge do end".into()),
            ("above and below the world", "for y = -4000, 4000 do pcall(setBlock, p.x, y, p.z, blocks.stone) end setBlock(p.x, 5000, p.z, blocks.stone)".into()),
            ("error of nothing", "error()".into()),
            ("error of a table", "error({1, 2, {}})".into()),
            ("error of a function", "error(print)".into()),
            ("error of a long text", "error(string.rep('x', 1000000))".into()),
            ("error in an error", "local function e() error(setmetatable({}, {__index = e})) end pcall(e) e()".into()),
            ("print a lot", "while true do print(string.rep('x', 100000)) end".into()),
            ("blocks by odd numbers", "setBlock(p, -1)".into()),
            ("blocks by odd numbers", "setBlock(p, 1e300)".into()),
            ("many upvalues of a loop", "local f = print for i = 1, 1e9 do local g = f f = function() return g() end end".into()),
            ("deep brackets", deep("(", "1", ")", 100_000)),
            ("deep tables", deep("{", "1", "}", 100_000)),
            ("deep functions", deep("function() return ", "1", " end", 50_000)),
            ("deep not", deep("not ", "1", "", 200_000)),
            ("deep minus", deep("- ", "1", "", 200_000)),
            ("long sums to the right", deep("1 .. ", "1", "", 100_000)),
            ("long powers", deep("2 ^ ", "1", "", 100_000)),
            ("long sums to the left", deep("", "1", " + 1", 100_000)),
            ("long sums of names", format!("local a = p.x{}", " + p.x".repeat(50_000))),
            ("long ands", format!("local a = p{}", " and p".repeat(50_000))),
            ("long ors", format!("local a = nil{}", " or nil".repeat(50_000))),
            ("many names", (0..300).map(|i| format!("local a{i} = {i} ")).collect::<String>()),
            ("many arguments", format!("print(1{})", ", 1".repeat(50_000))),
            ("a long table", format!("local t = {{1{}}}", ", 1".repeat(200_000))),
            ("many labels", (0..20_000).map(|i| format!("::a{i}:: ")).collect::<String>()),
            ("many breaks", format!("while p do {} end", "if p then break end ".repeat(40_000))),
            ("many ifs", format!("while true do {} end", "if p then p.x = 1 end ".repeat(40_000))),
            ("deep blocks", format!("{}{}", "do ".repeat(100_000), "end ".repeat(100_000))),
            ("deep ifs", format!("{}{}", "if p then ".repeat(100_000), "end ".repeat(100_000))),
            ("long chain of calls", format!("print{}", "()".repeat(200_000))),
            ("long chain of fields", format!("print(p{})", ".x".repeat(200_000))),
            ("long else ifs", format!("if a then {} end", "elseif a then ".repeat(60_000))),
        ];
        let mut bad = Vec::new();
        let harmless = ["tostring for ever", "shared tables", "deep recursion through pcall", "table of itself", "steps too small", "error of nothing", "many names", "many arguments", "a long table"];
        for (name, body) in all {
            let began = Instant::now();
            // As the runs do it: on a thread, a panic is a mistake too.
            let r = std::thread::spawn(move || std::panic::catch_unwind(|| run_in(&body, work(), quick).map(|_| ()))).join();
            let took = began.elapsed();
            println!("{name}: {took:.0?} {}", match &r { Ok(Ok(Ok(()))) => "went through".into(), Ok(Ok(Err(e))) => e.to_string().chars().take(110).collect::<String>(), _ => "PANIC".into() });
            let through = matches!(r, Ok(Ok(Ok(())))) && !harmless.contains(&name);
            if !matches!(r, Ok(Ok(_))) || took > Duration::from_secs(4) || through {
                bad.push(name);
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
    /// Without the change in `src/piccolo` this panics.
    #[test]
    fn tables_grow_after_removing() {
        assert_eq!(says("local t = {} for i = 1, 3000 do t['k' .. i] = i if i % 3 > 0 then t['k' .. i] = nil end end local n = 0 for k, v in pairs(t) do n = n + 1 end print(n)"), "1000");
    }
    #[test]
    fn a_script_can_be_stopped() {
        let w = work();
        let stop = w.stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let began = Instant::now();
        let e = run_in("while true do pcall(error, 'x') end", w, Duration::from_secs(30)).err().unwrap();
        assert!(e.text.contains("stopped") && began.elapsed() < Duration::from_secs(2), "{e} {:?}", began.elapsed());
    }
}

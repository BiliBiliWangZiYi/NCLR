//! 1.21.1 intermediary block behavior. Resolve a registration site, not a
//! class name: two instances of the same class may capture different settings.
use super::{Field, Scan, insert, vanilla};
use crate::{
    classfile::{self as cf, ClassFile, Constant},
    flow,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::OnceLock,
};

#[path = "behavior/eval.rs"]
mod eval;
#[path = "behavior/geometry.rs"]
mod geometry;

pub type Boxes = Vec<[f64; 6]>;
pub type State = BTreeMap<String, String>;
type Domains = BTreeMap<String, Vec<String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Neighbor {
    pub offset: [i32; 3],
    pub same_block: bool, // false tests air
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Row {
    pub light: Option<u8>,
    pub outline: Option<Boxes>,
    pub collision: Option<Boxes>,
    pub occlusion: Option<Boxes>,
    pub support: Option<Boxes>,
    pub interaction: Option<Boxes>,
    pub skylight: Option<bool>,
    pub dampening: Option<u8>,
    /// Collision when the test succeeds. The ordinary row is the false arm.
    pub conditional: Option<(Neighbor, Boxes)>,
}

#[derive(Default, Clone)]
pub struct Behavior {
    pub defaults: State,
    pub defaults_known: bool,
    pub occludes: Option<bool>,
    pub rows: Vec<(State, Row)>,
    pub incomplete: bool,
    pub ambiguous: bool,
    pub source: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct Seed {
    pub class: String,
    pub method: Field,
    pub pc: usize,
    pub pos: usize,
    pub factory: Option<Field>,
}

struct Program {
    class: ClassFile,
    bodies: Vec<OnceLock<Option<flow::Body>>>,
}
impl Program {
    fn body(&self, index: usize) -> Option<&flow::Body> {
        self.bodies
            .get(index)?
            .get_or_init(|| {
                let code = self.class.methods.get(index)?.code.as_ref()?;
                flow::decode(code, &[]).ok()
            })
            .as_ref()
    }
}

#[derive(Default)]
pub(super) struct Index {
    classes: BTreeMap<String, Option<Program>>,
    pub blocks: BTreeMap<String, Option<Seed>>,
    pub items: BTreeMap<String, Option<Seed>>,
    pub bindings: BTreeMap<Field, Option<String>>,
}
impl Index {
    pub(super) fn index(&mut self, c: &ClassFile) {
        // Keep just classes which can contribute to a behavior expression.
        if c.super_name != "java/lang/Enum" && !c.constants.iter().any(|k| {
            matches!(k, Constant::Utf8(v) if ["class_265", "class_2248", "class_4970", "class_2680",
                "class_1747", "class_1792", "class_2350", "ToIntFunction", "$SwitchMap$"]
                .iter().any(|key| v.contains(key)))
        }) {
            return;
        }
        let program = Program {
            class: c.clone(),
            bodies: (0..c.methods.len()).map(|_| OnceLock::new()).collect(),
        };
        if self.classes.insert(c.name.clone(), Some(program)).is_some() {
            self.classes.insert(c.name.clone(), None);
        }
    }
    pub(super) fn merge(&mut self, other: Self) {
        for (name, p) in other.classes {
            self.classes
                .entry(name)
                .and_modify(|old| *old = None)
                .or_insert(p);
        }
        for (k, v) in other.blocks {
            insert(&mut self.blocks, k, v);
        }
        for (k, v) in other.items {
            insert(&mut self.items, k, v);
        }
        for (k, v) in other.bindings {
            insert(&mut self.bindings, k, v);
        }
    }
}

const SETTINGS: &str = "net/minecraft/class_4970$class_2251";
const BLOCK: &str = "net/minecraft/class_2248";
const SHAPE: &str = "net/minecraft/class_265";
const DIRECTION: &str = "net/minecraft/class_2350";
const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const OFFSETS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

#[derive(Default)]
struct Abi {
    base: BTreeMap<&'static str, (&'static str, &'static str, &'static str)>,
    overrides: BTreeMap<&'static str, BTreeSet<&'static str>>,
    shapes: BTreeMap<&'static str, BTreeMap<&'static str, Boxes>>,
}
fn abi() -> &'static Abi {
    static TABLE: OnceLock<Abi> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = Abi::default();
        for row in include_str!("../vanilla-behavior-1.21.1.txt").lines() {
            let fields = row.split_ascii_whitespace().collect::<Vec<_>>();
            match fields.as_slice() {
                ["override", class, names @ ..] => {
                    t.overrides
                        .entry(*class)
                        .or_default()
                        .extend(names.iter().copied());
                }
                ["field" | "shape", class, name, spec] => {
                    let shape = match *spec {
                        "empty" => vec![],
                        "full" => geometry::full(),
                        raw => {
                            let bounds: [f64; 6] = raw
                                .split(',')
                                .map(|v| v.parse::<f64>().expect("ABI coordinate") / 16.)
                                .collect::<Vec<_>>()
                                .try_into()
                                .expect("six bounds");
                            if !geometry::valid(&bounds) {
                                continue;
                            }
                            vec![bounds]
                        }
                    };
                    t.shapes.entry(*class).or_default().insert(*name, shape);
                }
                ["base", field, id, flags, light] => {
                    t.base.insert(*field, (*id, *flags, *light));
                }
                _ => unreachable!("invalid vanilla behavior report"),
            }
        }
        t
    })
}

#[derive(Clone, Default)]
struct Settings {
    collision: Option<bool>,
    occludes: Option<bool>,
    light: Value,
}
impl Settings {
    fn vanilla(field: &str) -> Option<Self> {
        let &(_, flags, light) = abi().base.get(field)?;
        let known = flags != "?";
        let light = if let Some(lit) = light.strip_prefix("lit=") {
            Value::Lit(lit.parse().ok()?)
        } else {
            light.parse().ok().map(Value::Int).unwrap_or_default()
        };
        Some(Self {
            collision: known.then_some(flags != "empty"),
            occludes: known.then_some(flags == "solid"),
            light,
        })
    }
}

#[derive(Clone, Default)]
enum Value {
    #[default]
    Unknown,
    Int(i32),
    Real(f64),
    Enum(String, Option<usize>),
    Property(String),
    Shape(Rc<Boxes>),
    Array(usize),
    Switch(Rc<Vec<Value>>),
    Function(Rc<(Field, Vec<Value>)>),
    Config(Rc<RefCell<Settings>>),
    Lit(i32),
    Alloc(String),
    Made(Rc<(Field, Vec<Value>)>),
    Block(String),
    This,
    State,
    DefaultState(State),
    World,
    Position([i32; 3]),
    Adjacent([i32; 3]),
    Operation(String),
}
impl Value {
    fn integer(&self) -> Option<i32> {
        if let Self::Int(i) = self {
            Some(*i)
        } else {
            None
        }
    }
    fn number(&self) -> Option<f64> {
        match self {
            Self::Real(v) if v.is_finite() => Some(*v),
            Self::Int(v) => Some((*v).into()),
            _ => None,
        }
    }
    fn serialized(&self) -> Option<String> {
        match self {
            Self::Enum(s, _) => Some(s.clone()),
            Self::Int(v) => Some(v.to_string()),
            _ => None,
        }
    }
    fn boxes(self) -> Option<Boxes> {
        if let Self::Shape(v) = self {
            Some((*v).clone())
        } else {
            None
        }
    }
    fn shape(b: Boxes) -> Self {
        Self::Shape(Rc::new(b))
    }
    fn eq_known(&self, other: &Self) -> Option<bool> {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => Some(a == b),
            (Self::Enum(a, _), Self::Enum(b, _)) | (Self::Block(a), Self::Block(b)) => Some(a == b),
            _ => None,
        }
    }
}

/// A fresh evaluator per registration. Only initializer constants survive a
/// change of state. No JVM, method handles, class loaders or native calls.
struct Eval<'a> {
    scan: &'a Scan,
    seed: &'a Seed,
    settings: Settings,
    item: Option<String>,
    fields: BTreeMap<Field, Value>,
    constants: BTreeMap<Field, Value>,
    arrays: Vec<Vec<Value>>,
    frozen_arrays: usize,
    defaults: State,
    defaults_known: bool,
    state: State,
    fuel: usize,
    depth: usize,
    neighbor: Option<Neighbor>,
    arm: bool,
    budget_hit: bool,
    fork: Option<(usize, usize)>,
    ambiguous: bool,
    querying: bool,
}
impl<'a> Eval<'a> {
    fn new(scan: &'a Scan, seed: &'a Seed, fuel: usize) -> Self {
        Self {
            scan,
            seed,
            item: None,
            settings: Settings::default(),
            fields: BTreeMap::new(),
            constants: BTreeMap::new(),
            arrays: vec![],
            frozen_arrays: 0,
            defaults: State::new(),
            defaults_known: true,
            state: State::new(),
            fuel,
            depth: 0,
            neighbor: None,
            arm: false,
            budget_hit: false,
            fork: None,
            ambiguous: false,
            querying: false,
        }
    }
    fn instance(&mut self) -> Option<Rc<(Field, Vec<Value>)>> {
        let seed = self.seed;
        let method = &seed.method;
        let mut v = self
            .run(method, vec![], Some((seed.pc, seed.pos)))
            .unwrap_or_default();
        if matches!(v, Value::Unknown) {
            if let Some(f) = &self.seed.factory {
                if f.1 != "<init>" && f.2.starts_with("()") {
                    v = Value::Function(Rc::new((f.clone(), vec![])));
                }
            }
        }
        if let Value::Function(f) = v {
            v = self.invoke_function(&f, vec![])?;
        }
        if let Value::Made(m) = v {
            if m.0.0 == self.seed.class {
                return Some(m);
            }
        }
        None
    }
    fn prepare(&mut self) {
        let Some(obj) = self.instance() else {
            self.defaults_known = false;
            return;
        };
        let mut args = vec![Value::This];
        args.extend(obj.1.clone());
        if self.call(&obj.0, args).is_none() {
            self.defaults_known = false;
            self.defaults.clear();
        }
        self.ambiguous = false;
    }
    // Only fork control flow during a pure state query. Never speculate
    // during registration, construction, or static field initialization.
    fn branch(&mut self, known: Option<bool>) -> Option<bool> {
        if let Some(v) = known {
            return Some(v);
        }
        self.ambiguous = true;
        let (bits, used) = self.fork.as_mut()?;
        if *used >= 2 {
            return None;
        }
        let result = (*bits >> *used) & 1 == 1;
        *used += 1;
        Some(result)
    }
    fn light(&mut self) -> Option<u8> {
        let light = self.settings.light.clone();
        let n = match light {
            Value::Lit(n) => match self.state.get("lit")?.as_str() {
                "true" => n,
                "false" => 0,
                _ => return None,
            },
            Value::Function(f) => self.invoke_function(&f, vec![Value::State])?.integer()?,
            other => other.integer()?,
        };
        (0..=15).contains(&n).then_some(n as u8)
    }
    fn channel(&mut self, name: &str) -> Option<Value> {
        let seed = self.seed;
        self.channel_from(&seed.class, name)
    }
    fn channel_from(&mut self, start: &str, name: &str) -> Option<Value> {
        let scan = self.scan;
        let mut class = start;
        for _ in 0..32 {
            if vanilla().classes.contains_key(class) {
                if class == BLOCK {
                    break;
                }
                let owner = class.strip_prefix("net/minecraft/")?;
                if abi()
                    .overrides
                    .get(owner)
                    .is_some_and(|set| set.contains(name))
                {
                    if let Some(boxes) = abi().shapes.get(owner).and_then(|s| s.get(name)) {
                        return Some(Value::shape(boxes.clone()));
                    }
                    return geometry::vanilla(class, name, &self.state).map(Value::shape);
                }
            } else if let Some(program) = scan.behavior.classes.get(class) {
                let p = program.as_ref()?;
                let prefix = "(Lnet/minecraft/class_2680;Lnet/minecraft/class_1922;Lnet/minecraft/class_2338;";
                let suffix = match name {
                    "method_9530" | "method_9549" => {
                        "Lnet/minecraft/class_3726;)Lnet/minecraft/class_265;"
                    }
                    "method_9579" => ")Z",
                    "method_9505" => ")I",
                    _ => ")Lnet/minecraft/class_265;",
                };
                if let Some(m) =
                    p.class.methods.iter().find(|m| {
                        m.name == name && m.descriptor.strip_prefix(prefix) == Some(suffix)
                    })
                {
                    let key = (class.to_owned(), name.to_owned(), m.descriptor.clone());
                    let mut args = vec![
                        Value::This,
                        Value::State,
                        Value::World,
                        Value::Position([0; 3]),
                    ];
                    if matches!(name, "method_9530" | "method_9549") {
                        args.push(Value::Unknown);
                    }
                    return self.run(&key, args, None);
                }
            }
            class = scan.parent(class)?;
        }
        if class != BLOCK {
            return None;
        }
        match name {
            "method_9530" => Some(Value::shape(geometry::full())),
            "method_9549" if self.settings.collision == Some(false) => Some(Value::shape(vec![])),
            "method_9549" if self.settings.collision == Some(true) => self.channel("method_9530"),
            "method_9571" => self.channel("method_9530"),
            "method_25959" => self.channel("method_9549"),
            "method_9584" => Some(Value::shape(vec![])),
            _ => None,
        }
    }
    fn begin_query(&mut self) {
        self.neighbor = None;
        if let Some((_, used)) = &mut self.fork {
            *used = 0;
        }
    }
    fn shape(&mut self, name: &str) -> Option<Boxes> {
        self.begin_query();
        let value = self.channel(name)?.boxes()?;
        if self.neighbor.is_some() {
            return None;
        }
        Some(value)
    }
    fn scalar(&mut self, name: &str) -> Option<i32> {
        self.begin_query();
        let value = self.channel(name)?.integer()?;
        self.neighbor.is_none().then_some(value)
    }
    fn row(&mut self) -> Row {
        self.querying = true;
        self.begin_query();
        self.arm = false;
        let light = self.light();
        let outline = self.shape("method_9530");
        let interaction = self.shape("method_9584");
        let support = self.shape("method_25959");
        let occlusion = match self.settings.occludes {
            Some(true) => self.shape("method_9571"),
            Some(false) => Some(vec![]),
            None => None,
        };
        let skylight = self
            .scalar("method_9579")
            .filter(|v| (0..=1).contains(v))
            .map(|v| v == 1);
        let dampening = self
            .scalar("method_9505")
            .filter(|v| (0..=15).contains(v))
            .map(|v| v as u8);
        self.begin_query();
        let mut collision = self.channel("method_9549").and_then(Value::boxes);
        let mut conditional = None;
        if let Some(query) = self.neighbor {
            self.arm = true;
            self.begin_query();
            let alt = self.channel("method_9549").and_then(Value::boxes);
            if let (Some(base), Some(alt)) = (collision.take(), alt) {
                if self.neighbor == Some(query) {
                    if base != alt {
                        conditional = Some((query, alt));
                    }
                    collision = Some(base);
                }
            }
        }
        Row {
            light,
            outline,
            collision,
            occlusion,
            support,
            interaction,
            skylight,
            dampening,
            conditional,
        }
    }
}

impl Scan {
    pub(super) fn item_class(&self, class: &str) -> bool {
        let mut current = class;
        for _ in 0..24 {
            if current == "net/minecraft/class_1747" {
                return true;
            }
            let Some(next) = self.parent(current) else {
                return false;
            };
            current = next;
        }
        false
    }
    pub fn item_bindings(&self) -> BTreeMap<String, String> {
        let mut result = BTreeMap::new();
        let mut left = 1_000_000usize;
        for (id, entry) in &self.behavior.items {
            let Some(seed) = entry else {
                continue;
            };
            if left == 0 {
                break;
            }
            let fuel = left.min(8192);
            let mut eval = Eval::new(self, seed, fuel);
            if let Some(obj) = eval.instance() {
                let mut args = vec![Value::This];
                args.extend(obj.1.clone());
                if eval.call(&obj.0, args).is_some() {
                    if let Some(block) = eval.item {
                        result.insert(id.clone(), block);
                    }
                }
            }
            left -= fuel - eval.fuel;
        }
        result
    }
    /// A state-definition override and a shape override are independent.
    /// Follow the real superclass chain even when appendProperties doesn't
    /// call super. Never fill an unresolved local override from its parent.
    pub fn inherited_shapes<'a>(&'a self, owner: &str, id: &str) -> Option<&'a str> {
        let mut class = self.registered_class(owner, id)?;
        for depth in 0..32 {
            if vanilla().classes.contains_key(class) {
                return (depth == 0 || class != BLOCK).then_some(class);
            }
            if let Some(program) = self.behavior.classes.get(class) {
                let def = &program.as_ref()?.class;
                if def.methods.iter().any(|m| {
                    matches!(
                        m.name.as_str(),
                        "method_9530"
                            | "method_9549"
                            | "method_9571"
                            | "method_25959"
                            | "method_9579"
                            | "method_9505"
                    ) && m.descriptor.starts_with("(Lnet/minecraft/class_2680;")
                }) {
                    return None;
                }
            }
            class = self.parent(class)?;
        }
        None
    }

    pub fn behavior(&self, id: &str, domains: &Domains, left: &mut usize) -> Option<Behavior> {
        self.analyze_behavior(id, domains, left, false)
    }
    /// A second pass may eliminate at most two unknown guards. Only
    /// results identical on every path survive the join.
    pub fn refine_behavior(
        &self,
        id: &str,
        domains: &Domains,
        left: &mut usize,
    ) -> Option<Behavior> {
        self.analyze_behavior(id, domains, left, true)
    }
    fn analyze_behavior(
        &self,
        id: &str,
        domains: &Domains,
        left: &mut usize,
        refine: bool,
    ) -> Option<Behavior> {
        let seed = self.behavior.blocks.get(id)?.as_ref()?;
        let count = domains
            .values()
            .try_fold(1usize, |n, v| n.checked_mul(v.len()))?;
        if !(1..=4096).contains(&count) || domains.len() > 12 || *left == 0 {
            return None;
        }
        let fuel = (*left).min(32_768 + count * if refine { 4096 } else { 1024 });
        let mut eval = Eval::new(self, seed, fuel);
        eval.prepare();
        let mut result = Behavior {
            defaults: eval.defaults.clone(),
            defaults_known: eval.defaults_known,
            occludes: eval.settings.occludes,
            source: seed.class.clone(),
            ..Default::default()
        };
        let arrays = eval.arrays.len();
        eval.frozen_arrays = arrays;
        let mut boxes = 0usize;
        for i in 0..count {
            let mut index = i;
            for (k, v) in domains.iter().rev() {
                eval.state.insert(k.clone(), v[index % v.len()].clone());
                index /= v.len();
            }
            eval.ambiguous = false;
            let mut row = eval.row();
            result.ambiguous |= eval.ambiguous;
            if refine && eval.ambiguous {
                for bits in 0..4 {
                    eval.fork = Some((bits, 0));
                    eval.arrays.truncate(arrays);
                    let other = eval.row();
                    if bits == 0 {
                        row = other;
                    } else {
                        macro_rules! join {
                            ($($key:ident),*) => {$(if row.$key!=other.$key {row.$key=None;})*};
                        }
                        // A varying condition must invalidate both arms together.
                        if row.conditional != other.conditional || row.collision != other.collision
                        {
                            row.conditional = None;
                            row.collision = None;
                        }
                        join!(
                            outline,
                            interaction,
                            occlusion,
                            support,
                            light,
                            skylight,
                            dampening
                        );
                    }
                }
                eval.fork = None;
            }
            boxes += row.conditional.as_ref().map_or(0, |(_, b)| b.len());
            boxes += [
                &row.outline,
                &row.collision,
                &row.interaction,
                &row.occlusion,
                &row.support,
            ]
            .iter()
            .filter_map(|b| b.as_ref())
            .map(Vec::len)
            .sum::<usize>();
            result.rows.push((eval.state.clone(), row));
            if boxes > 65536 || eval.fuel == 0 || eval.budget_hit {
                result.incomplete = true;
                break;
            }
            eval.arrays.truncate(arrays);
        }
        *left -= fuel - eval.fuel;
        Some(result)
    }
}

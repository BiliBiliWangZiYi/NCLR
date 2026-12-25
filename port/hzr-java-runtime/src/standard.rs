//! Bindings for the small JDK surface reachable from client callbacks.
use super::{
    Bindings, Method, Result,
    Value::{self, *},
    Vm,
};

pub fn is_a(name: &str, parent: &str) -> bool {
    match parent {
        "java/lang/Number" => matches!(
            name,
            "java/lang/Integer"
                | "java/lang/Long"
                | "java/lang/Short"
                | "java/lang/Byte"
                | "java/lang/Double"
                | "java/lang/Float"
        ),
        "java/lang/CharSequence" => matches!(name, "java/lang/String" | "java/lang/StringBuilder"),
        "java/lang/Throwable" | "java/lang/Exception" | "java/lang/RuntimeException" => {
            (name.starts_with("java/lang/") && name.ends_with("Exception"))
                || matches!(
                    name,
                    "java/util/NoSuchElementException"
                        | "java/util/ConcurrentModificationException"
                )
        }
        "java/lang/IndexOutOfBoundsException" => name == "java/lang/ArrayIndexOutOfBoundsException",
        "java/lang/Iterable" if name == "java/util/ServiceLoader" => true,
        "java/util/function/Supplier" if name == "java/util/ServiceLoader$Provider" => true,
        "java/lang/Iterable" | "java/util/Collection" => {
            is_a(name, "java/util/List")
                || is_a(name, "java/util/Set")
                || matches!(name, "java/util/ArrayDeque" | "java/util/Deque" | "java/util/Queue")
        }
        "java/util/List" => matches!(
            name,
            "java/util/ArrayList"
                | "com/google/common/collect/ImmutableList"
                | "java/util/LinkedList"
                | "java/util/List"
                | "net/minecraft/core/NonNullList"
        ),
        "java/util/Set" => matches!(
            name,
            "com/google/common/collect/ImmutableSet"
                | "java/util/HashSet"
                | "java/util/LinkedHashSet"
                | "java/util/concurrent/ConcurrentHashMap$KeySetView"
                | "java/util/Set"
        ),
        "java/util/Map" => matches!(
            name,
            "com/google/common/collect/HashBiMap"
                | "com/google/common/collect/BiMap"
                | "java/util/HashMap"
                | "java/util/LinkedHashMap"
                | "java/util/EnumMap"
                | "java/util/IdentityHashMap"
                | "java/util/WeakHashMap"
                | "java/util/concurrent/ConcurrentHashMap"
                | "java/util/TreeMap"
                | "java/util/Map"
        ),
        "[Ljava/lang/Object;" => name.starts_with("[L") || name.starts_with("[["),
        _ => false,
    }
}
fn eq(vm: &Vm, l: Value, r: Value) -> bool {
    if l == r {
        return true;
    }
    let (Ok(a), Ok(b)) = (vm.obj(l), vm.obj(r)) else {
        return false;
    };
    a.class == b.class
        && (a.class == "java/lang/String" && a.text == b.text
            || a.get("#value").is_some() && a.get("#value") == b.get("#value"))
}
pub(crate) fn box_primitive(vm: &mut Vm, class: &str, value: Value) -> Result<Value> {
    let obj = if class == "java/lang/Boolean" {
        vm.intern(class, if value.boolean()? { "true" } else { "false" })?
    } else {
        vm.alloc(class)?
    };
    vm.set(obj, "#value", value)?;
    Ok(obj)
}

pub fn call(
    vm: &mut Vm,
    h: &mut dyn Bindings,
    m: &Method,
    receiver: Option<Value>,
    a: &[Value],
) -> Result<Option<Value>> {
    let (c, n, d) = (m.owner.as_str(), m.name.as_str(), m.desc.as_str());
    let o = receiver.unwrap_or(Null);
    let result = match (c, n, d, a) {
        ("java/lang/ThreadLocal", "withInitial", "(Ljava/util/function/Supplier;)Ljava/lang/ThreadLocal;", [supplier]) => {
            let tl = vm.alloc("java/lang/ThreadLocal")?;
            vm.set(tl, "#supplier", *supplier)?;
            tl
        }
        ("java/lang/ThreadLocal", "<init>", "()V", []) => Void,
        ("java/lang/ThreadLocal", "get", "()Ljava/lang/Object;", []) => {
            if let Some(v) = vm.obj(o)?.get("#value") {
                v
            } else if let Some(supplier) = vm.obj(o)?.get("#supplier") {
                let v = vm.apply(h, supplier, &[])?;
                vm.set(o, "#value", v)?;
                v
            } else {
                Null
            }
        }
        ("java/lang/ThreadLocal", "set", "(Ljava/lang/Object;)V", [v]) => {
            vm.set(o, "#value", *v)?;
            Void
        }
        ("java/lang/ThreadLocal", "remove", "()V", []) => {
            vm.obj_mut(o)?.fields.remove("#value");
            Void
        }
        ("java/lang/System", "getProperty", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", [_, default]) => {
            if *default == Null {
                vm.string("")?
            } else {
                *default
            }
        }
        ("java/lang/System", "getProperty", "(Ljava/lang/String;)Ljava/lang/String;", [_]) => {
            vm.string("")?
        }
        ("java/lang/System", "getenv", "(Ljava/lang/String;)Ljava/lang/String;", [_]) => Null,
        ("java/lang/System", "getenv", "()Ljava/util/Map;", []) => vm.alloc("java/util/HashMap")?,
        ("java/lang/System", "currentTimeMillis", "()J", []) => J(0),
        ("java/lang/System", "nanoTime", "()J", []) => J(0),
        ("java/lang/System", "lineSeparator", "()Ljava/lang/String;", []) => vm.string("\n")?,
        // Service filters inspect the guest type without loading a host class
        // or running the provider's initializer.
        ("java/lang/Class", "getName", "()Ljava/lang/String;", []) => {
            vm.string(&vm.text(o)?.replace('/', "."))?
        }
        ("java/lang/Class", "isInstance", "(Ljava/lang/Object;)Z", [value]) => {
            I(vm.is_instance(h, *value, vm.text(o)?) as i32)
        }
        ("java/lang/Class", "isAssignableFrom", "(Ljava/lang/Class;)Z", [other]) => {
            if *other == Null {
                return Err(vm.exception("java/lang/NullPointerException"));
            }
            if vm.kind(*other)? != "java/lang/Class" {
                return Err("invalid guest class".into());
            }
            I(vm.classes
                .is_a_with(vm.text(*other)?, vm.text(o)?, |name, parent| {
                    h.is_a(name, parent) || is_a(name, parent)
                }) as i32)
        }
        ("java/lang/Class", "cast", "(Ljava/lang/Object;)Ljava/lang/Object;", [value]) => {
            if *value != Null && !vm.is_instance(h, *value, vm.text(o)?) {
                return Err(vm.exception("java/lang/ClassCastException"));
            }
            *value
        }
        ("java/lang/Class", "getClassLoader", "()Ljava/lang/ClassLoader;", [])
        | ("java/lang/ClassLoader", "getSystemClassLoader", "()Ljava/lang/ClassLoader;", [])
        | ("java/lang/Thread", "getContextClassLoader", "()Ljava/lang/ClassLoader;", []) => {
            vm.intern("java/lang/ClassLoader", "guest")?
        }
        ("java/lang/Thread", "currentThread", "()Ljava/lang/Thread;", []) => {
            vm.intern("java/lang/Thread", "guest")?
        }
        (
            "java/util/ServiceLoader",
            "load",
            "(Ljava/lang/Class;)Ljava/util/ServiceLoader;",
            [class],
        )
        | (
            "java/util/ServiceLoader",
            "load",
            "(Ljava/lang/Class;Ljava/lang/ClassLoader;)Ljava/util/ServiceLoader;",
            [class, _],
        ) => {
            if *class == Null {
                return Err(vm.exception("java/lang/NullPointerException"));
            }
            if vm.kind(*class)? != "java/lang/Class" {
                return Err("invalid service type".into());
            }
            if let Some(&loader) = a.get(1)
                && loader != Null
                && loader != vm.intern("java/lang/ClassLoader", "guest")?
            {
                return Err("foreign service loader".into());
            }
            let service = vm.text(*class)?.to_owned();
            let loader = vm.named(c, &service)?;
            reload_services(vm, loader)?;
            loader
        }
        ("java/util/ServiceLoader", "reload", "()V", []) => {
            reload_services(vm, o)?;
            Void
        }
        ("java/util/ServiceLoader", "findFirst", "()Ljava/util/Optional;", []) => {
            let result = vm.alloc("java/util/Optional")?;
            if !vm.obj(o)?.elements.is_empty() {
                let first = service_instance(vm, h, o, 0)?;
                vm.set(result, "#some", first)?;
            }
            result
        }
        (
            "java/util/ServiceLoader" | "java/lang/Iterable",
            "iterator",
            "()Ljava/util/Iterator;",
            [],
        ) if vm.kind(o)? == "java/util/ServiceLoader" => {
            let it = vm.alloc("java/util/Iterator")?;
            vm.set(it, "#list", o)?;
            let token = vm.obj(o)?.get("#epoch").ok_or("missing service epoch")?;
            vm.set(it, "#epoch", token)?;
            it
        }
        (
            "java/util/ServiceLoader" | "java/lang/Iterable",
            "forEach",
            "(Ljava/util/function/Consumer;)V",
            [callback],
        ) if vm.kind(o)? == "java/util/ServiceLoader" => {
            let epoch = vm.obj(o)?.get("#epoch");
            for idx in 0..vm.obj(o)?.elements.len() {
                let value = service_instance(vm, h, o, idx)?;
                vm.apply(h, *callback, &[value])?;
                if epoch != vm.obj(o)?.get("#epoch") {
                    return Err(vm.exception("java/util/ConcurrentModificationException"));
                }
            }
            Void
        }
        ("java/util/ServiceLoader", "stream", "()Ljava/util/stream/Stream;", []) => {
            // Provider handles describe classes without running constructors.
            let service = vm.text(o)?.to_owned();
            let mut providers = Vec::new();
            for idx in 0..vm.obj(o)?.elements.len() {
                let provider = vm.named("java/util/ServiceLoader$Provider", &service)?;
                vm.set(provider, "#provider", I(idx as i32))?;
                providers.push(provider);
            }
            vm.sequence("java/util/stream/Stream", &providers)?
        }
        ("java/util/ServiceLoader$Provider", "type", "()Ljava/lang/Class;", []) => {
            let class = provider_class(vm, o)?;
            vm.intern("java/lang/Class", &class)?
        }
        (
            "java/util/ServiceLoader$Provider" | "java/util/function/Supplier",
            "get",
            "()Ljava/lang/Object;",
            [],
        ) if vm.kind(o)? == "java/util/ServiceLoader$Provider" => {
            let class = provider_class(vm, o)?;
            vm.construct(h, &class, "()V", &[])?
        }
        (
            "java/util/Optional",
            "orElseThrow",
            "(Ljava/util/function/Supplier;)Ljava/lang/Object;",
            [supplier],
        ) => {
            if let Some(v) = vm.obj(o)?.get("#some") {
                v
            } else {
                let err = vm.apply(h, *supplier, &[])?;
                return Err(super::Error::thrown(err, vm.kind(err)?));
            }
        }
        (
            "java/util/concurrent/atomic/AtomicBoolean"
            | "java/util/concurrent/atomic/AtomicInteger",
            "<init>" | "set",
            _,
            [I(v)],
        ) => {
            vm.set(o, "#atomic", I(*v))?;
            Void
        }
        (
            "java/util/concurrent/atomic/AtomicBoolean"
            | "java/util/concurrent/atomic/AtomicInteger",
            "<init>",
            _,
            [],
        ) => Void,
        (
            "java/util/concurrent/atomic/AtomicBoolean"
            | "java/util/concurrent/atomic/AtomicInteger",
            "get",
            _,
            [],
        ) => vm.obj(o)?.get("#atomic").unwrap_or(I(0)),
        (
            "java/util/concurrent/atomic/AtomicInteger",
            "incrementAndGet" | "getAndIncrement" | "decrementAndGet" | "getAndDecrement",
            _,
            [],
        ) => {
            let old = vm.obj(o)?.get("#atomic").unwrap_or(I(0)).int()?;
            let new = old.wrapping_add(if n.to_ascii_lowercase().contains("increment") {
                1
            } else {
                -1
            });
            vm.set(o, "#atomic", I(new))?;
            I(if n.starts_with("get") { old } else { new })
        }
        ("java/lang/Object" | "java/lang/Record", "<init>", "()V", []) => Void,
        ("java/lang/Object", "getClass", "()Ljava/lang/Class;", []) => {
            vm.intern("java/lang/Class", &vm.kind(o)?.to_owned())?
        }
        ("java/lang/Object" | "java/lang/String", "equals", "(Ljava/lang/Object;)Z", [x]) => {
            I(eq(vm, o, *x) as i32)
        }
        ("java/lang/Object" | "java/lang/String", "toString", "()Ljava/lang/String;", []) => {
            vm.string(&vm.display(o)?)?
        }
        ("java/lang/Enum", "<init>", "(Ljava/lang/String;I)V", [name, ordinal]) => {
            vm.set(o, "#name", *name)?;
            vm.set(o, "#ordinal", *ordinal)?;
            Void
        }
        ("java/lang/Enum", "ordinal", "()I", []) => {
            vm.obj(o)?.get("#ordinal").ok_or("enum ordinal")?
        }
        ("java/lang/Enum", "name" | "toString", "()Ljava/lang/String;", []) => {
            vm.obj(o)?.get("#name").ok_or("enum name")?
        }
        ("java/util/Objects", "requireNonNull", _, [x, ..]) => {
            if *x != Null {
                *x
            } else {
                return Err(vm.exception("java/lang/NullPointerException"));
            }
        }
        ("java/util/Objects", "equals", _, [x, y]) => I(eq(vm, *x, *y) as i32),
        ("java/lang/String", "isEmpty", "()Z", []) => I(vm.text(o)?.is_empty() as i32),
        ("java/lang/String", "length", "()I", []) => I(vm.text(o)?.encode_utf16().count() as i32),
        ("java/lang/String", "concat", _, [x]) => {
            vm.string(&format!("{}{}", vm.text(o)?, vm.text(*x)?))?
        }
        ("java/lang/String", "startsWith", _, [x]) => {
            I(vm.text(o)?.starts_with(vm.text(*x)?) as i32)
        }
        ("java/lang/String", "endsWith", _, [x]) => I(vm.text(o)?.ends_with(vm.text(*x)?) as i32),
        ("java/lang/String", "toLowerCase", _, [] | [_]) => {
            vm.string(&vm.text(o)?.to_lowercase())?
        }
        ("java/lang/String", "valueOf", _, [x]) => vm.string(&vm.display(*x)?)?,
        ("java/lang/StringBuilder", "<init>", "()V", []) => Void,
        ("java/lang/StringBuilder", "append", _, [x]) => {
            let s = vm.display(*x)?;
            vm.reserve(s.len())?;
            vm.obj_mut(o)?.text.push_str(&s);
            o
        }
        ("java/lang/StringBuilder", "toString", _, []) => vm.string(&vm.text(o)?.to_owned())?,
        ("java/lang/Math", "abs", _, [I(i)]) => I(i.wrapping_abs()),
        ("java/lang/Math", "abs", _, [J(i)]) => J(i.wrapping_abs()),
        ("java/lang/Math", "abs", _, [F(v)]) => F(v.abs()),
        ("java/lang/Math", "abs", _, [D(v)]) => D(v.abs()),
        ("java/lang/Math", "min", _, [I(x), I(y)]) => I(*x.min(y)),
        ("java/lang/Math", "min", _, [J(x), J(y)]) => J(*x.min(y)),
        ("java/lang/Math", "min", _, [F(x), F(y)]) => F(x.min(*y)),
        ("java/lang/Math", "min", _, [D(x), D(y)]) => D(x.min(*y)),
        ("java/lang/Math", "max", _, [I(x), I(y)]) => I(*x.max(y)),
        ("java/lang/Math", "max", _, [J(x), J(y)]) => J(*x.max(y)),
        ("java/lang/Math", "max", _, [F(x), F(y)]) => F(x.max(*y)),
        ("java/lang/Math", "max", _, [D(x), D(y)]) => D(x.max(*y)),
        ("java/lang/Math", "ceil", _, [D(v)]) => D(v.ceil()),
        ("java/lang/Math", "floor", _, [D(v)]) => D(v.floor()),
        ("java/lang/Math", "round", _, [F(v)]) => I((v + 0.5).floor() as i32),
        ("java/lang/Math", "round", _, [D(v)]) => J((v + 0.5).floor() as i64),
        ("java/lang/Math", "sqrt", _, [D(v)]) => D(v.sqrt()),
        ("java/lang/Math", "pow", _, [D(a), D(b)]) => D(a.powf(*b)),
        ("java/lang/Math", "sin", _, [D(v)]) => D(v.sin()),
        ("java/lang/Math", "cos", _, [D(v)]) => D(v.cos()),
        ("java/lang/Math", "tan", _, [D(v)]) => D(v.tan()),
        ("java/lang/Math", "asin", _, [D(v)]) => D(v.asin()),
        ("java/lang/Math", "acos", _, [D(v)]) => D(v.acos()),
        ("java/lang/Math", "atan", _, [D(v)]) => D(v.atan()),
        ("java/lang/Math", "atan2", _, [D(y), D(x)]) => D(y.atan2(*x)),
        ("java/lang/Math", "exp", _, [D(v)]) => D(v.exp()),
        ("java/lang/Math", "log", _, [D(v)]) => D(v.ln()),
        ("java/lang/Math", "log10", _, [D(v)]) => D(v.log10()),
        ("java/lang/Math", "toRadians", _, [D(v)]) => D(v.to_radians()),
        ("java/lang/Math", "toDegrees", _, [D(v)]) => D(v.to_degrees()),
        ("java/lang/Math", "floorMod", _, [I(x), I(y)]) => I(x.rem_euclid(*y)),
        ("java/lang/Math", "floorMod", _, [J(x), J(y)]) => J(x.rem_euclid(*y)),
        ("java/lang/Math", "clamp", _, [I(v), I(lo), I(hi)]) => I((*v).clamp(*lo, *hi)),
        ("java/lang/Math", "clamp", _, [J(v), J(lo), J(hi)]) => J((*v).clamp(*lo, *hi)),
        ("java/lang/Math", "clamp", _, [D(v), D(lo), D(hi)]) => D(v.clamp(*lo, *hi)),
        ("java/lang/Math", "PI", _, []) => D(std::f64::consts::PI),
        ("java/lang/Math", "E", _, []) => D(std::f64::consts::E),
        ("java/lang/Integer", "MAX_VALUE", _, []) => I(i32::MAX),
        ("java/lang/Integer", "MIN_VALUE", _, []) => I(i32::MIN),
        ("java/lang/Long", "MAX_VALUE", _, []) => J(i64::MAX),
        ("java/lang/Long", "MIN_VALUE", _, []) => J(i64::MIN),
        ("java/lang/Double", "MAX_VALUE", _, []) => D(f64::MAX),
        ("java/lang/Double", "MIN_VALUE", _, []) => D(f64::MIN_POSITIVE),
        ("java/lang/Double", "POSITIVE_INFINITY", _, []) => D(f64::INFINITY),
        ("java/lang/Double", "NEGATIVE_INFINITY", _, []) => D(f64::NEG_INFINITY),
        ("java/lang/Double", "NaN", _, []) => D(f64::NAN),
        ("java/lang/Float", "MAX_VALUE", _, []) => F(f32::MAX),
        ("java/lang/Float", "MIN_VALUE", _, []) => F(f32::MIN_POSITIVE),
        ("java/lang/Float", "POSITIVE_INFINITY", _, []) => F(f32::INFINITY),
        ("java/lang/Float", "NEGATIVE_INFINITY", _, []) => F(f32::NEG_INFINITY),
        ("java/lang/Float", "NaN", _, []) => F(f32::NAN),
        ("java/lang/Integer", "compare", _, [I(a), I(b)]) => I(a.cmp(b) as i32),
        ("java/lang/Long", "compare", _, [J(a), J(b)]) => I(a.cmp(b) as i32),
        ("java/lang/Double", "compare", _, [D(a), D(b)]) => I(a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal) as i32),
        ("java/lang/Float", "compare", _, [F(a), F(b)]) => I(a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal) as i32),
        ("java/lang/Integer", "toString", _, [I(v)]) => vm.string(&v.to_string())?,
        ("java/lang/Long", "toString", _, [J(v)]) => vm.string(&v.to_string())?,
        ("java/lang/Double", "toString", _, [D(v)]) => vm.string(&v.to_string())?,
        ("java/lang/Float", "toString", _, [F(v)]) => vm.string(&v.to_string())?,
        ("java/lang/Boolean", "toString", _, [I(v)]) => vm.string(if *v != 0 { "true" } else { "false" })?,
        ("java/lang/Long", "parseLong", _, [v]) => J(vm.text(*v)?.parse().map_err(|_| vm.exception("java/lang/NumberFormatException"))?),
        ("java/lang/Double", "parseDouble", _, [v]) => D(vm.text(*v)?.parse().map_err(|_| vm.exception("java/lang/NumberFormatException"))?),
        ("java/lang/Float", "parseFloat", _, [v]) => F(vm.text(*v)?.parse().map_err(|_| vm.exception("java/lang/NumberFormatException"))?),
        ("java/lang/Boolean", "parseBoolean", _, [v]) => I(vm.text(*v)?.eq_ignore_ascii_case("true") as i32),
        ("java/lang/String", "isBlank", _, []) => {
            I(vm.text(o)?.chars().all(char::is_whitespace) as i32)
        }
        (
            "java/lang/Integer"
            | "java/lang/Long"
            | "java/lang/Float"
            | "java/lang/Double"
            | "java/lang/Short"
            | "java/lang/Byte"
            | "java/lang/Character"
            | "java/lang/Boolean",
            "valueOf",
            _,
            [v],
        ) if !matches!(v, Null | Ref(_)) => box_primitive(vm, c, *v)?,
        ("java/lang/Integer", "intValue", "()I", [])
        | ("java/lang/Boolean", "booleanValue", "()Z", [])
        | ("java/lang/Float", "floatValue", "()F", [])
        | ("java/lang/Long", "longValue", "()J", [])
        | ("java/lang/Double", "doubleValue", "()D", [])
        | ("java/lang/Short", "shortValue", "()S", [])
        | ("java/lang/Byte", "byteValue", "()B", [])
        | ("java/lang/Character", "charValue", "()C", []) => {
            vm.obj(o)?.get("#value").ok_or("not boxed")?
        }
        (
            "java/lang/IllegalArgumentException"
            | "java/lang/IllegalStateException"
            | "java/lang/Exception"
            | "java/lang/RuntimeException",
            "<init>",
            _,
            [],
        ) => Void,
        (
            "java/lang/IllegalArgumentException"
            | "java/lang/IllegalStateException"
            | "java/lang/Exception"
            | "java/lang/RuntimeException",
            "<init>",
            _,
            [msg],
        ) => {
            vm.set(o, "#message", *msg)?;
            Void
        }
        (class, "clone", _, []) if class.starts_with('[') => {
            vm.sequence(class, &vm.obj(o)?.elements.clone())?
        }
        ("java/util/stream/Stream", "of", _, [v]) if vm.kind(*v)?.starts_with('[') => {
            vm.sequence(c, &vm.obj(*v)?.elements.clone())?
        }
        ("java/util/stream/Stream", "of", _, [v]) => vm.sequence(c, &[*v])?,
        ("java/util/stream/Stream", "empty", _, []) => vm.alloc(c)?,
        (
            "java/util/stream/Stream",
            "filter" | "map" | "forEach" | "anyMatch" | "allMatch" | "noneMatch",
            _,
            [cb],
        ) => {
            let mut values = Vec::new();
            let mut yes = n != "anyMatch";
            for x in vm.obj(o)?.elements.clone() {
                let r = vm.apply(h, *cb, &[x])?;
                match n {
                    "filter" => {
                        if r.boolean()? {
                            values.push(x)
                        }
                    }
                    "map" => values.push(r),
                    "forEach" => (),
                    _ => {
                        if r.boolean()? == (n != "allMatch") {
                            yes = n == "anyMatch";
                            break;
                        }
                    }
                }
            }
            match n {
                "filter" | "map" => vm.sequence(c, &values)?,
                "forEach" => Void,
                _ => I(yes as i32),
            }
        }
        ("java/util/stream/Stream", "findFirst" | "findAny", _, []) => {
            let optional = vm.alloc("java/util/Optional")?;
            if let Some(&x) = vm.obj(o)?.elements.first() {
                vm.set(optional, "#some", x)?;
            }
            optional
        }
        ("java/util/stream/Stream", "toList", _, []) => {
            vm.sequence("java/util/List", &vm.obj(o)?.elements.clone())?
        }
        ("java/util/stream/Stream", "count", _, []) => J(vm.obj(o)?.elements.len() as i64),
        ("java/util/stream/Stream", "reduce", _, [op]) => {
            let out = vm.alloc("java/util/Optional")?;
            let mut it = vm.obj(o)?.elements.clone().into_iter();
            if let Some(mut v) = it.next() {
                for x in it {
                    v = vm.apply(h, *op, &[v, x])?;
                }
                vm.set(out, "#some", v)?;
            }
            out
        }
        ("java/util/Optional", "empty", _, []) => vm.alloc(c)?,
        ("java/util/Optional", "of" | "ofNullable", _, [x]) => {
            if *x == Null && n == "of" {
                return Err(vm.exception("java/lang/NullPointerException"));
            }
            let v = vm.alloc(c)?;
            if *x != Null {
                vm.set(v, "#some", *x)?;
            }
            v
        }
        ("java/util/Optional", "isPresent" | "isEmpty", _, []) => {
            I((vm.obj(o)?.get("#some").is_some() == (n == "isPresent")) as i32)
        }
        ("java/util/Optional", "get" | "orElseThrow", _, []) => match vm.obj(o)?.get("#some") {
            Some(value) => value,
            None => return Err(vm.exception("java/util/NoSuchElementException")),
        },
        ("java/util/Optional", "orElse", _, [x]) => vm.obj(o)?.get("#some").unwrap_or(*x),
        ("java/util/Optional", "ifPresent", _, [fun]) => {
            if let Some(x) = vm.obj(o)?.get("#some") {
                vm.apply(h, *fun, &[x])?;
            }
            Void
        }
        ("java/util/Optional", "filter", _, [p]) => {
            if let Some(v) = vm.obj(o)?.get("#some")
                && !vm.apply(h, *p, &[v])?.boolean()?
            {
                vm.alloc(c)?
            } else {
                o
            }
        }
        ("java/util/Optional", "map" | "flatMap", _, [fun]) => {
            let Some(x) = vm.obj(o)?.get("#some") else {
                return Ok(Some(o));
            };
            let y = vm.apply(h, *fun, &[x])?;
            if n == "flatMap" {
                y
            } else {
                let v = vm.alloc(c)?;
                if y != Null {
                    vm.set(v, "#some", y)?;
                }
                v
            }
        }
        ("java/util/Collections", "emptyList", _, []) => vm.alloc("java/util/List")?,
        ("java/util/Collections", "emptySet", _, []) => vm.alloc("java/util/Set")?,
        ("java/util/Map", "of", _, _) if a.len() % 2 == 0 => vm.sequence(c, a)?,
        ("java/util/Collections", "emptyMap", _, []) => vm.alloc("java/util/Map")?,
        ("java/util/Collections", "newSetFromMap", _, [_]) => {
            vm.sequence("java/util/Set", &[])?
        }
        ("java/util/Collections", "synchronizedMap" | "synchronizedSet" | "synchronizedList" | "unmodifiableMap" | "unmodifiableSet" | "unmodifiableList", _, [v]) => *v,
        ("java/util/concurrent/ConcurrentHashMap", "newKeySet", _, []) => {
            vm.alloc("java/util/concurrent/ConcurrentHashMap$KeySetView")?
        }
        ("java/util/concurrent/Executors", "newSingleThreadExecutor" | "newFixedThreadPool" | "newCachedThreadPool", _, _) => {
            vm.alloc("java/util/concurrent/ExecutorService")?
        }
        ("java/util/concurrent/ExecutorService", "shutdown" | "shutdownNow" | "execute", _, _) => Void,
        ("java/util/concurrent/ExecutorService", "isShutdown" | "isTerminated", _, []) => I(1),
        ("java/util/concurrent/ExecutorService", "awaitTermination", _, _) => I(1),
        ("java/util/concurrent/ExecutorService", "submit", _, _) => {
            vm.alloc("java/util/concurrent/CompletableFuture")?
        }
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "<init>", _, _) => Void,
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "add", _, _) => I(1),
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "getInt" | "get", _, _) => I(0),
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "size", _, []) => I(0),
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "contains", _, _) => I(0),
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "clear", _, []) => Void,
        ("it/unimi/dsi/fastutil/ints/IntArrayList", "toIntArray", _, []) => {
            vm.sequence("[I", &[])?
        }
        ("java/lang/String", "replace", _, [from, to])
            if d.starts_with("(Ljava/lang/CharSequence;") =>
        {
            let s = vm.text(o)?;
            let a = vm.text(*from)?;
            let b = vm.text(*to)?;
            let count = s.matches(a).count();
            if s.len()
                .saturating_add(count.saturating_mul(b.len().saturating_sub(a.len())))
                > 65536
            {
                return Err("string limit".into());
            }
            let out = s.replace(a, b);
            vm.charge((s.len() + out.len()) as u64)?;
            vm.string(&out)?
        }
        ("java/lang/String", "split", _, [delim]) => {
            let d = vm.text(*delim)?;
            if d.len() != 1 || ".^$*+?{}()[]|\\".contains(d) {
                return Err("regex split unsupported".into());
            }
            let s = vm.text(o)?;
            let mut parts = s.split(d).take(1025).map(str::to_owned).collect::<Vec<_>>();
            if parts.len() > 1024 {
                return Err("split limit".into());
            }
            if !s.is_empty() {
                while parts.last().is_some_and(String::is_empty) {
                    parts.pop();
                }
            }
            let vals = parts
                .iter()
                .map(|s| vm.string(s))
                .collect::<Result<Vec<_>>>()?;
            vm.sequence("[Ljava/lang/String;", &vals)?
        }
        ("java/lang/String", "trim" | "strip", _, []) => {
            vm.string(&vm.text(o)?.trim().to_owned())?
        }
        ("java/lang/Integer", "parseInt", _, [v]) => I(vm
            .text(*v)?
            .parse()
            .map_err(|_| vm.exception("java/lang/NumberFormatException"))?),
        ("com/google/common/collect/Multimap", "clear", _, []) => {
            vm.obj_mut(o)?.elements.clear();
            Void
        }
        ("com/google/common/collect/Multimap", "put", _, [k, v]) => {
            let entry = vm.sequence("java/util/Map$Entry", &[*k, *v])?;
            vm.reserve(32)?;
            vm.obj_mut(o)?.elements.push(entry);
            I(1)
        }
        ("com/google/common/collect/Multimap", "entries", _, []) => {
            vm.sequence("java/util/ArrayList", &vm.obj(o)?.elements.clone())?
        }
        ("com/google/common/collect/ImmutableListMultimap", "of", _, []) => vm.alloc(c)?,
        ("com/google/common/collect/ImmutableListMultimap", "copyOf", _, [v]) => {
            vm.sequence(c, &vm.obj(*v)?.elements.clone())?
        }
        ("java/util/Map$Entry", "getKey" | "getValue", _, []) => *vm
            .obj(o)?
            .elements
            .get(usize::from(n == "getValue"))
            .ok_or("entry")?,
        ("com/google/common/collect/ArrayListMultimap", "create", _, []) => vm.alloc(c)?,
        ("java/util/List" | "java/util/Set" | "java/util/Map", "copyOf", _, [v]) => {
            vm.sequence(c, &vm.obj(*v)?.elements.clone())?
        }
        ("java/util/Arrays", "asList", _, [v]) => {
            vm.sequence("java/util/List", &vm.obj(*v)?.elements.clone())?
        }
        ("java/util/List" | "java/util/Set", "of", _, values) => {
            if d.starts_with("([L") && values.len() == 1 {
                vm.sequence(c, &vm.obj(values[0])?.elements.clone())?
            } else {
                vm.sequence(c, values)?
            }
        }
        (
            "com/google/common/collect/ImmutableList" | "com/google/common/collect/ImmutableSet",
            "of",
            _,
            _,
        ) => vm.sequence(c, a)?,
        ("com/google/common/collect/Lists", "newArrayList", _, []) => {
            vm.alloc("java/util/ArrayList")?
        }
        ("com/google/common/collect/Sets", "newHashSet", _, []) => vm.alloc("java/util/HashSet")?,
        ("com/google/common/collect/HashBiMap", "create", _, []) => vm.alloc(c)?,
        ("com/google/common/collect/Maps", "newHashMap", _, []) => vm.alloc("java/util/HashMap")?,
        ("java/util/Iterator", "hasNext", _, []) => {
            let (list, idx) = iterator(vm, o)?;
            I((idx < vm.obj(list)?.elements.len()) as i32)
        }
        ("java/util/Iterator", "next", _, []) => {
            let (list, idx) = iterator(vm, o)?;
            let v = if vm.kind(list)? == "java/util/ServiceLoader" {
                service_instance(vm, h, list, idx)?
            } else {
                *vm.obj(list)?.elements.get(idx).ok_or("iterator end")?
            };
            vm.set(o, "#index", I(idx as i32 + 1))?;
            v
        }
        _ if c.starts_with("java/util/")
            || c == "java/lang/Iterable"
            || c.starts_with("com/google/common/collect/")
            || c == "net/minecraft/core/NonNullList" =>
        {
            return collections(vm, h, c, n, o, a);
        }
        _ => return Ok(None),
    };
    Ok(Some(result))
}
// The cache is an ordinary guest object so VM cloning and GC preserve its lifetime.
fn reload_services(vm: &mut Vm, loader: Value) -> Result<()> {
    let len = vm
        .classes
        .services
        .get(vm.text(loader)?)
        .map_or(0, Vec::len);
    let token = vm.alloc("java/lang/Object")?;
    vm.set(loader, "#epoch", token)?;
    let old = vm.obj(loader)?.elements.len();
    vm.reserve(len.saturating_sub(old) * size_of::<Value>())?;
    let entries = &mut vm.obj_mut(loader)?.elements;
    entries.clear();
    entries.resize(len, Null);
    Ok(())
}

fn provider_class(vm: &Vm, provider: Value) -> Result<String> {
    let idx = vm
        .obj(provider)?
        .get("#provider")
        .ok_or("invalid provider")?
        .int()? as usize;
    Ok(vm
        .classes
        .services
        .get(vm.text(provider)?)
        .and_then(|names| names.get(idx))
        .ok_or("unknown service provider")?
        .clone())
}

fn service_instance(vm: &mut Vm, h: &mut dyn Bindings, loader: Value, idx: usize) -> Result<Value> {
    let Some(&cached) = vm.obj(loader)?.elements.get(idx) else {
        return Err(vm.exception("java/util/NoSuchElementException"));
    };
    if cached != Null {
        return Ok(cached);
    }
    let class = vm
        .classes
        .services
        .get(vm.text(loader)?)
        .and_then(|names| names.get(idx))
        .ok_or("unknown service provider")?
        .clone();
    let epoch = vm.obj(loader)?.get("#epoch");
    let provider = vm.construct(h, &class, "()V", &[])?;
    if vm.obj(loader)?.get("#epoch") != epoch {
        return Err("service reloaded during initialization".into());
    }
    vm.obj_mut(loader)?.elements[idx] = provider;
    Ok(provider)
}

fn iterator(vm: &mut Vm, o: Value) -> Result<(Value, usize)> {
    let obj = vm.obj(o)?;
    if let Some(epoch) = obj.get("#epoch")
        && vm
            .obj(obj.get("#list").ok_or("invalid iterator")?)?
            .get("#epoch")
            != Some(epoch)
    {
        return Err(vm.exception("java/util/ConcurrentModificationException"));
    }
    Ok((
        obj.get("#list").ok_or("invalid iterator")?,
        obj.get("#index").unwrap_or(I(0)).int()? as usize,
    ))
}

fn collections(
    vm: &mut Vm,
    h: &mut dyn Bindings,
    c: &str,
    n: &str,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let map = is_a(c, "java/util/Map");
    if !map
        && !is_a(c, "java/util/Collection")
        && !matches!(c, "java/util/Collection" | "java/lang/Iterable")
    {
        return Ok(None);
    }
    let v = match (n, a) {
        ("<init>", []) | ("<init>", [I(_)]) => Void,
        ("<init>", [x]) => {
            let members = vm.obj(*x)?.elements.clone();
            vm.reserve(members.len() * 16)?;
            vm.obj_mut(o)?.elements = members;
            Void
        }
        ("isEmpty", []) => I(vm.obj(o)?.elements.is_empty() as i32),
        ("size", []) => I((vm.obj(o)?.elements.len() / if map { 2 } else { 1 }) as i32),
        ("clear", []) => {
            vm.obj_mut(o)?.elements.clear();
            Void
        }
        ("stream", []) if !map => {
            vm.sequence("java/util/stream/Stream", &vm.obj(o)?.elements.clone())?
        }
        ("iterator", []) if !map => {
            let i = vm.alloc("java/util/Iterator")?;
            vm.set(i, "#list", o)?;
            i
        }
        ("add", [x]) if !map => {
            if is_a(c, "java/util/Set") && vm.obj(o)?.elements.iter().any(|y| eq(vm, *x, *y)) {
                I(0)
            } else {
                vm.reserve(32)?;
                vm.obj_mut(o)?.elements.push(*x);
                I(1)
            }
        }
        ("get", [I(i)]) if !map => match vm.obj(o)?.elements.get(*i as usize) {
            Some(x) => *x,
            None => return Err(vm.exception("java/lang/IndexOutOfBoundsException")),
        },
        ("set", [I(i), v]) if !map => {
            let old = vm
                .obj_mut(o)?
                .elements
                .get_mut(*i as usize)
                .ok_or("list index")?;
            std::mem::replace(old, *v)
        }
        ("contains", [k]) if !map => I(vm.obj(o)?.elements.iter().any(|v| eq(vm, *v, *k)) as i32),
        ("forEach", [f]) if !map => {
            for e in vm.obj(o)?.elements.clone() {
                vm.apply(h, *f, &[e])?;
            }
            Void
        }
        ("keySet" | "values", []) if map => {
            let offset = usize::from(n == "values");
            let entries = vm
                .obj(o)?
                .elements
                .iter()
                .skip(offset)
                .step_by(2)
                .copied()
                .collect::<Vec<_>>();
            vm.sequence(
                if offset == 0 {
                    "java/util/Set"
                } else {
                    "java/util/ArrayList"
                },
                &entries,
            )?
        }
        ("containsValue", [x]) if map => {
            vm.charge(vm.obj(o)?.elements.len() as u64)?;
            I(vm.obj(o)?
                .elements
                .iter()
                .skip(1)
                .step_by(2)
                .any(|v| eq(vm, *v, *x)) as i32)
        }
        ("get" | "put" | "remove" | "getOrDefault" | "containsKey", [k, ..]) if map => {
            vm.charge(vm.obj(o)?.elements.len() as u64)?;
            let pos = vm
                .obj(o)?
                .elements
                .chunks_exact(2)
                .position(|pair| eq(vm, pair[0], *k));
            let old = pos.map(|i| vm.obj(o).unwrap().elements[2 * i + 1]);
            if n == "containsKey" {
                I(pos.is_some() as i32)
            } else if n == "getOrDefault" {
                old.unwrap_or(*a.get(1).ok_or("missing default")?)
            } else {
                if n == "remove"
                    && let Some(i) = pos
                {
                    vm.obj_mut(o)?.elements.drain(2 * i..2 * i + 2);
                }
                if n == "put" {
                    let value = *a.get(1).ok_or("missing value")?;
                    if c.ends_with("BiMap")
                        && vm
                            .obj(o)?
                            .elements
                            .chunks_exact(2)
                            .enumerate()
                            .any(|(i, pair)| pos != Some(i) && eq(vm, pair[1], value))
                    {
                        return Err(vm.exception("java/lang/IllegalArgumentException"));
                    }
                    if let Some(i) = pos {
                        vm.obj_mut(o)?.elements[2 * i + 1] = value;
                    } else {
                        vm.reserve(64)?;
                        vm.obj_mut(o)?.elements.extend([*k, value]);
                    }
                }
                old.unwrap_or(Null)
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Classes, Limits};

    #[test]
    fn system_properties_and_string_helpers() {
        let mut vm = Vm::new(Classes::default(), Limits::default());
        let key = vm.string("the_sift.checkForUpdates").unwrap();
        let default = vm.string("true").unwrap();
        let value = call(
            &mut vm,
            &mut (),
            &Method::new(
                "java/lang/System",
                "getProperty",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            ),
            None,
            &[key, default],
        )
        .unwrap()
        .unwrap();
        assert_eq!(vm.text(value).unwrap(), "true");
        let blank = vm.string(" \t").unwrap();
        let result = call(
            &mut vm,
            &mut (),
            &Method::new("java/lang/String", "isBlank", "()Z"),
            Some(blank),
            &[],
        )
        .unwrap()
        .unwrap();
        assert_eq!(result, I(1));
    }
}

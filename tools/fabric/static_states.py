"""Compile synthetic 1.21.1 intermediary declarations and scan them without a JVM."""
import json
from pathlib import Path
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[2]

# Compile-only signatures. Include an item with the same path, an enum with
# unrelated field names, a field alias, and a block with conditional properties.
JAVA = """
package net.minecraft;
import java.util.function.Supplier;

class class_2769 {}
class class_2746 extends class_2769 {
    static native class_2746 method_11825(String key);
}
class class_2758 extends class_2769 {
    static native class_2758 method_11867(String key, int min, int max);
}
class class_2754 extends class_2769 {
    static native class_2754 method_11850(String key, Class<?> type);
}
class class_2741 { static class_2746 field_12484; }
class class_2689 {
    static class class_2690 {
        native class_2690 method_11667(class_2769... properties);
    }
}
class Item {}
enum Display {
    A("discard", "zig", 7), B("discard", "arc", 22), C("discard", "bar", 1);
    private final String label;
    Display(String other, String label, int weight) { this.label = label; }
    public String method_15434() { return label; }
}
class Gauge extends class_2248 {
    static final class_2754 STYLE = class_2754.method_11850("style", Display.class);
    static final class_2746 ENABLED = class_2741.field_12484;
    static final class_2746 AUX = class_2746.method_11825("aux");
    static final class_2758 LEVEL = class_2758.method_11867("level", 5, 7);
    void method_9515(class_2689.class_2690 builder) {
        builder.method_11667(STYLE, ENABLED, LEVEL, AUX);
    }
}
class Conditional extends class_2248 {
    void method_9515(class_2689.class_2690 builder) {
        if (System.nanoTime() > 0) builder.method_11667(Gauge.STYLE);
    }
}
class Register {
    static native Object block(String key, Supplier<class_2248> factory);
    static native Object item(String key, Supplier<Item> factory);
    static final Object B = block("dial", Gauge::new);
    static final Object I = item("dial", Item::new);
    static final Object C = block("conditional", () -> new Conditional());
}
"""

HELPERS = """
package fixture;
import net.minecraft.class_2248;
import java.util.function.Supplier;
class Helpers {
    enum Kind { FLAT, LIT }
    static class Flat extends class_2248 {}
    static class Borrowed extends class_2248 {}
    static class Unresolved extends class_2248 {
        void method_9515(Object builder) { throw new IllegalStateException(); }
    }
    static native Object block(String id, Supplier<class_2248> factory);
    static Object variant(String id, Kind kind) {
        Object value;
        if (kind == Kind.FLAT) value = block(id, Flat::new);
        else value = block(id, Unresolved::new);
        return value;
    }
    static Object pair(String first, String second, boolean enabled) {
        Object value;
        if (enabled) value = block(first, Flat::new);
        else value = block(first, Unresolved::new);
        return block(second, Unresolved::new);
    }
    static Object forward(String a, String b, boolean enabled) {
        return pair(a, b, enabled);
    }
    static final Object A = variant("alpha", Kind.FLAT);
    static final Object B = variant("beta", Kind.LIT);
    static final Object C = forward("one", "other", true);
    static final Object D = forward("two", "last", false);
    static final Object E = pair("ambiguous", "extra", Boolean.getBoolean("input"));
    static final Object F = block("borrowed", Borrowed::new);
}
"""

RUST = r"""
fn main() {
    let mut scan = block_states::Scan::new(std::collections::BTreeMap::from([
        ("field_12484".into(), ("powered".into(), vec!["true".into(), "false".into()]))
    ]));
    let mut borrowed = vec![];
    for arg in std::env::args().skip(1) {
        let bytes = std::fs::read(arg).unwrap();
        let name = classfile::parse_limited(&bytes).unwrap().name;
        if matches!(name.as_str(), "net/minecraft/Display" | "fixture/Helpers$Borrowed") {
            borrowed.push((name, bytes));
        }
        else { scan.scan("meter", &name, &bytes).unwrap(); }
    }
    let needed = scan.dependencies();
    for (name, data) in borrowed {
        assert!(needed.contains(&name));
        scan.scan_dependency(&name, &data).unwrap();
    }
    scan.resolve();
    let p = scan.layout("meter", "meter:dial").unwrap();
    assert_eq!(p.len(), 4);
    assert_eq!(p["style"], ["zig", "arc", "bar"]);
    assert_eq!(p["level"], ["5", "6", "7"]);
    assert_eq!(p["powered"], ["true", "false"]);
    assert_eq!(p["aux"], ["true", "false"]);
    assert!(scan.layout("meter", "meter:conditional").is_none());
    assert!(scan.layout("meter", "different:dial").is_none());
    for id in ["alpha", "one", "borrowed"] {
        assert!(scan.layout("meter", &format!("meter:{id}")).unwrap().is_empty(), "{id}");
    }
    for id in ["beta", "two", "other", "last", "ambiguous", "extra"] {
        assert!(scan.layout("meter", &format!("meter:{id}")).is_none(), "{id}");
    }
}
"""


def check(work):
    java = work / "Register.java"
    java.write_text(JAVA)
    base = work / "class_2248.java"
    base.write_text("package net.minecraft; public class class_2248 {}")
    helpers = work / "Helpers.java"
    helpers.write_text(HELPERS)
    subprocess.run(["javac", "-proc:none", "--release", "21", "-d", work, java, base, helpers], check=True)
    modules = [
        ROOT / "port/hzr-bytecode/src/classfile.rs",
        ROOT / "port/hzr-bytecode/src/flow.rs",
        ROOT / "port/hzr-export-models/src/components.rs",
        ROOT / "port/hzr-export-models/src/block_states.rs",
    ]
    rust = work / "test.rs"
    rust.write_text("".join(f"#[path={json.dumps(str(p), ensure_ascii=False)}] mod {p.stem};\n"
                            for p in modules) + RUST)
    binary = work / "test"
    subprocess.run(["rustc", "--edition=2024", "-Adead_code", rust, "-o", binary], check=True)
    classes = sorted(work.rglob("*.class"))
    for order in (classes, reversed(classes)):
        subprocess.run([binary, *order], check=True)
    print("PASS enum serialization, dependency selection, property aliases, guarded factories and conditional rejection")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(directory))

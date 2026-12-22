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
class class_2248 {}
class Item {}
enum Display {
    A("zig"), B("arc"), C("bar");
    private final String label;
    Display(String label) { this.label = label; }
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

RUST = r"""
fn main() {
    let mut scan = block_states::Scan::new(std::collections::BTreeMap::from([
        ("field_12484".into(), ("powered".into(), vec!["true".into(), "false".into()]))
    ]));
    for arg in std::env::args().skip(1) {
        let bytes = std::fs::read(arg).unwrap();
        let name = classfile::parse_limited(&bytes).unwrap().name;
        scan.scan("meter", &name, &bytes).unwrap();
    }
    let p = scan.layout("meter", "meter:dial").unwrap();
    assert_eq!(p.len(), 4);
    assert_eq!(p["style"], ["zig", "arc", "bar"]);
    assert_eq!(p["level"], ["5", "6", "7"]);
    assert_eq!(p["powered"], ["true", "false"]);
    assert_eq!(p["aux"], ["true", "false"]);
    assert!(scan.layout("meter", "meter:conditional").is_none());
    assert!(scan.layout("meter", "different:dial").is_none());
}
"""


def check(work):
    java = work / "Register.java"
    java.write_text(JAVA)
    subprocess.run(["javac", "-proc:none", "--release", "21", "-d", work, java], check=True)
    modules = [
        ROOT / "port/hzr-bytecode/src/classfile.rs",
        ROOT / "port/hzr-export-models/src/components.rs",
        ROOT / "port/hzr-export-models/src/block_states.rs",
    ]
    rust = work / "test.rs"
    rust.write_text("".join(f"#[path={json.dumps(str(p), ensure_ascii=False)}] mod {p.stem};\n"
                            for p in modules) + RUST)
    binary = work / "test"
    subprocess.run(["rustc", "--edition=2024", "-Adead_code", rust, "-o", binary], check=True)
    classes = sorted((work / "net/minecraft").glob("*.class"))
    for order in (classes, reversed(classes)):
        subprocess.run([binary, *order], check=True)
    print("PASS enum serialization, property aliases, item/block separation and conditional rejection")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(directory))

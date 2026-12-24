package nclr;

import java.lang.reflect.Modifier;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.StringJoiner;
import java.util.TreeSet;
import java.util.TreeMap;
import java.util.Arrays;
import net.fabricmc.api.ClientModInitializer;
import net.minecraft.*;
import org.objectweb.asm.ClassReader;
import org.objectweb.asm.Opcodes;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.MethodInsnNode;
import org.objectweb.asm.tree.TypeInsnNode;

/** Run on a trusted 1.21.1 Fabric installation, after all main initializers.
 * Records state domains only. No world, server, player or account data. */
@SuppressWarnings({"rawtypes", "unchecked"})
public final class StateReport implements ClientModInitializer {
    private static String property(class_2769 p) {
        var values = new StringJoiner(",");
        for (var v : p.method_11898()) values.add(p.method_11901((Comparable) v));
        return p.method_11899() + "=" + values;
    }

    public static void export(Path path, boolean vanilla) throws Exception {
        var lines = new ArrayList<String>();
        var fields = new TreeSet<String>();
        var inherited = new TreeSet<String>();
        var classes = new TreeMap<String,String>();
        var domainsByClass = new TreeMap<String,String>();
        int raw = 0;
        for (var b : class_7923.field_41175) {
            var id = class_7923.field_41175.method_10221(b);
            var definition = b.method_9595();
            var domains = new StringJoiner(" ");
            for (var p : definition.method_11659()) domains.add(property(p));
            if (vanilla) {
                domainsByClass.merge(b.getClass().getName(), domains.toString(),
                    (a, c) -> a.equals(c) ? a : "?");
                for (Class<?> c = b.getClass(); c != null && class_2248.class.isAssignableFrom(c);
                        c = c.getSuperclass()) {
                    if (classes.containsKey(c.getName())) break;
                    boolean defines = Arrays.stream(c.getDeclaredMethods()).anyMatch(
                        m -> m.getName().equals("method_9515"));
                    classes.put(c.getName(), c.getSuperclass().getName() + (defines ? " +" : " -"));
                    for (var f : c.getDeclaredFields()) {
                        if (!Modifier.isStatic(f.getModifiers()) || !class_2769.class.isAssignableFrom(f.getType())) continue;
                        f.setAccessible(true);
                        var value = (class_2769) f.get(null);
                        if (value != null) inherited.add(c.getName() + "." + f.getName() + " " + property(value));
                    }
                }
            }
            int ordinal = 0;
            for (var state : definition.method_11662()) {
                if (class_2248.field_10651.method_10206(state) != raw++)
                    throw new IllegalArgumentException("Non-contiguous state IDs for " + id);
                int index = 0;
                for (class_2769 p : definition.method_11659()) {
                    var values = new ArrayList<>(p.method_11898());
                    index = index * values.size() + values.indexOf(state.method_11654(p));
                }
                if (index != ordinal++) throw new IllegalArgumentException("State order for " + id);
            }
            lines.add(id + "\t" + b.getClass().getName() + "\t" + ordinal + "\t" + domains);
        }
        if (raw != class_2248.field_10651.method_10204()) throw new IllegalStateException("State count");
        if (vanilla) {
            for (var f : class_2741.class.getDeclaredFields()) {
                if (Modifier.isStatic(f.getModifiers()) && class_2769.class.isAssignableFrom(f.getType())) {
                    f.setAccessible(true);
                    fields.add(f.getName() + " " + property((class_2769) f.get(null)));
                }
            }
            Files.write(path.resolveSibling("vanilla-fields.txt"), fields);
            var abi = new ArrayList<String>();
            // Two abstract bases build their own properties. Use the vanilla
            // property objects themselves. A subclass overriding the face
            // predicate cannot use the all-directions default.
            var age = class_4865.class.getDeclaredField("field_22509");
            age.setAccessible(true);
            domainsByClass.putIfAbsent(class_4865.class.getName(), property((class_2769) age.get(null)));
            var faces = new TreeSet<String>();
            for (var direction : class_2350.values()) faces.add(property(class_5778.method_33374(direction)));
            if (faces.size() != class_2350.values().length) throw new IllegalStateException("Face properties");
            domainsByClass.putIfAbsent(class_5778.class.getName(), String.join(" ", faces));
            abi.add("guard " + class_5778.class.getName().replace('.', '/')
                + " method_33369 (Lnet/minecraft/class_2350;)Z");
            classes.forEach((key, parent) -> abi.add(("class " + key.replace('.', '/') + " "
                + parent.replace('.', '/') + " " + domainsByClass.getOrDefault(key, "?")).stripTrailing()));
            inherited.forEach(row -> abi.add("field " + row.replace("net.minecraft.", "net/minecraft/")));
            for (var dye : class_1767.values()) {
                if (!dye.method_7792().equals(dye.method_15434())) throw new IllegalStateException("Dye names");
                abi.add("enum net/minecraft/class_1767 " + dye.name() + " " + dye.method_7792());
            }
            // Intermediary factories often erase a concrete type to Block.
            // Record only straight-line new/dup/.../init/return sequences.
            var node = new ClassNode();
            try (var stream = class_2246.class.getResourceAsStream("class_2246.class")) {
                new ClassReader(stream).accept(node, ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
            }
            for (var m : node.methods) {
                if ((m.access & Opcodes.ACC_STATIC) == 0 || !m.desc.endsWith(")Lnet/minecraft/class_2248;")
                        || !m.tryCatchBlocks.isEmpty() || m.instructions.size() < 4) continue;
                var first = m.instructions.getFirst();
                var end = m.instructions.getLast();
                if (first instanceof TypeInsnNode type && type.getOpcode() == Opcodes.NEW
                        && first.getNext().getOpcode() == Opcodes.DUP
                        && end.getOpcode() == Opcodes.ARETURN
                        && end.getPrevious() instanceof MethodInsnNode init
                        && init.getOpcode() == Opcodes.INVOKESPECIAL && init.name.equals("<init>")
                        && init.owner.equals(type.desc) && classes.containsKey(type.desc.replace('/', '.'))) {
                    boolean simple = true;
                    for (var insn = first.getNext(); insn != end; insn = insn.getNext()) {
                        int op = insn.getOpcode();
                        if (op == Opcodes.NEW || op == Opcodes.ATHROW || op >= Opcodes.IFEQ && op <= Opcodes.RETURN
                                || op == Opcodes.IFNULL || op == Opcodes.IFNONNULL) simple = false;
                    }
                    if (simple) abi.add("factory " + node.name + " " + m.name + " " + m.desc + " " + type.desc);
                }
            }
            Files.write(path.resolveSibling("vanilla-classes-1.21.1.txt"), abi);
        }
        Files.write(path, lines);
    }

    public void onInitializeClient() {
        try {
            export(Path.of("nclr-states.tsv"), false);
        } catch (Exception e) {
            throw new IllegalStateException("Cannot export the Fabric state table", e);
        }
    }

    public static void main(String[] args) throws Exception {
        class_155.method_36208();
        class_2966.method_12851();
        export(Path.of("vanilla.tsv"), true);
    }
}

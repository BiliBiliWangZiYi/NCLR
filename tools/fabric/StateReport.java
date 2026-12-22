package nclr;

import java.lang.reflect.Modifier;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.StringJoiner;
import java.util.TreeSet;
import net.fabricmc.api.ClientModInitializer;
import net.minecraft.*;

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
        int raw = 0;
        for (var b : class_7923.field_41175) {
            var id = class_7923.field_41175.method_10221(b);
            var definition = b.method_9595();
            var domains = new StringJoiner(" ");
            for (var p : definition.method_11659()) domains.add(property(p));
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

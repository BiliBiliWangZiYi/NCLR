import javax.tools.ToolProvider;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;

public final class NCLRBridge {
    private NCLRBridge() {}

    private static native void nativeLog(String message);

    public static void bootstrap() throws IOException {
        String version = Runtime.version().toString();
        String vm = System.getProperty("java.vm.name", "unknown");
        if (!vm.contains("Zero") || Runtime.version().feature() < 26) {
            throw new IllegalStateException("Expected OpenJDK Zero with Java 26 classfile support, got " + vm + " " + version);
        }
        if (ToolProvider.getSystemJavaCompiler() == null) {
            throw new IllegalStateException("The jdk.compiler module is unavailable");
        }
        Path directory = Files.createTempDirectory(Path.of(System.getProperty("java.io.tmpdir")), "nclr-path-");
        Path file = null;
        try {
            file = directory.resolve("世界-🌍.txt");
            String expected = "NCLR UTF-8 世界 🌍";
            Files.writeString(file, expected, StandardCharsets.UTF_8);
            if (!Files.readString(file, StandardCharsets.UTF_8).equals(expected)) {
                throw new IOException("Java UTF-8 path round trip failed");
            }
        } finally {
            if (file != null) Files.deleteIfExists(file);
            Files.deleteIfExists(directory);
        }
        nativeLog("UTF-8 path round trip passed; sun.jnu.encoding="
                + System.getProperty("sun.jnu.encoding"));
        nativeLog(vm + " " + version);
    }
}

# Java Fabric runtime

## Scope

The Java runtime is a bounded, no-JIT Rust interpreter for imported client-side Fabric callbacks. It is independent of the iOS launcher and can be linked into the Horizon workspace as `hzr-java-runtime` and `hzr-fabric-runtime`.

The runtime supports the following operations.

- JVM class-file parsing with modified UTF-8, method handles, bootstrap records, exception tables and method descriptors.
- Verified instruction decoding with instruction-boundary checks for branches, switch tables, wide locals, invocation operands and exception ranges.
- A handle-based object heap with cycle-safe collection between callbacks, instruction, object, memory and call-depth budgets.
- Method dispatch, constructors, inheritance, fields, arrays, arithmetic, comparisons, exceptions, LambdaMetafactory and StringConcatFactory.
- A small standard-library surface for strings, boxing, collections, optional values, math, iterators and common Guava collection factories.
- Fabric entrypoint discovery, menu registration, extended menu codecs, payload registration and client receiver registration.
- ForgeConfigAPIPort-style configuration builders, bounded TOML application and registered config files.

The runtime deliberately exposes typed host bindings. Interpreted code cannot obtain a file descriptor, native pointer, arbitrary socket or unrestricted thread. Unsupported calls return a diagnostic with the Java method and callback trace.

## Imported package format

The generic Fabric converter stores class bytes and a lookup table under a private resource namespace.

```text
assets/<package-id>/nclr/fabric_runtime/entrypoints.json
assets/<package-id>/nclr/fabric_runtime/classes.json
assets/<package-id>/nclr/fabric_runtime/classes/<sha256-of-class-path>.class
```

`classes.json` maps the original JVM binary name to the lower-case resource file name. This keeps resource paths portable while preserving case-sensitive Java class names. Class entries are bounded during import and are accepted by the package validator only below this exact namespace with the Java class magic.

The converter continues to preserve ordinary `assets/` and `data/` resources through the existing path and content checks. It does not copy arbitrary JAR entries, scripts, native libraries or nested JARs into the runtime namespace.

Reimport the original JARs once after updating a resource-only or protocol-only installation. Those packages lack the class data needed to create menus and process input. The importer compares the original compressed members and preserves a backup when adding generated metadata to an otherwise identical package. The [launcher and loopback guide](../tools/fabric/README.md) covers the import sequence and controls.

## How a session opens a menu

1. The client reads protocol declarations and dependency versions from the enabled packages. A library can satisfy a dependency without declaring its own network protocol. See the [protocol implementation notes](fabric-mod-protocol.md).
2. The client loads registered callbacks from local packages. During configuration it binds codecs to the server's registry IDs and applies matching server configuration data to a session copy. A reconnect starts with a fresh copy.
3. When Fabric sends an extended menu request, the client invokes the registered factory with the supplied initial data. The order of `addSlot` calls maps wire indices to player and storage slots. The first full content update must match this layout. A mismatch closes the menu before any items in that update are applied.
4. Slot actions use the ordinary multiplayer click path. Button clicks and key bindings invoke the registered callbacks. The server confirms inventory and equipment changes. The headless test viewport uses the same size and input helpers as the rendered window.
5. At resource mount time the model resolver follows local base references and compatible single-material geometry for custom models. It leaves the archive intact. The fallback represents the base appearance and cannot reproduce arbitrary effects, animated contents or every variant of a Java renderer.

## Current verified scope

The regression suite includes the following checks.

- Rust unit tests for bytecode boundaries, object collection and runtime limits.
- A JDK differential test covering loops, switch tables, arrays, inheritance, records, LambdaMetafactory, string concatenation, arithmetic exceptions and index exceptions.
- Actual Traveler's Backpack 11.4.8 conversion. The package contains the runtime entrypoint descriptor, class index and hashed class files, and passes the full Horizon package validator.
- Actual Traveler's Backpack runtime registration replay. The bounded runtime discovers three extended menus, three client screens, six clientbound payloads, six receivers, six serverbound payloads and three ForgeConfigAPIPort config files.
- The live menu bridge. It performs the Fabric handshake, opens a server-selected menu, derives interleaved player and container slot mappings, applies server item-stack updates, routes screen buttons and key bindings, refreshes the custom screen after payloads, and clears state on disconnect.
- An isolated Fabric 26.3 server with Fabric API, Traveler's Backpack 11.4.8 and ForgeConfigAPIPort 26.3.1. The client imports the two mod JARs. Test inputs cover 27 and 36 storage slots, changes through item components and server configuration, survival placement, storage, equipment, touch key input and persistence after reconnect.
- An unrelated Java fixture returns two different layouts from one factory. The player slots are interleaved with storage slots. The test checks both wire mapping directions, draw commands, retrieval, a server-side item count and rejection of an undersized update after reopening.
- A JDK differential test for primitive lambda return adaptation. Boolean and integer method references are boxed according to LambdaMetafactory's instantiated method type, constructor handles return their created object, and void method references remain void.

## Deliberate boundary

The runtime connects to the live Horizon play session for a limited set of Fabric APIs. It does not load Mixin transformers, run arbitrary renderers or execute unrestricted Java. The screen bridge accepts validated draw commands and the resource bridge accepts validated models and textures. Server item and block state remain authoritative. Optional startup paths can still report unbound calls, including fluid transfer, recipe serializers and advancements. The tests above do not cover those features.

## Acceptance evidence

The loopback suite runs a headless Horizon game client against a real local Java server. It checks resolved sprites, geometry, draw commands, hit targets and server replies. These results do not verify GPU output or touch delivery on an iPhone. The launcher build separately checks the final binary symbols, runtime markers and IPA contents. For device acceptance, repeat the two-JAR flow in the launcher guide and verify the displayed textures, button placement, touch key and reconnect behavior on the phone.

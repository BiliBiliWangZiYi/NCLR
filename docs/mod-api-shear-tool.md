# Tool-aware mob shearing (ABI 1 additive extension)

The existing `MobRef::shear(host)` uses a newly created, plain vanilla shears stack. It remains unchanged for existing guests. Ports of helpers such as Touhou Little Maid instead need the actual held/enchanted item passed to shearing parts and tool-dependent loot tables.

`mob.shear_with_tool(host, &tool)` checks the normal `shears_harvest` ability after validating the supplied stack against the registry, and runs the same native shearing as a dispenser. Entity parts receive the exact stack and components; the call refuses invalid tools, unshearable or stale mobs. It neither owns nor mutates the maid's equipment: the caller must consume durability on successful return. It is server-only. This does not claim full Forge compatibility.

ABI 1 retains all old dispatch numbers and appends host import 2115 (`BackendMut::mob_shear_with_tool`). No existing callback or codec changes.

The native entity-part shearing regression exercises a custom pig that refuses plain shears and accepts a tool with damage 7 and Fortune II, checks invalid tools and the actual returned loot, and asserts the caller's stack is untouched. The integration fixture requires `HORIZON_TEST_RESOURCES` like the existing daily shearing test.

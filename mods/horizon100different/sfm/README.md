# Super Factory Manager for Horizon

A clean-room Rust rewrite of [Super Factory Manager](https://github.com/TeamDman/SuperFactoryManager)
4.34.0 for [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.3).
Not affiliated with TeamDman; the original mod's MPL-2.0 licence and copyright
travel with this port (`LICENSE`, `LICENSE-NOTICE.md`).

One package: `sfm.hmod` carries the code (`src/`) and the content (`assets/`,
`data/` — the Factory Manager, the six inventory cables and their six facades,
the water tank, the buffer, the printing press, the program disk, the label gun,
the network tool, the printing form and the two experience items, their models,
textures, recipes, loot tables, lang and creative tab).

## What works

- **The Factory Manager block** (`sfm:manager`), the **inventory cable family**
  (`sfm:cable`, `fancy_cable`, `tough_cable`, `tough_fancy_cable`,
  `tunnelled_cable`, `tunnelled_fancy_cable`), the **water tank**
  (`sfm:water_tank`), the **buffer** (`sfm:buffer`), the **program disk**
  (`sfm:disk`), the **label gun**
  (`sfm:labelgun`) and the **network tool** (`sfm:network_tool`), carried from
  the jar's own models and textures. The fancy
  variants render their connections (the pin's connecting-block template) and
  the tunnelled ones pass a capability through from the opposite side.
- **The six cable facades** (`cable_facade`, `fancy_cable_facade`,
  `tough_cable_facade`, `tough_fancy_cable_facade`, `tunnelled_cable_facade`,
  `tunnelled_fancy_cable_facade`): a cable is painted with the network tool
  (the block in the other hand is the paint; an empty hand clears) or through
  `/sfm facade` (whose spread modes the tool's keybinds would pick) and keeps
  its network membership and capabilities; the facade's
  block entity stores the painted block state, face and texture mode, which
  `/sfm facade show` reads back, and a facade can be repainted, cleared, or
  moved to another cable shape with the appearance kept.
- **The water tank** answers the fluid capability on every side with one tank
  whose capacity is its network's (`2^(n-1)` buckets over the active tanks
  touching it, upstream's formula): it is a water source that can be drained
  without ever emptying, and it refuses every fill.
- **The buffer** holds one resource kind at a time - an item stack or a fluid
  tank - and answers that kind's capability on every side; its own `resource`
  block state follows what it holds. A program reads it and fills it like any
  container, and the other kinds are refused while one is held.
- **An SFML program** runs on the manager's own tick:
  `EVERY [<n>] [GLOBAL] [+<offset>] TICKS|TICK|SECONDS|SECOND DO … END` (the number
  defaults to 1 and a `g` suffix means `GLOBAL`; the offset is the residue that fires
  on the chosen clock) (and `EVERY REDSTONE PULSE DO … END`, one
  run per rising edge of the manager's redstone power) with `INPUT`/`OUTPUT` statements —
  quantity, `EACH`, `RETAIN`, `EMPTY SLOTS IN` on an output, `SLOTS <n>` /
  `SLOTS <n>-<m>` ranges on a label access, `ROUND ROBIN BY BLOCK|BY LABEL`,
  resource ids, `*globs*` and quoted regex patterns (`"minecraft:(iron|gold)_ingot"`),
  a resource type before the id (`fluid::water`, `sfm:fluid:*:*`),
  `WITH`/`WITHOUT` tag clauses (`WITH TAG minecraft:planks`, `#tag`, `NOT`, `AND`,
  `OR`, parentheses), a comma-separated resource-limit list (each entry with its
  own quantity, retention and `WITH`), `EXCEPT`, labels (bare or quoted) and a `SIDE`
  list (absolute sides, and `LEFT`/`RIGHT`/`FRONT`/`BACK` resolved through the
  block's own `facing`) — plus `FORGET [<labels>]` (no label drops everything the inputs
  gathered; a label list drops only what those source blocks gathered), and
  `IF <condition> THEN … ELSE … END` (conditions
  `TRUE`/`FALSE`, `NOT`/`AND`/`OR` with parentheses, `REDSTONE [<comparison> <number>]`,
  and `<labels> HAS <comparison> <number> [resources] [WITH …]` with `OVERALL`,
  `SOME`, `EVERY`/`EACH`, `ONE` or `LONE`).
- **Item and fluid movement over the cable network**: a label may sit on any
  block, but the manager only reaches blocks that are a cable of its network or
  touch one (upstream's rule) - every cable variant is one member. It moves
  items through the item capability and
  fluids (in millibuckets) through the fluid capability - a cauldron or a tank
  block is a fluid source and destination like a chest is an item one. One
  trigger moves whole stacks; what a target refuses goes back into the source in
  the same transaction, so nothing is lost.
- **The disk and the gun**: a disk clicks into the manager's disk slot and
  carries the program and the labels (a broken manager gives it back); the gun
  toggles its active label on a block, pushes its labels to the manager, and has
  pull / clear / pick modes plus a contiguous-run modifier (`/sfm gun`).
- **The printing press** (`sfm:printing_press`) copies a book, map, written
  book or program disk: click it with a `sfm:form` (a wrapped reference stack,
  made with `/sfm form`, which keeps the held stack's components), an ink and
  the paper, then press it with a piston head above it.
  The paper becomes a copy of the form's inner stack (same item, same data) and
  one ink is spent; a press recipe is any carried `sfm:printing_press` file
  (`enchanted_book_copy`, `map_copy`, `written_book_copy`, `program_copy`). An
  empty-hand click takes the contents back out (paper, form, ink), a broken
  press carries them on its dropped item, and `/sfm press <x y z>` reads the
  three slots. The experience shard and goop (`sfm:xp_shard`, `sfm:xp_goop`)
  ship as items; 9 shards craft one goop. Any disks in a crafting grid reset to
  that many empty ones (the jar's `sfm:disk_reset` special recipe).

## What it does not do yet

The manager's text editor and screen, the disk menu and the gun GUI,
the form's inner-item renderer (a form shows its base model), the falling-anvil
paths that make forms and experience shards (a form is made with `/sfm form`),
the water tank's `in_water` block state (its model does not switch),
the facades' painted appearance (the client model wrapper that draws the
painted block in the cable's place is a client surface this pin does not
expose, so a facade shows its cable's model),
and the resources that are not items or fluids (energy, chemicals, redstone as a
resource). The full list is in `notes.md`.

## Using it

1. Place a **Factory Manager** and an **Inventory Cable** beside it; put a chest
   against the cable.
2. Put labels on the chests:
   `/sfm label <manager x y z> <chest x y z> a` (and `b` on the second chest).
3. Give the manager a program — `;` is a line break, because a chat line cannot
   hold one:
   `/sfm program <manager x y z> EVERY 20 TICKS DO;INPUT FROM a;OUTPUT TO b;END`
4. `/sfm show <manager x y z>` reads its state (`no_program`, `running`,
   `invalid`), its tick, its labels and what the last program tick moved.
5. Paint a cable: hold a block in mind and run
   `/sfm facade <x> <y> <z> minecraft:stone` (add `network`, `same` or
   `contiguous` for upstream's spread modes); `/sfm facade show <x> <y> <z>`
   reads the stored appearance back, and `/sfm facade <x> <y> <z> air` clears it.
6. Copy a book: place a **Printing Press** with an air gap under a
   downward-facing piston, hold the item to copy and run `/sfm form` to wrap it,
   then click the press with the form, an ink (`sfm:xp_goop` for the enchanted
   book, black dye for a map, a written book or a program disk) and the paper.
   Extend the piston and the press prints; click it empty-handed to take the
   result out. A program disk copies its program onto another disk, and any
   disks in a crafting grid reset to empty ones.
   `/sfm press <x y z>` reads its three slots.

Crafting: 16 cables from iron bars, a chest, black dye and a light weighted
pressure plate; the fancy cable from a cable (and back); the tough and tunnelled
ones from obsidian or fences around a cable or a fancy cable; a manager from
chests, cables and a repeater; a water tank from 6 iron bars, 2 water buckets and
a light weighted pressure plate (`gbg/gpg/gbg`); a network tool from a sign, a
redstone lamp, a heavy weighted pressure plate and 2 iron ingots (` LC/ SP/S  `);
a disk from 3 paper, red/green/blue dyes, a redstone block, a repeater and 2
redstone (`pbp/aRc/ede`); a printing press from an anvil, 2 iron bars, black
dye, 2 stone, a light weighted pressure plate and a piston (`pip/sas/gxg`); and
9 experience shards into one goop (shapeless).

## Building

The package is built by `cargo horizon-mod` on the hosted slice pipeline
(`ports/tools/gh-slice.sh` in the campaign, on `test/github-actions-sfm`),
which fetches the pinned SDK into `.horizon/sdk/` on first use and runs the
whole ladder: `cargo fmt --check`, clippy, the tests, `cargo horizon-mod build`
twice (byte-identical), `check`, `fits`, `tools/e2e.sh` and the inverted
`SELFTEST=1` leg. A hosted PASS is the acceptance leg; `gh-slice.sh mirror`
deploys the built `sfm.hmod`. `tools/e2e.sh` needs a game the launcher compiled
this package into, passed as `GAME=`; `SELFTEST=1` inverts one assertion so the
run must fail.

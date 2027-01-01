# CC: Tweaked for Horizon

The **three computers** of CC: Tweaked 1.121.0 on Horizon — Computer, Advanced
Computer and Command Computer — each with a terminal that runs a program: place
one, load a chunk with `/computercraft load`, and read the result with
`/computercraft screen`. A running program also **asks its neighbours**: the six
blocks beside a computer answer the package's `computercraft:peripheral`
capability, so `peripheral.call('right', 'getType')` reaches the block on the
computer's right.

One flat `.hmod` (mod API `0.2`), built by the launcher against Horizon
`7ec3f5b46c2cd06bff377e8080bffef3e7edff19` / mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`. It supersedes the retired `.hnmod`
of PR #788.

The slice list below is the slice-9 snapshot of this file; `notes.md` carries
every later slice (the current one is slice 96: an `__index` function returning a
call's result - `local inner={} local function get() return inner end local t=setmetatable({},{__index=function() return get() end}) t.a.b=1 print(inner.b)`
prints `1`, because an exactly-one-call return keeps the origin its callee
published; a multi-value return, a builtin answer or a call-local return stays
copy-local) and is the authoritative record of what is implemented and what is still a gap.

## What this slice implements

- `computercraft:computer_normal`, `computercraft:computer_advanced` and
  `computercraft:computer_command` — the jar's sixteen blockstates hold three
  computers, and all three are here: `facing` × `state` (off/on/blinking) on the
  stone template, upstream's blockstate model chain (`minecraft:block/orientable`
  with each computer's own front/side/top textures, the lit screen texture while
  running), **one** block entity type declared in code over the whole family,
  each block's own self-drop loot table, each block's own crafting recipe with
  26.3 ingredients, and one creative tab.
- A **Lua 5.2 subset** interpreter (`src/runtime.rs`): `print`, numbers, strings,
  `..`, `+ - * / % ^`, comparisons, `and`/`or`/`not`, `#`, `local`, assignment,
  `if`/`elseif`/`else`, `while`, numeric `for`, comments, `return`, blocks and
  scopes, **calls as expressions** (`print(peripheral.getType('right'))`) and the
  577 unit tests of the current subset.
- The **peripheral surface** (`src/peripheral.rs`): the `Peripheral` trait a
  block answers (its type name, its method names, one call at a time), the
  `computercraft:peripheral` `CapabilityKey`, and the six-side neighbour
  geometry relative to a computer's facing. The interpreter's
  `peripheral.getType` / `peripheral.getNames` / `peripheral.call` ask it through
  a `World` the glue supplies, so a computer with no peripheral beside a side
  answers `nil`. The package ships one probe block,
  `computercraft:peripheral_harness`, that answers the key so the path can be
  proved in game.
- The jar's two **monitor blocks** (`computercraft:monitor_normal` and
  `computercraft:monitor_advanced`) now answer that same key, so the answering
  half is proved by real upstream blocks rather than only the probe: both report
  the one type the artefact documents, and the computer's 16-column terminal
  wraps it to exactly `computercraft:mo|nitor`. Their recipes (one normal, four
  advanced), self-drop loot and generated panel art ship with the package.
- The jar's **disk drive** (`computercraft:disk_drive`) now answers that same key
  with the artefact's one type (`computercraft:drive`, wrapped to
  `computercraft:dr|ive` by the 16-column terminal) and its exact eleven method
  names from `rom/help/drives.txt`; `isDiskPresent` reads the jar's own
  `state=empty|full|invalid` signal, so a floppy inserted makes it answer `true`.
  The **floppy disk item** (`computercraft:disk`), the drive's block/recipe/loot
  and generated slot-face art ship with the package. The drive's media/audio
  methods and the physical GUI eject are recorded gaps, like the monitors'
  colour terminal.
- The jar's **speaker** (`computercraft:speaker`) answers that same key with only
  the artefact's type: `peripheral.getType()` reports `computercraft:speaker` (wrapped
  to `computercraft:sp|eaker` on the 16-column terminal), and a stone neighbour
  answers `nil`. `SpeakerPeripheral.class` exposes `getType`, `playNote`, `playSound`,
  `playAudio` and `stop` — there is **no** `getVolume`/`setVolume`; volume is an
  internal default to the artefact's sound methods, not a Lua method. The four sound
  methods and the DFPWM media events are `blocked(lua-disk-media)`. The block,
  recipe (stone, note block, redstone), self-drop loot and generated grille art ship
  with the package.
- The jar's **printer** (`computercraft:printer`) answers that same key with only
  the artefact's type: `peripheral.getType()` reports `computercraft:printer`
  (wrapped to `computercraft:pr|inter` on the 16-column terminal), and a stone
  neighbour answers `nil`. `PrinterPeripheral.class` and `rom/help/printers.txt`
  agree on nine methods (`getInkLevel`, `getPaperLevel`, `newPage`,
  `setPageTitle`, `getPageSize`, `setCursorPos`, `getCursorPos`, `write`,
  `endPage`); all nine need the Lua item/table/terminal surface and are
  `blocked(lua-item-surface)`. `startPrint`/`getPaper` are **not** artefact
  methods and are not carried. The block's `facing` × `top` × `bottom` states,
  recipe, self-drop loot and generated tray art ship with the package.
- The jar's **redstone relay** (`computercraft:redstone_relay`) answers that same
  key with `getType()`'s own javap literal: `peripheral.getType()` reports
  `computercraft:redstone_relay` (wrapped to `computercraft:re|dstone_relay` on
  the 16-column terminal), and a stone neighbour answers `nil`. It inherits ten
  `RedstoneMethods` functions (thirteen Lua names with the `Analogue` aliases),
  but each takes a `ComputerSide` the shared capability handler is never told,
  so all are `blocked(no-computer-side-redstone-access)` and none is invented.
  The block's `facing` state, self-drop loot and generated two-port art ship;
  its jar recipe needs `computercraft:wired_modem`, a later family, so it is not
  carried.
- The terminal is kept in the block entity's saved compound and drawn on the
  block's front face with the font atlas; `/computercraft screen` returns it as
  one line of JSON naming the block it read, for machines.

## Layout (SDK format)

```
horizon-mod.toml   id, version, api = "0.2", [native] pins
Cargo.toml         the port's own crate; horizon-mod-api from .horizon/sdk/
src/lib.rs         the one impl Hooks + the family's BlockEntityPart
src/family.rs      the three computers, by id and by registrar path (pure, tested)
src/peripheral.rs  the side geometry, the Peripheral trait and its key, the probe block (pure, tested)
src/monitor.rs     the two monitors' shared type, artefact method list and 16-column wrap (pure, tested)
src/drive.rs       the disk drive's type, artefact method list, presence answers and wrap (pure, tested)
src/speaker.rs     the speaker's artefact type only; all methods blocked (pure, tested)
src/printer.rs     the printer's artefact type only; all methods blocked (pure, tested)
src/relay.rs       the relay's artefact type only; all methods blocked (pure, tested)
src/runtime.rs     the pure Lua subset and terminal (pure, unit-tested)
src/commands.rs    the command surface and the JSON readout (pure, tested)
src/screen.rs      the drawn terminal's geometry (pure, tested)
assets/, data/     the carried content, with the textures generated by tools/gen_textures.py
LICENSE, LICENSE-NOTICE.md   the CCPL text and where every notice was read
```

## What it does not implement (see `notes.md`)

The ROM (105 Lua files), the shell, `require`,
the monitors' colour terminal and `monitor_touch`/`monitor_resize`
events, the drive's media/audio methods and GUI eject, the speaker's `playNote`/
`playAudio`/`stop` and its DFPWM media events, the printer's ink/paper/page methods,
turtles, pocket computers, the GUI, the advanced
computer's colour palette, the command computer's command API, and the jar's other
seven block types (lectern, `turtle_normal`/`turtle_advanced`, `cable`,
`wired_modem_full` and `wireless_modem_normal`/`wireless_modem_advanced`). A second
crate can only answer `computercraft:peripheral` through a
shared `[api]` crate publishing the trait (the pin refuses one capability name
with two handler types), so that is a recorded gap for any add-on.

## Commands

```
/computercraft load <x> <y> <z> <program>   load a chunk and boot it (any of the three)
/computercraft run <x> <y> <z>              run the loaded chunk again
/computercraft run <x> <y> <z> <program>    load this chunk and run it
/computercraft screen <x> <y> <z>           one line of JSON: the block and the terminal
/computercraft power <x> <y> <z> on|off     power the computer down/up
```

## Building and verifying

```sh
cargo test --offline                     # 575 tests, no game needed
cargo horizon-mod build                  # -> target/horizon-mod/computercraft.hmod
cargo horizon-mod check computercraft.hmod
cargo horizon-mod fits computercraft.hmod
```

The in-game legs (`tools/e2e.sh`, `tools/visual.sh`) need a game the launcher
built with this package:

```sh
ports/tools/launcher-game.sh build computercraft
eval "$(ports/tools/launcher-game.sh env computercraft)"
bash tools/e2e.sh
```

## Licence

CC: Tweaked is under the **ComputerCraft Public License 1.0.0** (`LICENSE`);
this port is a derivative under the same licence. `LICENSE-NOTICE.md` records
where each notice was read and how the "complete source, same licence"
obligation is met. Both files are inside the package. Builds, evidence and the
gap list: `notes.md` and `VALIDATION.md`.

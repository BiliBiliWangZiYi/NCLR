# Extra Disks for Horizon

A clean-room Rust port of [Extra Disks](https://github.com/ChaoticTrials/ExtraDisks)
(`1.21.1-4.0.15`, **Apache-2.0**) to [Horizon](https://github.com/horizon-rust/horizon),
Minecraft Java Edition 26.3.

**Slices 1–32: the 256k, 1024k, 4096k, 16384k, 65536k, 262144k and 1048576k item storages, plus the
creative infinite one and the 16384b, 65536b, 262144b, 1048576b and infinite fluid rungs, their
five fluid storage parts, the five chemical storage parts, the eight item storage parts, the advanced machine casing block with
the advanced storage housing item, the two withering processor items, and the storage-upgrade
recipes.** Each item rung has one storage block and one storage disk, holding
**262,144 items** (256k), **1,048,576 items** (1024k), **4,194,304 items** (4096k),
**16,777,216 items** (16384k), **67,108,864 items** (65536k), **268,435,456 items** (262144k),
**1,073,741,824 items** (1048576k) and **no capacity limit** (infinite) in up to 256 resources,
with insert, extract, contents that survive a relaunch and the
upstream refusal of an insert past capacity for the finite rungs. Breaking a block drops it with its
contents **inside the item** (the block item is a storage container, as
upstream) and placing it back restores them, clamped to capacity; an empty
block's item carries nothing (0.2.2). A **comparator** beside a block reads its
fullness (0 empty, 8 at half, 15 full), through the `signal` state the block
publishes (0.2.3). The **4096k rung** was added in 0.2.4, the **16384k rung** in
0.2.5, the **65536k rung** in 0.2.6, the **262144k rung** in 0.2.7, the **1048576k rung**
in 0.2.8, the **256k rung** in 0.2.9 and the **infinite rung** in 0.2.10: same
engine, block, disk and commands. The **fluid rungs** (`16384b`, 16,384,000 mB, in 0.2.11; `65536b`,
65,536,000 mB, in 0.2.12; `262144b`, 262,144,000 mB, in 0.2.13; `1048576b`, 1,048,576,000 mB, in 0.2.14;
`infinite`, no capacity limit, in 0.2.15): one fluid storage block per rung reaching the game's `FLUIDS` capability,
one fluid disk with its `ITEM_FLUIDS` handler, and the bucket right-click (a filled bucket pours in,
an empty one takes a bucket out). The five **fluid storage parts** (`16384b_fluid_storage_part` …
`infinite_fluid_storage_part`) are carried as inert items in 0.2.16: upstream they are Refined
Storage's crafting components, and this port has no drive or network to give them a storage
behaviour, so `/extradisks fluid disk info` refuses each by name and it carries no storage
component. The **eight item storage parts** (`256k_item_storage_part` … `infinite_item_storage_part`)
are carried the same way in 0.2.18: `/extradisks disk info` refuses each by name and it carries no
storage component, while the matching item storage disk is read by the same command. The **advanced
machine casing** block and the **advanced storage housing** item are
carried in 0.2.17: upstream they are the crafting components the storage blocks and disks return,
so neither is storage - `/extradisks info` refuses a placed casing like any other non-storage
block, and the disk command refuses the housing by name. The **two withering processors**
(`raw_withering_processor` and `withering_processor`) are carried in 0.2.19 as inert items: they
carry no storage component and the disk command refuses them by name, while the infinite item
storage disk is read by the same command (the differential). The **withering processor's smelting
recipe** is carried in 0.2.20: one raw processor cooks into one withering processor in a furnace
(200 ticks, 0.5 experience), the jar's only recipe that needs nothing from Refined Storage. The
**storage-upgrade recipes** are carried in 0.2.21: the jar's own `extradisks:upgrade_recipe`
crafting kind matches a storage container with the next rung's storage part and moves the
container's stored resources onto the upgraded result (the 1024k … infinite item block upgrades,
each proved in game; the recipes whose base alternatives are only Refined Storage's items cannot
match here). The **fluid container upgrades** are carried in 0.2.22: the 65536b … infinite fluid
block and fluid disk upgrades whose base lists name this port's own fluid containers, proved in
game with a 1,000 mB payload moved from a 16384b container onto the upgraded result.
The **five chemical storage parts** (`65536b_chemical_storage_part` … `infinite_chemical_storage_part`)
are carried as inert items in 0.2.23: upstream they are Refined Storage's crafting components, the pin
knows no chemical resource, so `/extradisks disk info` refuses each by name and it carries neither
storage component, while the infinite item storage disk is read by the same command (the differential).
The **jar's 12 translations** (`de_de` … `zh_tw`) are carried verbatim beside `en_us` in 0.2.24: the
game overlays the selected locale on `en_us`, so a player reading Russian sees the Russian names the
jar ships where they exist (the chemical family has no Russian line in the jar, so those names stay
English - the per-key fallback). The **item capability** is answered in 0.2.25: the storage block
exposes its contents as the game's `ITEMS` handler, so a hopper above it pushes items in and a
hopper below pulls them out, with the same hopper pair over a vanilla barrel as the differential.
The **storage menu** opens in 0.2.26: right-clicking the block shows a two-slot menu (an insert
slot beside a take-all slot) over the same storage, and the clicks move a stack in and out, with
a vanilla barrel's menu as the differential. The menu's **slot rules** land in 0.2.27: the insert
slot refuses a stack the block cannot take (the storage full beyond the list's offers, or a
257th resource), while the list slots keep giving a stack even from a full block. The
**storage list** lands in 0.2.28: one take-only slot per stored resource (a 9 x 6 grid, up to
54 of them), each offering a stack of its own resource and count, so a player takes the
resource they choose. The **list's paging** lands in 0.2.29: the screen draws a previous and a
next arrow beside the page's number, a press on one is a menu button the client sends to the
server, and the page lives in the block's saved data, so every resource past the 54th is
reachable from the menu (the storage keeps up to 256). The **search box** lands in 0.2.30:
the menu draws a text field over the list, a click focuses it, and the typed filter (a
case-insensitive substring of the item id) narrows the list and its page count, sent to
the server as a payload and kept in the block's saved data while the menu is open. The
**sort control** lands in 0.2.31: the screen draws a sort button beside the search box,
and a press cycles the list between the storage's own order, count order (most items
first) and id order; the mode lives in the block's saved data, so it survives closing
the menu. The **fluid storage menu** lands in 0.2.32: a fluid storage block opens its
own menu too (an insert slot where a bucket exchanges with the tank, beside a take slot
that offers one bucket of the tank's first fluid), so the fluid a block holds can be
handled from a GUI, not only by a bucket right-click and the commands. The
**stored-fluid list** lands in 0.2.33: the fluid menu lists every stored fluid, one
bucket offer per slot in the tank's order, so a tank holding several fluids is read
and taken from one by one instead of only its first. The priority
half of upstream's panel stays unported (there is no network to prioritise).

```text
/extradisks info <x> <y> <z>                      what the block holds
/extradisks insert <x> <y> <z> <item> <count>     put items in (admin: no inventory)
/extradisks extract <x> <y> <z> <item> <count>    take items out (into the inventory)
/extradisks disk info                             the held storage disk
/extradisks disk insert|extract <item> <count>    put in / take out of it
/extradisks fluid info <x> <y> <z>                what the fluid block holds
/extradisks fluid insert|extract <x> <y> <z> <fluid> <count>
/extradisks fluid disk info|insert|extract ...    the held fluid disk
```

Right-click the block to open its storage menu: put a stack in the insert slot
and it is stored; the list beside it offers a stack of each stored resource in
its own slot, taking one hands it back, the search box above it narrows the
list to the resources whose id contains what you type, and the sort button
beside the box cycles the list between the storage's order, count and id.
A fluid storage block opens its own menu: a bucket in the insert slot pours
into the tank, and the list offers one bucket of each stored fluid.
Breaking it
drops the block item carrying its contents; place that item to get them back.

## What is not here yet

The chemical storage ladder and the remaining storage
upgrades (the item and chemical disk upgrades, whose base alternatives are
Refined Storage's disks only), the other
**recipes** (all but the processor smelting and the carried upgrades need Refined
Storage's own items), the **network** (the block is standalone storage, not a
Refined Storage node), the rest of upstream's GUI (its sorting/priority panel)
and the energy use. The full list is in
[`notes.md`](notes.md#gaps--deviations-slice-1).

## Install

`extradisks.hmod` is one file and carries both halves: the content (`assets/`,
`data/` — the block, the disk item, models, textures, lang, loot, creative tab)
and the code (`src/`, compiled by the launcher against the pinned game build).
Put it in the launcher's mod list and play. It is built for Horizon
`7ec3f5b46c2cd06bff377e8080bffef3e7edff19` with horizon-mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0` (SDK/API `0.2`).

## Build and test

Everything runs in this folder; the SDK is fetched into `.horizon/sdk/` by the
first `cargo horizon-mod` command and is never packed.

```sh
CARGO_INCREMENTAL=0 cargo test                        # the pure modules' 59 tests
CARGO_INCREMENTAL=0 cargo clippy --all-targets -- -D warnings
cargo fmt --check
rm -f Cargo.lock                                      # see notes.md, trap 5
CARGO_INCREMENTAL=0 cargo horizon-mod build           # -> target/horizon-mod/extradisks.hmod
cp target/horizon-mod/extradisks.hmod ./extradisks.hmod
cargo horizon-mod check extradisks.hmod               # the registry's own check
cargo horizon-mod fits extradisks.hmod --build 7ec3f5b46c2cd06bff377e8080bffef3e7edff19
```

`tools/e2e.sh` is the in-game scenario. The slice pipeline is hosted (Tier G primary) on the
author repository's `test/github-actions-extradisks` branch:

```sh
ports/tools/gh-slice.sh prepare extradisks    # branch + adapted workflow, pushed
ports/tools/gh-slice.sh dispatch extradisks   # RUN_ID
ports/tools/gh-slice.sh watch-bg extradisks <run-id>
ports/tools/gh-slice.sh await extradisks <run-id>
ports/tools/gh-slice.sh mirror extradisks <run-id>
```

The workflow runs the ladder and the full harness (`PASS` + `EXIT:0`) plus the inverted
`SELFTEST=1` leg, which must fail (`EXIT:1`). A local leg runs the script directly:
`bash tools/e2e.sh` (with `GAME`/`CTL`/`RES` exported, as `launcher-game.sh env` does).

## Licence

Apache-2.0 (the original mod's licence, read from its `neoforge.mods.toml`); see
[`LICENSE`](LICENSE) and [`LICENSE-NOTICE.md`](LICENSE-NOTICE.md), both inside the
package. The port is a rewrite from the mod's observed behaviour, its data files
and its public documentation — no Java code is translated.

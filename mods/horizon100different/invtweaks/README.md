# Inventory HUD Tweaks — Horizon port

A clean-room Rust port of **Inventory Tweaks - ReFoxed** by **LobsterJonn** (current maintainer),
with credit to MutantGumdrop, Yuitakaa, StanleyMines, Landmaster (original author), JimeoWan and
Kobata. Upstream: <https://github.com/JDKDigital/InvTweaksRefoxed> (analysed at commit
`e441747c289b46376980f03f3858a5269c1397ad`). Upstream licence **Apache-2.0**; this port is
Apache-2.0 too (`LICENSE`, `LICENSE-NOTICE.md`).

## What this slice does

Inventory Tweaks' mechanics are reached as chat commands, because the pinned Horizon SDK has no
stamped client→server keybind action. The server rule is the same as upstream's:

- `/invtweaks sort` — condense partial stacks of the same item up to that item's reported
  maximum stack size (`ItemsHost::max_stack_size`), then reorder the acting player's **main
  inventory (slots 9–35)** into item-id order (upstream's `MOD` sort order), leaving the
  **hotbar (slots 0–8)** locked, matching upstream's default `D /LOCKED` rule. The merged stack
  keeps the source stack's components; a totals guard restores the inventory if a write
  refuses or counts would change.
- `/invtweaks throw <item:id>` — upstream's **ThrowAll** (Ctrl+Shift+drop a stack throws every
  stack of that item in the same inventory). Every matching stack in the player's inventory,
  hotbar included, is taken out of its slot and thrown from the player's eyes with `drop_stack`.
  Other items keep their slots, a refused toss returns its untouched stack to its own slot, and
  a guard checks that only the target item was removed before the command reports success.
- `/invtweaks quickstack` — upstream's **QuickStack** (the button on an open container). Stacks in
  the player's main inventory (hotbar locked) are moved into the open container's own slots only
  where that slot already holds the same item, up to the slot's room; a non-matching item stays.
  The menu's player-inventory slots are skipped, and both sides are written in one transaction.
- `/invtweaks sortcontainer` — upstream's **external / under-cursor sort** (`PacketSortInv`). The
  open container's own slots are reordered into item-id order in one transaction (all sources
  cleared, then every saved stack written to its destination), leaving the player's inventory and
  hotbar untouched; a totals guard catches any lost or duplicated stack.
- `/invtweaks container <low-high>` — upstream's per-container `ContOverride.sortRange`: write a
  container slot range that `/invtweaks sortcontainer` must confine itself to. Slots outside the
  range keep their stacks and the whole-container totals guard still runs.
- `/invtweaks other <grid>` — upstream's `/OTHER` fallback (`Ruleset.compiledFallbackRules`):
  set the order the main inventory fills in when sorting, as an upstream grid spec (`A1-C9`,
  `D9-A1`, `A1-C9v`, …). Upstream normalises every fallback spec to the whole player grid, so
  the spec only decides the order, never the set; the hotbar stays locked here.
- `/invtweaks lock <slot>` — write a per-world `rules.txt` that marks a main slot (9–35) `/LOCKED`.
  The line also accepts upstream's grid spelling (`A1-B2` is slots 9, 10, 18, 19); a bare number
  keeps this port's slot meaning. `/invtweaks sort` then leaves that slot and its stack untouched
  while the other main slots still sort and condense; the totals and condensing guards continue
  to cover only the movable slots.
- `/invtweaks freeze <slot>` — mark a main slot (9–35) `/FROZEN`. Upstream's
  `Sorting.lockedPlayerSlots` merges `/FROZEN` into `/LOCKED`, so a frozen slot is excluded from
  the sort and condense, from quick-stack sources and from throw-all targets; the existing totals
  and condense guards are unchanged.
- `/invtweaks rules` — read the locked, frozen, container range and `/OTHER` back from the rules
  file (a parsed chat reply).
- `/invtweaks help` — list the commands.

The rules are pure, unit-tested functions in `src/runtime.rs`; `src/lib.rs` is the thin game
adapter. See `notes.md` for the coverage table, the in-game transcript and every gap.

## Not in this slice

The quick-stack and sort **GUI buttons** and the three keybinds are replaced by commands;
auto-refill, the GUI buttons and the JEI plugin are **not ported**. The config-driven rules
(`/LOCKED`, `/FROZEN`, the `/CONTAINER` range and `/OTHER`) are ported through the per-world
`rules.txt` above; the `A1-C9` grid syntax is ported for `/OTHER` and for the `/LOCKED`/`/FROZEN`
lines. Each gap is recorded in `notes.md` with the reason (no stamped surface, client-only
state, or deliberately out of scope). The default `CREATIVE` sort order needs a client-only
creative-tab order the server hook cannot read, so the port uses upstream's `MOD` order instead.

## Build and check

Built against the campaign pin `ee172b7b26ebc080a62d0914363e5e3c4de68c84` (mixins
`4b21053b491513f3991272cca1898e39889de06c`, game 26.4.1). The SDK is fetched into `.horizon/sdk/` by any
`cargo horizon-mod` command and is never packed.

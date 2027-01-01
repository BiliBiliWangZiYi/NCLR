# DimStorage for Horizon — the chest and the tank

The **dimensional chest**: a 54-slot inventory shared by every chest on the same public
frequency (default `public / 1`), opened through a vanilla 9×6 container menu and persisted in the
world. The **dimensional tank**: one 16,000 mB fluid per frequency, shared by every tank on its
channel, filled and drained with buckets, also persisted; since **0.2.4** every transfer commits
to the channel's one balance before it reports success, a drained channel cannot be restored by a
stale saved tank, and a fill that does not fit is refused whole before anything moves; since
**0.2.5** a channel the world cannot create (a new frequency at the store's channel cap) is refused
before the bucket moves, and a store write that is refused is never mistaken for the tank's balance;
since **0.2.6** the chest side of that refusal holds too: a put into a new frequency at the cap is
refused whole, a refused chest write is never reported as stored, and a chest on a refused channel
keeps its own items (unshared) until a channel frees; since **0.2.10** a frequency can be owned by
the player who made it (`/dimstorage own`), a channel change keeps that owner, and only the owner
(or an operator) may retune it; since **0.2.11** a tank placed into water is waterlogged (its
declared `waterlogged` state, set from the fluid at the placement position as upstream's
`SimpleWaterloggedBlock` does), while the bucket path still moves exactly one bucket on its
channel; since **0.2.12** a tank can be locked (`/dimstorage lock <pos>`, the headless stand-in for
upstream's screen button): a locked tank refuses every bucket transfer through it and its channel
stays unchanged, and only the frequency's owner or an operator may toggle the lock; since
**0.2.13** another player's frequency refuses the bucket click on a tank (upstream's `canAccess`
in `useItemOn`): the bucket, the tank and its channel stay unchanged and the player is told why,
while the owner's own tank takes the bucket; since **0.2.14** the same rule gates the chest's
headless transfer commands: `/dimstorage put` and `/dimstorage take` on another player's
frequency are refused with the message and touch neither the store nor the hand, while the
owner's own chest takes the same commands; since **0.2.15** it gates the `/dimstorage info`
readout too: another player's frequency (chest or tank) refuses it with the message and prints
no readout, while the owner's own block still prints it; since **0.2.16** it gates the block
break as upstream's `onDestroyedByPlayer` does: a survival break of a chest or tank on another
player's frequency is refused (the block and its contents stay), creative is excepted, and the
owner's own break proceeds and drops its frequency item; since **0.2.17** the **dimensional
tablet** is shipped: a sneak-click on a chest binds it to that chest's frequency (a sneak-click
elsewhere toggles autocollect), a right-click in the air opens the bound channel's 54 slots as a
remote menu whose clicks commit to the shared store, and it collects its configured items from
the player's inventory into the channel; since **0.2.18** that remote menu's click kinds are
complete: a right-click splits a stack and places one back, a shift-click quick-moves in both
directions, and a left-click swaps the cursor with another kind of stack; since **0.2.19** the
tablet's collect list is read from its config file `config/dimstorage-server.toml` (upstream's
`Config.DimTablet.allow_list`, which defaults to the upstream list when the file is missing or the
key absent, an explicit empty list collects nothing, and a changed file is re-read); since
**0.2.20** `/dimstorage add` and `/dimstorage remove` edit that list in game (the item in the main
hand is added or removed, upstream's `DimCommands`), so a player needs no file access; since
**0.2.21** `/dimstorage list` prints the list and `/dimstorage removeAll` empties it (the same
`DimCommands`), and the collect rule follows the emptied file at once; since **0.2.22** the
`/dimtablet` root is registered beside `/dimstorage` as the same command family (upstream's own
root, with `/dimstorage` a redirect to it upstream), so every command answers under both roots;
since **0.2.23** an empty bucket on a waterlogged tank takes that water first: the hand becomes a
water bucket and the `waterlogged` property clears, the channel unchanged (upstream's
`SimpleWaterloggedBlock` pickup, which the glass template cannot provide at the engine level),
while the same empty-bucket click on a non-waterlogged tank still drains the channel as before;
since **0.2.24** the tank opens its own menu (`dimstorage:dim_tank`, upstream's `DimTankMenu` /
`ScreenDimTank`): a click the bucket path does not consume opens the tank's screen over the
channel's contents, whose data slots carry the amount, capacity and fluid id the screen draws on
upstream's carried GUI (the pin's menu types need one container slot, which the screen hides);
since **0.2.25** that screen carries the owner, lock and auto-eject buttons (upstream's
`FrequencyScreen` widgets at their own coordinates beside the tank's panel): a press toggles the
same saved state `/dimstorage own|lock|eject` set, the lock refuses every bucket transfer until it
is pressed again, and the button labels read the state back through the menu's data slots; since
**0.2.26** it carries the rest of `FrequencyScreen`: the frequency text field beside them shows the
tank's channel and takes typed digits and the editing keys while it has the focus, and its Change
button retunes the tank to the typed channel (keeping the frequency's owner, through the same
queued path `/dimstorage channel` uses); since **0.2.27** the chest's own 54-slot
menu is access-gated too (the pin's `container_opened` hook, upstream's `canAccess` in
`BlockEntityFrequencyOwner.useItemOn`): another player's frequency refuses the menu with the
message and opens no container screen, while a public frequency or the owner's own chest opens
and takes a deposit; since **0.2.28** `/dimstorage lock` works on a chest as well as a tank, and
a locked chest's menu is refused with its message (upstream's locked chest closes its item
handler; the menu that exposes the inventory is this port's refusal point) while a locked tank
keeps its screen (its lock button lives on it) and the same chest after unlocking opens and takes
a deposit; since **0.2.29** the chest's own screen carries the same frequency widgets as the
tank's (owner, change and lock buttons over a channel field, upstream's `FrequencyScreen` on
`ScreenDimChest`): a press toggles the chest's saved lock or moves its frequency between the
player and public, the field's Change retunes it, and the menu's data slots carry the state the
widgets draw; since **0.2.30** that screen carries upstream's `PanelScreen` settings toggle, the
20 × 20 button at the panel's right edge: the widgets start hidden (the chest's menu opens with
the settings closed, as upstream's `isOpen = false` does), a press slides them out and another
slides them back, and a hidden widget takes no press; since **0.2.31** the tank's screen carries
the same toggle (the same `PanelScreen` on `ScreenDimTank`): its owner, change, lock and
auto-eject widgets and its channel field start hidden too, a toggle press reveals them and
another hides them, and a press on a hidden widget reaches nothing; since **0.2.32** the tank's
in-world renderer draws its channel's fluid inside the tank's shell (upstream's
`DimTankRenderer`): the fluid rises with the amount, from nothing when the channel is empty to
the rim at 16,000 mB, and the client copy it draws from is the block entity's update tag;
since **0.2.33** the chest's in-world renderer draws it too (upstream's `DimChestRenderer`):
its own chest model turned to the block's facing, a lid that turns up as the chest's `open`
state turns on, and a status indicator (red locked, blue owned, green public), all from the
model layers the port registers; the opaque cube model that used to hide the renderer is
replaced by an empty model, so the chest you see is the renderer's; since **0.2.34** the
indicator's three states are proven in game: the lamp reads green on a public chest, red
while it is locked, green again once unlocked and blue once it is owned, while a vanilla
chest at the same cell carries none of them, and the lamp row each colour draws is the
tested mapping from colour to texture row; since **0.2.35** a tank placed into a channel
that already holds fluid draws it at once (its first tick syncs the client copy), where
before the renderer showed an empty tank until the channel's contents changed.

- Upstream: DimStorage 9.1.1, `Edivad99/DimStorage`, AGPL-3.0-only.
- Native package version **0.2.36** (supersedes 0.2.35, 0.2.34, 0.2.33, 0.2.32, 0.2.31, 0.2.30, 0.2.29, 0.2.28, 0.2.27, 0.2.26, 0.2.25, 0.2.24, 0.2.23, 0.2.22, 0.2.21, 0.2.20, 0.2.19, 0.2.18, 0.2.17, 0.2.16, 0.2.15, 0.2.14, 0.2.13, 0.2.12, 0.2.11, 0.2.10, 0.2.9, 0.2.8, 0.2.7, 0.2.6, 0.2.5, 0.2.4, 0.2.3, 0.2.0/0.2.1 and the retired
  `.hnmod` 0.1.0), built against Horizon `c666da0` / mixins `4b21053b` for 26.3.
- Class/tier: content · machines.
- **Local-only** until the maintainer approves publishing (ARCHITECTURE.md §8). The licence
  allows redistribution under AGPL-3.0 with the complete corresponding source.

## Layout

| Path | What it is |
|---|---|
| `horizon-mod.toml` | the manifest and the only identity: `api = "0.2"`, `side = "both"`, the SDK pin under `[native]` |
| `Cargo.toml` | one crate; its only dependency is `horizon-mod-api` from `.horizon/sdk/` |
| `src/lib.rs` | the one `#[mod_api::horizon_mod] impl Hooks` |
| `src/support.rs` | the game glue: the chest's and the tank's block entity Parts, the store files, break/explosion accounting, the bucket path, the commands |
| `src/runtime.rs` | the pure truth (frequency, the 54-slot store, the merged store, the tank store, the menu data, the tank's and chest's buttons, frequency field and settings panel, the tank renderer's fluid box, the chest renderer's lid and indicator, the two file codecs, the access rules), with its 86 tests |
| `assets/dimstorage/`, `data/dimstorage/` | the carried content (block, items, models, textures, recipes, loot, tags, advancements, lang, creative tab) |
| `FINDINGS.md` | the upstream behaviour analysis |
| `notes.md` | scope, hook map, gaps, the migration record and the verification evidence |
| `tools/e2e.sh` | the in-game scenario, kept for a launcher-built game |
| `LICENSE`, `LICENSE-NOTICE.md` | the AGPL text and the provenance notice, **inside** the package |

## Build and verify

Hosted is the pipeline (Tier G primary): the whole ladder and the in-game leg run in the author
repo's workflow on `test/github-actions-dimstorage`, and a hosted PASS is the slice's acceptance
leg.

```sh
ports/tools/gh-slice.sh prepare dimstorage     # test branch = author main + these bytes + workflow
ports/tools/gh-slice.sh dispatch dimstorage    # prints RUN_ID and ROUTE_DECISION
ports/tools/gh-slice.sh watch-bg dimstorage <run-id>
ports/tools/gh-slice.sh await dimstorage <run-id>
ports/tools/gh-slice.sh mirror dimstorage <run-id>

cargo horizon-mod check dimstorage.hmod
cargo horizon-mod fits dimstorage.hmod --build nightly
```

`cargo fmt --check` (never `--all`: the fetched SDK is a path dependency), `cargo test` and
`cargo clippy --all-targets -- -D warnings` are the compile gate the hosted ladder runs;
`cargo horizon-mod build` packs, it does not compile. The built `.hmod` is copied from
`target/horizon-mod/` to this directory — that file is the deliverable.

The in-game scenario in `tools/e2e.sh` places four chests in an Overworld arena at y=100: two share
`public / 1`, one is on `public / 2`, one on `public / 3`; a vanilla barrel is the differential
control. It deposits 8 diamonds through the menu, withdraws one, checks isolation and the barrel,
then caps the tank channel and refuses the 17th bucket, drains a bucket with the clock frozen,
removes the sibling tank before its next tick and relaunches to prove the channel kept exactly the
drained amount (read from the block's own compound and the store), all before a final relaunch.
It then grows the store's own file to its 4,096-channel cap, relaunches, and crouch-clicks a full
bucket into a tank on a channel the store has never known: the tank stays empty, the bucket stays
full and the player is told why, while the same click after retuning to a known channel lands at
16,000 mB and creates no channel; the tank's own menu then opens on a click, its title, its block
and its 36 player slots read back from the screen, with the channel readout captured as a frame,
and the screen's lock button is clicked at its upstream coordinates: the tank then refuses a
water bucket (the channel and the bucket unchanged), and the second click lets the same bucket
land; the eject and owner buttons toggle their state too; the chest's screen buttons are clicked
at the same coordinates: two lock presses toggle the chest's lock back off, one press then refuses
the chest's menu with its message, and the owner and change widgets move its frequency; the
settings toggle is then pressed: the panel starts closed so a press on the hidden lock does
nothing, the revealed lock locks, and closing the panel again makes the next press inert. The
chest renderer leg captures the same view empty, closed, open and closed again: the lid band
grows on open while the body band stays, and a vanilla chest at the same distance draws none of
the dimstorage model's neutral grey (its wood-brown is asserted present, so the band is its).
The indicator leg reads the chest's lamp by colour after each command: green public, red
locked, green again unlocked and blue owned, with the body band unchanged and a vanilla chest at
the same cell carrying none of the three.
`SELFTEST=1|tank|capacity|transfer|channel|own|lock|ownput|tablet|tabletclick|tabletconfig|tabletadd|tabletlist|dimtabletalias|waterlog|waterpickup|tankmenu|tanklock|tankfreqfield|chestgate|chestlock|chestlockbutton|chestpaneltoggle|tankpaneltoggle|tankrenderer|chestrenderer|chestindicator` flips one assertion each and must fail. The script
expects a **launcher-built** game (`GAME=`, optional `CONTROL_GAME=`), which this machine provides:
`ports/tools/launcher-game.sh build dimstorage` then `run --step e2e`; see `notes.md`.

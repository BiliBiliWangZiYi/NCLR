# MineColonies for Horizon — slices 1–28

A Horizon port of [MineColonies](https://github.com/ldtteam/minecolonies): **a town hall founds a
colony, its citizens take jobs that tick in the world** — a farmer, a lumberjack, a miner, a guard,
a cook, a sawmill carpenter, a stonemason, a builder and a courier, each in **its own building,
with its trade tool and its food requested from the colony**, the colony's **happiness** moves
with their hunger and their meals, **a raid marches on it in three waves** its guard fights, and
`/minecolonies colony|citizen|job|building|requests` configures it.
The **scythe** itself is a working tool now: a player's right click harvests the mature crop it
points at and wears it.

Delivered as **one flat SDK package**: [`minecolonies.hmod`](minecolonies.hmod) 0.2.30 — `horizon-mod.toml`
(api `0.2`, `side = "both"`, `capabilities = ["registries"]`, `[native]` pinned to
`c666da0`/`4b21053b`), `src/` (the Rust), `assets/` and `data/` (the blocks, the item and the citizen
entity type) and the licence files. Install it and place the town hall; `/minecolonies colony info`
shows the colony.

## What this port does

- **Founding.** Placing `minecolonies:blockhuttownhall` founds a colony named `<you>'s Colony`
  with you as its owner, a 64-block (4-chunk) radius, and the whole record saved with the town
  hall. Placing it where a colony would be too close (under
  `max(minColonyDistance, initialColonySize) × 16` = 128 blocks, measured horizontally), or where
  you already own a colony, is refused before the block appears. `/minecolonies colony rename`,
  `… colony radius <chunks>`, `… colony info`.
- **Citizens.** `/minecolonies citizen hire [name]` recruits a citizen into the colony;
  `/minecolonies citizen list` shows the roster.
- **Jobs.** `/minecolonies job assign <citizen> farmer|lumberjack|miner|guard|cook|sawmill|stonemason|builder|deliveryman`,
  each stepping once per 40 ticks on the roster's own cadence:
  - **farmer** — needs a `minecolonies:blockhutfarmer`; walks to a mature crop inside the colony,
    harvests it and leaves it replanted; the colony counts the crop.
  - **lumberjack** — needs a `minecolonies:blockhutlumberjack`; finds a tree inside the colony,
    walks to it and fells **every connected log**
    from the top down, leaving the leaves; the logs go into the colony's chest and the colony counts
    them; the stump's soil gets a sapling back **when the chest holds one**.
  - **miner** — needs a `minecolonies:blockhutminer` (the mine); sinks a **1×1 shaft** straight
    down from where it stands, one block per step, never into bedrock, water or lava, never past the
    colony, and every drop goes into the colony's chest.
  - **guard** — needs a `minecolonies:blockhutguardtower`; finds the nearest **hostile** mob inside
    the colony within its search, walks to it and strikes it with its sword, and the colony counts
    the kill. It is the first job whose target is an entity.
  - **cook** — needs a `minecolonies:blockhutcook` (the Dining Hall); the colony's chest is its
    pantry: three `minecraft:wheat` there bake one `minecraft:bread` back into it, and the colony
    counts the meal (`job info` reads `N meals baked`). It needs no hand tool.
  - **sawmill** (upstream's first crafter; the job is labelled *Carpenter*, as upstream labels
    it) — needs a `minecolonies:blockhutsawmill`; the colony's chest is its workbench: one
    `minecraft:oak_log` becomes four `minecraft:oak_planks` back into it, and the colony counts
    each craft (`job info` reads `N items crafted`). It needs no hand tool.
  - **stonemason** (the crafter family's second hut) — needs a `minecolonies:blockhutstonemason`;
    the colony's chest is its workbench: one `minecraft:cobblestone` and one `minecraft:sand`
    become one `minecraft:sandstone`, eight `minecraft:sandstone` and one
    `minecraft:ender_pearl` become **eight** `minecraft:end_stone` (counts on both sides),
    one `minecraft:cobblestone` and one `minecraft:prismarine_shard` become one
    `minecraft:prismarine`, one `minecraft:stone_bricks` and one shard become one
    `minecraft:prismarine_bricks`, and one `minecraft:cobblestone` and one `minecraft:red_sand`
    become one `minecraft:red_sandstone` (the jar's own recipes), the first the store can run,
    and the colony counts each craft. It needs no hand tool.
  - **builder** (upstream's mason of structures) — the first job with no hut of its own: it
    raises the colony's **standing huts**. It walks to the nearest one and builds its ring: one
    wall block of the hut's own id from the colony's chest per step, eight to a ring. `job info`
    reads the ring and the level (`0/8 built, level 1`, `4/8 built, level 1`, `8/8 built, level
    2`); the eighth block raises the hut one level and the colony's claim follows the new
    level's radius. The jar's `blueprints/**` are All Rights Reserved art the port may not
    carry, so the ring is the port's documented stand-in for the schematic.
  - **deliveryman** (upstream's *Courier*) — needs a `minecolonies:blockhutdeliveryman` (the
    Courier's Hut): it carries what a citizen asked for from the colony's chest to the citizen,
    when the citizen's own store search cannot reach the chest. It walks to the requester and
    hands the item over (a tool into the hand, a meal eaten). It never serves itself: its own
    hunger is a delivery another courier carries, so a colony with one courier leaves a hungry
    courier hungry.
  A job is **refused** while its building is not standing inside the colony, `/minecolonies job info`
  reports the building as `present` or `missing`, its **level** when present, **and the tool in
  the citizen's hand**, and **breaking the hut** takes the building with it.
- **The Warehouse.** `minecolonies:blockhutwarehouse` is a colony building with **no job of its
  own** (upstream: *"There are no workers assigned to the Warehouse, but Couriers use the
  Warehouse."*). It is a **27-slot container** on its block entity, and it is the courier's
  **second source**: a delivery is taken from the colony's chest first, and from the Warehouse
  when the chest holds none. With the chest empty and the Warehouse holding one scythe, the
  courier takes it from the Warehouse and the request clears; with the Warehouse emptied too the
  request stays open. Right-clicking the Warehouse opens **its own storage window** (titled
  *Warehouse*, the racks' 27 slots over your inventory): what you move into a rack slot is what
  the courier can take, and the window reads the same store after it is closed and re-opened.
- **Tools and requests.** Every working job that uses a tool needs its **trade tool** in its single
  held slot — the farmer a `minecolonies:scythe`, the lumberjack a `minecraft:iron_axe`, the miner a
  `minecraft:iron_pickaxe`, the guard a `minecraft:iron_sword` (the cook, the sawmill and the
  stonemason use none). Without it the worker **does not work** and the colony records a request;
  `/minecolonies requests` reads
  `1 request: Bo needs minecraft:iron_axe` (or `requests: none`). One tool in the colony's chest is
  taken into the citizen's hand, the request clears, and the job runs.
- **Crafting requests.** A tool the port carries a recipe for is asked for as a **crafting
  request** (`StandardRequests$AbstractCraftingRequest`): the colony's crafter (the sawmill) reads
  the recipe's ingredients from the colony's chest and makes the tool into it. The scythe's
  carried recipe takes two `minecraft:iron_ingot` and two `minecraft:stick`; with the ingredients
  in the chest the sawmill crafts the scythe and the courier puts it in the farmer's hand, and
  with one ingredient short the request stays and nothing is made. The request reads the same
  line as a tool request, `1 request: Bo needs minecolonies:scythe`.
- **Food and hunger.** A citizen has a **saturation** (full 60), spends one point per work tick,
  and at **zero** stops working and asks the colony for food the way it asks for a tool:
  `/minecolonies requests` reads `1 request: Bo needs minecraft:bread`, and one bread from the
  colony's chest is eaten, the citizen reads full again, the request clears and the job runs.
  `job info` prints the saturation (`saturation 46/60`, `saturation 0/60 (hungry)`).
- **Happiness.** The colony has one saved mood, **0–10** (upstream's `MAX_HAPPINESS`), shown by
  `colony info` as `happiness 9/10`. A fed citizen's work recovers a point; the work tick that
  starves a citizen costs one; a meal gives it back. Upstream averages per-citizen weighted
  modifiers; this port keeps the one colony value those modifiers move.
- **Raids.** `/minecolonies colony raid` starts a raid on the colony: **three waves of three
  raiders** (`minecraft:zombie`; upstream's own raider types are jar art the port may not carry)
  around the town hall. `colony info` reads `raid 1/3`, `2/3`, `3/3`; the guard fights the
  raiders as it fights any hostile and the colony counts its kills; when a wave falls the next
  spawns, and the last wave's fall ends the raid (`no raid`) and costs the colony **one
  happiness**. The raid is saved with the colony, so it survives a relaunch.
- **Colony growth from buildings.** Placing a hut claims the chunks of the hut's chunk ± the
  building's claim range at the hut's level (1 at levels 1–3 and 2 at 4–5; 2 at level 1 and 3
  above for the guard tower), skipping every chunk farther than `maxColonySize` (20 chunks) from
  the colony centre: `colony info` grows from `64 blocks (4 chunks)` to cover the claim and never
  passes `320 blocks (20 chunks)`, and the manager is told `All land within <range> chunks of
  <building> has been claimed.` The colony is one square, so it grows to the farthest claimed
  chunk rather than upstream's union of claim boxes.
- **Building levels.** Every hut's marker saves a level (1–5), a ring progress and `/minecolonies
  building upgrade <hut> [level]` raises it (the builder's manual stand-in): the claim is
  re-derived from the new level's radius, so a farmer's hut four chunks out keeps the 80-block
  colony at levels 2–3 and widens it to 96 blocks at level 4. `job info` prints the level
  (`farmer's hut present, level 4`). A hut saved before levels existed reads level 1.
- **The scythe in a player's hand.** Right-clicking with `minecolonies:scythe` harvests the mature
  crop the crosshair points at (within 4.5 blocks), leaves it replanted at age 0, and wears the
  scythe one point. An immature crop, a crop already replanted, or one beyond the reach is left
  alone, and the scythe does not wear.
- **The request GUI.** `/minecolonies requests open` opens a menu titled **Requests** with one
  row per open request (the item the citizen needs). A click on a row cancels that request: the
  row leaves the menu and the request is not reopened until the citizen's need changes or it gets
  what it asked for. With no requests the same command opens the same menu with no rows.
- **The citizen's request window.** `/minecolonies citizen open <name>` opens the same titled
  **Requests** menu for one citizen: only that citizen's open requests are listed, one row each.
  A click on a row cancels it exactly as the colony window's click does, and the window keeps
  listing that citizen's requests. A citizen with no request opens the titled menu with no rows.
- **Pickups.** A dropped item entity inside the colony is a **pickup request**:
  `/minecolonies requests` reads `1 request: pickup minecraft:iron_ingot`, and the colony's
  courier (the town hall itself, on one round per work interval) carries it into the colony's
  chest and clears the request. An item dropped outside the colony opens no request and stays on
  the ground. The courier waits out the item's vanilla pickup delay, and what the chest cannot
  hold stays on the ground.
- **Deliveries.** A worker that needs an item but stands farther than 16 blocks from the colony's chest (outside its store search) cannot take it itself: its request is a **delivery** (`StandardRequests$DeliveryRequest`), and the colony's courier (the **deliveryman**) walks to it and hands the item over from the colony's stores: the chest first, then the **Warehouse**. With no courier employed the item stays in the store and the request stays open. The request reads the same line as the others, `1 request: Bo needs minecolonies:scythe`. A **meal** is eaten, not handed: a hungry worker's bread delivery feeds it (its saturation is restored and the request clears), so a courier delivering to a hungry farmer leaves it fed, not holding a bread it never eats. A **courier** is never its own servant: `delivery_request` skips its own row, so a courier's own hunger is a delivery the colony's *other* courier carries (with one courier it stays hungry).
- **Persistence.** The colony, its roster (each citizen's job and **saturation**), its happiness,
  its job counters, its open requests (and the cancellations), and the tool in a citizen's hand
  are saved with the world, and the jobs resume after a relaunch. A level-scoped colony index keeps every founded colony's id, name, owner and
  centre, so a town hall in an unloaded chunk still counts for the 128-block and one-colony-per-player
  rules (upstream keeps a per-world colony list).

## What this port does not do

The other ~32 jobs, the building schematics (`blueprints/**`), the research tree, the colony and
citizen UIs, the rest of the request system (pickup priorities, the request priorities), the mod's own raider
types (the raid itself runs, with vanilla raiders), permissions and world-gen colonies are **not
implemented** — see
[`notes.md`](notes.md#gaps-stated-not-hidden) and its coverage table.
The citizen draws with its villager template's model; its own texture is generated but a renderer
for it is a later slice.

## Licence

The **code is GPL-3.0-only** (the same v3 terms as the original MineColonies code), with the source in
this repository — see [`LICENSE`](LICENSE) and [`LICENSE-NOTICE.md`](LICENSE-NOTICE.md), both of
which also travel **inside** `minecolonies.hmod`. MineColonies' **assets are All Rights Reserved**,
so **none were copied**: every texture and model here is generated by
[`tools/gen_assets.py`](tools/gen_assets.py) from the palette recorded in
[`notes.md`](notes.md), and is this port's own work under the GPL-3.0.

## Building and testing

The slice pipeline is **hosted** (GitHub Actions on the author repo, branch
`test/github-actions-minecolonies`); no cargo/build/test/e2e runs on the dev host. The workflow runs
fmt, clippy, unit tests, the package twice (byte-identical), `cargo horizon-mod check` and `fits`,
the full in-game e2e (phases A–AG) and the inverted `SELFTEST=1` leg, then uploads the package:

```sh
ports/tools/gh-slice.sh prepare minecolonies
ports/tools/gh-slice.sh dispatch minecolonies      # prints ROUTE_DECISION + RUN_ID
ports/tools/gh-slice.sh watch-bg minecolonies <run-id>
ports/tools/gh-slice.sh await minecolonies <run-id>
ports/tools/gh-slice.sh mirror minecolonies <run-id>   # logs, shots, and the deployed .hmod
```

The family inversions (`TOOL_SELFTEST=1`, `MINER_SELFTEST=1`, `HUT_SELFTEST=1`,
`FOUNDING_SELFTEST=1`, `SATIETY_SELFTEST=1`, `SCYTHE_SELFTEST=1`, `GUARD_SELFTEST=1`,
`COOK_SELFTEST=1`, `SAWMILL_SELFTEST=1`, `STONEMASON_SELFTEST=1`, `HAPPINESS_SELFTEST=1`,
`RADIUS_SELFTEST=1`, `LEVEL_SELFTEST=1`, `BUILDER_SELFTEST=1`, `RAID_SELFTEST=1`,
`REQUESTS_SELFTEST=1`, `CITIZEN_SELFTEST=1`, `PICKUP_SELFTEST=1`, `DELIVERY_SELFTEST=1`,
`WAREHOUSE_SELFTEST=1`, `EAT_SELFTEST=1`, `OWN_SELFTEST=1`, `WAREHOUSE_MENU_SELFTEST=1`) can be
dispatched as `-f selftest_name=<name>` (`scythe` for the scythe's, `guard` for the guard's, `cook`
for the cook's, `sawmill` for the sawmill's, `stonemason` for the stonemason's, `happiness` for the
happiness rule's, `radius` for the colony claim's, `level` for the building level's, `builder`
for the builder's, `raid` for the raid's, `requests` for the request GUI's, `citizen` for the citizen window's, `pickup` for the
pickup's, `delivery` for the delivery's, `warehouse` for the Warehouse's, `eat` for the delivered meal's, `own` for the courier's own hunger, `warehouse_menu` for the Warehouse's own window); the workflow's
inverted leg requires the run to
fail at the printed `(selftest… must fail)` marker.

The carried content is regenerated, never edited, and no asset byte comes from the jar:

```sh
python3 tools/assemble_content.py --check
python3 tools/gen_assets.py --check
python3 tools/check_provenance.py
```

## Migration from the retired `.hnmod`

0.1.1 was an `.hnmod` (submission #951, closed) whose code, helpers and embedded content lived in
`mixins/minecolonies/`. The retired artifacts, and the proof that `src/runtime.rs` is byte-identical
to the bundle's `runtime.rs`, are in
[`../_shared/evidence/minecolonies/legacy/`](../_shared/evidence/minecolonies/legacy/README.md);
the recipe, the helper → hook table and the new gaps are in
[`notes.md`](notes.md#migration-to-the-sdk-format).

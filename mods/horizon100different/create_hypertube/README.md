# Create: Hypertube for Horizon

Ride through glass tubes between two entrances. This is a Rust port of
[Create: Hypertube](https://github.com/PedroRok/CreateHypertubes) (Apache-2.0)
for [Horizon](https://github.com/horizon-rust/horizon), Minecraft 26.3.

## What this slice does

- **Hypertube** — place a line of tubes; they join along one axis and draw as
  glass where they connect.
- **Hypertube Entrance** — place it looking along the line you want to travel.
  Stand in the cell behind its mouth and it pulls you in.
- **Travel** — the ride carries you along the run at **0.5 blocks a tick** (the
  jar's speed at its minimum powered speed), and leaves you 1.5 blocks past the
  entrance at the far end. A run shorter than two tubes does nothing, and
  anything that is not a tube (a wall, air) ends the run where it stands.
- **Exit momentum** — a finished ride leaves you with the jar's exit velocity:
  `lastDir * max(speed, 1)` (`TravelManager.finishTravel`), 1.0 blocks a tick
  along the last travel direction at the minimum speed, so you shoot out of the
  far mouth instead of stopping dead at the teleport's zero motion. An escape
  ends the ride through the same `finishTravel`; its forced exit takes
  `lastDir` from your look, so you are carried on where you are looking.
- **Corner runs** — a run may turn: each tube is followed along the axis its
  own state names, and where it turns the path is the jar's bezier curve
  between the two straight parts (`BezierConnection`: control points 0.4 of
  the chord along each end's travel direction), so an L of tubes carries you
  round the corner on a curve and out past the far entrance.
- **Curved tube renderer** — the corner's curve is drawn too: the jar renders
  each bezier connection as a glass tube (`BezierTextureRenderer`, four segments
  around the curve), and this port draws the same four-sided tube as unlit
  geometry along every corner near you (a content block has no block entity to
  render itself).
- **Every living traveller** — a villager, a cow or any other living entity in the
  mouth rides too, as the jar's default `BLACKLIST` mode says: only
  `minecraft:wither` and `minecraft:ender_dragon` are refused. A spectator, and
  anyone holding sneak, are not pulled.
- **The entity-list config and tag** — `config/create_hypertube-server.toml`
  carries the jar's `entityListMode` (`TAG_ONLY`, `WHITELIST`, `BLACKLIST`,
  `TAG_WITH_BLACKLIST`), `entityWhitelist` and `entityBlacklist`, and the
  carried `create_hypertube:traveller_entities` tag is what the tag modes read.
- **The speed multiplier** — `speedMultiplier` in the same server config is
  applied where the jar applies it: to the tube's kinetic speed, before its
  speed curve. At this port's stand-in 16 rpm, `2.0` rides at
  `travel_speed(32)` = 0.5667 blocks a tick (not twice the 0.5: the curve's first
  term is already saturated), and `0.5` rides slower.
- **Suction particles** — an entrance with a traveller standing in its mouth
  emits the jar's `create_hypertube:suction_particle`, drawn from the carried
  sprite set and moved by its own provider: it accelerates toward the entrance
  and fades in and out.
- **Suction sound** — the same entrance loops the jar's `create_hypertube:suction`
  sound (`sounds.json` and both carried `.ogg`s) while the traveller stays in
  the mouth, and stops it when the mouth empties.
- **Travelling sound** — while you ride, the jar's travelling loop plays
  (`create_hypertube:traveling`, whose only sound is `wind_tunnel.ogg`) and
  follows you along the run; it stops when the ride ends.
- **Detached camera** — while you ride, the camera is drawn from the run's own
  path behind you instead of from your eyes (the jar's detached camera), and it
  returns to you when the ride ends.
- **Escape key** — while you ride, holding the jar's escape key
  (`key.hypertube.tube_escape`, left shift by default) charges the jar's hold
  and lets you out of the tube: the ride ends where you are, you keep the
  exit's momentum along your look, and the camera returns to you. With no ride
  under way the key does nothing.
- **The entrance's own states** — the jar's entrance also carries
  `has_block_in_front` (a block in the cell opposite its facing), `locked` (its
  manual lock: a redstone edge toggles it, and a locked entrance takes only a
  sneaking traveller while an unlocked one refuses the sneak) and `waterlogged`
  (water flowing in fills the entrance instead of replacing it).
- **Tube collision** — a tube is the jar's thin solid box along its axis
  (`HypertubeBlock.SHAPE_*`), so you cannot walk through it; while you ride, the
  port empties it for you with the pin's player collision exclusions (set on
  both the server and client halves), as the jar empties it for an entity
  carrying its travel tag.
- **The entrance's own collision** — an entrance is solid where the jar's
  `HyperEntranceBlock.getShape` reaches: a box 7 px past its cell on the mouth
  side (where a traveller stands to be pulled), full in the other two axes, and
  its face follows the entrance's `facing`.
- **Travel damage immunity** — a finished ride leaves you one hit of immunity
  for the jar's travel window (2 s, `finishTravel`'s `hypertube_immunity` and
  `LAST_TRAVEL_TIME`): the first damage after it is zeroed
  (`ModServerEvents.onEntityHurt`), and while you are still riding nothing
  hurts you at all. A travelling player also breaks no block
  (`ModServerEvents.playerBreakBlock`).

Both blocks are craftable (copper, glass, iron, a hopper), and in
the creative menu under *Create: Hypertube*.

## What it does not do yet

- **No kinetic power.** Create's rotation network is not linkable, so an
  entrance always runs at its minimum powered speed and **accelerators are not
  ported**.
- **No junctions or splitters** — a junction block and the smart-tube
  attachments are not ported; the corner's bezier path and its curved tube
  renderer are carried.
- **Only part of the client half**: no swim pose (the pin has no entity-pose
  write); the suction particles and sound, the travelling sound, the detached
  camera, the escape key and the curved tube renderer are carried.
- **The other server config keys** (the two stress impacts and
  `tubeCollision`) are not carried: there is no kinetic network to stress, and
  the extra collision the jar adds along bezier curves is not carried (the
  tube's own solid box is, and a corner is a path, not a block-entity filler).

The full list, with the reasons, is in [`notes.md`](notes.md); the upstream
behaviour it was built from is in [`FINDINGS.md`](FINDINGS.md).

## Install

One file: `create_hypertube.hmod`. It is the flat SDK package — the blocks, the
models, the textures, the recipes, the loot tables and the code all travel
inside it.

## Build it yourself

The package is built by the SDK's own tool, which fetches the pinned SDK into
`.horizon/sdk/` on first use:

```sh
cargo test                        # the pure travel rules and the glue's tests
cargo horizon-mod build           # -> target/horizon-mod/create_hypertube.hmod
cargo horizon-mod check create_hypertube.hmod
cargo horizon-mod fits create_hypertube.hmod --build 7ec3f5b    # the pin
```

Building a **game** that carries it and running the in-game checks is the hosted
pipeline's job (`ports/tools/gh-slice.sh prepare/dispatch/mirror create_hypertube`
on `test/github-actions-create_hypertube`), which builds the pin game with the
launcher, runs `tools/e2e.sh` and uploads the logs and the package artifact;
[`VALIDATION.md`](VALIDATION.md) keeps the earlier transcripts.

## Licence

The port's code and the carried assets are Apache-2.0, as upstream's are: see
[`LICENSE`](LICENSE) and [`LICENSE-NOTICE.md`](LICENSE-NOTICE.md). The original
art and audio belong to their author, "Rok".

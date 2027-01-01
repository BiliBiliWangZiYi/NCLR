# Freecam for Horizon

Control your camera separately from your player. A [Horizon](https://github.com/horizon-rust/horizon)
native mod ported from the [Freecam](https://modrinth.com/mod/freecam) mod
([MIT](https://github.com/MinecraftFreecam/Freecam)).

While the freecam is active your view flies freely — through walls, at any
speed — while your player stays where they were. Tripod cameras let you keep
up to nine saved spots and jump between them.

## Keys

| Key | Action |
| --- | --- |
| `F4` | Toggle the freecam (rebindable in Options > Mods) |
| `F4` + `1`–`9` | Open tripod camera n (keeps its spot when closed) |
| Reset key + `1`–`9` | Reset tripod camera n to the player (rebindable; unbound by default) |

The same movement keys fly the camera (the player's are taken while
detached), `Left Ctrl` sprints, the mouse turns the camera, and `F5` is
ignored while detached so it cannot disturb the view.

## Settings (Options > Mods > Freecam)

- **Flight mode** — `Default` flies at exactly the set speed; `Creative`
  eases into its target with momentum, like vanilla creative flight.
- **Horizontal / vertical speed** — 0.25× to 8×.
- **Initial perspective** — where the camera starts: first person (just in
  front of the eyes), third person (4 blocks behind), or mirrored.
- **Show player** — draw your own body while detached.
- **Disable on damage** — return the camera when the player is hurt.
- **Freeze player** — the player's whole simulation tick is skipped while
  detached: no gravity, no momentum, no drift. A tick that drives the player
  runs anyway, so a bot's held keys (Baritone) or a stick's push keep
  working with the camera away — and so does the bot's mining or building
  in place, whose clicks and dig progress run on the game's tick, which no
  freeze holds.
- **Interaction** — `Off` (the player neither digs nor places), `Camera`
  (target and interact from the camera, while a click of your own is down),
  or `Player` (the game's own ray). With `Camera`, every interaction you
  make — attack/break (mining progress included), use/place and pick — is
  attempted at whatever the camera's ray hits, along its whole flight, even
  far past the player's own reach; the integrated server may reject what is
  too far from the player, in which case the block snaps back. Only the
  keyboard, mouse and pad count as your hand: clicks from the agent source
  (horizon-ctl, a script, a driving bot) keep the game's own targeting
  whatever the setting, so bots dig and place where they look.
- **Notify / Notify tripods** — the on-screen toasts, per camera kind.

Settings are stored per install through Horizon's mod settings.

## Install

Freecam needs a Horizon Nightly, not the stable release: it is a native
`.hmod` pinned to one Nightly build (`[native] horizon` in
`horizon-mod.toml`), and the launcher builds it against that build's
signed SDK. Install `freecam-0.4.0.hmod` from the release page through
the launcher's mod browser, or build it yourself:

```sh
cargo horizon-mod build    # writes target/horizon-mod/freecam.hmod
```

**Multiplayer:** some servers disallow freecam-style camera movement.
Check the server's rules first. While detached your player stays where it
was; with Interaction `Off` (the default) it cannot dig or place.

## Development

The mod's logic lives in `src/lib.rs` — the brain: state machine, movement,
settings and messages, with no game types — which doubles as this
repository's tested library (`cargo test`) and as the crate the helpers
reach as `freecam::`. The files in `src/mixins/` are small helpers that
bridge the game to it; each holds one function, injected into the game at
the point its `[[native.mixin]]` row in `horizon-mod.toml` names, by
[horizon-mixins](https://github.com/horizon-rust/horizon-mixins), where it
compiles inside the game's own module.

```sh
cargo test                                          # the brain's tests
cargo horizon-mod build                             # pack target/horizon-mod/freecam.hmod
cargo horizon-mod check target/horizon-mod/freecam.hmod
```

`horizon-mod.toml` pins the exact Horizon and horizon-mixins revisions
the helpers were written against (`[native] horizon` / `mixins`). After
moving the pin, re-check every target in the new source: function
signatures drift (0.4.0 at `7ec3f5b4` reads settings through
`Game::setting`, where 0.3.x used the then-wider `stored_setting`), and
`horizon-mixins plan` against a pristine checkout of the pinned Horizon
names any target that no longer resolves.

## Ported from the original

- The static-velocity motion (diagonal spread, sprint's 1.5×, speeds as
  blocks per tick), and the creative flight's easing as the port's take on
  vanilla's momentum.
- Tripods: spots kept per slot, the active one moved to the player on reset,
  idle ones forgotten, the flown freecam spot discarded when a tripod opens,
  the `Opening/Closing/Reset camera %s` toasts.
- Damage and world-close exits; the close is silent, the tripods forget.
- The dummy input on entry (the player's held fly keys are dropped so they
  do not walk on), and the view-kind remember/restore around the detach.
- The camera-side interaction goes past the original's: the pick runs along
  the camera's whole ray, so far edits are attempted and left to the server.

## Not ported (yet)

- Collision for the camera itself (the original's `ignoreAll` lower bound —
  this port always ignores blocks).
- The original's `showHand`, `showSubmersion` and `outlinePlayer` overlays.
- `controlPlayer` (moving the player from the freecam) and full-brightness.
- Server-side restriction hooks and the chunk-load check before a tripod
  restores far from the player (spot restores trust the chunks are there).
- Controller sticks are not intercepted; pad movement still moves the player.

# Accelerated Decay — a Horizon native mod (SDK format)

A port of **Accelerated Decay 21.0.0** (nanite/AcceleratedDecay, original author ErrorMikey) to
Horizon 26.3, written as one flat SDK package (mod API `0.2`).

One real second after a `#minecraft:logs` block is removed, the leaves around it that are
already ready to decay (`distance == 7`, not `persistent`) are removed in a single flood fill over
the 26-neighbour cube, and a waterlogged leaf leaves `minecraft:water` behind. The game's own
distance machinery still decides which leaves are ready; this mod only stops waiting for the random
tick. A player's break hears it through `player_destroyed_block`; any other cause (explosion,
fire, a command, another mod's machine) hears it through `block_changed_by`, so a tree felled by
anything opens the same scan.

If the player who felled the log dies (or leaves) during that one second, the leaves stay: upstream
drops the pending scan for a dead or absent breaker, and the port refuses each removal while the
breaker is not alive.

**Licence: GPL-3.0-only** — the jar's `META-INF/neoforge.mods.toml` declares `license = "GPL3"`, so
the artefact is the authority over the repository's stale MIT text (see `LICENSE-NOTICE.md`).
Local-only until the licence terms and the maintainer's approval allow publishing
(`ARCHITECTURE.md` §8 of the campaign).

## Layout

```text
accelerateddecay.hmod          # the delivered package (port root, never target/)
  horizon-mod.toml             # the only manifest: id/version/api/side/capabilities + [native] pins
  Cargo.toml                   # depends on horizon-mod-api from .horizon/sdk/ (fetched, never shipped)
  src/lib.rs                   # the one #[mod_api::horizon_mod] impl Hooks (the glue)
  src/runtime.rs               # the pure engine and its tests — byte-identical to the 0.1.0 file
  LICENSE, LICENSE-NOTICE.md   # the licence travels inside the package
  uses.json                    # generated: the SDK surface the sources name
tools/e2e.sh                   # the in-game scenario (needs a launcher-built game)
notes.md                       # behaviour, class/tier, gaps, verification, the migration recipe
```

## Build, test, check

Hosted only (owner ruling 2026-12-17): the pipeline runs in the author repo's GitHub
Actions workflow on the `test/github-actions-accelerateddecay` branch; no local cargo.

```sh
# from the campaign root
bash ports/tools/gh-slice.sh prepare accelerateddecay   # test branch from main + exact slice bytes + adapted workflow
bash ports/tools/gh-slice.sh dispatch accelerateddecay --kind full   # prints ROUTE_DECISION and RUN_ID
bash ports/tools/gh-slice.sh watch-bg accelerateddecay <RUN_ID>
bash ports/tools/gh-slice.sh await accelerateddecay <RUN_ID>         # blocks on the local status file
bash ports/tools/gh-slice.sh mirror accelerateddecay <RUN_ID>        # mirrors the text logs and the hmod-package artifact
```

The workflow runs `cargo fmt --check`, clippy, the tests, `cargo horizon-mod build` twice
(byte-identical), `cargo horizon-mod check` / `fits`, and `tools/e2e.sh` (default plus the
inverted `SELFTEST=1` leg) against the pin read from `horizon-mod.toml`. It also builds the
game with the launcher and exports it, which is what `tools/e2e.sh` needs
(`GAME=<launcher-built horizon-client> CTL=<horizon-ctl>`).

There is no `Cargo.lock` in the package on purpose: the crate has no registry dependency of its
own, and a lock would ship resolved versions the SDK was not built against.

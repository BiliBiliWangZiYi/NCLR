# Info Lines

Three small lines in the top left corner for [Horizon](https://github.com/horizon-rust/horizon): the clock, your
coordinates and the way you face. They start hidden; **H** (rebindable in Controls) shows and hides them.

```
2026-12-29 14:05:12
x: 104.3 y: 71.0 z: -220.8
Facing: NORTH (Negative Z)
```

The look follows [MiniHUD](https://github.com/sakura-ryoko/minihud) by masa and sakura-ryoko, but this is new code with
none of MiniHUD's in it, and it has no settings. For more lines, overlays and settings, use the full MiniHUD port in
Horizon's mod browser. Both use H by default, so pick one.

**Multiplayer:** some servers disallow HUD mods that show coordinates. Check the server's rules first.

Built for Horizon Nightly 2026-12-28 (`a397caeaceaf33013856fcc42e439022effa5edb`), Minecraft 26.4.1. It is a native mod: the launcher compiles it on your computer for exactly that build. It uses no mixins and has no network, file or process access.

MIT licensed, see `LICENSE`.

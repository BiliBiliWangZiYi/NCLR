# Cursors Extended (Unofficial)

An unofficial port of [Cursors Extended](https://github.com/fishstiz/cursors_extended) by fishstiz (MIT) to
[Horizon](https://github.com/horizon-rust/horizon). The idea and the cursor images are fishstiz's, who doesn't make or
endorse this port. Please report problems with it here, not to them.

It replaces the system's mouse pointer in menus with Minecraft-styled ones: an arrow, a pointing hand over buttons and
items, a closed hand while you carry an item, a quick-move hand while you hold Shift over one, a text beam and resize
arrows.

Built for Horizon Nightly 2026-12-28 (`a397caeaceaf33013856fcc42e439022effa5edb`), Minecraft 26.4.1. It is a native mod: the launcher compiles it on your computer for exactly that build.

## What is missing

Only the default cursor pack is included. The original's settings screen, cursor scaling, animated cursors and
resource pack cursors are not ported.

## How it works

- Three mixins create the images once the window exists, pick the frame's cursor, and step aside when the game sets its own.
- One `unsafe` block, in `src/mixins/make_cursors.rs`: the game hands the mod its event loop behind a trait, and making
  a cursor needs the winit type behind it. It runs only when the game has a real window.
- No network, file or process access.

Tested on Linux (Wayland). Not tested on Windows or macOS.

MIT licensed, see `LICENSE`. Not affiliated with fishstiz, Mojang or Microsoft.

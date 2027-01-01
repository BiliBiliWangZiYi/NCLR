# Replay Cinema

Record your play in [Horizon](https://github.com/horizon-rust/horizon), film it again from any angle, and render it to
an MP4.

It is built on [Replay Studio](https://github.com/Joansitoh/replay-studio) by Joansitoh and the Horizon contributors
(MIT), Horizon's official replay editor, and adds:

- **Video export** at 1080p, 1440p or 4K, 60 fps, every frame rendered in full however slow the computer is.
- **Speed keyframes**, for slow motion and fast forward that ease in and out.
- **Time-of-day keyframes**, to move the sun during a shot.
- **Smoother camera paths**, copy and paste, undo and redo, and marks for the part to export.

This is not the official Replay Studio, and Joansitoh and Horizon don't endorse it. **Use one or the other:** both open
with F8. Replays keep their camera paths in either.

Built for Horizon Nightly 2026-12-28 (`a397caeaceaf33013856fcc42e439022effa5edb`), Minecraft 26.4.1. It is a native mod: the launcher compiles it on your computer for exactly that build.

## Use

1. **F8** opens the recordings. Record, play, stop, then open the recording.
2. Fly with **F** (WASD, Space, Shift; the wheel sets the speed). **K** adds a camera keyframe.
3. Add speed and time-of-day keyframes on the timeline. **I** and **O** mark where the export starts and ends.
4. **Export** in the top bar. The video goes to `exports/` in the game folder.

`/replaycinema` does the same from chat, for example `/replaycinema export 1440`.

## What it starts and writes

- An export starts **a second, hidden copy of the game** that plays the replay and renders it. It works in a temporary
  folder under `exports/`, which links your resource packs and mods and copies your options. The folder is removed at
  the end, and a failed export leaves a log.
- The hidden game runs **ffmpeg**, which you need to have installed and on your `PATH`, with x264.
- "Open Exports Folder" starts your file manager.
- The mod makes no network calls of its own.

## Limits

- Tested on Linux only. The Windows and macOS code paths have never been run. Windows needs permission to make symbolic links.
- No sound in the video.
- Each export holds up to 64 GiB of raw frames: about 3 minutes at 1080p60, 1 min 40 s at 1440p60 or 45 s at 4K60. Mark
  shorter parts for more. 1440p was tested; 4K was not.
- Two mixins let an export start on a recording begun mid-session, and carry on when the player crosses a chunk border.

**Multiplayer:** the free camera works only while you watch a replay, never in a live world. Some servers still disallow
replay tools; check the rules first.

Inspired by what [Flashback](https://github.com/Moulberry/Flashback) does for Fabric. No Flashback code or assets are used.

MIT licensed, see `LICENSE`.

# Upscaling with NVIDIA DLSS (unofficial)

DLSS Super Resolution (and DLAA) in Horizon, in place of the game's own upscaler.

**You need:** Windows, an NVIDIA RTX graphics card with a recent driver, and in Options > Video Settings the Vulkan
graphics API and TAA on.

**Horizon version:** 0.1.0 works only with Horizon Nightly 2026-12-25 (`0342a42`, Minecraft 26.4.1). Every other Nightly needs a
new version of this mod.

## Use

1. Install the mod, then open **Options > Mods > Upscaling with NVIDIA DLSS > Config** and turn **NVIDIA DLSS** on.
2. Join a world. The first time, the mod downloads NVIDIA's `nvngx_dlss.dll` (56 MiB) from NVIDIA's own page on github.com, checks that
   it is exactly the expected file (size and SHA-256), and keeps it in `%LOCALAPPDATA%\horizon-dlss-upscaling`. A message
   tells you when it is ready. No restart is needed.
3. The game's **Upscaling** setting picks the DLSS mode: Quality, Balanced, Performance, Ultra Performance, or DLAA when
   it is off.

If anything is missing, a message says why and the game's own upscaler does the picture. To remove everything, turn the
setting off, remove the mod and delete `%LOCALAPPDATA%\horizon-dlss-upscaling`.

## What comes from NVIDIA

Nothing in this mod. It holds no NVIDIA file: it starts the NGX that is part of your graphics driver, and the DLSS
library is downloaded from NVIDIA to your PC only after you turn the setting on, under NVIDIA's own
[RTX SDKs licence](https://github.com/NVIDIA/DLSS/blob/v310.9.16/LICENSE.txt), which you accept by doing so.

This mod is not made, sponsored or approved by NVIDIA. NVIDIA, GeForce RTX and NVIDIA DLSS are trademarks of NVIDIA
Corporation.

## How it works

Two hooks: `vulkan_device_request` asks for the three Vulkan extensions NGX needs, and `native_upscale` gives each frame
(colour, depth, motion, jitter) to DLSS. `src/ngx.rs` calls the driver, `src/library.rs` fetches and checks the library,
`src/upscaler.rs` holds the state.

## Known limits

- A shader pack with its own post-processing keeps its own picture, without DLSS, unless it asks for the game's upscaler
  (`[frame] antialiasing = "engine"`), which has not been tested with this version.
- No Ray Reconstruction, Frame Generation or Linux.
- On an HDR screen, the brightest highlights may be clipped: the game does not tell mods that its picture goes past white.
- With the mod installed and the setting off, the picture is exactly the game's own, but the game still draws the motion
  picture an upscaler needs, a small cost each frame. Remove the mod if you do not use it.

The mod's own code is under the [MIT licence](LICENSE).

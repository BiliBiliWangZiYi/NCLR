# 1.7 Old Animations (for Horizon)

Classic Minecraft **1.7 Old Animations** brought to **Horizon (Minecraft Rust Edition)** as a lightweight, zero-dependency Native Mod.

Designed to pair seamlessly with Horizon's built-in **Options → Horizon Settings → PvP & HUD → Combat feel: Legacy (1.8.9)**.

## Features

- **1.7 Sword Blockhitting (Blockhit on Blocks)**: Hold Left-Click + Right-Click with a sword aimed at a block (or click while blocking) to play the classic Minecraft 1.7.10 continuous block-swing animation.
- **1.7 Punch-While-Eating / Drinking**: Hold Left-Click against a block while eating food or drinking potions/milk/honey to swing in 1.7 style.
- **1.7 Punch-While-Drawing-Bow**: Hold Left-Click against a block while drawing a bow to play the classic 1.7 bow-punch animation.
- **100% Client-Side & Fair-Play Safe**: Purely visual first-person hand transforms via `render_hand`. Sends **zero** extra packets and never modifies clicks, reach, or attack timing — safe on Hypixel and other PvP servers.
- **Preserves Resource Packs & Shaders**: Modifies the hand pose transform without replacing item rendering, keeping custom models, OptiFine CIT, enchantment glint, and shader packs intact.
- **Zero External Dependencies**: Pure Rust `std` + `horizon-mod-api` (builds in ~5 seconds).

## In-Game Controls & Commands

All commands are client-side only (never sent to the server):

| Key / Command | Action |
| --- | --- |
| **`F7`** | Toggle 1.7 Old Animations on/off |
| `/oldanim` | Show current status and toggles |
| `/oldanim toggle` | Master toggle on/off |
| `/oldanim blockhit` | Toggle 1.7 sword blockhit animation |
| `/oldanim consume` | Toggle 1.7 eating/drinking punch animation |
| `/oldanim bow` | Toggle 1.7 bow-draw punch animation |
| `/oldanim speed <3-12>` | Customize swing duration in ticks (default `6`, vanilla 1.7 speed) |

## Installation

1. Open **Horizon Launcher** → **Mods** → **Horizon** (or **Add from GitHub**).
2. Install **1.7 Old Animations**, enable native code, and press **Build**.
3. For the full classic PvP experience, enable **Options → Horizon Settings → PvP & HUD → Combat feel: Legacy (1.8.9)**.

## License

MIT

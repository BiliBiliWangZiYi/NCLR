> **WASM build notes (NCLR):** `ahash` hash seeds and Lua `math.random` (`piccolo`) use fixed or monotonic counter seeds on `wasm32-unknown-unknown` because the host exposes no ambient CSPRNG import. These values are non-cryptographic (hash-table layout and Lua script `math.random` sequences only); native non-WASM builds are unchanged.

<img src="icon.png" width="96" align="right" alt="">

# BuildEdit

**A building tool for Minecraft, written in Rust and inspired by Axiom.** It opens as a full-screen editor in your world: select, copy, paint and shape your world while you fly through it. Undo takes back every step.

![Moss painted up a tall wall with the gradient painter](docs/gradient.gif)

*BuildEdit is an independent project. It is not a port of Axiom, it contains none of Axiom's code or assets, and it is not affiliated with or endorsed by Axiom or Moulberry. More under [Licence and credits](#licence-and-credits).*

## Download

| Minecraft | Runs on | File |
|---|---|---|
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [buildedit-0.1.0.hmod](https://github.com/ItsTheLemon/BuildEdit/releases/download/v0.1.0/buildedit-0.1.0.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`), developer builds only | [buildedit-0.1.0-26.3.hmod](https://github.com/ItsTheLemon/BuildEdit/releases/download/v0.1.0-26.3/buildedit-0.1.0-26.3.hmod) |

BuildEdit runs on [Horizon](https://playhorizon.dev), the Rust version of Minecraft: Java Edition. It is not a Fabric or Forge mod. Each file works only on the build it names. The normal launcher doesn't build mods for 26.3 any more, so the 26.3 file is for people who run their own developer build.

## Install

1. Download the file for your version.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the launcher.
3. Start the game. The launcher builds the mod on your computer and asks you to allow native code. Native code can do whatever a program on your computer can do, so only allow mods you trust. All of the source is here.

## Your first five minutes

1. Open a world of your own with **cheats on**. Try it in a copy first if you care about the world.
2. Press **Right Shift**. The editor opens; the same key closes it.
3. **Look around** by dragging with the left mouse button. **Scroll** to move towards what you point at. **W A S D**, **Space** and **Shift** fly as usual.
4. **Pick a tool** on the left. Its settings appear beside it. Rest the mouse on anything to read what it does.
5. **Use the tool** with the **right mouse button** in the world. On a trackpad, that is a two-finger click.
6. Made a mistake? **Ctrl+Z**.

Can't find something? **Ctrl+K** searches all tools, blocks and settings.

## How to...

### Copy and move a build

![A tree is copied, pasted, undone, moved and placed again](docs/copy.gif)

1. Take **Box** and drag over the build with the right mouse button. Pull the arrows until the box fits.
2. Press **Ctrl+C**, then **Ctrl+V**. You see the real blocks before anything is placed.
3. Drag the arrows to move the copy, the rings to turn it and the cubes to scale it. Press **Enter** to place it.
4. Not quite right? **Ctrl+Z** gives you the preview back in the same place, so you can move it and place it again.

### Paint a gradient

1. Take **Gradient** and point at a wall, floor or ceiling. The gradient shows on all of it.
2. Click to take that surface, then drag **Start** and **End** to where the gradient should begin and stop.
3. Choose blocks or a ready-made gradient. **Flat layers** gives clean stripes, **Mixed** scatters the blocks, **Soft mix** blends only the borders.
4. Press **Enter** to paint.

### Weather a surface

![Bricks showing through concrete with the noise painter](docs/noise.gif)

Take **Noise**, choose a pattern and the blocks, and brush over the surface. There are fifteen patterns, and you can draw your own, use a picture or write a formula. The panel shows the pattern with your blocks before you paint.

### Hang a cable or draw a road

![A moss cable hung between two towers with the path tool](docs/path.gif)

Take **Path**, click the points one after another, drag them where you want them, and press **Enter**.

### Change a block's properties

![Stairs turned, flipped and waterlogged from the side panel](docs/properties.gif)

**Right-click any block in the side panels** to set the way it faces, its half, waterlogged and so on. The picture changes with it, so you see what you will place.

**The [guide](docs/GUIDE.md) explains the rest, tool by tool.**

## What's in it

- **Select:** box, lasso, freehand and magic select, then grow, shrink, smooth or combine.
- **Paint:** painter, noise, gradient, biome and script brushes, with block mixes by percent.
- **Build:** shapes, paths, text in any font, 3D modelling, stamps, extrude and flood fill.
- **Terrain:** elevation, slope, sculpt, smooth, roughen, rock, weld, melt, distort and shatter.
- **Operations:** fill, walls, outline, hollow, replace, drain, shading and more, on whatever is selected.
- **Masks:** change only what you want. Tick simple rules, put them together from blocks, or write a script.
- **Your own tools:** put one together from rules without code, or write it in Lua with its own sliders. See [CUSTOM-TOOLS.md](docs/CUSTOM-TOOLS.md).
- **Files:** opens and saves `.bp`, `.litematic`, `.schem` and structure files.
- **While you play:** hold **Left Alt** for switches such as long reach, fast placing and replacing.

## Keys

| Key | In the editor |
|---|---|
| Right Shift | Open and close the editor |
| Right mouse (two fingers on a trackpad) | Use the tool |
| Left mouse | Drag to look around, pull arrows and points |
| Ctrl + left mouse, Ctrl + right mouse | Circle round a point, move sideways |
| Scroll; Alt + scroll | Move forward or back; size of the tool |
| Middle mouse, or Alt + right mouse | Pick a block |
| Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+J | Copy, cut, paste, duplicate |
| Enter, Delete | Place or confirm, clear or drop |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+K | Search everything |

You can change them under **Help > Mouse and keys**. Would you rather use tools with the left button? **View > Camera > Tools with: Left button**.

## Multiplayer

BuildEdit works in **your own worlds only**. On somebody else's server its edits, its Left Alt switches, brightness and see-through water are all off. Some servers don't allow mods like this at all, so check the server's rules before you join with it.

## Network and privacy

It uses the network for one thing: pictures you place as notes by typing a web address. It asks before it contacts a host for the first time. That host sees your IP address, as with any picture. There is no telemetry and no update check.

Your settings, blueprints and tools are kept in `config/buildedit/` in the game's folder.

## Known limits

- This is a first version. Back up a world you care about before large edits.
- Made and tested on a Mac. Windows and Linux are not tried yet.
- Chests, signs and beds show as plain boxes until they are placed.
- See-through water is not possible on the official builds yet.

Found a bug? [Open an issue](https://github.com/ItsTheLemon/BuildEdit/issues) and say what you did, what happened, and which game build you use.

## Licence and credits

**BuildEdit is free and open source.** You may use, share and change it, and build whatever you like with it. If you pass on a changed version, you have to share its source under the same licence and keep the notices.

| What | Licence |
|---|---|
| BuildEdit's own code | [LGPL-3.0-or-later](LICENSE) |
| A few parts that follow the Horizon port of Litematica (masa, sakura-ryoko) | LGPL-3.0-only, so the mod as a whole is passed on under version 3 |
| The layout of `.bp` files, after [AxiomPaperPlugin](https://github.com/Moulberry/AxiomPaperPlugin) by Moulberry | [MIT](LICENSE-AxiomPaperPlugin) |
| [piccolo](https://github.com/kyren/piccolo), the Lua interpreter, by kyren | [MIT](LICENSE-piccolo) |
| The font Archivo | [SIL Open Font License 1.1](LICENSE-Archivo) |

[NOTICE](NOTICE) lists every part and library with its licence.

**About Axiom.** [Axiom](https://axiom.moulberry.com) by Moulberry is the editor that inspired this one, and people who know it will find their way around. BuildEdit is its own program, written in Rust. None of the Axiom mod's code, pictures, presets or scripts are in it. Two things follow Moulberry's open-source, MIT-licensed projects: the `.bp` file layout from AxiomPaperPlugin, and the formulas for brush shapes from [AxiomClientAPI](https://github.com/Moulberry/AxiomClientAPI). **File > Import Axiom files** copies your own blueprints and presets from your own computer. Axiom is a name of its owner; it is used here only to say what this mod is inspired by and works with.

BuildEdit is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.

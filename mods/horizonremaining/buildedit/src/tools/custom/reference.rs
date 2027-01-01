r####"# Custom tools

A custom tool is a Lua file in `config/buildedit/tools/`. It appears in the **Tools** window (or in the **Operations** menu) without a restart, and is read again each time you save it.

- **Window > Custom tools** lists all tools. **New tool** puts one together from rules, without code; **Show script** there shows it as Lua. **New script** starts one from a template. There you also copy, edit and open the folder. "Add examples" puts six small tools there to use and to learn from. "Open folder" also puts this text there, as `_REFERENCE.md`.
- `my_tool.lua` with `my_tool.png` beside it, or a folder `my_tool/` with `tool.lua` and `icon.png`. The PNG is optional and may be up to 256 x 256; a script can also draw its icon itself.
- Files and folders that begin with `_` or `.` are left out.

## A first tool, step by step

1. Open **Window > Custom tools** and press **New script > Brush**. A script opens beside the world; it already works.
2. Delete its text and put this there:

```lua
tool {
    name = "Snow Cover",
    about = "Lays snow on top of the ground.",
    kind = "brush",
    options = {
        { id = "amount", type = "number", min = 0.0, max = 1.0, default = 0.8, about = "How much of the ground is covered." },
    },
}

function paint(x, y, z)
    local here = getBlock(x, y, z)
    local below = getBlock(x, y - 1, z)
    if isAir(here) and isFullBlock(below) and chance(options.amount) then
        return blocks.snow
    end
end
```

3. Press **Save**. The tool stands in the Tools window under "Custom". A mistake shows below the text, with its line.
4. Take the tool and paint over the ground with the right mouse button. Ctrl+Z takes a stroke back.

How it works: `tool { ... }` says what the tool is called and which options it has. The editor then calls `paint` for every block the brush passes, with its place: `x` is east, `y` is up, `z` is south. What `paint` returns is placed there; without a `return` the block stays as it is. The slider for "Amount" comes by itself, and `options.amount` is its value.

Things to try: return `blocks.snow_block` instead, or replace the condition by `if here == blocks.dirt then`. For a tool with points instead of a brush, make one with **New script > Points**.

## `tool { ... }`

| Field | Meaning |
|---|---|
| `name` | The name of the tool. Needed. |
| `kind` | `"brush"`, `"points"`, `"box"` or `"operation"`. Needed. |
| `about` | What it does and when to use it, in one or two plain sentences. Shown under the mouse and in the options. Tools and options without it work, but the log reminds you. |
| `icon` | Its picture, see below. Without one its first letters are shown. |
| `group` | The group in the Tools window: one that exists (`"Select"`, `"Paint"`, `"Build"`, `"Terrain"`) or your own. Without it: "Custom". |
| `key` | The key at first, like `"k"` or `"ctrl+shift+k"`. A key that already means something is not taken; the player can change it under Keybinds. |
| `points` | For `kind = "points"`: how many, `2` or `{ 2, 20 }` for least and most (up to 100). |
| `reach` | How far from its points or its brush the tool reads and sets blocks: 32 if left out, at most 256. |
| `options` | The list of options. |

### The icon

`icon = { light = "M5 13V21H19V13", amber = "M2 12.5L12 4L22 12.5Z" }` draws lines on a field of 24 x 24, `0 0` at the top left. Light is what is there, amber what your tool changes. The text is that of an SVG path with `M` (go to), `L` (line to), `H`, `V` (across, down), `Q`, `C` (curves) and `Z` (close); amber shapes that are closed are filled and should have no dents. A PNG beside the script is used instead, if there is one.

### Kinds and their functions

| Kind | You write | It is called |
|---|---|---|
| `brush` | `function paint(x, y, z, far)` | once for each block of the brush a stroke passes. `far` is 0 in the middle and 1 at the edge. What it returns is placed there: a block, a list of blocks (one is drawn), or nothing. |
| `brush` | `function touch(at, face)` | instead of `paint`: once for each place the mouse passes. `at` is the block, `face` the side of it as a vector. Set blocks with `setBlock`. |
| `points` | `function run(points)` | with the points clicked, `points[1].x` and so on. |
| `box` | `function run(box)` | with `box.min`, `box.max`, `box.size`, and the corners as they were clicked, `box.first` and `box.second`. |
| `operation` | `function run(box)` | with the box round the selection; ask `isSelected(x, y, z)`. |

`run` works out a preview first. The player can move the points and change options; Enter or "Place" puts it into the world. It must therefore do the same each time: use `random`, `chance` and `pick`, which repeat themselves until "New seed".

One stroke or one run is one step of Undo. If a script fails or is stopped, nothing of that stroke or run is placed.

### Options

Each has an `id`; the script reads the value as `options.<id>`. `name` (without it: the id), `about` (what it does, shown under the mouse) and `default` can be left out. Presets work by themselves.

| `type` | Further fields | Value |
|---|---|---|
| `"number"` | `min`, `max` (0 to 100 if left out) | A number. With `max = 8` it goes in whole steps, with `max = 8.0` it does not. |
| `"switch"` | | `true` or `false` |
| `"choice"` | `choices = { "Gable", "Hip" }` | The chosen text |
| `"block"` | | A block. Without a default it follows the active block. |
| `"blocks"` | `default = { "stone", { "andesite", 3 } }` | A list of blocks with shares |
| `"text"` | | A text |

## Functions

Where a function takes a place as `x, y, z` you can also give one vector or point: `getBlock(points[1])`. Where it takes a block you can give `blocks.stone`, a name `"oak_stairs[facing=east]"`, an option, or a list of blocks, of which one is drawn at random.

### Blocks

| Function | What it does | Example |
|---|---|---|
| `blocks.name` | The block of that name, as in the game's ids. A name the game does not have is a mistake. | `blocks.oak_planks` |
| `getBlock(x, y, z)` | The block there, without its properties; for comparing. Blocks this run has set count. | `if getBlock(x, y, z) == blocks.stone then` |
| `getBlockState(x, y, z)` | The block with its properties. | `local old = getBlockState(x, y, z)` |
| `setBlock(x, y, z, block)` | Sets a block. | `setBlock(x, y + 1, z, blocks.torch)` |
| `setBlocks(list, block)` | Sets all places of a list. | `setBlocks(linePoints(a, b), options.block)` |
| `blockState(text)` | The block of a text, or `nil`. | `blockState("oak_slab[type=top]")` |
| `blockName(block)` | Its name. | `if blockName(b) == "dirt" then` |
| `activeBlock()` | The block in hand. If a mix is in hand, see below. | `setBlock(p, activeBlock())` |
| `withBlockProperty(block, "name=value", ...)` | The block with properties changed. A property it does not have changes nothing. | `withBlockProperty(blocks.oak_stairs, "facing=west", "half=top")` |
| `getBlockProperty(block, name)` | The value as a text, or `nil`. | `getBlockProperty(old, "facing")` |
| `copyProperties(from, to)` | `to` with the properties both have. | `copyProperties(old, blocks.birch_stairs)` |
| `isAir(block)` | It is air. | `if isAir(getBlock(x, y, z)) then` |
| `isSolid(block)` | It is ground: stone, wood, leaves, but not plants or water. | `isSolid(getBlock(x, y - 1, z))` |
| `isFullBlock(block)` | It fills its whole place. | `isFullBlock(blocks.oak_slab)` is `false` |
| `isFluid(block)` | It is water or lava. | `if isFluid(getBlock(p)) then` |
| `isReplaceable(block)` | Air, grass and what else gives way. | `isReplaceable(getBlock(x, y + 1, z))` |
| `isBlockTagged(block, tag)` | It has a tag of the game. | `isBlockTagged(b, "logs")` |
| `getFluidBlockStateOrAir(block)` | The water or lava in a block, else air. | `setBlock(p, getFluidBlockStateOrAir(old))` |
| `getBlockRGB(block)` | Its mean colour, `0xRRGGBB`. | `getBlockRGB(blocks.sand)` |
| `findClosestBlockToRGB(colour, flags, n)` | The block of that colour. Flags, added up: 1 solid, 2 opaque, 4 full, 8 alike on all sides, 16 no ores, 32 no glazed terracotta, 64 no block entities. | `findClosestBlockToRGB(0xC08040, 7)` |
| `pick(list, at)` | One of a list of blocks by its share: at random, or with `at` from 0 to 1 along the list, for gradients. | `pick(options.mix, (y - low) / height)` |

**The mix in hand.** The player can hold several blocks with shares, laid by chance, in patches or as a gradient. You need not do anything for it: if a tool uses `activeBlock()` or has a `"block"` option that follows the active block, everything it makes of that block is mixed afterwards, in the preview too. Stairs and slabs of that block become stairs and slabs of the others.

### The world

| Function | What it does | Example |
|---|---|---|
| `getHeight(x, z)` | The y of the highest block of a column, or `nil`. Plants do not count. | `local y = getHeight(x, z)` |
| `findGround(x, y, z, reach)` | The y of the ground nearest to a place, up to `reach` (8) above or below; `nil` if there is none. | `local y = findGround(x, y, z, 20)` |
| `getSlope(x, y, z)` | How steep the ground is there, 0 to 90 degrees. | `if getSlope(x, y, z) > 40 then` |
| `exposure(x, y, z)` | How open a place is: the part of its 26 neighbours that is not solid, 0 to 1. | `if exposure(x, y, z) < 0.3 then` |
| `skyAbove(x, y, z)` | Nothing solid is above it. | `if skyAbove(x, y, z) then` |
| `getBiome(x, y, z)` | The biome's name. | `if getBiome(p) == "desert" then` |
| `isSelected(x, y, z)` | The block is selected; always true without a selection. | `if isSelected(x, y, z) then` |
| `canPlace(x, y, z)` | Selection and tool mask let it change. Both always apply; ask only if your tool should act on it. | `if not canPlace(p) then return end` |
| `fits(x, y, z, mask)` | The block is one that a tool mask, written as text, lets through. The Script view of **Tool masks** shows the text of any mask you put together. | `if fits(x, y, z, "surface, block = stone") then` |

### Chance and noise

| Function | What it does | Example |
|---|---|---|
| `random(from, to)` | A number between two numbers; `random()` lies between 0 and 1. | `local r = random(2, 5)` |
| `chance(p)` | `true` with this chance. | `if chance(0.2) then` |
| `math.random(from, to)` | A whole number, both ends included. | `math.random(1, 6)` |
| `whiteNoise(x, y, z, seed)` | A number from 0 to 1 that belongs to the place. | `whiteNoise(x, 0, z)` |
| `getSimplexNoise(x, y, z, seed)` | Soft noise, about -1 to 1. Divide the place for larger patches. | `getSimplexNoise(x / 12, y / 12, z / 12)` |
| `fractalNoise(x, y, z, layers, seed)` | The same with finer detail; 4 layers if left out. | `fractalNoise(x / 30, 0, z / 30, 3)` |
| `getVoronoiEdgeNoise(x, y, z, seed)` | How far the edge of a cell is, for cracks and cobbles. | `getVoronoiEdgeNoise(x / 5, y / 5, z / 5) < 0.1` |

Without a seed, noise is another one for each stroke or run.

### Shapes and lines

| Function | What it does | Example |
|---|---|---|
| `fillBox(a, b, block, hollow)` | A box between two corners. | `fillBox(box.min, box.max, blocks.glass, true)` |
| `fillSphere(center, radius, block, hollow)` | A ball. | `fillSphere(p, 5, options.mix)` |
| `fillCylinder(foot, radius, height, block, hollow)` | An upright cylinder. | `fillCylinder(p, 3, 10, blocks.stone)` |
| `fillLine(a, b, radius, block)` | A round beam; radius 0 is one block thick. | `fillLine(a, b, 1.5, blocks.oak_log)` |
| `linePoints(a, b)` | The places of a straight line. | `for i, p in ipairs(linePoints(a, b)) do` |
| `curvePoints(points)` | The places of a soft curve through all points. | `setBlocks(curvePoints(points), blocks.chain)` |
| `circlePoints(center, radius)` | The places of a flat ring. | `setBlocks(circlePoints(p, 8), blocks.stone)` |

### Vectors and directions

A vector has `x`, `y` and `z`. Methods: `a:add(b)`, `a:sub(b)`, `a:mul(number)`, `a:length()`, `a:distance(b)`, `a:unit()` (length 1), `a:lerp(b, t)` (from `a` to `b`, `t` from 0 to 1), `a:dot(b)`, `a:cross(b)`, `a:floor()`, `a:round()`; `==` compares.

| Function | What it does | Example |
|---|---|---|
| `vec(x, y, z)` | Makes a vector. | `local up = p:add(vec(0, 1, 0))` |
| `facing(x, z)` | The direction a way points in, as blocks write it. | `facing(b.x - a.x, b.z - a.z)` |
| `facingVec(direction)` | One step in a direction. | `p:add(facingVec("north"))` |
| `turnRight(direction)` | The direction to its right. | `turnRight("north")` is `"east"` |
| `opposite(direction)` | The other way. | `opposite("east")` is `"west"` |

`print(...)` writes to the log of the Custom tools window and under the script in the editor. From Lua itself there are `math`, `string`, `table`, `coroutine`, `pairs`, `ipairs`, `pcall` and the like. Vectors have no `+` or `*`. For texts there are `string.format`, `string.sub`, `string.len`, `string.rep`, `string.upper`, `string.lower`, `string.byte` and `string.find`, which looks for plain text, not patterns; write `string.len(s)`, as `s:len()` does not work. To skip the rest of a loop, write `goto continue` and `::continue::` before its `end`.

## What a script can and cannot do

You can use tools of other people without having to trust them. A script can only read blocks, biomes, the selection and the options, set blocks through the editor, and write lines into the log.

| It cannot | How |
|---|---|
| read or write files, use the network, start programs, load other code | These functions are not there (`io`, `os`, `require`, `load`, `dofile`, `package`, `debug`). |
| change more than you let it | The selection and the tool mask are applied after the script, outside of it. Undo takes everything back. |
| place anything unseen | A `run` is shown before it is placed. While its file is read, a script can set nothing. |
| hang the game | It runs beside the game: 0.5 s for reading the file, 2 s for one `paint` or `touch`, 20 s for a step of a stroke or a run. "Stop" ends it sooner. |
| fill the memory | 96 MB for each thread, 10 000 blocks for one `paint`, 8 million for one `fill...`, 4096 sections of 16 x 16 x 16 for a run. |
| reach far away | Only as far as `reach` (at most 256 blocks) from the brush, the points or the selection. |

A script can still build something you do not want, or draw a preview you do not like: look at it, and use Undo.

## When something is wrong

The message with its line stands in the tool options, in the Custom tools window and in the editor, where the line is marked. While a file has a mistake, the version before it stays in use. Common ones:

- `the script failed, nothing is placed`: in the status bar; the mistake follows in brackets.
- `there is no block ...`: the name is not one of this version of the game.
- `... is too far away`: raise `reach`.
- `expected function, found nil`: a function is called that does not exist; look for a typing mistake.
- `too much is nested here`: more than about 100 brackets or 200 parts in one expression.
- `it runs too long and was stopped`: a loop does not end, or the brush is very large for what `paint` does.
"####

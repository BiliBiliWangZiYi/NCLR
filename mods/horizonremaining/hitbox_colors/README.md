# Hitbox Colors

A [Horizon](https://github.com/horizon-rust/horizon) mod (Minecraft 26.3) that recolours the
entity hitboxes the game shows with **F3+B**:

- **Style:** pick the box colour (14 presets including an animated rainbow, or any `#RRGGBB`),
  its opacity and line width, and hide the eye line or view arrow.
- **Reach:** a box turns another colour while that entity is within your attack reach, and
  optionally a third colour while it is under your crosshair.
- **Filter:** show every box, only mobs and players, or only players.

Press **F3+B** to show hitboxes; the mod draws nothing while they are hidden. Boxes stay hidden
behind blocks, as the game's own are, and invisible mobs and players get none.

"In reach" is the distance from your eyes to the nearest point of the entity's box, against your
entity interaction range (3 blocks in survival, 5 in creative). "Under the crosshair" is the
entity the game itself has targeted, in front of any block. A held item with its own attack range
(a spear, for example) can hit from further than the reach shown.

## Install

Install it from the launcher's **Mods** page, or add the `.hmod` file from a release there.

## Settings

**Options > Mods > Hitbox Colors** has every setting. **Controls** has a key to turn the colours
on and off; it is unbound at first.

The same settings are in `config/hitbox_colors.cfg`, created on first use. A change saved to the
file is picked up while the game runs. Colours there are a name (`white`, `red`, `orange`,
`yellow`, `lime`, `green`, `cyan`, `light_blue`, `blue`, `purple`, `magenta`, `pink`, `black`,
`rainbow`) or `#RRGGBB`. A file from version 1 works as it is.

| Key | Values | Default |
| --- | --- | --- |
| `enabled` | `true` / `false` (false: the game's own look) | `true` |
| `box_color` | a colour | `white` |
| `opacity` | `10` to `100` (percent) | `100` |
| `line_width` | `0.5` to `10` (pixels) | `2.5` |
| `eye_line` | `true` / `false` | `true` |
| `view_arrow` | `true` / `false` | `true` |
| `show` | `all`, `mobs` (mobs and players), `players` | `all` |
| `reach_colors` | `true` / `false` | `true` |
| `reach_for` | `players`, `hostile` (players and hostile mobs), `mobs` | `players` |
| `in_reach_color` | a colour | `red` |
| `aim_color` | a colour, or `same` (as `in_reach_color`) | `same` |

Your own box in third person counts as a player, but never as in reach. In a very crowded view
(more than about 100 boxes) the nearest boxes are drawn first, and distant ones may lose their eye
line and arrow or be left out.

## Multiplayer

The mod only changes how boxes are drawn on your screen. It never changes your reach, your aim or
anything sent to a server. Some servers may still disallow hitbox or reach displays: check the
server's rules first, and turn off `reach_colors` or the mod where they ask for it.

## What it reads, writes and sends

- **Reads:** the entities whose hitboxes the game is drawing, your eye position, reach and
  crosshair target.
- **Writes:** `config/hitbox_colors.cfg` and its own settings in the game folder.
- **Sends:** nothing.

## Build

```
cargo horizon-mod build
cargo test
```

The package is written to `target/horizon-mod/hitbox_colors.hmod`.

## Tested

The unit tests cover the config file, the settings page, the colour choice and the line shapes.
The package builds against Horizon `c666da0`.

## License

MIT, see [LICENSE](LICENSE).

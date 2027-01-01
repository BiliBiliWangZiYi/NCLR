# Gliders (for Horizon)

Craft a paraglider, jump off something high and glide down. A port to
[Horizon](https://github.com/horizon-rust/horizon) of
[Gliders](https://modrinth.com/mod/gliders) by Jeryn99, TommyBricks, Lucraft and cassiancc.

## How to play

1. Craft **Re-Inforced Paper** (leather and paper), then a **paraglider** from it, string, sticks
   and a feather. Iron, gold, diamond or netherite scrap around the paper make the better ones.
2. Put the paraglider in your **chest slot**.
3. Jump off something high and **press jump again** while you fall. Press it once more to fold
   the paraglider away. Next to a campfire, fire or magma it opens from the ground too.

## What it does

- Five paragliders, with 50, 100, 200, 300 and 500 durability. One point wears off every five
  seconds of gliding.
- You sink slowly and take no fall damage while the paraglider is open. It folds when you land
  or reach water.
- **Warm air** over fire, soul fire, magma blocks and lit campfires carries you straight up, from
  as far as 18 blocks above it. Snowflakes rise from it while you glide.
- **Rain**: after ten seconds of gliding in it, lightning comes for you. It breaks a plain
  paraglider. With the **Copper Upgrade** the paraglider takes the bolt and charges up, and you
  only take a jolt.
- **The Nether** burns a paraglider out in seconds, unless it has the **Nether Upgrade**.
- At an **anvil**: a paraglider and its own reinforced paper is a full repair (5 levels), a
  paraglider and an upgrade installs the upgrade (10 levels). As in the original, the anvil takes
  the whole stack beside the paraglider. Mending works; Unbreaking doesn't slow the wear.
- You can't attack, use items or sneak while you glide.
- Name a paraglider **xwing** on an anvil for a surprise.

Settings, in Options > Mods > Gliders > Config: Glider Perspective (third person while gliding,
as in the original), the paraglider overhead in first person, hanging from the paraglider, the
warm air particles and the wind sound. Texts are in English and Russian.

## Differences from the original

- A paraglider goes in the chest slot only (there is no Curios or Trinkets slot).
- You see your own player swing under the paraglider as in the original. Other players keep the
  game's usual pose under theirs: Horizon gives a mod no way to draw another player's skin.
- While your own player hangs, the outer skin layers (hat, jacket, sleeves, trousers) are always
  drawn, and armour trims on the helmet, leggings and boots are not.
- The death message names the player; the original's shows `&s`.

## Credits and license

Gliders is by **Jeryn99, TommyBricks, Lucraft and cassiancc**:
<https://github.com/Jeryn99/Gliders>, GPL-3.0-or-later. The mechanics, the paraglider's model and
animation, the textures and the sounds are theirs (taken from commit `a69cba4`, version 1.1.8);
the code here is a rewrite in Rust for Horizon's mod API.

This port is under the same license, GPL-3.0-or-later. See `LICENSE`.

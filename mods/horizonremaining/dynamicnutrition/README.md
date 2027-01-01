# Dynamic Nutrition for Horizon

Five nutrients, tracked from everything you eat, with values modelled on real food. This is the
edition for [Horizon](https://gitlab.com/horizon-rust/horizon), written in Rust as a native mod. The
Java edition is on the `main` branch.

| | |
|---|---|
| Horizon | Made for the 29 December 2026 nightly (`fbf1ec3`), which plays Minecraft 26.4.1 |
| Environment | Client and server |
| Dependencies | None |
| Licence | All Rights Reserved, with a written permission for Horizon, see [GRANT.md](GRANT.md) |

## What it does

- **Every food is worth amounts of five nutrients**: carbs, protein, fat, vitamins and minerals.
- **Each nutrient has two effects**, one above its green line and one below its red line. They show as
  two icons, Well Nourished and Malnourished. Milk does not clear them: the cure is food.
- **What you do decides which nutrients you burn**, and what you eat decides how long it fills you.
- **Eating the same food again and again is worth less.**
- **Ketosis** after a full day of few carbs with fat to spare.

## Where to look

- **Press N**, or use the small button on the inventory, for the five bars.
- **The strip over the hunger bar** shows all five, and what the food in your hand would add.
- **The food finder** opens from the question mark on the bars, **the food browser** from its crate.
- **Food tooltips** say what a food is worth to you now.

## Settings

32 settings in **Options > Mods > Dynamic Nutrition > Config**. In multiplayer the server's own
values decide the rules.

Attributes that an effect should also change go in `config/dynamicnutrition-attributes.txt`. Food
values of your own go in a data pack, in `data/<name>/nutrition/<file>.json`, as in the Java edition.

## Not in this edition

The Java edition's support for other Java mods (AppleSkin's preview, temperature mods, Expanded
Foodsystem's stations), and its setting that hides the two icons beside the inventory.

## What was tested

On Windows, in single player, on Minecraft 26.4.1: the values of the 40 vanilla foods, eating, the
effects, hunger, dying, ketosis, the screens, the strip, the tooltips, the settings page, and leaving
and rejoining a world. The food values, the strip and the tooltips also beside Karak Tea, Crate
Delight and AppleSkin +.

Other mods' food was tested on Minecraft 26.3, before this edition moved to 26.4.1, in one game with
Farmer's Delight 0.5.1, Expanded Delight 0.6.1, End's Delight, Nether's Delight, Ocean's Delight,
Karak Tea, Roots Classic, Crate Delight, both AppleSkin ports and Realistic Survival: 247 of the 248
foods had values, and a food of each food mod that adds edible ones was eaten. Some of those mods were
made for older Horizon builds, so adapted copies were used.

Multiplayer servers, Linux and macOS have not been tested.

## Building

`py -3 tools/build.py` copies the shared files from the Java edition, checked out beside this folder as
`dynamicnutrition-monolith`, and runs Horizon's mod tool. `tools/test_game.py` plays the rules in a
running game.

Third-party material is listed in [NOTICE.txt](NOTICE.txt).

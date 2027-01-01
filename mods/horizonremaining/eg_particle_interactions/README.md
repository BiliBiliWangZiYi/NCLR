<img src="icon.png" width="96" align="right" alt="">

# Particle Interactions for Horizon

**New particles when you place, break and use blocks and items, from falling petals to sparks.**

A port of the Fabric mod [Particle Interactions](https://modrinth.com/mod/particle-interactions) by **Enchanted_Games** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Petals from cherry leaves, bits of the block when you place and break it](screenshots/particles.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [0.10.5-h1](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/tag/v0.10.5-h1) | [eg_particle_interactions-0.10.5-h1.hmod](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/download/v0.10.5-h1/eg_particle_interactions-0.10.5-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [0.10.5](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/tag/v0.10.5) | [eg_particle_interactions-0.10.5.hmod](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/download/v0.10.5/eg_particle_interactions-0.10.5.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [0.10.5-26.3](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/tag/v0.10.5-26.3) | [eg_particle_interactions-0.10.5-26.3.hmod](https://github.com/ItsTheLemon/horizon-particle-interactions/releases/download/v0.10.5-26.3/eg_particle_interactions-0.10.5-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

In the normal game, a cherry tree and a stone wall break the same way: into tiny squares. Placing a block, stripping a log or lighting a fire shows little or nothing at all.

Particle Interactions gives these moments their own look. Leaves break into leaves, flowers into petals and grass into blades. Flint and steel throws sparks that bounce on the floor. Furnaces glow, campfires send up embers, and running through tall grass stirs it up. Nothing about how the game plays changes. It is only for the eyes.

## Features

- **Blocks break into what they are.** Leaves, petals, grass blades, sticks, moss, snow, dust, honey, slime and redstone each have their own particles. Many kinds of leaves have their own shape. Other blocks still give bits of themselves.
- **Placing shows too.** A placed block throws out particles along its edges. Under water it lets off bubbles as well. Both amounts can be changed.
- **Plants rustle.** Walk or run through grass, flowers, crops, vines, cobwebs or thin snow and bits fly up. You can change the list of blocks.
- **Tools at work.** Stripping a log, tilling soil and making a path each throw up matching bits. Flint and steel makes sparks, a fire charge makes smoke, and the brush raises dust.
- **Fire and heat.** Fires and campfires give off sparks and embers. Furnaces and blast furnaces glow at the front, and smokers smoke.
- **Sparks from metal.** Using an anvil or grindstone throws sparks. Minecarts close to full speed spark at the wheels, and lightning leaves sparks and arcs where it hits.
- **Water and lava.** Buckets splash when you empty them. Bubbles pop on lava, and seagrass sends up small streams of bubbles.
- **Small touches.** Repeaters, comparators and redstone dust puff when you change them. Item frames give off dust, honey drips when you fill a bottle, and sand and gravel leave a trail as they fall.
- **Particles act like things.** They bounce, react to water and can give off more particles. Each of these can be switched off to save work.
- **Change it to your taste.** Nearly every effect has its own switch, and most have a slider for amount or chance. Resource packs can change the mod's particles too.

## Getting started

1. Install the mod and join a world. Everything is on from the start.
2. Break some leaves and a flower, then place a few blocks.
3. Light a campfire with flint and steel and watch the sparks.
4. To change something, open **Options > Mods > Particle Interactions > Config** and pick a tab.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Breaking cherry leaves](screenshots/leaves.jpg)
*Breaking cherry leaves*

![Placing cherry planks](screenshots/place.jpg)
*Placing cherry planks*

![The settings screen](screenshots/config.jpg)
*The settings screen*

## Settings

<details>
<summary><b>General / Compatibility</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Projectile particle velocity fix | Yes | Bits from thrown eggs and snowballs fly farther, as they did in old versions. |
| Pixel consistent block / item particles | Yes | Lines block and food crumbs up with the pixels of their texture. Turn it off if crumbs look wrong with a resource pack. |
| Particle fluid reactivity | Yes | Particles react to water and lava. |
| Particle bounce physics | Yes | Particles bounce when they land. |
| Allow additional particle emissions | Yes | Particles can give off more particles. |

</details>

<details>
<summary><b>Block Interactions / Ambient</b> (17)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Max particles when block placed | 3 | Bits per edge of a placed block, from 0 to 20. 0 turns them off. |
| Max particles when block broken | 4 | Bits along each side of a broken block, from 0 to 20. The total grows fast. |
| Max particles when block placed (Underwater Bubble) | 12 | Bubbles when you place under water, from 0 to 50. |
| Block Rustling enabled | Yes | Bits fly up when you move through plants. |
| Block Rustling Blocks | 33 entries | The blocks and block groups that rustle. |
| Spark enabled (Campfire Ambient) | Yes | Sparks from lit campfires. |
| Ember enabled (Campfire Ambient) | Yes | Embers from lit campfires. |
| Spark enabled (Fire Ambient) | Yes | Sparks from fire. |
| Ember enabled (Fire Ambient) | Yes | Embers from fire. |
| Particle enabled (Anvil Crafting Sparks) | Yes | Sparks when an anvil is used. |
| Particle enabled (Grindstone Crafting Sparks) | Yes | Sparks when a grindstone is used. |
| Particle enabled (Block Falling) | Yes | Bits from falling and landing blocks. |
| Particle enabled (Redstone Interaction) | Yes | Dust when you change a repeater, comparator or redstone dust. |
| Smoker Smoke enabled | Yes | Thick smoke from lit smokers. |
| Furnace Embers enabled | Yes | Embers and sparks from lit furnaces. |
| Vanilla furnace particles enabled | No | Also shows the normal game's flame and smoke at furnaces. |
| Blast Furnace Sparks enabled | Yes | Sparks from lit blast furnaces. |

</details>

<details>
<summary><b>Item Interactions</b> (9)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Brushing particle mode | Dust | Dust, Vanilla-like (the normal crumbs) or Disabled. |
| Spawn when item used (Flint & Steel Spark) | Yes | Sparks when you light something. |
| Spawn when item used (Fire Charge Smoke) | Yes | Smoke when you use a fire charge. |
| Spawn when item used (Axe Strip) | Yes | Bits when you strip a log. |
| Spawn when item used (Hoe Till) | Yes | Bits when you till soil. |
| Spawn when item used (Shovel Flatten) | Yes | Bits when you make a path. |
| Spawn when honey collected | Yes | Honey drops when you fill a bottle. |
| Replace vanilla honey drops | Yes | Hives drip the mod's honey drops. |
| Accurate mace smash particles | Yes | A mace smash shows bits of the block under each spot, and not only of the one under the target. |

</details>

<details>
<summary><b>Entity Particles</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Spawn particles at max speed? | Yes | Wheel sparks on fast minecarts. |
| Spawn only with passenger? | Yes | Only for minecarts that carry someone or something. |
| Particle enabled (Lightning Strike) | Yes | Sparks and arcs where lightning hits. |
| Item Frame Interaction enabled | Yes | Dust when you use an item frame. |
| Amount of Sulfur Cube particles on block consume | 4 | Bits when a sulfur cube takes in a block, from 0 to 20. |

</details>

<details>
<summary><b>Fluid Interactions / Ambient (sliders for amount and chance are next to the switches in every tab)</b> (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Amount of particles when fluid placed | 15 | Splash when you empty a bucket, from 0 to 30. |
| Lava Bubble Pop enabled | Yes | Bubbles that pop on lava. |
| Underwater Bubble Stream enabled | Yes | Small streams of bubbles under water. |
| Underwater Bubble Stream Blocks | seagrass, tall seagrass | The blocks that give off these bubbles. |

</details>

## Differences from the Fabric mod

- *Particle z-fighting fix* and *Firefly fixes* are in the settings but do nothing. They do not reach the game's own particles.
- Some crumbs are not lined up to pixels as in the original.
- *Show config button in options screen* does nothing. The Config button is always in **Options > Mods**.
- *Render distance (blocks)* for falling blocks does nothing. Falling blocks follow the general distance for ambient particles, which is 3 chunks.
- In the Debug group only *Show particle emitter bounds* works. The other four options do nothing.
- The last option in the block tab, for falling leaves, shows its internal name (`leaves_particle_behaviour`) in place of a proper label. It works: the mod's leaves, the normal game's leaves, or none.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Does it slow the game down?**  
It adds particles, so it costs a little. If you notice it, lower the amounts for placing and breaking, or turn off bounce, fluid reactivity and additional emissions.

**Can I change how far away the particles show?**  
Yes, but only in the file `config/eg_particle_interactions.json`, in the part called `general`: `interaction_render_distance` (6), `block_render_distance` (6) and `ambient_render_distance` (3). The numbers are chunks. Edit it while the game is closed.

**Do other players see my particles?**  
No. They are only drawn in your own game.

**Can I turn off just one effect?**  
Yes. Nearly every effect has its own switch in the settings.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-particle-interactions`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-particle-interactions/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Particle Interactions belong to **Enchanted_Games**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-particle-interactions/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/particle-interactions), [source code](https://github.com/Enchanted-Games/block-place-particles), CC-BY-NC-4.0
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

The original's licence, CC BY-NC 4.0, does not allow commercial use, so neither does this port.

## Licence

CC-BY-NC-4.0, the same as the original: [LICENSE-particle-interactions.txt](LICENSE-particle-interactions.txt). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

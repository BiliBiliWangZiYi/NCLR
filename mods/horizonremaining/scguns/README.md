# Scorched Guns for Horizon

A port (by now closer to a remake) of **Scorched Guns 2** to **Horizon** (Minecraft Rust Edition, Minecraft 26.4.1).

**Version 1.0.0: the Antique tier.**

## Features

- Five guns with 3D models, first person animations and player arms: Flintlock Pistol, Hand Cannon, Musket, Blunderbuss and Doublet.
- Gun Bench and Antique Blueprint; powder and ball, grapeshot and crafting parts.
- Real bullets flown by the mod: tracers, bullet holes, headshots (1.5x), shields, falloff, `/tick freeze` support.
- World reactions: fragile blocks break, iron doors can be forced, bells, targets, TNT, water, candles, stalactites.
- Skeletons, zombies and pillagers pick up dropped guns and use them.
- Ammo HUD, five death messages, 13 languages.
- Gun information in the item tooltip.
- A starter gun and ammo in the bonus chest.
- Camera tilt when strafing (mod setting: only with guns, or always) and gun sway when jumping or falling.

## Controls

| Action | Input |
|---|---|
| Fire | Left click |
| Aim | Hold right click |
| Reload | R (changeable in Controls) |

Creative mode needs no ammo and no reload. Mod setting **Delay meter** shows the server response time of each shot.

**Testing with a mannequin:** `/summon minecraft:mannequin`, drop a gun next to it, then right click it with an empty hand for one shot, or sneak and right click to toggle continuous fire. It uses the ammo in its off hand.

## Gun traits

| `type` | Guns | Traits |
|---|---|---|
| `pistol` | Flintlock Pistol | No draw time. Shield loses 5 durability. |
| `rifle` | Musket | Goes through one target. Steadier when crouching still. Shield loses 10 and is disabled 25% of the time. |
| `shotgun` | Hand Cannon, Blunderbuss, Doublet | Pellets. Forces iron doors, breaks beds and composters, pushes back at close range, small recoil jump, disables shields. |

No gun fires under water, and they misfire 15% of the time in the rain.

## Add a gun

`data/<namespace>/guns/<item id>.json`. Only `type` is needed; anything written in the file overrides the preset.

```json
{ "type": "shotgun", "damage": 18, "magazine": 1 }
```

| Field | Meaning |
|---|---|
| `damage`, `pellets`, `spread` | Total damage, bullets per shot, cone in degrees |
| `magazine`, `reload`, `rate`, `draw` | Rounds; ticks to reload, between shots and after switching to the gun |
| `speed`, `life`, `gravity`, `falloff` | Bullet flight and damage drop (`start`, `end`, `min`) |
| `heavy`, `pierce`, `steady` | Heavy gun; targets it goes through; recoil factor when crouching still |
| `shield` | `wear` and `disable_chance` |
| `ammo` | Accept only this ammo item |
| `shoot_particles`, `smoke`, `particles`, `muzzle` | Effects. `""` in `shoot_particles` means none. Types are listed in `KNOWN` (`src/particles.rs`) |
| `sounds`, `wear` | See `src/sounds.rs`; durability per shot |

A new gun still needs its item and assets. Use the files of an existing gun as a template:

| File | Purpose |
|---|---|
| `data/<ns>/horizon/item/<gun>.json` | The item (`arm_pose` = third person pose) |
| `assets/<ns>/items/`, `models/item/`, `textures/item/` | Model and texture; `display.thirdperson_*` places it in the hand |
| `assets/<ns>/gun_animations/aim`, `shot` | Aim position, zoom, kick and camera recoil |
| `assets/<ns>/gun_animations/model`, `clip` | Optional bone model and animations (`flash`, `arms`, `"pose": "point"`) |
| `assets/<ns>/lang/` | `item.<ns>.<gun>` |

The Gun Bench recipes and blueprint pages of the built-in guns are in code (`src/bench.rs`).

## Add ammo

`data/<namespace>/ammo/<item id>.json`. Only `fits` is needed.

```json
{ "fits": ["pistol", "rifle"], "damage": 1.0, "bonus": { "#minecraft:undead": 50 },
  "effects": [ { "id": "minecraft:glowing", "seconds": 5, "level": 1 } ], "fire": 0, "freeze": 0 }
```

`damage` multiplies all damage; `bonus` only against an entity type or `#tag`. The off hand ammo is used first, and a magazine never mixes two kinds.

## Block and entity tags

In `data/scguns/tags/block/`: `bullet_unbreakable`, `bullet_always_breaks`, `bullet_heavy_only`, `bullet_forced_doors`, `bullet_ignites`, `bullet_puts_out`, `bullet_rings`, `bullet_targets`, `sound_glass`, `sound_metal`, `water`. Bullets also break any block with hardness up to 0.7 that is not listed as unbreakable.

`data/scguns/tags/entity_type/no_head.json`: creatures without headshots.

## Code map

Every file in `src/` starts with a summary of what it does and what it is linked to. Start at `src/lib.rs`.

| To change | Look at |
|---|---|
| Firing, reloading, bullets, block breaking | `src/guns.rs` |
| Gun type presets | `src/gun_types.rs` |
| Mobs / mannequin | `src/guns/mobs.rs`, `mannequin.rs` |
| Headshots, special interactions | `src/guns/headshot.rs`, `quirks.rs` |
| World reactions | `src/guns/world.rs`, `impact.rs` |
| First person drawing | `src/animation.rs` |
| HUD, sounds that follow, smoke | `src/guns/hud.rs`, `src/effects.rs` |

## Install

In the Horizon launcher open **Mods**, choose **Add from GitHub**, enter this repository and click **Build**. The game version the mod is pinned to is in `horizon-mod.toml`. If the SDK download fails with error 404, set `HORIZON_SDK_BASE=https://horizon-mirror.nikitagrimm.de`.

## Credits and license

- **Scorched Guns 2** by Ribs498 and team (ported with their permission), based on MrCrayfish’s Gun Mod.
- **Horizon port** by Pastelb96.

Licensed under the **GNU GPL version 3** (see [LICENSE](LICENSE)), like the original. Sounds are CC0; textures and models belong to their original authors.

Version history: [CHANGELOG.md](CHANGELOG.md).

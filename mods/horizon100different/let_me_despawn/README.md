# Let Me Despawn for Horizon

A Horizon port of the mod **`let-me-despawn`** by **frikinjay** —
<https://github.com/frikinjay/let-me-despawn> — LGPL-3.0, behaviour for behaviour.

## What it does

Vanilla marks a mob persistent the moment it picks up or equips an item, and a
persistent mob never despawns on its own. Persistent mobs are one of the largest
sources of entity lag, and modded worlds make it worse by spawning more of them.

This mod lets those mobs run the normal despawn check again. Anything they picked
up is dropped on the ground first, so nothing is lost.

A mob named with a name tag still never despawns.

## How it works

The original clears `persistenceRequired` inside `Mob.setItemSlotAndDropWhenKilled`
and drops the equipment in `Mob.checkDespawn` / `Mob.remove`.

Horizon's `MobRef::set_persistence_required` can only set that flag, never clear
it, and `Hooks::mob_despawn` hands out a read-only host that refuses the reads
this needs. So the whole check runs in **`entity_tick_pre`**, which has a
writable host:

1. A mob that is persistent only because it carries gear, has no custom name, and
   that vanilla's own `Mob.checkDespawn` rule would discard gets its equipment
   dropped at its feet.
2. It is removed on the **next** tick, so the item is not taken with it.

`entity_tick_pre` sits behind `entity_tick_listened`: a mod that hooks it must
hook that gate too and set `listened`, or the game tells no entity's tick at all.

### Vanilla's despawn rule, reproduced

`Mob.checkDespawn` discards a non-persistent mob when either holds:

- it is more than the category's despawn distance from every player (128 blocks,
  64 for water ambient), or
- it has been idle for more than 600 ticks, the 1-in-800 roll lands, and no player
  is within 32 blocks.

A mob outside both stays put, exactly as it did before this mod.

## Differences from the original

| | Original (Fabric/NeoForge) | This port (Horizon) |
|---|---|---|
| How persistence is cleared | `persistenceRequired = false` in a mixin | not cleared; the mob is discarded directly, which has the same visible result |
| Where the check runs | `Mob.checkDespawn` mixin | `entity_tick_pre`, gated by `entity_tick_listened` |
| Equipment drop | `spawnAtLocation` in `checkDespawn` / `remove` | `EntityRef::spawn_at_location`, one tick before removal |
| Which items drop | only the ones marked `picked` | every equipment slot of the mob |
| Config file (`mobNames`) | `config/letmedespawn.json` | not ported; every persistent gear-carrying mob is handled |
| `/letmedespawn` commands | add/remove mob names | not ported |
| Stacked-name matching (`Almanac.matchesStackedName`) | consulted before despawning | not ported; any custom name keeps the mob |
| Mobs in loaded but non-ticking chunks | handled by `checkDespawn` | not handled; `entity_tick_pre` only fires for ticking entities |

The "which items drop" row is the one visible difference: the original marks a
picked-up stack with a `picked` NBT tag and drops only those, while Horizon has
no mob-pickup hook to mark them with, so every slot drops. In practice that means
a mob that spawned with a helmet and later picked up a sword drops both.

## Building

```sh
horizon-launcher native-build path/to/let_me_despawn --trust-native-code
```

Native mods are compiled into the game by the launcher against the SDK the
`[native]` table pins; `cargo horizon-mod build` alone produces a `.hmod` that
the game does not load.

## Credits

- **frikinjay** — the original `let-me-despawn`: <https://github.com/frikinjay/let-me-despawn>.
- The Horizon project — the mod API this is written against.

## Licence

This port is **LGPL-3.0**, matching the original. See `LICENSE`.

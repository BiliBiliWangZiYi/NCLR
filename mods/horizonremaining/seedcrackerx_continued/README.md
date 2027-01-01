# SeedCrackerX Continued

Works out a world's seed from the structures and dungeons in the chunks your client was sent. For Horizon, Minecraft 26.4.1.

> **Playing on a server?** Some servers do not allow seed crackers, and an anticheat may react to them. Check the server's rules first.
> Outlines never go through walls on servers, only in worlds you host.

A port of [SeedCrackerX](https://github.com/19MisterX98/SeedcrackerX) 2.16.2, built on
[luhnox/horizon-seedcrackerx](https://github.com/luhnox/horizon-seedcrackerx) 0.2.3 (both MIT, see `NOTICE.md`).

Much of the logic is theirs, and a good part is new here: finding seeds on 26.4, the structure search, remembering seeds and more.
[CREDITS.md](CREDITS.md) says who made what. [CHANGELOG.md](CHANGELOG.md) says what each version changed.

## What it does

- **Finds the seed of the world you are in**, in single player and on servers. You only explore; it searches by itself.
- **Works on Minecraft 26.4**, where servers no longer send what other seed crackers need.
- **Outlines what it finds**, through walls in single player and worlds you host: shipwrecks, trial chambers, dungeons and more. It goes on after the seed is
  found.
- **Tells you what is still missing**, for example "Need about 2 more structures".
- **Remembers the seed** of each world and server, so it is there when you come back.
- **Notices a reset server**, and finds the new seed when you ask it to.
- **Stays light:** it works in the background and reads only the chunks that matter.
- **Stays offline:** nothing is sent anywhere.

In the game it was tried in three new worlds, and each time the seed was the one `/seed` gave.

## How to use it

1. Join a world and fly or walk around. Oceans are quickest, for their shipwrecks.
2. The chat counts what was found and says what is still needed. About four structures and a few dungeons are enough.
3. When there is enough it searches, for up to a minute or two. You can go on playing.
4. **"Found the world seed"** comes with the number. Click it to copy it.

It only works while the game is not paused. If you fly past a structure very fast it can be missed: slow down near it for a moment.

## What it looks for

| | Name in commands | Outline | Helps with |
|---|---|---|---|
| Shipwreck | `SHIPWRECK` | cyan | the first 48 bits |
| Trial chambers | `TRIAL_CHAMBERS` | orange | the first 48 bits |
| Desert temple | `DESERT_TEMPLE` | pink | the first 48 bits |
| Jungle temple | `JUNGLE_TEMPLE` | pink | the first 48 bits |
| Igloo | `IGLOO` | pale blue | the first 48 bits |
| Witch hut | `SWAMP_HUT` | pink | the first 48 bits |
| Pillager outpost | `PILLAGER_OUTPOST` | orange | the first 48 bits |
| Ocean monument | `MONUMENT` | blue | the first 48 bits |
| Buried treasure | `BURIED_TREASURE` | yellow | the first 48 bits, a little |
| End city | `END_CITY` | purple | the first 48 bits |
| End pillars | `END_PILLARS` | purple | 16 of the first 48 bits |
| Dungeon | `DUNGEON` | red | the last 16 bits, and being certain |

## Install

In the Horizon launcher, open **Mods**, choose **Add from GitHub**, paste this repository's address, then press **Build**. Or put
a packed `seedcrackerx_continued-<version>.hmod` in the instance's `horizon-native-mods` folder, restart the launcher and press **Build**.

It is a native mod: it runs with your rights, so read the source first. Many servers do not allow mods like this.

## Which Horizon versions it works with

Meant for every Horizon build of Minecraft 26.4. They are all 26.4.1; Horizon never released a build of plain 26.4.

The manifest names one build because the format asks for one. On any other 26.4.1 build the launcher compiles the mod again, which
works because it uses only the public mod API and no mixins. It has been compiled against these seven,
from the first day of 26.4.1 on, and played on the one of 24 December:

| Horizon commit | Date | |
|---|---|---|
| `c7911282` | 20 December 2026 | the first of 26.4.1 |
| `7081b952` | 21 December | |
| `cc7bbeba` | 22 December | |
| `e1851c5f` | 23 December | |
| `ee172b7b` | 24 December | Nightly; the one it was played on |
| `0342a42b` | 25 December | Nightly |
| `95110dcd` | 26 December | |

A later update can still change the mod API. `.github/workflows/horizon.yml` compiles and tests the mod against the newest Horizon
every day, and opens an issue here when that fails. A new Minecraft version (26.4.2, 26.5) needs its number in `seedcrackerx/horizon-mod.toml`,
and a check that structures and dungeons are still placed the same way.

## How it finds a seed

Minecraft 26.4 stopped sending the hash of the seed, which SeedCrackerX used for its last step. This version waits instead:

1. **Structures give the first 48 bits.** Every kind counts: shipwrecks, trial chambers, temples, igloos, witch huts,
   outposts, monuments and buried treasure. The search starts after about four or five, and takes up to a minute or two in the
   background; more structures make it faster. Each later find rules out seeds that do not fit.
2. **Dungeons give the last 16.** They are placed by the whole seed. Three are enough once one structure seed is left.

It prints a seed as found only when it is the only one that fits and chance is ruled out. The search then
ends, but new structures still get outlines.

## It remembers the seed

A seed that was found is saved for that world or server. On the next visit it is shown at once and nothing is searched. It stays until
you ask for a change:

- Without a seed yet, the finds of earlier visits are used once you are near them and the dungeons are still there. If three or more
  are gone, the chat says that this looks like a different world and offers to start fresh.
- What you find is held against the saved seed. If most of the last finds do not fit, the chat says so once: the server was probably
  reset.
- `/seedcracker seed check` then forgets the old seed with everything found in the old world, and searches again with what you found
  on this visit. If the seed still fits, it says so and changes nothing.
- `/seedcracker data clear` forgets it whether it fits or not.

A world is known by the name of its folder, a server by its address.

## Commands

| Command | What it does |
|---|---|
| `/seedcracker` | What was found, and what to look for next |
| `/seedcracker seed check` | Checks the saved seed, and starts over if the world changed |
| `/seedcracker cracker ON` / `OFF` | Turns searching on or off |
| `/seedcracker render outlines OFF` / `ON` / `XRAY` | Outlines: none, hidden behind blocks, or through walls (on servers always hidden behind blocks) |
| `/seedcracker render distance 64` / `128` / `256` / `ALL` | How far away outlines are drawn |
| `/seedcracker finder` | Lists what is looked for |
| `/seedcracker finder type <NAME> ON` / `OFF` | Turns one kind of structure on or off |
| `/seedcracker finder reload` | Reads the loaded chunks again |
| `/seedcracker data restore` | Uses what was found on an earlier visit, without waiting for the check that it is the same world |
| `/seedcracker data fresh` | Drops what earlier visits found and keeps what this one did |
| `/seedcracker data clear` | Forgets the seed and everything found in this world |

The same settings are in Options > Mods.

## What it touches

- **Network:** nothing. The online seed database of the original is not in this version.
- **Files:** its settings, and `horizon-mod-data/seedcrackerx_continued/found/`, one small text file for each world, with the seed
  and the places of what was found.
- **The game:** only the public mod API, no mixins. It never asks the game for the seed, in single player either.
- **Load:** one low-priority thread reads chunks, and a search uses one more. **Seed search: Fast** in the settings uses
  two, for about half the wait.
- **Other mods:** it adds no blocks, items or keys, and leaves at least half of the free outline lines of each frame to others.

## Performance

| | Cost |
|---|---|
| Exploring | Under 0.2% of one processor core once the chunks around you are read |
| Searching for the seed | One low-priority processor thread, until the search ends. **Seed search: Fast** uses two and takes about half as long |
| Memory | About 5 MB at most while exploring |
| Graphics | Only the outlines, at most 1,200 lines, and none when nothing is in range |

A search with 4 structures and 12 dungeons took about 43 seconds on Gentle and 24 on Fast. Processor time and memory were
measured outside the game with saved worlds, so your numbers will differ. Frame rate has not been measured.

## Limits

- Worlds or chunks made before 1.18 place dungeons differently, so their seed is not finished.
- A server that hides spawners (anti-xray) hides dungeons until you are close to them.
- Servers behind one address (a network of several worlds) share one seed and one set of finds. Use `/seedcracker seed check` after changing world.
- Many servers do not allow mods like this.

## Changes from horizon-seedcrackerx 0.2.3

- New `.hmod` package and mod API; no mixins.
- Fixed `WorldgenRandom`: it drew numbers as the source it wraps does, not as the game does, so no dungeon ever fit its seed.
- The last step uses dungeons alone, across all structure seeds still possible.
- The structure search is new: it uses every kind of structure from the start, copes with one that was changed, and uses one
  thread (or two) instead of all of them.
- Outlines are brighter, fade with distance and stop at 128 blocks by default.
- Chunks are tested cheaply first, and only those that may hold something are copied, the nearest first.
- A trial chamber is still found with up to 2% of its blocks changed (glow lichen, a dungeon built into it).
- Removed: the seed database, biome search, and the finders SeedCrackerX's README says to keep off (emerald ore, end gateway,
  desert well, warped fungus).

## Building and testing

The mod API comes from Horizon's source, linked where the SDK would be:

```sh
git clone --depth 1 https://github.com/horizon-rust/horizon ../horizon
mkdir -p seedcrackerx/.horizon/sdk && ln -s "$PWD/../horizon" seedcrackerx/.horizon/sdk/api
cd tests && cargo test --release
```

The mod is in `seedcrackerx/`; the launcher takes no Rust files beside a mod's own, so the tests are a crate of their own. The
ignored tests need chunks of a real world, which are not in this repository.

This port to 26.4.1 was written with Claude; see [CREDITS.md](CREDITS.md).

## Something wrong?

[Open an issue](https://github.com/ThribhuwanR/seedcrackerx-horizon/issues/new/choose): no seed found, a wrong seed, a structure that
is not detected, a crash, or an idea. Add what `/seedcracker` says and your mod and Horizon versions. Issues are public, so leave out
server addresses and seeds you want to keep private.

## Licence

[MIT](LICENSE), like SeedCrackerX and luhnox's port. You may use, change and share it, as long as you keep the copyright notices of
everyone who made it. [NOTICE.md](NOTICE.md) lists the originals and [CREDITS.md](CREDITS.md) says who did what.

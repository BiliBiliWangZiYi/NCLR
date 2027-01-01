# Dungeon Explorer (unofficial)

A native Horizon mod for the Catacombs of Hypixel SkyBlock. Its features and the look of its menu are
after [NoammAddons](https://github.com/Noamm9/NoammAddons); the Terminal Solver and the Invincibility
Timer are after Odin; the Terminal Display, the Deployables, the Croesus features and the keys of the
Wither and Blood doors are after Devonian. It is written anew in Rust, and is not made or supported by
the authors of those mods.

Install: put `dungeon.hmod` in `horizon-native-mods`, turn it on in the launcher, press **Compile**,
start the game.

- **Right Shift** or `/de`: the menu. Left click turns a feature on, right click opens its options.
- `/de hud`: move and size what is on the screen.
- `/de water`: in the Water Board, finds a new way from the levers and doors as they are. A key can be chosen for it too.
- `/termsim`: practise the terminals, with or without the solver; the records are apart.
- `/ndw add`, `edit`, `remove`, `clear`: your own waypoints in dungeon rooms.
- `/croesusblacklist`: items Croesus Profit shall not count.
- `/de gyro`: in the boss room of floor 6, marks the block you aim at as one to gyro during the terracottas, or unmarks it: for your class, Berserk or Archer, or the one named after it (`/de gyro archer`).
- `/pcbl`: players whose party commands are not answered.

The menu takes the colour of the theme chosen in HQL, or one of your own.

Mobs, keys, doors, secrets and players are only marked when you can see them. Nothing plays for you: a key or a click does
one thing, Auto Requeue aside. Everything but the practice terminals is off until you turn it on in the menu; what refuses a wrong click, takes a key
or writes to the party has a switch of its own, off too.

## Multiplayer

**Servers may forbid some of this.** Some features may be disallowed or trigger anticheats on the server you join: read its rules first (Hypixel's are at hypixel.net/rules) and turn off what they do not allow. What changes your input, or writes to other players, is off until you turn it on. Nothing is drawn through walls. Use at your own risk; not affiliated with Hypixel or Mojang.

## What it asks the network

- `hysky.de`: prices, only in dungeons, in the Dungeon Hub and when an auction is made; nothing about you is sent.
- `api.hypixel.net`: the public page of the mayor, without a key.

## Licence

GPL-3.0-or-later, see `LICENSE`.

- NoammAddons, by Noamm and contributors: GPL-3.0.
- Devonian, by DocilElm and Ch1ck3nNeedsRNG: GPL-3.0.
- The secret routes: Secret Routes Mod (https://github.com/yourboykyle/SecretRoutes), Copyright 2025 yourboykyle, wyannnnn (R-aMcC), zzyyrraa, Itplays, 3ppopka: GPL-3.0. Renamed and turned to this mod's rooms, 2026-12-30.
- The places of the blood room's mobs: predever (clear.predever.com).
- Odin, Copyright (c) 2025, odtheking, and the room columns of dtMap, Copyright (c) 2026, rice.who:
  BSD 3-Clause License, as follows.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Written with the help of an AI coding agent (Claude Code). Report problems in this repository.

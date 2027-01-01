<img src="icon.png" width="96" align="right" alt="">

# Villager Trade Reroller for Horizon

**Rerolls a villager's trades by itself until the trade you want comes up.**

A port of the Fabric mod [Villager Trade Reroller](https://modrinth.com/mod/villager-trade-reroller) by **Joplayz** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Pick a villager and a trade. The mod breaks and places the workstation until the trade shows up](screenshots/reroll.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [4.1.3-h2](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/tag/v4.1.3-h2) | [villager-4.1.3-h2.hmod](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/download/v4.1.3-h2/villager-4.1.3-h2.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [4.1.3-h1](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/tag/v4.1.3-h1) | [villager-4.1.3-h1.hmod](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/download/v4.1.3-h1/villager-4.1.3-h1.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [4.1.3-26.3-h1](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/tag/v4.1.3-26.3-h1) | [villager-4.1.3-26.3-h1.hmod](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/releases/download/v4.1.3-26.3-h1/villager-4.1.3-26.3-h1.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

A new villager's first trades are random. To get the one you want, such as a cheap Mending book from a librarian, you break its workstation, wait for it to lose its job, place the workstation again, open the trades and look. Then you do it again, often for an hour.

This mod does that loop for you. You pick a villager and its workstation, say which trade you want and how much you will pay, and press a key. A small panel counts the attempts while you watch. When the trade comes up, everything stops, a sound plays and the trade window stays open so you can buy it.

## Features

- **The whole loop, by itself.** It opens the villager, reads the trades, breaks the workstation, waits until the job is gone, places the workstation from your hotbar and checks again. It goes on until a trade fits or you stop it.
- **Books and items.** Look for an enchanted book with a lowest level and a highest price, or for any other beginner trade with the item, amount, payment and price you want. Lists with a search box help you pick, and **Custom search** takes any item name or ID.
- **All 13 workstations.** It works for every job: lectern, composter, barrel, fletching table, loom, blast furnace, smithing table, grindstone, brewing stand, cauldron, stonecutter, cartography table and smoker.
- **Many searches at once.** Add as many searches as you like. Any one that fits stops the reroller. Each one is marked Searching, Found, Acquired or Ignored.
- **Easy pairing.** Aim at a villager and press a key to see the workstations near it, with green markers in the world. If you place a workstation next to a single villager, the mod pairs the two by itself.
- **Search from the trade window.** A **Find trades** button appears in a villager's trade window. Pick a trade, set the price and click **Save and start**.
- **Wishlists.** Save your searches under a name and load them again later. You can copy a list as text and paste one from a friend. Three starter lists are included: armor books, tool books and sticks for emeralds.
- **Saved trades and better prices.** The best offer for each search is kept. **Search better** goes on until a cheaper one turns up. For books, the lowest price the normal game can give is shown as well.
- **Status panel.** A small panel shows the state, attempts, time and keys. The detailed version lists every search with its price limit and best offer. You can drag it anywhere and change its size from 50% to 150%.
- **Careful with your things.** It picks the best tool in your hotbar and skips tools that are almost broken. It pauses, and tells you why in chat, if you open a menu, walk too far away, change worlds or run out of workstations.
- **Sound and message when found.** An experience sound and a small pop-up tell you that a trade was found. Both can be switched off.

## Getting started

1. Check that the server you play on allows this. Find an adult villager you have never traded with, and place a workstation next to it.
2. Put a matching tool in your hotbar, for example an axe for a lectern. Stand close enough to pick up the workstation when it drops.
3. Aim at the villager and press **L**. Choose the workstation and click **Use this pair**.
4. In Horizon, **L** also opens the Advancements screen. If that opens instead, change one of the two keys under **Options > Controls > Key Binds**.
5. In the screen that opens, click **+ Book search** or **+ Item trade**, pick a trade and set the highest price.
6. Click **Resume / Retry**, or close the screen and press **J**. Press **J** again to pause, or **K** to stop at once.
7. When a trade is found, buy it once. That locks the villager's trades so they stay.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Rerolling a librarian, with the attempts counted](screenshots/working.jpg)
*Rerolling a librarian, with the attempts counted*

![The main screen next to a librarian](screenshots/screen.jpg)
*The main screen next to a librarian*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Pause / Resume Reroller | J | Starts, pauses or goes on. |
| Emergency Stop (Reroller) | K | Stops at once. |
| Select villager / workstation | L | Pairs the villager or workstation you aim at. |
| Open Reroller Config | N | Opens the main screen, or the saved trades if one was just found. Pauses the reroller. |
| Next HUD page | H | Shows the next page of the detailed panel. |

## Settings

<details>
<summary><b>Workstation setup</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Use targeted block | button | Saves the block you aim at as the workstation's place. |
| Clear Position | Not set | Forgets the saved place. |
| Workstation X | not set | The workstation's place, typed by hand. The box shows 0 until one is set. |
| Workstation Y | not set | The same. The box shows 64 until one is set. |
| Workstation Z | not set | The same. The box shows 0 until one is set. |

</details>

<details>
<summary><b>Timing</b> (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Close Screen Delay (ticks) | 20 | How long to wait after closing the trades before breaking the workstation, from 5 to 100. 20 ticks are one second. |
| Retry Delay (ticks) | 40 | How long to wait after breaking the workstation before placing it again, from 10 to 200. Raise both on a slow server. |

</details>

<details>
<summary><b>Display</b> (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Show HUD Overlay | on | Shows the status panel once you have started. |
| Detailed HUD | off | Lists every search with its state, price limit and best offer. |
| Play sound when found | on | Plays the experience sound when a trade fits. |
| Show found notification | on | Shows a small pop-up with the item or book. |
| Move HUD | button | Drag the panel, change its size (100%) in all, in width or in height, and turn on snapping to edges and center (off). |

</details>

<details>
<summary><b>Each book search</b> (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Enchantment name or ID | none | The book you want. |
| Min Level | 1 | The lowest level that counts. |
| Maximum payment quantity | 64 | The most emeralds you will pay. |

</details>

<details>
<summary><b>Each item search</b> (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Item received (name or ID) | from the trade you pick | The item you want. |
| Minimum received quantity | from the trade you pick | The smallest amount that counts. |
| Maximum payment quantity | from the trade you pick | The most you will pay. |
| Payment item (name or ID) | from the trade you pick | What you pay with. |
| Second payment (optional name or ID) | from the trade you pick | A second item the trade asks for. If empty, trades that ask for one do not count. |
| Maximum second payment | from the trade you pick | The most of that second item you will pay. |

</details>

## Differences from the Fabric mod

- If you make the panel wider or taller on its own, the box stretches but the letters do not. They follow the smaller of the two sizes. In the original the letters stretch as well.
- The settings open from **Options > Mods** or with **N**, so you need no extra menu mod.
- It only works on adult villagers at the first level that nobody has traded with, as in the original. Locked trades cannot be rerolled.
- The lists show the normal game's beginner trades. On servers with changed trades, use **Custom search**.

## Multiplayer

It clicks, breaks and places for you. Many servers don't allow that, and it can set off an anticheat. Check the rules first. It does nothing until you start it. Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Is it allowed on servers?**  
Many servers do not allow it. The mod clicks, breaks and places for you, and that can set off an anticheat. Check the rules first. It does nothing until you start it.

**Why does it say the villager kept its job?**  
Another workstation of the same kind is close by, so the villager took that one. Remove it and resume.

**Can I do something else while it runs?**  
No. Stay next to the villager and keep menus closed. Opening one pauses the reroller.

**Does it use up my tools?**  
Breaking the workstation wears the tool down as usual. Tools with 10 uses or fewer left are skipped.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-villager-trade-reroller`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Villager Trade Reroller belong to **Joplayz**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-villager-trade-reroller/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/villager-trade-reroller), [source code](https://github.com/Joplayz/villager-reroll), MIT
- YetAnotherConfigLib: by isXander, [LGPL-3.0](https://github.com/isXander/YetAnotherConfigLib), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-yacl](LICENSE-yacl). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

<img src="icon.png" width="96" align="right" alt="">

# Controlling for Horizon

**Search, sort and filter your key binds, and find keys that clash.**

A port of the Fabric mod [Controlling](https://modrinth.com/mod/controlling) by **Jaredlll08** to [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**This is a 1:1 port, not a lookalike.** It is translated from the original mod's own source code, not a new mod inspired by it. The goal is that you get the same mod people play on Fabric: the same features, the same screens and the same settings. Anything that still differs is listed under [Differences from the Fabric mod](#differences-from-the-fabric-mod).

![Type to find a key bind](screenshots/search.gif)

## Download

| Minecraft | Made for | Release | File |
| --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [26.3.4-h1](https://github.com/ItsTheLemon/horizon-controlling/releases/tag/v26.3.4-h1) | [controlling-26.3.4-h1.hmod](https://github.com/ItsTheLemon/horizon-controlling/releases/download/v26.3.4-h1/controlling-26.3.4-h1.hmod) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [26.3.4](https://github.com/ItsTheLemon/horizon-controlling/releases/tag/v26.3.4) | [controlling-26.3.4.hmod](https://github.com/ItsTheLemon/horizon-controlling/releases/download/v26.3.4/controlling-26.3.4.hmod) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [26.3.4-26.3](https://github.com/ItsTheLemon/horizon-controlling/releases/tag/v26.3.4-26.3) | [controlling-26.3.4-26.3.hmod](https://github.com/ItsTheLemon/horizon-controlling/releases/download/v26.3.4-26.3/controlling-26.3.4-26.3.hmod) |

Pick the file for the Horizon build you play on. Each file works only on the build it names.

**About the 26.3 file:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1 (checked on 24 December 2026). The 26.3 file is for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 file.

## About

The more mods you have, the longer the Key Binds screen gets. Finding one action means scrolling through all of them. When two actions share a key, you have to look for the other one yourself.

Controlling replaces that screen with one you can search. Type part of a name and only the matching actions stay. Buttons at the bottom sort the list, show only the clashes, show only the actions without a key, or list the keys that are still free. Actions from your other mods are in the same list.

## Features

- **Search as you type.** The cursor is in the search box when the screen opens. Type part of an action's name and the list shrinks to what matches.
- **Search by key or category.** Start with `key:` to find what is on a key, or `category:` to see one group of actions. `name:` does the same as plain text. You can use more than one at once.
- **Suggestions.** A small list under the box offers search words and values that exist. Pick one with the arrow keys and Enter, or click it. Parts of a search that the mod does not know are underlined.
- **Show Conflicts.** Lists only the actions that share a key with another action. Press the button again to see everything.
- **Show Unbound.** Lists only the actions that have no key.
- **Clashes stand out.** An action that shares its key gets a yellow bar and yellow brackets. Point at it to read which other actions use that key.
- **Sort.** One button goes through the orders: none, action A to Z, action Z to A, key A to Z and key Z to A.
- **Toggle Free.** Switches to a list of every key that nothing uses yet. You can search that list too. Press the button again to go back.
- **Safer Reset Keys.** The first press changes the button to **Confirm?**. Only the second press resets all keys. Each action also has its own Reset button.

## Getting started

1. Open **Options > Controls > Key Binds**. The new screen is there right away.
2. Type part of an action's name, for example `drop`.
3. Click the button next to the action and press a key or a mouse button. Esc removes the key instead.
4. Press **Show Conflicts** to see if anything clashes.

## Screenshots

Taken in game with this port, on Minecraft 26.4.1.

![Searching for sneak](screenshots/found.jpg)
*Searching for sneak*

![The new Key Binds screen](screenshots/keys.jpg)
*The new Key Binds screen*

## Keys

| Action | Default | What it does |
| --- | --- | --- |
| Jump to the search box | `Ctrl + F` (`Cmd + F` on macOS) | Only inside the Key Binds screen. Puts the cursor back in the search box. |
| Clear the search | `Right mouse button` on the box | Empties the search box. |
| Leave the box or the screen | `Esc` | The first press leaves the search box, the next one closes the screen. |

## Differences from the Fabric mod

- Tab and arrow keys don't move between the buttons.
- Horizon can store a key together with Shift, Ctrl or Alt. The screen shows such keys, but a key you set here is always a single key.
- Show Conflicts compares only the main key. Two actions on the same key with different Shift, Ctrl or Alt keys are listed together.

## Multiplayer

Some servers may not allow some of these features, and an anticheat may flag them. Check the server's rules before you use it there.

## Questions

**Where are the settings?**  
There are none. The mod only changes the Key Binds screen, and your keys are saved where the game saves them.

**Why does Show Conflicts list actions that aren't yellow?**  
Two actions that share a key and are both still on their default keys are not marked yellow, but Show Conflicts lists them.

**Where did the category headings go?**  
They are hidden while you search, sort or filter. Clear the search, set Sort to None and press **Show All** to get them back.

**How do I remove a key from an action?**  
Click its button and press Esc.

## Install

1. Download the file for your Horizon build from the table at the top.
2. Put it in the `horizon-native-mods` folder of your instance and turn it on in the Horizon launcher.
3. Start the game. The launcher builds the mod and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** `horizon-launcher native-build path/to/horizon-controlling`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-controlling/tree/mc-26.3) branch is for 26.3.

## Credits

The idea, the design and the original code of Controlling belong to **Jaredlll08**. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-controlling/issues) and not to them.

- Original mod: [Modrinth](https://modrinth.com/mod/controlling), [source code](https://github.com/jaredlll08/Controlling), MIT
- Searchables: by Jaredlll08, [MIT](https://github.com/jaredlll08/Searchables), ported along with it
- Cloth Config: by shedaniel, [LGPL-3.0](https://github.com/shedaniel/cloth-config), ported along with it
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude)

## Licence

MIT, the same as the original: [LICENSE](LICENSE). Bundled libraries keep their own: [LICENSE-cloth](LICENSE-cloth), [LICENSE-searchables](LICENSE-searchables). The icon is cut from a screenshot of this port and isn't the original's logo.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

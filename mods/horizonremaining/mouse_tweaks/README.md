# Mouse Tweaks for Horizon

Standalone version of Horizon's built-in Mouse Tweaks controls (`horizon_inventory`), packaged
as its own mod. Original Mouse Tweaks by Ivan Molodetskikh (YaLTeR), BSD-3-Clause.

- Right-drag holding a stack: one item into each slot.
- Left-drag holding a stack: gathers matching items. Shift + left-drag: moves every slot passed.
- Scroll wheel over a slot: down sends one item to the other side, up brings one back.
- Sort buttons on the inventory and chests, plus an optional sort key.

**Everything starts off.** Turn the controls on in Mods → Mouse Tweaks. They change what mouse clicks do
in inventories; some servers may not allow that, so check a server's rules before using them there.

Works in the player inventory, chests, barrels, ender chests, shulker boxes, hoppers,
dispensers, droppers, furnaces and crafting tables. Settings: Mods → Mouse Tweaks.
Don't also turn on the built-in **Horizon Inventory** mod: both would handle the same clicks.

## Install

Native (Rust source) mod, pinned to Horizon build `c666da0c` (Minecraft 26.3, 19 Dec 2026).

    horizon-launcher native-build mouse_tweaks --trust-native-code

Licence: LGPL-3.0-or-later (from Horizon's code), see LICENSE and LICENSE-GPL-3.0.txt.

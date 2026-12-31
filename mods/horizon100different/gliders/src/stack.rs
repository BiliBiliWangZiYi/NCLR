// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! Paragliders as item stacks: reading and writing what has been done to one, what the anvil
//! makes of one, and what its tooltip says.

use crate::flight::{self, GliderFlags};
use mod_api::*;

pub fn flags(stack: &ItemStack) -> GliderFlags {
    stack
        .custom_model_data_strings()
        .first()
        .map(|word| GliderFlags::read(word))
        .unwrap_or_default()
}

pub fn set_flags(stack: &mut ItemStack, flags: GliderFlags) -> bool {
    let word = flags.word();
    let data = Tag::compound([("strings", Tag::List(vec![Tag::String(word.as_str().into())]))]);
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_model_data".into(), data);
    stack.apply_components(&patch).is_ok()
}

/// The words written in a name: its literal parts, in order. A name given on an anvil is all
/// literal; the item's own name is a translation and gives nothing.
fn words(text: &Text, into: &mut String) {
    if let mod_api::text::TextContent::Literal(part) = &text.content {
        into.push_str(part);
    }
    for child in &text.children {
        words(child, into);
    }
}

/// Whether the paraglider has been named into the X-Wing.
pub fn is_space(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.display_name(host).is_some_and(|name| {
        let mut written = String::new();
        words(&name, &mut written);
        flight::is_space_name(&written)
    })
}

/// The paraglider in `player`'s chest slot: its place in [`flight::TIERS`], what has been done to
/// it and whether it is the X-Wing. None when they wear something else.
pub fn worn_stack(host: &dyn Host, player: PlayerRef) -> Option<(usize, GliderFlags, bool)> {
    let living = host.living(player.entity())?;
    let stack = living.equipment(host, EquipmentSlot::Chest)?;
    let tier = flight::tier_of(&stack.item().id(host))?;
    Some((tier, flags(&stack), is_space(host, &stack)))
}

/// As [`worn_stack`], without the name.
pub fn worn(host: &dyn Host, player: PlayerRef) -> Option<(usize, GliderFlags)> {
    let living = host.living(player.entity())?;
    let stack = living.equipment(host, EquipmentSlot::Chest)?;
    let tier = flight::tier_of(&stack.item().id(host))?;
    Some((tier, flags(&stack)))
}

/// The original's anvil: its own paper repairs a paraglider whole and mends it if broken, for 5
/// levels; an upgrade goes on for 10. Like the original, the anvil takes the whole stack put
/// beside it. Anything else is left to the game.
pub fn anvil(host: &dyn Host, update: &mut mod_api::item::menu::AnvilUpdate) {
    let Some(tier) = flight::tier_of(&update.left.item().id(host)) else {
        return;
    };
    let Some(added) = update.right.as_ref().map(|right| right.item().id(host)) else {
        return;
    };
    let mut made = flags(&update.left);
    let mut result = update.left.clone();
    let cost = if added == flight::TIERS[tier].paper {
        made.broken = false;
        result.set_damage(0);
        5
    } else if added == flight::COPPER_UPGRADE_ID {
        made.copper = true;
        10
    } else if added == flight::NETHER_UPGRADE_ID {
        made.nether = true;
        10
    } else {
        return;
    };
    if !set_flags(&mut result, made) {
        return;
    }
    update.output = Some(result);
    update.xp_cost = cost;
    // Nothing counted: the anvil empties the slot, as the original's never set a count.
    update.material_cost = 0;
}

/// The original's lines: which upgrades it carries, under its name.
pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let plain: &dyn Host = host;
    if flight::tier_of(&event.stack.item().id(plain)).is_none() {
        return;
    }
    let flags = flags(event.stack);
    if !(flags.copper || flags.nether) {
        return;
    }
    let mut extra = vec![line("tooltip.gliders.installed_upgrades", false)];
    if flags.copper {
        extra.push(line("tooltip.gliders.copper_upgrade", true));
    }
    if flags.nether {
        extra.push(line("tooltip.gliders.nether_upgrade", true));
    }
    let at = event.lines.len().min(1);
    event.lines.splice(at..at, extra);
}

fn line(key: &str, bullet: bool) -> (Text, u32) {
    let text = Text::translate(key, Vec::new());
    let text = if bullet { Text::literal("- ").append(text) } else { text };
    // u32::MAX keeps the text's own colour, which the language file gives it.
    (text, u32::MAX)
}

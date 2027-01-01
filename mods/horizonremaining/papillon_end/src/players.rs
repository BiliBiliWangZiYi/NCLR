//! What stays with a player: the codex gift and the items kept at death.
use crate::util::*;
use mod_api::{
    AttachmentCodec, AttachmentType, BlockClick, Compound, GameRuleValue, Holder, ItemDrop, ItemStack, LevelRef, RandomSource, Registrar,
    ServerHost, SoundSource, Tag,
};

/// `codex`: the player has had their codex. `kept`: the items a death left them.
static PLAYER: AttachmentType<Compound> = AttachmentType {
    namespace: "papillon_end",
    name: "player",
    default: Compound::new,
    codec: Some(AttachmentCodec { encode: |data| Ok(data.clone()), decode: |data| Ok(data.clone()) }),
    copy_on_death: true,
    sync: false,
};
const KEPT_RULE: &str = "papillon_end:kept_items_percent";

const DRAGON_RULE: &str = "papillon_end:dragon_respawn";

pub fn register(registrar: &mut dyn Registrar) {
    let category = "papillon_end:papillon_end";
    // A refusal already stops the mod from loading, with its reason.
    let _ = registrar.game_rule_category(category);
    let _ = registrar.game_rule_int(KEPT_RULE, category, 40, 0, 100);
    let _ = registrar.game_rule_bool(DRAGON_RULE, category, false);
}

/// Whether this click would call the Ender Dragon back while the rule forbids it: a crystal on
/// the bedrock of the exit portal once the dragon is dead.
pub fn refuses_crystal(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let [x, _, z] = click.pos;
    if x.abs() > 4 || z.abs() > 4 || !click.stack.is_some_and(|s| is_item(host, s, "minecraft:end_crystal")) {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let Some(level) = player.level(host).filter(|l| l.dimension_id() == "minecraft:the_end") else { return false };
    let dead = level.dragon_fight(host).is_some_and(|f| f.dragon_killed);
    if !dead || level.block(host, click.pos) != host.block_key("minecraft:bedrock") {
        return false;
    }
    if matches!(host.game_rule(DRAGON_RULE), Ok(GameRuleValue::Bool(true))) {
        return false;
    }
    let _ = player.tell(host, message("dragon_no_respawn", "gray"));
    true
}

fn read(host: &mut dyn ServerHost, player: u128) -> Compound {
    PLAYER.get_existing(host, Holder::Player(player)).ok().flatten().unwrap_or_default()
}

/// The codex, once, to whoever sets foot in the End.
pub fn entered(host: &mut dyn ServerHost, uuid: u128, dimension: &str) {
    if dimension != "minecraft:the_end" {
        return;
    }
    let mut data = read(host, uuid);
    if data.contains_key(&"codex".into()) {
        return;
    }
    let (Some(player), Some(book)) = (host.player(uuid), stack(host, "papillon_end:codex", 1)) else { return };
    if player.give_stack(host, book).is_err() {
        return;
    }
    data.insert("codex".into(), Tag::Byte(1));
    let _ = PLAYER.set(host, Holder::Player(uuid), data);
    let _ = player.tell(host, message("codex_received", "light_purple"));
    player.play_sound(host, "minecraft:block.amethyst_block.resonate", SoundSource::Players, 1.0, 0.8);
}

/// How many of `count` stacks are kept.
fn kept_count(count: usize, percent: i32) -> usize {
    (count as f64 * f64::from(percent.clamp(0, 100)) / 100.0).round() as usize
}
/// Takes `count` random items out of `from`.
fn take_random<T>(from: &mut Vec<T>, count: usize, mut below: impl FnMut(usize) -> usize) -> Vec<T> {
    (0..count.min(from.len())).map(|_| from.swap_remove(below(from.len()))).collect()
}

/// A part of what a dying player drops stays theirs. With keepInventory nothing drops, so nothing is done.
pub fn died(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, drops: &mut Vec<ItemDrop>) {
    let percent = match host.game_rule(KEPT_RULE) {
        Ok(GameRuleValue::Int(percent)) => percent,
        _ => 40,
    };
    let count = kept_count(drops.len(), percent);
    let Some(kept) = draw(host, level, |r| take_random(&mut *drops, count, |n| (r.next_double() * n as f64) as usize)) else { return };
    let mut data = read(host, uuid);
    let mut saved = match data.remove(&"kept".into()) {
        Some(Tag::List(list)) => list,
        _ => vec![],
    };
    let before = saved.len();
    saved.extend(kept.iter().filter_map(|d| d.stack.to_saved_nbt(host)).map(Tag::Compound));
    data.insert("kept".into(), Tag::List(saved.clone()));
    // Whatever could not be put aside drops as usual: nothing may be lost.
    if saved.len() - before != kept.len() || PLAYER.set(host, Holder::Player(uuid), data).is_err() {
        drops.extend(kept);
    }
}

pub fn respawned(host: &mut dyn ServerHost, uuid: u128) {
    let mut data = read(host, uuid);
    let Some(Tag::List(kept)) = data.remove(&"kept".into()) else { return };
    let Some(player) = host.player(uuid) else { return };
    if PLAYER.set(host, Holder::Player(uuid), data).is_err() {
        return;
    }
    for tag in kept {
        if let Tag::Compound(nbt) = tag
            && let Some(stack) = ItemStack::from_saved_nbt(host, &nbt)
        {
            let _ = player.give_stack(host, stack);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_stacks_out_of_ten_are_kept() {
        assert_eq!([0, 1, 2, 10, 41].map(|n| kept_count(n, 40)), [0, 0, 1, 4, 16]);
        assert_eq!((kept_count(7, 0), kept_count(7, 100), kept_count(7, 900)), (0, 7, 7));
    }

    #[test]
    fn items_are_split_between_kept_and_dropped_without_loss() {
        let mut dropped: Vec<i32> = (0..10).collect();
        let mut kept = take_random(&mut dropped, 4, |n| n / 2);
        assert_eq!((kept.len(), dropped.len()), (4, 6));
        kept.append(&mut dropped);
        kept.sort_unstable();
        assert_eq!(kept, (0..10).collect::<Vec<_>>());
    }
}

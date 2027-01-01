use mod_api::{
    EntityRef, Host, Identifier, ItemCost, ItemStack, MerchantOffer, RandomSource, ServerHost,
};

#[derive(Clone, Copy)]
struct Quantity {
    item: &'static str,
    minimum: u32,
    choices: i32,
}

struct Trade {
    minimum_level: i32,
    payment: Quantity,
    second_payment: Option<Quantity>,
    reward: Quantity,
}

const fn quantity(item: &'static str, minimum: u32, choices: i32) -> Quantity {
    Quantity { item, minimum, choices }
}

const EMERALD: Quantity = quantity("minecraft:emerald", 1, 1);

const fn buy(level: i32, item: &'static str, minimum: u32, choices: i32) -> Trade {
    Trade { minimum_level: level, payment: quantity(item, minimum, choices), second_payment: None, reward: EMERALD }
}

const fn sell(level: i32, item: &'static str, minimum: u32, choices: i32) -> Trade {
    Trade { minimum_level: level, payment: EMERALD, second_payment: None, reward: quantity(item, minimum, choices) }
}

const BUTCHER: &[Trade] = &[
    buy(1, "mocreatures_horizon:raw_duck", 14, 5),
    buy(1, "mocreatures_horizon:raw_ostrich", 10, 3),
    buy(1, "mocreatures_horizon:raw_rat", 14, 5),
    buy(1, "mocreatures_horizon:raw_turkey", 10, 3),
    buy(1, "mocreatures_horizon:raw_venison", 10, 3),
    sell(2, "mocreatures_horizon:cooked_duck", 6, 3),
    sell(2, "mocreatures_horizon:cooked_ostrich", 5, 3),
    sell(2, "mocreatures_horizon:cooked_rat", 8, 5),
    sell(2, "mocreatures_horizon:cooked_turkey", 5, 3),
    sell(2, "mocreatures_horizon:cooked_venison", 5, 3),
];

const CLERIC: &[Trade] = &[
    buy(1, "mocreatures_horizon:ancient_silver_scrap", 4, 3),
    buy(1, "mocreatures_horizon:heart_of_darkness", 1, 1),
    buy(1, "mocreatures_horizon:heart_of_fire", 1, 1),
    buy(1, "mocreatures_horizon:heart_of_undead", 1, 1),
    sell(4, "mocreatures_horizon:mystic_pear", 2, 2),
];

const FISHERMAN: &[Trade] = &[
    Trade {
        minimum_level: 1,
        payment: quantity("minecraft:emerald", 2, 3),
        second_payment: None,
        reward: quantity("mocreatures_horizon:fish_net", 1, 1),
    },
    buy(1, "mocreatures_horizon:shark_tooth", 4, 3),
    sell(2, "mocreatures_horizon:cooked_crab", 6, 3),
    sell(2, "mocreatures_horizon:cooked_turtle", 5, 3),
];

const LEATHERWORKER: &[Trade] = &[
    buy(1, "mocreatures_horizon:fur", 9, 4),
    buy(1, "mocreatures_horizon:hide", 6, 4),
    buy(1, "mocreatures_horizon:reptile_hide", 3, 4),
];

const fn scroll(item: &'static str) -> Trade {
    Trade {
        minimum_level: 1,
        payment: quantity("minecraft:paper", 1, 1),
        second_payment: Some(quantity("minecraft:feather", 1, 1)),
        reward: quantity(item, 1, 1),
    }
}

const LIBRARIAN: &[Trade] = &[
    scroll("mocreatures_horizon:scroll_of_freedom"),
    scroll("mocreatures_horizon:scroll_of_renaming"),
    scroll("mocreatures_horizon:scroll_of_sale"),
];

const SMITH: &[Trade] = &[
    Trade {
        minimum_level: 2,
        payment: quantity("minecraft:emerald", 4, 3),
        second_payment: None,
        reward: quantity("mocreatures_horizon:ancient_silver_ingot", 1, 1),
    },
    buy(2, "mocreatures_horizon:ancient_silver_ingot", 3, 2),
];

pub fn populate(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(merchant) = host.merchant(entity) else { return; };
    let Some(profession) = merchant.profession(host) else { return; };
    let trades = match profession.as_str() {
        "minecraft:butcher" => BUTCHER,
        "minecraft:cleric" => CLERIC,
        "minecraft:fisherman" => FISHERMAN,
        "minecraft:leatherworker" => LEATHERWORKER,
        "minecraft:librarian" => LIBRARIAN,
        "minecraft:armorer" | "minecraft:weaponsmith" | "minecraft:toolsmith" => SMITH,
        _ => return,
    };
    let Some(level) = merchant.level(host) else { return; };
    let Some(world) = entity.level(host) else { return; };
    let Some(existing) = merchant.offers(host) else { return; };
    let existing_pairs: Vec<_> = existing.iter()
        .map(|offer| (
            offer.base_cost_a.stack.item().id(host),
            offer.cost_b.as_ref().map(|cost| cost.stack.item().id(host)),
            offer.result.item().id(host),
        ))
        .collect();

    for trade in trades.iter().filter(|trade| trade.minimum_level <= level) {
        if existing_pairs.iter().any(|(input, second, output)| {
            input == trade.payment.item && second.as_deref() == trade.second_payment.map(|item| item.item) && output == trade.reward.item
        }) {
            continue;
        }
        let Some((payment, reward)) = world.with_random(host, |random| {
            // Draw each quantity with Horizon's world random, just as the Java
            // trade rolled a count once when it was added to a villager.
            (random_count(trade.payment, random), random_count(trade.reward, random))
        }) else { continue; };
        let Some(payment) = stack(host, trade.payment.item, payment) else { continue; };
        let Some(reward) = stack(host, trade.reward.item, reward) else { continue; };
        // Legacy MerchantRecipe offers allow seven uses. Award the experience
        // for the modern villager tier so these offers can also level it up.
        let xp = match trade.minimum_level {
            1 => 2,
            2 => 5,
            _ => 15,
        };
        let second = match trade.second_payment {
            Some(cost) => {
                let Some(stack) = stack(host, cost.item, cost.minimum) else { continue; };
                Some(ItemCost::new(stack))
            }
            None => None,
        };
        let offer = MerchantOffer::new(ItemCost::new(payment), second, reward, 7, xp, 0.05);
        let _ = merchant.add_offer(host, offer);
    }
}

fn stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key, count)
}

fn random_count(quantity: Quantity, random: &mut impl RandomSource) -> u32 {
    if quantity.choices > 1 {
        quantity.minimum + random.next_int_bound(quantity.choices).unwrap_or(0) as u32
    } else {
        quantity.minimum
    }
}

fn merchant_offers(game: &mut Game<'_>, p: &play::MerchantOffers) {
    if game.open_menu_name(p.container) == "minecraft:merchant" {
        mod_villager::offers_received(p.container);
    }
}

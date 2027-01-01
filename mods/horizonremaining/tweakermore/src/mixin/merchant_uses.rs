// `MerchantScreenWidgetButtonPageMixin.renderMaxUsesAmount`.
fn tm_merchant_uses(this: &mut Game<'_>, batch: &mut HudBatch, value: bool) -> bool {
    if value && ::mod_tweakermore::flags::on("villagerOfferUsesDisplay") {
        let cursor = this.cursor.pixel();
        let (ox, oy) = this.inventory_origin(batch);
        let (x, y) = (cursor.0 - ox - SHIFT - 5.0, cursor.1 - oy - 18.0);
        let offer = this.station.as_ref().and_then(|s| s.merchant.as_ref()).and_then(|m| {
            let row = (y / 20.0).floor();
            (row >= 0.0 && row < 7.0).then(|| m.session.offers.get(m.scroll + row as usize)).flatten()
        });
        if let Some(offer) = offer
            && (50.0..=65.0).contains(&x)
        {
            let text = Text::literal(format!("{} / {}", offer.uses, offer.max_uses));
            horizon_client::ui::tooltip(batch, &this.gui.atlas, &[text], cursor);
        }
    }
    value
}

fn sbp_use_block(value: (InteractionResult, DryUse)) -> (InteractionResult, DryUse) {
    // if (Minecraft.getInstance().player == player) FastPlaceData.lastUseBlock = use.consumesAction();
    mod_smartblockplacement::set_last_use_block(value.0.consumes_action());
    value
}

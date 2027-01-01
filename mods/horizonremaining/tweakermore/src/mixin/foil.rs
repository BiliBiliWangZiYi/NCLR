// potionItemShouldHaveEnchantmentGlint.
fn tm_foil(value: bool, stack: &ItemStack) -> bool {
    value
        || mod_tweakermore::flags::POTION_GLINT.load(std::sync::atomic::Ordering::Relaxed)
            && ["minecraft:potion", "minecraft:splash_potion", "minecraft:lingering_potion"].contains(&&*stack.item)
}

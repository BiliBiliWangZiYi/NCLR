// Skeleton helper for [[native.mixin]] pluto-throw-sound
// (throw_item, MODIFY_VARIABLE on the `sound` store). The real body
// replaces the vanilla throw sound with the thrown type's registered
// throw sound, when it has one.
fn pluto_throw_sound(value: &'static str, stack: &crate::items::ItemStack) -> &'static str {
    value
}

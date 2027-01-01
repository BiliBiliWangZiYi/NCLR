//! `com.redlimerl.detailab.mixins.EntityAttributeInstanceInvoker`: an `@Invoker` for
//! `AttributeInstance.getModifiersOrEmpty`. Nothing in the mod calls it; Horizon's
//! `LivingRef::attribute_modifiers` reads an attribute's modifiers where the renderer needs them.

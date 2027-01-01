fn playfulcats_animate(m:&crate::mobs::Mob,s:&crate::mobs::anim::State,p:&mut crate::mobs::anim::Poses)->Option<()> {
    crate::mobs::playfulcats_animation::animate(m,s,p).then_some(())
}

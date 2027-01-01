fn skill_incoming(call: mod_api::__private::LivingIncomingDamageCall<'_>) -> mod_api::__private::LivingIncomingDamageCall<'_> {
    let mut amount=call.container.new_damage();
 crate::game::kotost_skilltree::incoming(call.entity,call.source.damage_type,call.source.causing,call.source.direct,call.victim.position,&mut amount,call.canceled);
 call.container.set_new_damage(amount); call
}

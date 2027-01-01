fn skill_target(call: mod_api::__private::LivingChangeTargetCall<'_>) -> mod_api::__private::LivingChangeTargetCall<'_> {
    let target=call.new_target.and_then(|v|crate::game::kotost_skilltree::uuid_of_entity(v.entity().id() as i32));
 crate::game::kotost_skilltree::change_target(call.mob.entity().id(),target,call.cancel);
 call
}

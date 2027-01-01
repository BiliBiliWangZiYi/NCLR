fn playfulcats_render(game:&crate::game::Game<'_>,mob:&horizon_client::mobs::Mob,partial:f32,camera:glam::DVec3,light:u32,out:&mut Vec<horizon_client::mesher::Vertex>)->core::ops::ControlFlow<bool> {
    if !game.mods.code_owner_enabled("playfulcats") {return core::ops::ControlFlow::Continue(())}
    match crate::game::playfulcats::render(game,mob,partial,camera,light,out) {Some(value)=>core::ops::ControlFlow::Break(value),None=>core::ops::ControlFlow::Continue(())}
}

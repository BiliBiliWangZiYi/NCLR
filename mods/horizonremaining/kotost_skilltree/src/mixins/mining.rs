fn skill_mining(game: &crate::game::Game<'_>, pos: [i32; 3], value: f32) -> f32 {
    let mut speed=value;
 if value>0.0 {
  let state=game.world.block(pos[0],pos[1],pos[2]);
  crate::game::kotost_skilltree::break_speed(game,state,&mut speed);
 }
 speed
}

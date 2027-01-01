fn skill_command(game: &mut crate::game::Game<'_>, command: &CommandInvocation, ran: &mut bool) {
    use crate::game::kst_server::KstServer;
 if command.literals.first().map(|s|s.as_str()) != Some("skilltree") { return; }
 if let Some(player)=game.classic_acting_player(){
 let mut line=command.literals.join(" ");
 for arg in &command.arguments {
  use mod_api::CommandArgumentValue as V;
  line.push(' ');
  match &arg.value {
    V::String(x)=>line.push_str(x),
    V::Integer(x)=>line.push_str(&x.to_string()),
    V::Number(x)=>line.push_str(&x.to_string()),
    V::Boolean(x)=>line.push_str(&x.to_string()),
    _=>return
  }
 }
 crate::game::kotost_skilltree::perform_command(game,&player,&line,ran);
 }
}

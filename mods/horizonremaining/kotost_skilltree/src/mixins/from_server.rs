fn skill_from_server(game: &mut crate::game::Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    use crate::game::kst_net::KstNet;
 if let horizon_protocol::packets::play::Clientbound::CustomPayload(p)=packet && Game::classic_channel(&p.channel){
 crate::game::kotost_skilltree::net_from_server(game,&p.channel,&p.data);
 }
}

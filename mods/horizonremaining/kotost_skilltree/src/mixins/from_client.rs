fn skill_from_client(game: &mut crate::game::Game<'_>, conn: u32, packet: &S) {
    use crate::game::kst_net::KstNet;
 if let S::CustomPayload(p)=packet && Game::classic_channel(&p.channel)
 && let Some(host)=game.lan.as_ref()
 && let Some(g)=host.hub.guests.iter().find(|g|g.conn==conn && g.placed && !g.released) {
 crate::game::kotost_skilltree::net_from_client(g.uuid,&p.channel,&p.data);
 }
}

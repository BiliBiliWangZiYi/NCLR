// Vanilla's server handles all packets of a tick in it, in order. Horizon's own server stops a
// player's at a block action with a movement packet behind it, and goes on the next tick: the
// torch, the piston and the new piston would be three ticks apart. While the mod breaks a block,
// the rest is taken in the same tick, once the game has handled the ones before it.
fn bedrock_miner_resume_inbox(value: bool, host: &LanHost) -> bool {
    value || mod_bedrock_miner::flow::resume_inbox(host.hub.guests.iter().map(|g| g.inbox.len()).sum())
}

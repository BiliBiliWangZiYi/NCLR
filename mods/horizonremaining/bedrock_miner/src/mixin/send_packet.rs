// The look a piston is placed with stands in for the player's in movement packets
// (`VanillaAllDirectionApproach.currentYawPitch`).
fn bedrock_miner_send_packet(value: horizon_protocol::packets::play::Serverbound) -> horizon_protocol::packets::play::Serverbound {
    use horizon_protocol::packets::play::Serverbound;
    let Some((yaw, pitch)) = mod_bedrock_miner::flow::held_look() else { return value };
    match value {
        Serverbound::MovePlayerPosRot(mut p) => {
            (p.yaw, p.pitch) = (yaw, pitch);
            Serverbound::MovePlayerPosRot(p)
        }
        Serverbound::MovePlayerRot(mut p) => {
            (p.yaw, p.pitch) = (yaw, pitch);
            Serverbound::MovePlayerRot(p)
        }
        other => other,
    }
}

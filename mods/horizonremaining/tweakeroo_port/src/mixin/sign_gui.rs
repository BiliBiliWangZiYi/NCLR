// `MixinAbstractSignEditScreen`: `disableSignGui` opens no editor (the copied text still goes on).
fn tw_sign_gui(game: &mut Game<'_>, pos: (i32, i32, i32), front: bool) -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::{disabled, copied_sign};
    use mod_tweakeroo_port::options::dis;
    if !disabled(dis::SIGN_GUI) {
        return std::ops::ControlFlow::Continue(());
    }
    if let Some(lines) = copied_sign() {
        game.send(horizon_protocol::packets::play::Serverbound::SignUpdate(
            horizon_protocol::packets::play::SignUpdate { pos: [pos.0, pos.1, pos.2], lines, front },
        ));
    }
    std::ops::ControlFlow::Break(())
}

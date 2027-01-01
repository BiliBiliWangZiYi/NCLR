// `MixinAbstractSignEditScreen`: no editor opens.
fn tw_sign_gui_remote() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::SIGN_GUI) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}

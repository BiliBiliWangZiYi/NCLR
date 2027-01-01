// bossBarScale: about the middle of the screen's top edge.
fn tm_boss_scale(value: Vec<hud_layout::GuiDraw>, w: i32) -> Vec<hud_layout::GuiDraw> {
    use hud_layout::{GuiDraw, PoseOp};
    let Some(scale) = mod_tweakermore::flags::modified("bossBarScale").map(|s| s as f32) else { return value };
    let x = w as f32 / 2.0;
    let mut out = vec![GuiDraw::Push(vec![PoseOp::Translate(x, 0.0), PoseOp::Scale(scale, scale), PoseOp::Translate(-x, 0.0)])];
    out.extend(value);
    out.push(GuiDraw::Pop);
    out
}

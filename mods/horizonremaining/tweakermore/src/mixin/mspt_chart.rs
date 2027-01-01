// serverMsptMetricsStatisticType: the tick chart draws the chosen statistic, with its name.
fn tm_mspt_chart(charts: &horizon_client::debug_chart::DebugCharts, font: &horizon_client::font::Font, width: i32, height: i32, limit: u32, mspt: f32, remote: bool, operation: impl FnOnce(&horizon_client::debug_chart::DebugCharts, &horizon_client::font::Font, i32, i32, u32, f32, bool) -> Vec<hud_layout::GuiDraw>) -> Vec<hud_layout::GuiDraw> {
    let Some((samples, name)) = ::mod_tweakermore::flags::mspt_samples().filter(|_| charts.fps && !charts.tick_times.is_empty()) else {
        return operation(charts, font, width, height, limit, mspt, remote);
    };
    let mut shown = charts.clone();
    shown.tick_times.reset();
    let empty = samples.is_empty();
    for sample in samples {
        shown.tick_times.log_full(sample);
    }
    let mut draws = operation(&shown, font, width, height, limit, mspt, remote);
    let chart = horizon_client::debug_chart::Chart::width(width / 2);
    if empty {
        draws.extend(horizon_client::debug_chart::Chart::Tps { mspt }.draw(font, &shown.tick_times, width - chart, chart, height));
    }
    let x = width - 2 - font.width(&name) as i32;
    draws.push(hud_layout::GuiDraw::Text { text: name.as_str().into(), x, y: height - 60 + 2, color: 0xFFE0_E0E0, shadow: true });
    draws
}

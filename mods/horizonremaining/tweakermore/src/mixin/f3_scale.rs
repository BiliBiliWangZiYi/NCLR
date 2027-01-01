// f3TextScale: the size of the F3 lines, in columns as wide as the screen at that size.
fn tm_f3_scale(value: &mut (f32, [i32; 2])) {
    if let Some(s) = mod_tweakermore::flags::modified("f3TextScale").filter(|s| *s > 0.0) {
        value.0 *= s as f32;
        value.1 = value.1.map(|v| (f64::from(v) / s) as i32);
    }
}

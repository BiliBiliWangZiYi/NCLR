//! `com.redlimerl.detailab.data.ArmorBarCodecs`.

use mod_api::serde_json::Value;

use crate::java_awt_color::Color;

/// `NUM_COLOR_CODEC`: `Codec.INT` as `new Color(int)`.
fn num_color_codec_decode(json: &Value) -> Result<Color, String> {
    let n = json.as_i64().ok_or_else(|| format!("Not a number: {json}"))?;
    Ok(Color::from_rgb(n as i32))
}

/// `HEX_COLOR_CODEC`: `new Color(Integer.parseInt(hex, 16))`.
fn hex_color_codec_decode(json: &Value) -> Result<Color, String> {
    let s = json.as_str().ok_or_else(|| format!("Not a string: {json}"))?;
    let n = i32::from_str_radix(s, 16).map_err(|e| format!("{e}"))?;
    Ok(Color::from_rgb(n))
}

/// `RGB_COLOR_CODEC`: three non-negative ints.
fn rgb_color_codec_decode(json: &Value) -> Result<Color, String> {
    let list = json.as_array().ok_or_else(|| format!("Not a list: {json}"))?;
    if list.len() != 3 {
        return Err(format!("List must have exactly 3 elements: {json}"));
    }
    let mut c = [0; 3];
    for (i, v) in list.iter().enumerate() {
        let n = v.as_i64().ok_or_else(|| format!("Not a number: {v}"))?;
        if n < 0 {
            return Err(format!("Value must be non-negative: {n}"));
        }
        c[i] = n as i32;
    }
    Ok(Color::rgb(c[0], c[1], c[2]))
}

/// `COLOR_CODEC`: `withAlternative(NUM, withAlternative(RGB, HEX))`.
pub fn color_codec_decode(json: &Value) -> Result<Color, String> {
    num_color_codec_decode(json)
        .or_else(|_| rgb_color_codec_decode(json))
        .or_else(|_| hex_color_codec_decode(json))
}

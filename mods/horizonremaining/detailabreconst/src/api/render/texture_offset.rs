//! `com.redlimerl.detailab.api.render.TextureOffset`.

use mod_api::serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureOffset {
    pub x: i32,
    pub y: i32,
}

impl TextureOffset {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// `CODEC`: `ExtraCodecs.NON_NEGATIVE_INT.listOf(2, 2)`.
    pub fn decode(json: &Value) -> Result<Self, String> {
        let list = json.as_array().ok_or("Not a list")?;
        if list.len() != 2 {
            return Err(format!("List must have exactly 2 elements: {json}"));
        }
        let n = |v: &Value| -> Result<i32, String> {
            let n = v.as_i64().ok_or_else(|| format!("Not a number: {v}"))?;
            if n < 0 || n > i32::MAX as i64 {
                return Err(format!("Value must be non-negative: {n}"));
            }
            Ok(n as i32)
        };
        Ok(Self::new(n(&list[0])?, n(&list[1])?))
    }
}

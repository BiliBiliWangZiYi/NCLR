//! Places nothing, and says whether the vein after it in a sequence is made: the settings for the ore we add.
use mod_api::{DatapackField, DatapackFieldKind, DatapackValue, FeatureContext, FeatureError, FeatureType};

use crate::settings;

pub struct Share;

impl Share {
    pub fn config() -> Vec<DatapackField> {
        vec![DatapackField::required("setting", DatapackFieldKind::Text { max_len: 16 })]
    }
}

impl FeatureType for Share {
    fn place(&self, context: &mut dyn FeatureContext, _: [i32; 3]) -> Result<bool, FeatureError> {
        let setting = match context.config().get("setting") {
            Some(DatapackValue::Text(name)) if name == "nether" => &settings::NETHER,
            Some(DatapackValue::Text(name)) if name == "cinnabar" => &settings::CINNABAR,
            _ => return Ok(false),
        };
        Ok(context.random().next_float() < setting.share())
    }
}

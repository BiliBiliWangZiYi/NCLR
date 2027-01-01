//! AE2-gated data pack entries emitted by `tools/build_content.py`.
//!
//! Injected via `Hooks::data_pack_files` only when `ae2` is present.

pub const AE2_GATED_RECIPE_KEY: &str = "recipe/ae2netanalyser:analyser";
pub const AE2_GATED_RECIPE: &[u8] = r##"{
  "type": "minecraft:crafting_shaped",
  "category": "misc",
  "key": {
    "C": "#c:ingots/copper",
    "I": "#c:ingots/iron",
    "L": "ae2:logic_processor",
    "M": "ae2:sky_dust"
  },
  "pattern": [
    "C C",
    "ILI",
    "MIM"
  ],
  "result": {
    "count": 1,
    "id": "ae2netanalyser:network_analyser"
  }
}
"##.as_bytes();

pub const AE2_GATED_ADVANCEMENT_KEY: &str = "advancement/ae2netanalyser:recipes/misc/analyser";
pub const AE2_GATED_ADVANCEMENT: &[u8] = r##"{
  "parent": "minecraft:recipes/root",
  "criteria": {
    "has_item": {
      "conditions": {
        "items": [
          {
            "items": "ae2netanalyser:network_analyser"
          }
        ]
      },
      "trigger": "minecraft:inventory_changed"
    },
    "has_the_recipe": {
      "conditions": {
        "recipe": "ae2netanalyser:analyser"
      },
      "trigger": "minecraft:recipe_unlocked"
    }
  },
  "requirements": [
    [
      "has_the_recipe",
      "has_item"
    ]
  ],
  "rewards": {
    "recipes": [
      "ae2netanalyser:analyser"
    ]
  }
}
"##.as_bytes();

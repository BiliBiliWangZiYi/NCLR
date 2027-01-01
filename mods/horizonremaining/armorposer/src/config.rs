//! `PoserConfig`: NeoForge's common and client specs, held by Forge Config API Port on Fabric as
//! `config/armorposer-common.toml` and `config/armorposer-client.toml`.

use std::sync::LazyLock;

use puzzleslib::config::{ConfigHolder, ConfigSpec, ConfigType, Entry, Kind, Value};

pub const MOD_ID: &str = "armorposer";

fn toggle(path: &'static str, comment: &'static [&'static str], default: bool) -> Entry {
    Entry::new(path, comment, Kind::Bool, Value::Bool(default)).no_default_line()
}

pub static CONFIG: LazyLock<ConfigHolder> = LazyLock::new(|| {
    let common = ConfigSpec {
        config_type: ConfigType::Common,
        entries: vec![
            toggle("General.enableConfigGui", &["Show the Armor Stand configuration GUI on shift right click"], true),
            toggle("General.enableNameTags", &["Allow Armor Stand to be renamed using name tags"], true),
            toggle("General.allowScrolling", &["Allow scrolling to increase / decrease an angle value in the posing screen"], true),
            toggle("General.nameBasedFeatures", &["Allow the spawned Armor Stand to have settings set based on its name"], false),
            Entry::new(
                "General.minScale",
                &["The minimum scale value allowed (Default: 0.0625)"],
                Kind::Double { min: 0.0625, max: 16.0 },
                Value::Double(0.0625),
            )
            .no_default_line(),
            Entry::new(
                "General.maxScale",
                &["The maximum scale value allowed (Default: 10.0)"],
                Kind::Double { min: 0.0625, max: 16.0 },
                Value::Double(10.0),
            )
            .no_default_line(),
            toggle("Restrict.restrictInvisibleToOP", &["Restrict the ability to toggle invisibility to server operators"], false),
            toggle("Restrict.restrictBasePlateToOP", &["Restrict the ability to toggle the base plate to server operators"], false),
            toggle("Restrict.restrictGravityToOP", &["Restrict the ability to toggle gravity to server operators"], false),
            toggle("Restrict.restrictShowArmsToOP", &["Restrict the ability to toggle arms to server operators"], false),
            toggle("Restrict.restrictSmallToOP", &["Restrict the ability to toggle small size to server operators"], false),
            toggle("Restrict.restrictNameVisibleToOP", &["Restrict the ability to toggle name visibility to server operators"], false),
            toggle("Restrict.restrictRotationToOP", &["Restrict the ability to rotate the Armor Stand to server operators"], false),
            toggle("Restrict.restrictAlignToOP", &["Restrict the align options for Armor Stand to server operators"], false),
            toggle("Restrict.restrictPositionToOp", &["Restrict the ability to position the Armor Stand to server operators"], false),
            toggle("Restrict.restrictResizeToOP", &["Restrict the ability to resize the Armor Stand to server operators"], false),
            Entry::new(
                "Restrict.restrictWhitelist",
                &["List of players allowed to bypass enabled restrictions. Entries can be either a username to bypass all restrictions (e.g. \"shynieke\") or a specific restriction using the format \"username,feature\" (e.g. \"shynieke,resize\")."],
                Kind::List,
                Value::List(Vec::new()),
            )
            .no_default_line(),
        ],
    };
    let client = ConfigSpec {
        config_type: ConfigType::Client,
        entries: vec![
            toggle("Client.directNametagOnly", &["Only render the nametag when directly looking at the Armor Stand. Set to false to use vanilla behavior (default: false)"], false),
            Entry::new(
                "Client.nametagRenderDistance",
                &["The distance squared at which Armor Stand nametags are rendered. Set to 0 to use vanilla behavior (default: 0)"],
                Kind::Int { min: 0, max: 64 },
                Value::Int(0),
            )
            .no_default_line(),
        ],
    };
    ConfigHolder::new(MOD_ID, vec![common, client])
        .with_own_screen()
        .with_section_comments(&[("General", "General settings"), ("Restrict", "Restrict settings"), ("Client", "Client settings")])
});

pub fn general(key: &str) -> bool {
    CONFIG.get_bool(&format!("General.{key}"))
}

pub fn min_scale() -> f64 {
    CONFIG.get_double("General.minScale")
}

pub fn max_scale() -> f64 {
    CONFIG.get_double("General.maxScale")
}

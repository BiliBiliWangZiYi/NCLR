// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// PaperDoll.java

use std::sync::LazyLock;

use puzzleslib::config::ConfigHolder;

use crate::config::client_config;

pub const MOD_ID: &str = "paperdoll";
pub const MOD_NAME: &str = "Paper Doll";

/// `ConfigHolder.builder(MOD_ID).client(ClientConfig.class)`.
pub static CONFIG: LazyLock<ConfigHolder> = LazyLock::new(|| ConfigHolder::new(MOD_ID, vec![client_config::spec()]).with_own_screen().with_section_comments(&[
        ("head_movement", "Define how the paper doll head is allowed to rotate while moving around."),
        ("display_actions", "Display the paper doll while performing these actions."),
    ]));

/// `id(path)`: `paperdoll:<path>`.
pub fn id(path: &str) -> String {
    format!("{MOD_ID}:{path}")
}

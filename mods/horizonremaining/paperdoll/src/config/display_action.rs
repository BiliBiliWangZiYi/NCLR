// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// DisplayAction.java

use mod_api::ClientHost;

use crate::config::client_config::{ClientConfig, DisplayActions};
use crate::horizon::local_player::Player;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayAction {
    Sprinting,
    Swimming,
    Crawling,
    Crouching,
    Flying,
    Gliding,
    Riding,
    SpinAttacking,
    Using,
}

const VALUES: [DisplayAction; 9] = [
    DisplayAction::Sprinting,
    DisplayAction::Swimming,
    DisplayAction::Crawling,
    DisplayAction::Crouching,
    DisplayAction::Flying,
    DisplayAction::Gliding,
    DisplayAction::Riding,
    DisplayAction::SpinAttacking,
    DisplayAction::Using,
];

impl DisplayAction {
    fn is_action_enabled(self, display_actions: &DisplayActions) -> bool {
        match self {
            DisplayAction::Sprinting => display_actions.sprinting,
            DisplayAction::Swimming => display_actions.swimming,
            DisplayAction::Crawling => display_actions.crawling,
            DisplayAction::Crouching => display_actions.crouching,
            DisplayAction::Flying => display_actions.flying,
            DisplayAction::Gliding => display_actions.gliding,
            DisplayAction::Riding => display_actions.riding,
            DisplayAction::SpinAttacking => display_actions.spin_attacking,
            DisplayAction::Using => display_actions.using_item,
        }
    }

    fn is_performing_action(self, player: &Player, host: &mut dyn ClientHost, is_riding: bool) -> bool {
        match self {
            DisplayAction::Sprinting => player.can_spawn_sprint_particle(&*host),
            DisplayAction::Swimming => {
                !player.is_visually_crawling() && player.is_visually_swimming() && player.get_swim_amount() > 0.0
            }
            DisplayAction::Crawling => player.is_visually_crawling(),
            DisplayAction::Crouching => !is_riding && player.is_crouching(&*host),
            DisplayAction::Flying => player.is_flying(&*host),
            DisplayAction::Gliding => player.is_fall_flying(&*host),
            DisplayAction::Riding => player.is_passenger(&*host),
            DisplayAction::SpinAttacking => player.is_auto_spin_attack(),
            DisplayAction::Using => player.is_using_item(&*host),
        }
    }

    pub fn is_active(player: &Player, host: &mut dyn ClientHost, is_riding: bool) -> bool {
        let display_actions = ClientConfig::get().display_actions;
        for display_action in VALUES {
            if display_action.is_action_enabled(&display_actions) && display_action.is_performing_action(player, host, is_riding) {
                return true;
            }
        }

        false
    }
}

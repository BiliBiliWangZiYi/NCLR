//! `mixin.GuiMessageLineMixin`.
use crate::chat_animation::current_time_millis;
use crate::config::mod_config::ModConfig;
use crate::util::timestamped_message_line;

/// `afterInit` (`<init>` TAIL): the new line's added time.
pub fn after_init(line: String) {
    timestamped_message_line::add_line(line, current_time_millis());
}

/// `injectIndicator` (`tag()` HEAD): no tag while Remove Message Indicator is on.
pub fn inject_indicator() -> bool {
    ModConfig::get().remove_message_indicator
}

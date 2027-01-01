//! Text from the client's language files (`Component.translatable`).

use mod_api::ClientHost;

/// `key` in the selected language, `fallback` when no lang file has it.
pub(crate) fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key).unwrap_or_else(|| fallback.to_owned())
}

/// A block's or item's name (`block.<ns>.<path>`, then `item.<ns>.<path>`),
/// its id when neither is translated.
pub(crate) fn name_of(host: &dyn ClientHost, id: &str) -> String {
    let key = id.replacen(':', ".", 1);
    host.translate(&format!("block.{key}"))
        .or_else(|| host.translate(&format!("item.{key}")))
        .unwrap_or_else(|| id.to_owned())
}

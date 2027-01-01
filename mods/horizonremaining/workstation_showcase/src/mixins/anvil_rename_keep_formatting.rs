// Keep legacy `§` formatting codes in the anvil rename text. Horizon's
// `Menu::rename` applies vanilla's `filterText`, which strips `§`; the client
// prefills the box and sends the item's raw custom name (`钻石剑Foo§a`), so
// the stripped server name (`钻石剑Fooa`) no longer matched the hover name and
// rewrote the item when it was put back in the anvil. Encode valid `§x` codes
// as `&x` on the wire: they pass Horizon's filter untouched and the mod's
// `compute_anvil` applies `&`→`§` formatting, so the raw name is preserved.
// Only do this when the integrated-server owner's rules will model the result;
// LAN guests and dedicated servers keep Horizon's vanilla stripping.
fn anvil_rename_keep_formatting(value: String) -> String {
    if !mod_workstation_showcase::preserve_section_names() {
        return value;
    }
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '§'
            && let Some(&next) = chars.peek()
            && matches!(
                next.to_ascii_lowercase(),
                '0'..='9' | 'a'..='f' | 'k'..='o' | 'r'
            )
        {
            out.push('&');
            out.push(chars.next().unwrap_or(next));
        } else {
            out.push(ch);
        }
    }
    out
}

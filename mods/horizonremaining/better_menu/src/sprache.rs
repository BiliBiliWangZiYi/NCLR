//! Die Mod spricht die Sprache, die in Minecraft eingestellt ist: Deutsch, sonst Englisch.
use mod_api::{ClientHost, Text};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static DEUTSCH: AtomicBool = AtomicBool::new(false);

/// Der deutsche oder der englische Text.
pub fn t<T>(deutsch: T, englisch: T) -> T {
    if DEUTSCH.load(Relaxed) { deutsch } else { englisch }
}
/// Fragt das Spiel; jedes Bild, denn die Sprache lässt sich jederzeit umstellen.
pub fn frage(host: &dyn ClientHost) {
    let text = |k: &str| host.text_string(&Text::translate_with_fallback(k, "", Vec::new())).unwrap_or_default();
    // Jede Sprachdatei von Minecraft nennt ihr Kürzel selbst.
    setze(&text("language.code"), &text("gui.yes"));
}
pub fn setze(kuerzel: &str, ja: &str) {
    let k = kuerzel.to_lowercase();
    // Auch die Dialekte: Österreichisch, Schweizerdeutsch, Bairisch, Fränkisch und so weiter.
    let deutsch = if k.contains('_') {
        ["de_", "bar_", "fra_de", "sxu_", "ksh_", "nds_", "swg_", "vmf_"].iter().any(|d| k.starts_with(d))
    } else {
        ja == "Ja"
    };
    DEUTSCH.store(deutsch, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprache_folgt_minecraft() {
        for (k, ja, soll) in [("de_de", "Ja", "x"), ("de_at", "Ja", "x"), ("en_us", "Yes", "y"), ("fr_fr", "Oui", "y"), ("nl_nl", "Ja", "y"), ("", "Ja", "x"), ("", "", "y")] {
            setze(k, ja);
            assert_eq!(t("x", "y"), soll, "{k}");
        }
        setze("en_us", "Yes");
    }
}

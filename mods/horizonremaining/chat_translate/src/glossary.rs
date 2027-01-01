//! Built-in Simplified Chinese glossary for Minecraft/server chat.
//!
//! `CORE_ENTRIES` are always included when the Minecraft prompt is used.
//! `DOMAIN_ENTRIES` are included only when one of their patterns occurs in
//! the message. If nothing matches, the caller keeps the generic prompt.
//!
//! To add a term, add an entry with lowercase ASCII patterns and the Chinese
//! hint. Matching uses ASCII word boundaries, so a pattern is not matched
//! inside another English word. Patterns may be single words or phrases.
//! Keep this table generic: it is the mod's own text, not game data.

#[derive(Clone, Copy)]
struct Entry {
    patterns: &'static [&'static str],
    hint: &'static str,
}

const CORE_ENTRIES: &[Entry] = &[
    Entry {
        patterns: &["mb"],
        hint: "mb = 我的错",
    },
    Entry {
        patterns: &["gm"],
        hint: "gm = 早上好",
    },
    Entry {
        patterns: &["dc"],
        hint: "dc = 掉线",
    },
    Entry {
        patterns: &["js"],
        hint: "js = just/只是",
    },
    Entry {
        patterns: &["we cooked"],
        hint: "we cooked = 我们赢了/干得漂亮",
    },
    Entry {
        patterns: &["goat"],
        hint: "goat = GOAT/大神",
    },
    Entry {
        patterns: &["bedwars", "bed wars", "bw"],
        hint: "BedWars = 起床战争 (or BedWars); bw = BedWars",
    },
];

const DOMAIN_ENTRIES: &[Entry] = &[
    Entry {
        patterns: &["creeper", "creepers"],
        hint: "creeper = 苦力怕",
    },
    Entry {
        patterns: &["mace", "maces"],
        hint: "mace = 重锤",
    },
    Entry {
        patterns: &["chunk", "chunks"],
        hint: "chunks = 区块",
    },
    Entry {
        patterns: &[
            "spawn",
            "spawns",
            "spawning",
            "spawn point",
            "smp spawn",
            "the spawn",
        ],
        hint: "spawn point = 出生点; spawning = 生成",
    },
    Entry {
        patterns: &[
            "grinder",
            "grinders",
            "mob grinder",
            "mob grinders",
            "mob farm",
            "mob farms",
            "farm",
            "farms",
        ],
        hint: "mob grinder/farm = 刷怪塔/农场",
    },
    Entry {
        patterns: &["hopper", "hoppers", "funnel", "funnels"],
        hint: "hopper (funnel) = 漏斗",
    },
    Entry {
        patterns: &["nautilus", "nautilus armor"],
        hint: "nautilus armor = 鹦鹉螺盔甲",
    },
    Entry {
        patterns: &["mending"],
        hint: "Mending = 经验修补",
    },
    Entry {
        patterns: &["unbreaking"],
        hint: "Unbreaking = 耐久",
    },
    Entry {
        patterns: &["fortune"],
        hint: "Fortune = 时运",
    },
    Entry {
        patterns: &["efficiency"],
        hint: "Efficiency = 效率",
    },
    Entry {
        patterns: &["sharpness"],
        hint: "Sharpness = 锋利",
    },
    Entry {
        patterns: &["toast", "toasts"],
        hint: "toast (notification) = 提示/通知",
    },
    Entry {
        patterns: &["solos"],
        hint: "solos = 单人模式",
    },
    Entry {
        patterns: &["doubles"],
        hint: "doubles = 双人模式",
    },
];

/// Return the glossary hints to append, or `None` when the message does not
/// contain a known core/domain term. A match activates the Minecraft prompt;
/// the core entries are then included as well.
pub(crate) fn matched_terms(text: &str) -> Option<Vec<&'static str>> {
    let core_active = CORE_ENTRIES.iter().any(|entry| matches(entry, text));
    let domain = DOMAIN_ENTRIES
        .iter()
        .filter(|entry| matches(entry, text))
        .map(|entry| entry.hint)
        .collect::<Vec<_>>();
    if !core_active && domain.is_empty() {
        return None;
    }
    let mut terms = CORE_ENTRIES
        .iter()
        .map(|entry| entry.hint)
        .collect::<Vec<_>>();
    terms.extend(domain);
    Some(terms)
}

fn matches(entry: &Entry, text: &str) -> bool {
    entry
        .patterns
        .iter()
        .any(|pattern| contains_word(text, pattern))
}

fn contains_word(text: &str, needle: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let mut start = 0;
    while let Some(relative) = text[start..].find(&needle) {
        let at = start + relative;
        let before = text[..at].chars().next_back();
        let after = text[at + needle.len()..].chars().next();
        if is_boundary(before) && is_boundary(after) {
            return true;
        }
        start = at + needle.len();
    }
    false
}

fn is_boundary(character: Option<char>) -> bool {
    character.is_none_or(|character| !(character.is_ascii_alphanumeric() || character == '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_core_and_only_relevant_domain_terms() {
        let terms = matched_terms("There is a creeper near the chunks").unwrap();
        assert!(terms.contains(&"creeper = 苦力怕"));
        assert!(terms.contains(&"chunks = 区块"));
        assert!(terms.contains(&"mb = 我的错"));
        assert!(!terms.contains(&"mace = 重锤"));
    }

    #[test]
    fn generic_chat_keeps_the_generic_prompt() {
        assert!(matched_terms("He said it's agent.").is_none());
        assert!(matched_terms("bist du raus?").is_none());
    }

    #[test]
    fn abbreviations_need_word_boundaries() {
        assert!(matched_terms("gm").is_some());
        assert!(matched_terms("sgma").is_none());
    }

    #[test]
    fn plural_and_phrase_terms_are_matched() {
        let terms = matched_terms("These are funnels. They capture.").unwrap();
        assert!(terms.contains(&"hopper (funnel) = 漏斗"));
        let terms = matched_terms("maces and creeper farms").unwrap();
        assert!(terms.contains(&"mace = 重锤"));
        assert!(terms.contains(&"creeper = 苦力怕"));
        assert!(terms.contains(&"mob grinder/farm = 刷怪塔/农场"));
    }

    #[test]
    fn server_abbreviations_and_games_are_matched() {
        let terms = matched_terms("we cooked, solos is better than doubles").unwrap();
        assert!(terms.contains(&"we cooked = 我们赢了/干得漂亮"));
        assert!(terms.contains(&"solos = 单人模式"));
        assert!(terms.contains(&"doubles = 双人模式"));
        assert!(matched_terms("double chest").is_none());
        assert!(
            matched_terms("got a key toast")
                .unwrap()
                .contains(&"toast (notification) = 提示/通知")
        );
    }
}

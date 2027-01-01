//! Keep messages and item components translatable until the receiving client draws them.
use mod_api::{ClientHost, Text};

pub(crate) fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

pub(crate) fn number(value: impl ToString) -> Text {
    Text::literal(value.to_string())
}

pub(crate) fn item_name(id: &str) -> Text {
    tr(&format!("item.{}", id.replace(':', ".")))
}

/// Custom screens draw strings, so resolve arguments with the client's active language here.
pub(crate) fn resolve(host: &dyn ClientHost, text: Text) -> String {
    host.text_string(&text).unwrap_or_else(|_| text.plain())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{collections::BTreeMap, fs};

    // Exercise the SDK's own template renderer against the shipped language files.
    pub(crate) struct Language(BTreeMap<String, String>);
    impl Language {
        pub(crate) fn load(code: &str) -> Self {
            let file = fs::read(format!("assets/civilization/lang/{code}.json")).unwrap();
            Self(mod_api::serde_json::from_slice(&file).unwrap())
        }
    }
    impl mod_api::Host for Language {}
    mod_api::impl_host_areas!(Language);
    impl mod_api::ServerHost for Language {}
    mod_api::impl_server_host_areas!(Language, except(config));
    impl mod_api::prelude::ConfigServerHost for Language {
        fn translate(&self, key: &str) -> Option<String> {
            Some(self.0[key].clone())
        }
    }

    fn placeholders(s: &str) -> Vec<&str> {
        let mut tokens = Vec::new();
        let mut rest = s;
        while let Some(i) = rest.find(['%', '{', '}']) {
            let part = &rest[i..];
            let end = if part.starts_with('{') {
                part.find('}').expect("unclosed journal placeholder") + 1
            } else {
                assert!(part.starts_with("%s") || part.starts_with("%%"), "{s}");
                2
            };
            tokens.push(&part[..end]);
            rest = &part[end..];
        }
        tokens.sort_unstable();
        tokens
    }

    #[test]
    fn both_languages_cover_the_same_messages_and_arguments() {
        let mut zh = Language::load("zh_cn").0;
        let en = Language::load("en_us").0;
        // Pinyin is a Chinese search index, never displayed as a message.
        zh.retain(|key, _| !key.starts_with("journal.civilization.pinyin."));
        assert_eq!(zh.len(), en.len());
        for (key, value) in &zh {
            let other = en
                .get(key)
                .unwrap_or_else(|| panic!("missing {key} in en_us"));
            assert!(
                !value.trim().is_empty() && !other.trim().is_empty(),
                "{key}"
            );
            assert!(
                !other.contains(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "{key}"
            );
            assert_eq!(placeholders(value), placeholders(other), "{key}");
        }
        for (folder, kind) in [("items", "item"), ("blockstates", "block")] {
            for entry in fs::read_dir(format!("assets/civilization/{folder}")).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "json") {
                    let name = path.file_stem().unwrap().to_str().unwrap();
                    let key = format!("{kind}.civilization.{name}");
                    assert!(en.contains_key(&key), "{key}");
                }
            }
        }
    }
}

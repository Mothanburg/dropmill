//! Unified localization resources and runtime locale management for DropMill.

use serde::{Deserialize, Deserializer, Serialize};
use std::sync::LazyLock;

rust_i18n::i18n!("locales", fallback = "en");

/// Translates a dot-separated key using the active locale.
pub fn tr(key: &str) -> String {
    rust_i18n::t!(key).into_owned()
}

/// Translates a key and substitutes `%{name}` placeholders.
#[doc(hidden)]
pub fn translate_fmt(key: &str, args: &[(&str, String)]) -> String {
    let mut text = tr(key);
    for (name, value) in args {
        text = text.replace(&format!("%{{{name}}}"), value);
    }
    text
}

/// Translates a key across workspace crates, with optional `name = value` interpolation.
#[macro_export]
macro_rules! t {
    ($key:expr $(,)?) => {
        $crate::tr($key)
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::translate_fmt(
            $key,
            &[$((stringify!($name), ::std::string::ToString::to_string(&$value))),+],
        )
    };
}

/// User-selected display language preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    System,
    #[serde(rename = "zh-CN")]
    ZhCn,
    En,
}

impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Str(String),
            Num(u8),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Num(1) => Ok(Self::ZhCn),
            Raw::Num(2) => Ok(Self::En),
            Raw::Num(_) => Ok(Self::System),
            Raw::Str(s) => match s.to_ascii_lowercase().as_str() {
                "zh" | "zh-cn" | "zh_cn" | "chinese" => Ok(Self::ZhCn),
                "en" | "en-us" | "en_us" | "english" => Ok(Self::En),
                _ => Ok(Self::System),
            },
        }
    }
}

/// Resolves a [`Language`] preference to a concrete locale tag (`"zh-CN"` or `"en"`).
pub fn resolve_locale(lang: Language) -> &'static str {
    static SYSTEM_IS_ZH: LazyLock<bool> = LazyLock::new(|| {
        sys_locale::get_locale().is_some_and(|locale| locale.to_ascii_lowercase().starts_with("zh"))
    });
    match lang {
        Language::ZhCn => "zh-CN",
        Language::En => "en",
        Language::System => {
            if *SYSTEM_IS_ZH {
                "zh-CN"
            } else {
                "en"
            }
        }
    }
}

/// Activates the resolved locale globally and returns its tag.
pub fn set_language(lang: Language) -> &'static str {
    let locale = resolve_locale(lang);
    rust_i18n::set_locale(locale);
    locale
}

/// Returns the currently active locale tag (`"zh-CN"` or `"en"`).
pub fn current_locale() -> &'static str {
    if rust_i18n::locale().starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    }
}

/// Returns whether the active locale is Simplified Chinese.
pub fn is_zh() -> bool {
    current_locale() == "zh-CN"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn parse_yaml_leaves(content: &str) -> BTreeMap<String, String> {
        let mut leaves = BTreeMap::new();
        let mut stack: Vec<(usize, String)> = Vec::new();
        for raw in content.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("_version:") {
                continue;
            }
            let indent = raw.len() - raw.trim_start_matches(' ').len();
            let Some((key, rest)) = trimmed.split_once(':') else {
                continue;
            };
            let key = key.trim().to_owned();
            let value = rest.trim();
            while stack.last().is_some_and(|(i, _)| *i >= indent) {
                stack.pop();
            }
            if value.is_empty() {
                stack.push((indent, key));
            } else {
                let mut full = String::new();
                for (_, seg) in &stack {
                    full.push_str(seg);
                    full.push('.');
                }
                full.push_str(&key);
                let unquoted = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or(value)
                    .to_owned();
                leaves.insert(full, unquoted);
            }
        }
        leaves
    }

    fn placeholders(text: &str) -> BTreeSet<String> {
        let mut vars = BTreeSet::new();
        let mut rest = text;
        while let Some(start) = rest.find("%{") {
            let after = &rest[start + 2..];
            if let Some(end) = after.find('}') {
                vars.insert(after[..end].to_owned());
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
        vars
    }

    #[test]
    fn locale_files_have_exact_key_and_placeholder_parity() {
        let en = parse_yaml_leaves(include_str!("../locales/en.yml"));
        let zh = parse_yaml_leaves(include_str!("../locales/zh-CN.yml"));
        assert!(!en.is_empty(), "en.yml must not be empty");

        let en_keys: BTreeSet<_> = en.keys().cloned().collect();
        let zh_keys: BTreeSet<_> = zh.keys().cloned().collect();
        let only_en: Vec<_> = en_keys.difference(&zh_keys).collect();
        let only_zh: Vec<_> = zh_keys.difference(&en_keys).collect();
        assert!(
            only_en.is_empty() && only_zh.is_empty(),
            "Locale key mismatch: only in en={only_en:?}, only in zh-CN={only_zh:?}"
        );

        for (key, en_val) in &en {
            let zh_val = &zh[key];
            assert!(!en_val.trim().is_empty(), "Empty EN value for {key}");
            assert!(!zh_val.trim().is_empty(), "Empty ZH value for {key}");
            assert_eq!(
                placeholders(en_val),
                placeholders(zh_val),
                "Placeholder mismatch for key {key}: en={en_val:?}, zh={zh_val:?}"
            );
        }
    }

    #[test]
    fn language_deserializes_strings_and_legacy_integers() {
        assert_eq!(
            serde_json::from_str::<Language>("0").unwrap(),
            Language::System
        );
        assert_eq!(
            serde_json::from_str::<Language>("1").unwrap(),
            Language::ZhCn
        );
        assert_eq!(serde_json::from_str::<Language>("2").unwrap(), Language::En);
        assert_eq!(
            serde_json::from_str::<Language>("\"system\"").unwrap(),
            Language::System
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"zh-CN\"").unwrap(),
            Language::ZhCn
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"en\"").unwrap(),
            Language::En
        );
    }

    #[test]
    fn switching_locale_updates_translations() {
        assert_eq!(set_language(Language::En), "en");
        assert_eq!(tr("inspector.title"), "Output settings");
        assert_eq!(set_language(Language::ZhCn), "zh-CN");
        assert_eq!(tr("inspector.title"), "输出设置");
        set_language(Language::En);
    }
}

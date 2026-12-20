use crate::preferences;
use nsh_core::i18n::Translations;
use std::sync::LazyLock;

pub const LANGUAGES: [(&str, &str); 7] = [
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("ru", "Русский"),
    ("pt", "Português (Brasil)"),
    ("ar", "العربية"),
    ("zh", "简体中文"),
];

const CATALOGS: [&str; 4] = [
    include_str!("../locales/app.json"),
    include_str!("../locales/hotkeys.json"),
    include_str!("../locales/camera.json"),
    include_str!("../locales/capture.json"),
];

static TEXTS: LazyLock<Translations> = LazyLock::new(|| {
    CATALOGS
        .iter()
        .fold(Translations::default(), |catalog, json| {
            catalog.extend(serde_json::from_str(json).expect("translation catalog"))
        })
});

// NSH's catalogs share English source keys across the independent window surfaces.
pub fn tr(key: &str) -> String {
    TEXTS
        .lookup(&preferences::language(), key)
        .map(|s| s.into_owned())
        .unwrap_or_else(|| key.to_owned())
}

pub fn message(key: &str, value: impl ToString) -> String {
    TEXTS.translate(
        &preferences::language(),
        key,
        &[("value", value.to_string())],
    )
}

#[test]
fn translations_cover_all_languages() {
    use std::collections::HashMap;
    for json in CATALOGS {
        let catalog: HashMap<String, HashMap<String, String>> = serde_json::from_str(json).unwrap();
        for (locale, _) in LANGUAGES {
            for key in catalog["en"].keys() {
                let translated = &catalog[locale][key];
                assert!(!translated.is_empty(), "{locale}: {key}");
                assert_eq!(key.contains("%{value}"), translated.contains("%{value}"));
            }
        }
    }
    assert_eq!(TEXTS.lookup("pt-BR", "Settings").unwrap(), "Configurações");
}

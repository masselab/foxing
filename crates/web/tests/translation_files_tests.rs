use std::collections::BTreeSet;
use web::i18n::{Language, TEXT_KEYS};

fn message_ids(language: &str) -> Vec<String> {
    let path = format!(
        "{}/locales/{language}/foxing.ftl",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
        .lines()
        .filter_map(|line| line.split_once(" = ").map(|(id, _)| id.trim().to_string()))
        .filter(|id| !id.is_empty() && !id.starts_with(['#', ' ']))
        .collect()
}

#[test]
fn every_language_defines_the_same_messages_once() {
    let french = message_ids("fr");
    let english = message_ids("en");
    let unique: BTreeSet<_> = french.iter().collect();
    assert_eq!(
        unique.len(),
        french.len(),
        "a message id is defined twice in fr"
    );
    assert_eq!(
        unique,
        english.iter().collect::<BTreeSet<_>>(),
        "fr and en define different message ids"
    );
}

#[test]
fn every_text_accessor_has_a_message_in_every_language() {
    for language in Language::ALL {
        for key in TEXT_KEYS {
            assert!(
                language.has_text(key),
                "{} has no message '{key}'",
                language.as_str()
            );
        }
    }
}

#[test]
fn messages_with_arguments_are_filled_without_isolation_marks() {
    assert_eq!(Language::Fr.pdf_page_alt(3, 12), "Page 3 sur 12");
    assert_eq!(Language::En.error_page_status(404), "Error 404");
    assert_eq!(
        Language::Fr.users_new_password_label("alice"),
        "Nouveau mot de passe pour alice"
    );
}

#[test]
fn accept_language_follows_the_quality_values() {
    assert_eq!(Language::preferred_in("en-US,en;q=0.9"), Language::En);
    assert_eq!(Language::preferred_in("fr-CA"), Language::Fr);
    assert_eq!(
        Language::preferred_in("de-DE, en;q=0.8, fr;q=0.5"),
        Language::En
    );
    assert_eq!(Language::preferred_in("fr;q=0.4, en;q=0.9"), Language::En);
    assert_eq!(Language::preferred_in("de, es"), Language::En);
    assert_eq!(Language::preferred_in(""), Language::En);
}

#[test]
fn dates_are_written_the_way_each_language_writes_them() {
    let at = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 5, 4, 9, 7, 0).unwrap();
    assert_eq!(Language::Fr.date(at), "4 mai 2026");
    assert_eq!(Language::En.date(at), "May 4, 2026");
    assert_eq!(Language::Fr.date_time(at), "4 mai 2026 à 09:07");
    assert_eq!(Language::En.date_time(at), "May 4, 2026 at 09:07");
}

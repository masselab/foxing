use domain::{
    DomainError, Identifier, InputField, LanguageCode, PartialDate, Publication, ISBN_SCHEME,
};

fn refused_field(outcome: Result<impl std::fmt::Debug, DomainError>) -> InputField {
    match outcome {
        Err(DomainError::InvalidInput(invalid)) => invalid.field,
        other => panic!("expected an invalid input, got {other:?}"),
    }
}

#[test]
fn language_codes_accept_iso_639_1_and_3_and_region_tags() {
    for raw in ["fr", "FR", "fra", "fr-FR", "fr_CA"] {
        assert_eq!(LanguageCode::parse(raw).unwrap().code(), "fra", "{raw}");
    }
    assert_eq!(LanguageCode::parse("en").unwrap().name(), "English");
    assert_eq!(LanguageCode::parse("fra").unwrap().tag(), "fr");
    assert_eq!(LanguageCode::parse("grc").unwrap().tag(), "grc");
    let french = LanguageCode::parse("fra").unwrap();
    assert_eq!(serde_json::to_string(&french).unwrap(), "\"fr\"");
    assert_eq!(
        serde_json::from_str::<LanguageCode>("\"fra\"").unwrap(),
        french
    );
    assert_eq!(
        refused_field(LanguageCode::parse("zz")),
        InputField::Language
    );
    assert_eq!(
        refused_field(LanguageCode::parse("  ")),
        InputField::Language
    );
}

#[test]
fn languages_written_out_in_english_or_in_their_own_language_are_accepted() {
    for (written, code) in [("English", "eng"), ("french", "fra"), ("Français", "fra")] {
        assert_eq!(
            LanguageCode::parse(written).unwrap().code(),
            code,
            "{written}"
        );
    }
}

#[test]
fn language_codes_accept_iso_639_2_bibliographic_codes() {
    for (bibliographic, terminology) in [
        ("fre", "fra"),
        ("ger", "deu"),
        ("dut", "nld"),
        ("chi", "zho"),
    ] {
        assert_eq!(
            LanguageCode::parse(bibliographic).unwrap().code(),
            terminology,
            "{bibliographic}"
        );
    }
}

#[test]
fn partial_dates_keep_their_precision_and_drop_the_time_of_day() {
    assert_eq!(PartialDate::parse("1983").unwrap().as_str(), "1983");
    assert_eq!(PartialDate::parse("1983-11").unwrap().as_str(), "1983-11");
    assert_eq!(
        PartialDate::parse(" 1983-11-24 ").unwrap().as_str(),
        "1983-11-24"
    );
    assert_eq!(
        PartialDate::parse("1983-11-24T00:00:00+00:00")
            .unwrap()
            .as_str(),
        "1983-11-24"
    );
    assert_eq!(PartialDate::parse("1983-11-24").unwrap().year(), "1983");
    for raw in ["1983-13", "1983-02-30", "83", "soon", "1983-11-24garbage"] {
        assert_eq!(
            refused_field(PartialDate::parse(raw)),
            InputField::PublicationDate,
            "{raw}"
        );
    }
}

#[test]
fn isbns_are_checked_and_stored_as_isbn_13_digits() {
    let from_ten = Identifier::new("ISBN", "0-441-01359-7").unwrap();
    assert_eq!(from_ten.scheme, ISBN_SCHEME);
    assert_eq!(from_ten.value, "9780441013593");
    assert_eq!(
        Identifier::new("isbn", "978-0-441-01359-3").unwrap().value,
        "9780441013593"
    );
    assert_eq!(
        refused_field(Identifier::new("isbn", "978-0-441-01359-4")),
        InputField::Identifier
    );
    assert_eq!(
        Identifier::new("Goodreads", " 234225 ").unwrap(),
        Identifier {
            scheme: "goodreads".to_string(),
            value: "234225".to_string()
        }
    );
    assert_eq!(
        refused_field(Identifier::new("has space", "x")),
        InputField::Identifier
    );
}

#[test]
fn a_publication_keeps_the_first_of_each_language_and_identifier_type() {
    let publication = Publication::new(
        Some("  Robert   Laffont "),
        None,
        vec![
            LanguageCode::parse("fr").unwrap(),
            LanguageCode::parse("fra").unwrap(),
            LanguageCode::parse("en").unwrap(),
        ],
        vec![
            Identifier::new("isbn", "0-441-01359-7").unwrap(),
            Identifier::new("isbn", "9782070368228").unwrap(),
            Identifier::new("calibre", "abc").unwrap(),
        ],
    )
    .unwrap();
    assert_eq!(publication.publisher.as_deref(), Some("Robert Laffont"));
    let codes: Vec<&str> = publication.languages.iter().map(|l| l.code()).collect();
    assert_eq!(codes, ["fra", "eng"]);
    assert_eq!(publication.isbn(), Some("9780441013593"));
    assert_eq!(publication.identifiers.len(), 2);
    assert_eq!(
        Publication::new(Some("  "), None, Vec::new(), Vec::new())
            .unwrap()
            .publisher,
        None
    );
}

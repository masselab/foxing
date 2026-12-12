use domain::{
    author_sort_name, byline, Author, Contributor, ContributorList, ContributorName,
    ContributorRole, DomainError, MAX_CONTRIBUTORS_PER_BOOK,
};

#[test]
fn sort_names_put_the_surname_first_and_leave_single_names_and_sorted_forms_alone() {
    assert_eq!(author_sort_name("Terry Pratchett"), "Pratchett, Terry");
    assert_eq!(author_sort_name("Ursula K. Le Guin"), "Le Guin, Ursula K.");
    assert_eq!(author_sort_name("Homer"), "Homer");
    assert_eq!(author_sort_name("Hugo, Victor"), "Hugo, Victor");
}

#[test]
fn a_byline_splits_on_ampersands_and_drops_repeated_names() {
    let list =
        ContributorList::authors_from_byline(" Neil Gaiman & Terry Pratchett & neil gaiman ")
            .unwrap();
    let names: Vec<&str> = list.items().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Neil Gaiman", "Terry Pratchett"]);
}

#[test]
fn an_empty_byline_or_too_many_contributors_is_refused() {
    assert!(matches!(
        ContributorList::authors_from_byline(" & "),
        Err(DomainError::InvalidInput(_))
    ));
    let crowd = (0..=MAX_CONTRIBUTORS_PER_BOOK)
        .map(|index| ContributorName::author(&format!("Writer {index}")).unwrap())
        .collect();
    assert!(matches!(
        ContributorList::new(crowd),
        Err(DomainError::InvalidInput(_))
    ));
}

#[test]
fn the_byline_credits_authors_and_falls_back_to_every_contributor_without_one() {
    let person = |name: &str, role| Contributor {
        author: Author::new(name).unwrap(),
        role,
    };
    let translated = [
        person("Antoine de Saint-Exupéry", ContributorRole::Author),
        person("Katherine Woods", ContributorRole::Translator),
    ];
    assert_eq!(byline(&translated), "Antoine de Saint-Exupéry");
    let anthology = [
        person("Jane Doe", ContributorRole::Editor),
        person("John Roe", ContributorRole::Editor),
    ];
    assert_eq!(byline(&anthology), "Jane Doe & John Roe");
}

#[test]
fn replacing_the_credited_authors_keeps_translators_and_illustrators() {
    let current = [
        Contributor::author(Author::new("Old Name").unwrap()),
        Contributor {
            author: Author::new("Katherine Woods").unwrap(),
            role: ContributorRole::Translator,
        },
    ];
    let replaced = ContributorList::authors_from_byline("New Name")
        .unwrap()
        .replacing_credited(&current)
        .unwrap();
    let credits: Vec<(&str, ContributorRole)> = replaced
        .items()
        .iter()
        .map(|c| (c.name.as_str(), c.role))
        .collect();
    assert_eq!(
        credits,
        [
            ("New Name", ContributorRole::Author),
            ("Katherine Woods", ContributorRole::Translator),
        ]
    );
}

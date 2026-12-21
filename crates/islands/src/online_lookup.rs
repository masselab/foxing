use crate::http::get_json;
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize)]
pub struct Candidate {
    pub source: String,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    pub isbn: Option<String>,
    pub cover: Option<String>,
}

impl Candidate {
    pub fn cover_preview_url(&self) -> Option<String> {
        self.cover
            .as_ref()
            .map(|cover| cover_preview_url(&self.source, cover))
    }

    fn details_line(&self) -> String {
        [
            self.publisher.as_deref(),
            self.published.as_deref(),
            self.isbn.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

pub fn cover_preview_url(source: &str, cover: &str) -> String {
    format!("/api/metadata/covers/{source}/{cover}")
}

pub fn source_name(source: &str) -> &'static str {
    match source {
        "open_library" => "Open Library",
        "google_books" => "Google Books",
        _ => "?",
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct FailureReport {
    problem: String,
    status: Option<u16>,
}

impl FailureReport {
    fn text(&self, lang: Lang) -> String {
        let problem = problem_text(lang, &self.problem);
        match self.status {
            Some(status) => format!("{problem} (HTTP {status})."),
            None => format!("{problem}."),
        }
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct SourceLookup {
    source: String,
    candidates: Option<Vec<Candidate>>,
    failed: Option<FailureReport>,
}

#[derive(Deserialize)]
struct LookupAnswer {
    sources: Vec<SourceLookup>,
}

#[derive(Clone, PartialEq)]
enum LookupState {
    Idle,
    Searching,
    Found(Vec<SourceLookup>),
    Picked(String),
}

fn problem_text(lang: Lang, problem: &str) -> &'static str {
    match problem {
        "timed_out" => lang.pick("pas de réponse à temps", "no answer in time"),
        "error_status" => lang.pick(
            "le service a répondu par une erreur",
            "the service answered with an error",
        ),
        "too_large" => lang.pick("réponse trop volumineuse", "answer too large"),
        "invalid_response" => lang.pick("réponse illisible", "unreadable answer"),
        "not_configured" => lang.pick(
            "clé d'API absente (GOOGLE_BOOKS_API_KEY)",
            "no API key (GOOGLE_BOOKS_API_KEY)",
        ),
        _ => lang.pick("service injoignable", "service unreachable"),
    }
}

fn lookup_url(title: &str, author: &str) -> String {
    format!(
        "/api/metadata/lookup?{}",
        form_urlencoded::Serializer::new(String::new())
            .append_pair("title", title)
            .append_pair("author", author)
            .finish()
    )
}

#[component]
fn CandidateRow(candidate: Candidate, lang: Lang, on_pick: Callback<Candidate>) -> impl IntoView {
    let cover = match candidate.cover_preview_url() {
        Some(url) => view! {
            <img class="lookup-cover" src=url alt="" loading="lazy" width="56" height="84" />
        }
        .into_any(),
        None => view! { <span class="lookup-cover lookup-cover-empty" aria-hidden="true"></span> }
            .into_any(),
    };
    let authors = candidate.authors.join(" & ");
    let details = candidate.details_line();
    let description = candidate.description.clone();
    let use_label = match lang {
        Lang::Fr => format!("Utiliser « {} »", candidate.title),
        Lang::En => format!("Use “{}”", candidate.title),
    };
    let title = candidate.title.clone();
    view! {
        <li class="lookup-candidate">
            {cover}
            <div class="lookup-text">
                <p class="lookup-title">{title}</p>
                {(!authors.is_empty()).then(|| view! { <p class="lookup-meta">{authors}</p> })}
                {(!details.is_empty()).then(|| view! { <p class="lookup-meta">{details}</p> })}
                {description.map(|text| view! { <p class="lookup-description">{text}</p> })}
            </div>
            <button
                type="button"
                class="btn btn-secondary btn-sm lookup-use"
                aria-label=use_label
                on:click=move |_| on_pick.run(candidate.clone())
            >
                {lang.pick("Utiliser", "Use")}
            </button>
        </li>
    }
}

#[component]
pub fn OnlineLookup(
    lang: Lang,
    title: RwSignal<String>,
    author: RwSignal<String>,
    on_pick: Callback<Candidate>,
    #[prop(into)] reset: Signal<bool>,
) -> impl IntoView {
    let state = RwSignal::new(LookupState::Idle);
    Effect::new(move |_| {
        if reset.get() {
            state.set(LookupState::Idle);
        }
    });

    let search = move |_| {
        if state.get_untracked() == LookupState::Searching {
            return;
        }
        let query_title = title.get_untracked().trim().to_string();
        if query_title.is_empty() {
            crate::browser::alert(lang.pick(
                "Indiquez un titre pour chercher en ligne.",
                "Enter a title to search online.",
            ));
            return;
        }
        state.set(LookupState::Searching);
        let url = lookup_url(&query_title, author.get_untracked().trim());
        spawn_local(async move {
            let failure = lang.pick("La recherche en ligne a échoué", "The online search failed");
            match get_json::<LookupAnswer>(&url, failure).await {
                Ok(answer) => state.set(LookupState::Found(answer.sources)),
                Err(message) => {
                    state.set(LookupState::Idle);
                    crate::browser::alert(&format!("{failure} : {message}"));
                }
            }
        });
    };

    let pick = Callback::new(move |candidate: Candidate| {
        state.set(LookupState::Picked(candidate.source.clone()));
        on_pick.run(candidate);
    });

    let results = move || match state.get() {
        LookupState::Idle | LookupState::Searching => None,
        LookupState::Picked(source) => Some(
            view! {
                <p class="lookup-notice" role="status">
                    <Icon name=IconName::Check />
                    {format!(
                        "{} {}{}",
                        lang.pick("Champs remplis depuis", "Fields filled from"),
                        source_name(&source),
                        lang.pick(
                            ". Vérifiez-les, puis enregistrez.",
                            ". Check them, then save.",
                        )
                    )}
                </p>
            }
            .into_any(),
        ),
        LookupState::Found(sources) => {
            let sections = sources
                .into_iter()
                .map(|lookup| {
                    let name = source_name(&lookup.source);
                    let body = match (lookup.candidates, lookup.failed) {
                        (Some(candidates), _) if !candidates.is_empty() => {
                            let rows = candidates
                                .into_iter()
                                .map(|candidate| {
                                    view! { <CandidateRow candidate=candidate lang=lang on_pick=pick /> }
                                })
                                .collect_view();
                            view! { <ul class="lookup-candidates">{rows}</ul> }.into_any()
                        }
                        (_, Some(failed)) => view! {
                            <p class="lookup-problem" role="alert">
                                <Icon name=IconName::Warning />
                                {failed.text(lang)}
                            </p>
                        }
                        .into_any(),
                        _ => view! {
                            <p class="lookup-empty">{lang.pick("Aucun résultat.", "No results.")}</p>
                        }
                        .into_any(),
                    };
                    view! {
                        <section class="lookup-source">
                            <h4 class="lookup-source-name">{name}</h4>
                            {body}
                        </section>
                    }
                })
                .collect_view();
            Some(view! { <div class="lookup-results">{sections}</div> }.into_any())
        }
    };

    view! {
        <div class="online-lookup">
            <div class="online-lookup-bar">
                <button
                    type="button"
                    class="btn btn-ghost btn-sm btn-online-lookup"
                    prop:disabled=move || state.get() == LookupState::Searching
                    on:click=search
                >
                    <Icon name=IconName::Search />
                    {move || if state.get() == LookupState::Searching {
                        lang.pick("Recherche…", "Searching…")
                    } else {
                        lang.pick("Chercher en ligne", "Search online")
                    }}
                </button>
                <p class="form-hint">
                    {lang.pick(
                        "Open Library et Google Books, avec le titre et les auteurs ci-dessus.",
                        "Open Library and Google Books, with the title and authors above.",
                    )}
                </p>
            </div>
            <div aria-live="polite">{results}</div>
        </div>
    }
}

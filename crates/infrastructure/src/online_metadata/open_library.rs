use super::{endpoint, isbn_13_first, language_tags, non_blank, validated_cover, BoundedHttp};
use async_trait::async_trait;
use domain::{
    CoverReference, DomainError, ExtractedCover, MetadataCandidate, MetadataProvider,
    MetadataQuery, MetadataSource, PartialDate, MAX_CANDIDATES_PER_SOURCE,
};
use futures_util::future::join_all;
use reqwest::Url;
use serde::Deserialize;

const SOURCE: MetadataSource = MetadataSource::OpenLibrary;
const SEARCH_FIELDS: &str = "key,title,author_name,first_publish_year,publisher,isbn,language,cover_i,editions,editions.title,editions.publisher,editions.isbn,editions.language,editions.publish_date,editions.cover_i";

pub struct OpenLibrary {
    http: BoundedHttp,
    api: Url,
    covers: Url,
}

#[derive(Deserialize)]
struct SearchAnswer {
    #[serde(default)]
    docs: Vec<WorkDoc>,
}

#[derive(Deserialize, Default)]
struct EditionDoc {
    title: Option<String>,
    #[serde(default)]
    publisher: Vec<String>,
    #[serde(default)]
    isbn: Vec<String>,
    #[serde(default)]
    language: Vec<String>,
    #[serde(default)]
    publish_date: Vec<String>,
    cover_i: Option<i64>,
}

#[derive(Deserialize, Default)]
struct EditionDocs {
    #[serde(default)]
    docs: Vec<EditionDoc>,
}

#[derive(Deserialize)]
struct WorkDoc {
    key: Option<String>,
    title: Option<String>,
    #[serde(default)]
    author_name: Vec<String>,
    first_publish_year: Option<i32>,
    #[serde(default)]
    publisher: Vec<String>,
    #[serde(default)]
    isbn: Vec<String>,
    #[serde(default)]
    language: Vec<String>,
    cover_i: Option<i64>,
    #[serde(default)]
    editions: EditionDocs,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum WorkDescription {
    Text(String),
    Typed { value: String },
}

#[derive(Deserialize)]
struct WorkRecord {
    description: Option<WorkDescription>,
}

fn year_in(raw: &str) -> Option<String> {
    raw.as_bytes()
        .windows(4)
        .position(|window| window.iter().all(u8::is_ascii_digit))
        .map(|start| raw[start..start + 4].to_string())
}

fn published(edition: &EditionDoc, first_publish_year: Option<i32>) -> Option<String> {
    edition
        .publish_date
        .iter()
        .find_map(|raw| {
            PartialDate::parse(raw)
                .map(|date| date.as_str().to_string())
                .ok()
                .or_else(|| year_in(raw))
        })
        .or_else(|| first_publish_year.map(|year| year.to_string()))
}

fn is_work_key(key: &str) -> bool {
    key.strip_prefix("/works/")
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn cover_reference(id: Option<i64>) -> Option<CoverReference> {
    id.filter(|id| *id > 0)
        .and_then(|id| CoverReference::parse(&id.to_string()).ok())
}

fn first(values: &[String]) -> Option<String> {
    values.iter().find_map(|value| non_blank(Some(value)))
}

impl OpenLibrary {
    pub fn new(http: BoundedHttp, api: Url, covers: Url) -> Self {
        Self { http, api, covers }
    }

    fn search_url(&self, query: &MetadataQuery) -> Url {
        let mut url = endpoint(&self.api, "search.json");
        {
            let mut pairs = url.query_pairs_mut();
            let terms = match query.author() {
                Some(author) => format!("{} {author}", query.title()),
                None => query.title().to_string(),
            };
            pairs.append_pair("q", &terms);
            if let Some(language) = query.preferred_language() {
                pairs.append_pair("lang", language.tag());
            }
            pairs
                .append_pair("limit", &MAX_CANDIDATES_PER_SOURCE.to_string())
                .append_pair("fields", SEARCH_FIELDS);
        }
        url
    }

    async fn description(&self, key: Option<&str>) -> Option<String> {
        let key = key.filter(|key| is_work_key(key))?;
        let url = endpoint(&self.api, &format!("{}.json", key.trim_start_matches('/')));
        match self.http.get_json::<WorkRecord>(SOURCE, url).await {
            Ok(record) => match record.description? {
                WorkDescription::Text(text) | WorkDescription::Typed { value: text } => {
                    non_blank(Some(&text))
                }
            },
            Err(error) => {
                tracing::warn!("Open Library work {key} gave no description: {error}");
                None
            }
        }
    }

    async fn candidate(&self, work: WorkDoc) -> Option<MetadataCandidate> {
        let edition = work.editions.docs.into_iter().next().unwrap_or_default();
        let title = non_blank(edition.title.as_deref()).or(non_blank(work.title.as_deref()))?;
        let description = self.description(work.key.as_deref()).await;
        let pick = |edition: &[String], work: &[String]| first(edition).or_else(|| first(work));
        let languages = if edition.language.is_empty() {
            &work.language
        } else {
            &edition.language
        };
        Some(MetadataCandidate {
            source: SOURCE,
            title,
            authors: work
                .author_name
                .iter()
                .filter_map(|name| non_blank(Some(name)))
                .collect(),
            description,
            publisher: pick(&edition.publisher, &work.publisher),
            published: published(&edition, work.first_publish_year),
            languages: language_tags(languages.iter().map(String::as_str)),
            isbn: isbn_13_first(edition.isbn.iter().map(String::as_str))
                .or_else(|| isbn_13_first(work.isbn.iter().map(String::as_str))),
            cover: cover_reference(edition.cover_i.or(work.cover_i)),
        })
    }
}

#[async_trait]
impl MetadataProvider for OpenLibrary {
    fn source(&self) -> MetadataSource {
        SOURCE
    }

    async fn search(&self, query: &MetadataQuery) -> Result<Vec<MetadataCandidate>, DomainError> {
        let answer: SearchAnswer = self.http.get_json(SOURCE, self.search_url(query)).await?;
        let candidates = answer
            .docs
            .into_iter()
            .take(MAX_CANDIDATES_PER_SOURCE)
            .map(|work| self.candidate(work));
        Ok(join_all(candidates).await.into_iter().flatten().collect())
    }

    async fn cover(&self, reference: &CoverReference) -> Result<ExtractedCover, DomainError> {
        let mut url = endpoint(&self.covers, &format!("b/id/{}-L.jpg", reference.as_str()));
        url.query_pairs_mut().append_pair("default", "false");
        let data = self
            .http
            .get_bytes(SOURCE, url, self.http.limits().max_cover_bytes)
            .await?;
        validated_cover(SOURCE, data).await
    }
}

use super::bounded_http::failure;
use super::{
    endpoint, isbn_13_first, language_tags, non_blank, validated_cover, ApiKey, BoundedHttp,
};
use crate::text::html_to_plain_text;
use async_trait::async_trait;
use domain::{
    CoverReference, DomainError, ExtractedCover, MetadataCandidate, MetadataProvider,
    MetadataQuery, MetadataSource, UpstreamProblem, MAX_CANDIDATES_PER_SOURCE,
};
use reqwest::Url;
use serde::Deserialize;

const SOURCE: MetadataSource = MetadataSource::GoogleBooks;
const VOLUME_FIELDS: &str = "items(id,volumeInfo(title,subtitle,authors,publisher,publishedDate,description,industryIdentifiers,language,imageLinks/thumbnail))";

pub struct GoogleBooks {
    http: BoundedHttp,
    api: Url,
    covers: Url,
    api_key: Option<ApiKey>,
}

#[derive(Deserialize)]
struct VolumesAnswer {
    #[serde(default)]
    items: Vec<Volume>,
}

#[derive(Deserialize)]
struct Volume {
    id: String,
    #[serde(rename = "volumeInfo")]
    info: VolumeInfo,
}

#[derive(Deserialize)]
struct IndustryIdentifier {
    identifier: String,
}

#[derive(Deserialize)]
struct ImageLinks {
    thumbnail: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VolumeInfo {
    title: Option<String>,
    subtitle: Option<String>,
    #[serde(default)]
    authors: Vec<String>,
    publisher: Option<String>,
    published_date: Option<String>,
    description: Option<String>,
    #[serde(default)]
    industry_identifiers: Vec<IndustryIdentifier>,
    language: Option<String>,
    image_links: Option<ImageLinks>,
}

fn quoted(term: &str) -> String {
    format!("\"{}\"", term.replace('"', " "))
}

fn candidate(volume: Volume) -> Option<MetadataCandidate> {
    let info = volume.info;
    let title = non_blank(info.title.as_deref())?;
    let title = match non_blank(info.subtitle.as_deref()) {
        Some(subtitle) => format!("{title} : {subtitle}"),
        None => title,
    };
    let has_cover = info
        .image_links
        .as_ref()
        .and_then(|links| links.thumbnail.as_deref())
        .is_some();
    Some(MetadataCandidate {
        source: SOURCE,
        title,
        authors: info
            .authors
            .iter()
            .filter_map(|name| non_blank(Some(name)))
            .collect(),
        description: info
            .description
            .as_deref()
            .map(html_to_plain_text)
            .and_then(|text| non_blank(Some(&text))),
        publisher: non_blank(info.publisher.as_deref()),
        published: non_blank(info.published_date.as_deref()),
        languages: language_tags(info.language.as_deref()),
        isbn: isbn_13_first(
            info.industry_identifiers
                .iter()
                .map(|identifier| identifier.identifier.as_str()),
        ),
        cover: has_cover
            .then(|| CoverReference::parse(&volume.id).ok())
            .flatten(),
    })
}

impl GoogleBooks {
    pub fn new(http: BoundedHttp, api: Url, covers: Url, api_key: Option<ApiKey>) -> Self {
        Self {
            http,
            api,
            covers,
            api_key,
        }
    }

    fn search_url(&self, query: &MetadataQuery, key: &ApiKey) -> Url {
        let mut terms = format!("intitle:{}", quoted(query.title()));
        if let Some(author) = query.author() {
            terms.push_str(&format!(" inauthor:{}", quoted(author)));
        }
        let mut url = endpoint(&self.api, "books/v1/volumes");
        url.query_pairs_mut()
            .append_pair("q", &terms)
            .append_pair("maxResults", &MAX_CANDIDATES_PER_SOURCE.to_string())
            .append_pair("printType", "books")
            .append_pair("fields", VOLUME_FIELDS)
            .append_pair("key", key.expose());
        url
    }
}

#[async_trait]
impl MetadataProvider for GoogleBooks {
    fn source(&self) -> MetadataSource {
        SOURCE
    }

    async fn search(&self, query: &MetadataQuery) -> Result<Vec<MetadataCandidate>, DomainError> {
        let key = self.api_key.as_ref().ok_or_else(|| {
            failure(
                SOURCE,
                UpstreamProblem::NotConfigured,
                "GOOGLE_BOOKS_API_KEY is not set".to_string(),
            )
        })?;
        let answer: VolumesAnswer = self
            .http
            .get_json(SOURCE, self.search_url(query, key))
            .await?;
        Ok(answer
            .items
            .into_iter()
            .take(MAX_CANDIDATES_PER_SOURCE)
            .filter_map(candidate)
            .collect())
    }

    async fn cover(&self, reference: &CoverReference) -> Result<ExtractedCover, DomainError> {
        let mut url = endpoint(&self.covers, "books/content");
        url.query_pairs_mut()
            .append_pair("id", reference.as_str())
            .append_pair("printsec", "frontcover")
            .append_pair("img", "1")
            .append_pair("zoom", "1");
        let data = self
            .http
            .get_bytes(SOURCE, url, self.http.limits().max_cover_bytes)
            .await?;
        validated_cover(SOURCE, data).await
    }
}

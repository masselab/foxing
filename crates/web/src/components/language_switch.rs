use crate::i18n::Language;
use crate::security::percent_encode_path;
use axum::http::Uri;
use leptos::prelude::*;

pub fn return_target(uri: &Uri) -> String {
    let kept_pairs = uri
        .query()
        .map(|query| {
            query
                .split('&')
                .filter(|pair| !pair.is_empty() && *pair != "lang" && !pair.starts_with("lang="))
                .collect::<Vec<_>>()
                .join("&")
        })
        .unwrap_or_default();
    if kept_pairs.is_empty() {
        uri.path().to_string()
    } else {
        format!("{}?{kept_pairs}", uri.path())
    }
}

pub fn language_switch_href(lang: Language, return_to: &str) -> String {
    format!(
        "/set-language?lang={}&return_to={}",
        lang.toggle().as_str(),
        percent_encode_path(return_to)
    )
}

#[component]
pub fn LanguageSwitch(
    lang: Language,
    return_to: String,
    #[prop(default = "btn btn-ghost btn-settings")] class: &'static str,
) -> impl IntoView {
    let href = language_switch_href(lang, &return_to);
    let label = lang.switch_language_aria();
    let name = format!("{} – {label}", lang.toggle_label());
    view! {
        <a href=href class=class aria-label=name title=label>
            <span>{lang.toggle_label()}</span>
        </a>
    }
}

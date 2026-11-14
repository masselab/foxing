use crate::i18n::Language;
use leptos::prelude::*;

#[component]
pub fn SiteFooter(lang: Language) -> impl IntoView {
    view! {
        <footer class="site-footer">
            <a href="/" class="site-footer-home">{lang.brand()}</a>
            <p>{lang.footer_text()}</p>
        </footer>
    }
}

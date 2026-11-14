use crate::i18n::Language;
use leptos::prelude::*;

#[component]
pub fn SiteFooter(lang: Language) -> impl IntoView {
    view! {
        <footer class="site-footer">
            <span class="site-footer-name">"Foxing"</span>
            <a href="/" class="site-footer-home">{lang.brand()}</a>
            <a href="/opds/portal" class="site-footer-link">{lang.footer_opds_catalog()}</a>
        </footer>
    }
}

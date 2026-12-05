use crate::assets::{APP_CSS_HREF, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use leptos::prelude::*;

#[component]
pub fn PageShell(
    lang: Language,
    title: String,
    #[prop(optional)] body_class: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang=lang.as_str()>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{title}</title>
                <script src=THEME_INIT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_HREF.as_str() />
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
                <script type="module" src=ISLANDS_BOOT_PATH></script>
            </head>
            <body class=body_class>{children()}</body>
        </html>
    }
}

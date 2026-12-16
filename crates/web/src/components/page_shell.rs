use crate::assets::{
    APPLE_TOUCH_ICON_PATH, APP_CSS_HREF, FAVICON_PATH, FAVICON_SVG_PATH, ISLANDS_BOOT_PATH,
    THEME_INIT_PATH,
};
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
                <link rel="icon" href=FAVICON_PATH sizes="32x32" />
                <link rel="icon" type="image/svg+xml" href=FAVICON_SVG_PATH />
                <link rel="apple-touch-icon" href=APPLE_TOUCH_ICON_PATH />
                <script type="module" src=ISLANDS_BOOT_PATH></script>
            </head>
            <body class=body_class>
                <a href="#main" class="btn btn-primary skip-link">{lang.skip_to_content()}</a>
                {children()}
            </body>
        </html>
    }
}

use crate::assets::{APP_CSS_PATH, FAVICON_PATH, THEME_INIT_PATH};
use crate::components::language_switch::LanguageSwitch;
use crate::i18n::Language;
use crate::security::percent_encode_path;
use leptos::prelude::*;

#[component]
pub fn LoginPage(
    #[prop(default = Language::Fr)] lang: Language,
    next: String,
    error: Option<String>,
) -> impl IntoView {
    let return_to = format!("/login?next={}", percent_encode_path(&next));
    let (title, hint, username_label, password_label, submit_label) = match lang {
        Language::Fr => (
            "Connexion",
            "Connectez-vous pour accéder à la bibliothèque.",
            "Nom d'utilisateur",
            "Mot de passe",
            "Se connecter",
        ),
        Language::En => (
            "Sign in",
            "Sign in to access the library.",
            "Username",
            "Password",
            "Sign in",
        ),
    };

    view! {
        <html lang=lang.as_str()>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{title}</title>
                <script src=THEME_INIT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
            </head>
            <body class="login-page">
                <main class="login-card">
                    <h1>{title}</h1>
                    <p class="login-hint">{hint}</p>
                    {error.map(|message| view! { <p class="login-error" role="alert">{message}</p> })}
                    <form method="post" action="/login">
                        <input type="hidden" name="next" value=next />
                        <label for="login-username">{username_label}</label>
                        <input id="login-username" name="username" autocomplete="username" required />
                        <label for="login-password">{password_label}</label>
                        <input id="login-password" name="password" type="password" autocomplete="current-password" required />
                        <button type="submit">{submit_label}</button>
                    </form>
                    <LanguageSwitch lang=lang return_to=return_to class="btn btn-ghost" />
                </main>
            </body>
        </html>
    }
}

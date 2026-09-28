use crate::i18n::Language;
use leptos::prelude::*;

const LOGIN_CSS: &str = r#"
:root {
    --surface: #111318;
    --surface-container: #1d2024;
    --on-surface: #e2e2e9;
    --on-surface-variant: #c4c6d0;
    --outline-variant: #44474f;
    --primary: #a8c7fa;
    --on-primary: #083063;
    --error: #ffb4ab;
}
* { box-sizing: border-box; }
body {
    margin: 0;
    min-height: 100vh;
    display: grid;
    place-items: center;
    padding: 16px;
    background: var(--surface);
    color: var(--on-surface);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
    line-height: 1.5;
}
.login-card {
    width: 100%;
    max-width: 400px;
    background: var(--surface-container);
    border: 1px solid var(--outline-variant);
    border-radius: 28px;
    padding: 32px 24px;
}
h1 { font-size: 24px; line-height: 1.2; margin: 0 0 8px; }
p.login-hint { color: var(--on-surface-variant); font-size: 15px; margin: 0 0 24px; }
label { display: block; font-size: 13px; font-weight: 500; margin-bottom: 6px; color: var(--on-surface-variant); }
input {
    width: 100%;
    min-height: 44px;
    font-size: 16px;
    padding: 10px 14px;
    margin-bottom: 16px;
    border-radius: 12px;
    border: 1px solid var(--outline-variant);
    background: var(--surface);
    color: var(--on-surface);
}
input:focus-visible, button:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; }
button {
    width: 100%;
    min-height: 44px;
    font-size: 15px;
    font-weight: 700;
    border: none;
    border-radius: 999px;
    background: var(--primary);
    color: var(--on-primary);
    cursor: pointer;
}
.login-error { color: var(--error); font-size: 15px; margin: 0 0 16px; }
"#;

#[component]
pub fn LoginPage(
    #[prop(default = Language::Fr)] lang: Language,
    next: String,
    error: Option<String>,
) -> impl IntoView {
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
                <style>{LOGIN_CSS}</style>
            </head>
            <body>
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
                </main>
            </body>
        </html>
    }
}

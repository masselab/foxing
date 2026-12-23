use crate::assets::FAVICON_SVG_PATH;
use crate::components::form_notice::FormRefusal;
use crate::components::language_switch::LanguageSwitch;
use crate::components::page_shell::PageShell;
use crate::components::site_footer::SiteFooter;
use crate::i18n::Language;
use crate::security::percent_encode_path;
use leptos::prelude::*;

pub const LOGIN_ERROR_ID: &str = "login-error";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginField {
    Username,
    Password,
}

#[component]
pub fn LoginPage(
    #[prop(default = Language::default())] lang: Language,
    next: String,
    error: Option<FormRefusal<LoginField>>,
    #[prop(default = String::new())] username: String,
) -> impl IntoView {
    let username_marks = FormRefusal::marks(error.as_ref(), LoginField::Username, LOGIN_ERROR_ID);
    let password_marks = FormRefusal::marks(error.as_ref(), LoginField::Password, LOGIN_ERROR_ID);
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
        <PageShell lang=lang title=title.to_string() body_class="login-page">
                <main id="main" tabindex="-1" class="login-card">
                    <img class="login-logo" src=FAVICON_SVG_PATH alt="" width="48" height="48" />
                    <h1>{title}</h1>
                    <p class="login-hint">{hint}</p>
                    {error.map(|refusal| view! { <p class="login-error" role="alert" id=LOGIN_ERROR_ID>{refusal.message}</p> })}
                    <form method="post" action="/login">
                        <input type="hidden" name="next" value=next />
                        <label for="login-username">{username_label}</label>
                        <input
                            id="login-username"
                            name="username"
                            autocomplete="username"
                            required
                            value=username
                            aria-invalid=username_marks.aria_invalid()
                            aria-describedby=username_marks.described_by()
                            autofocus=username_marks.autofocus()
                        />
                        <label for="login-password">{password_label}</label>
                        <input
                            id="login-password"
                            name="password"
                            type="password"
                            autocomplete="current-password"
                            required
                            aria-invalid=password_marks.aria_invalid()
                            aria-describedby=password_marks.described_by()
                            autofocus=password_marks.autofocus()
                        />
                        <button type="submit">{submit_label}</button>
                    </form>
                    <LanguageSwitch lang=lang return_to=return_to class="btn btn-ghost" />
                </main>
                <SiteFooter lang=lang />
        </PageShell>
    }
}

use crate::browser::{focus_element, open_modal, reload_current_page};
use crate::http::{get_json, post_empty_ignoring_response, post_json_reporting_failure, Failure};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize)]
struct AuthUser {
    username: String,
    role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedInUser {
    pub username: String,
    pub role: String,
}

impl AuthStatus {
    fn seeded(signed_in: Option<SignedInUser>) -> Self {
        match signed_in {
            Some(user) => Self {
                authenticated: true,
                user: Some(AuthUser {
                    username: user.username,
                    role: user.role,
                }),
                loaded: true,
            },
            None => Self::default(),
        }
    }
}

#[derive(Clone, Default, Deserialize)]
struct AuthStatus {
    #[serde(default)]
    authenticated: bool,
    user: Option<AuthUser>,
    #[serde(skip)]
    loaded: bool,
}

#[derive(Serialize)]
struct Credentials {
    username: String,
    password: String,
}

const USERNAME_INPUT_ID: &str = "auth-username-input";
const PASSWORD_INPUT_ID: &str = "auth-password-input";
const ERROR_BANNER_ID: &str = "auth-error-banner";
const PASSWORD_MIN_CHARS: usize = 6;
const PASSWORD_MAX_CHARS: usize = 128;
const BAD_REQUEST: u16 = 400;
const UNAUTHORIZED: u16 = 401;
const CONFLICT: u16 = 409;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthField {
    Username,
    Password,
}

impl AuthField {
    fn input_id(self) -> &'static str {
        match self {
            Self::Username => USERNAME_INPUT_ID,
            Self::Password => PASSWORD_INPUT_ID,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthRequest {
    SignIn,
    Register,
}

fn refused_fields(request: AuthRequest, status: Option<u16>, password: &str) -> Vec<AuthField> {
    let password_fits =
        (PASSWORD_MIN_CHARS..=PASSWORD_MAX_CHARS).contains(&password.chars().count());
    match (request, status) {
        (AuthRequest::SignIn, Some(UNAUTHORIZED)) => vec![AuthField::Username, AuthField::Password],
        (AuthRequest::Register, Some(CONFLICT)) => vec![AuthField::Username],
        (AuthRequest::Register, Some(BAD_REQUEST)) if !password_fits => vec![AuthField::Password],
        (AuthRequest::Register, Some(BAD_REQUEST)) => vec![AuthField::Username],
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy)]
struct AuthText {
    lang: Lang,
}

impl AuthText {
    fn button(self, status: &AuthStatus) -> String {
        match &status.user {
            _ if !status.loaded => self.lang.pick("Connexion", "Login").to_string(),
            Some(user) if status.authenticated => user.username.clone(),
            _ => self.lang.pick("Connexion", "Sign in").to_string(),
        }
    }

    fn button_name(self, status: &AuthStatus) -> String {
        match &status.user {
            Some(user) if status.loaded && status.authenticated => {
                format!(
                    "{}{}",
                    self.lang.pick("Compte : ", "Account: "),
                    user.username
                )
            }
            _ => self.button(status),
        }
    }

    fn title(self, register: bool) -> &'static str {
        if register {
            self.lang.pick("Créer un compte", "Create an account")
        } else {
            self.lang.pick("Espace Utilisateur", "User Account")
        }
    }

    fn submit(self, register: bool) -> &'static str {
        if register {
            self.lang.pick("Créer le compte", "Create account")
        } else {
            self.lang.pick("Se connecter", "Sign in")
        }
    }

    fn toggle(self, register: bool) -> &'static str {
        if register {
            self.lang.pick(
                "Se connecter à un compte existant",
                "Sign in to existing account",
            )
        } else {
            self.lang.pick("Créer un compte", "Create an account")
        }
    }

    fn indicator(self, register: bool) -> &'static str {
        if register {
            self.lang.pick(
                "Créez un nouveau profil de lecture pour votre bibliothèque.",
                "Create a new reading profile for your library.",
            )
        } else {
            self.lang.pick(
                "Connectez-vous pour gérer votre bibliothèque et synchroniser vos liseuses.",
                "Sign in to manage your library and sync your e-readers.",
            )
        }
    }

    fn role(self, role: &str) -> &'static str {
        if role == "admin" {
            self.lang.pick("Administrateur", "Administrator")
        } else {
            self.lang.pick("Membre", "Member")
        }
    }
}

async fn refresh_status(status: RwSignal<AuthStatus>, failure: &str) -> Result<(), String> {
    let mut fresh = get_json::<AuthStatus>("/api/auth/me", failure).await?;
    fresh.loaded = true;
    status.set(fresh);
    Ok(())
}

#[island]
pub fn AuthMenu(lang: Lang, signed_in: Option<SignedInUser>) -> impl IntoView {
    let text = AuthText { lang };
    let status = RwSignal::new(AuthStatus::seeded(signed_in));
    let register_mode = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let refused = RwSignal::new(Vec::<AuthField>::new());
    let busy = RwSignal::new(false);
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let dialog = NodeRef::<leptos::html::Dialog>::new();

    let status_failure = lang.pick(
        "Impossible de vérifier la session",
        "Could not check the session",
    );

    Effect::new(move |_| {
        spawn_local(async move {
            if let Err(message) = refresh_status(status, status_failure).await {
                error.set(Some(message));
            }
        });
    });

    let close_dialog = move || {
        if let Some(dialog) = dialog.get_untracked() {
            dialog.close();
        }
    };

    let toggle_mode = move |_| {
        register_mode.update(|mode| *mode = !*mode);
        error.set(None);
        refused.set(Vec::new());
    };

    let refuse = move |failure: Failure, request: AuthRequest, secret: &str| {
        let fields = refused_fields(request, failure.status, secret);
        let first = fields.first().copied();
        refused.set(fields);
        error.set(Some(failure.message));
        if let Some(field) = first {
            focus_element(field.input_id());
        }
    };

    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let name = username.get_untracked().trim().to_string();
        let secret = password.get_untracked();
        if name.is_empty() || secret.is_empty() || busy.get_untracked() {
            return;
        }
        let registering = register_mode.get_untracked();
        busy.set(true);
        error.set(None);
        refused.set(Vec::new());
        spawn_local(async move {
            let credentials = Credentials {
                username: name,
                password: secret,
            };
            let request = if registering {
                AuthRequest::Register
            } else {
                AuthRequest::SignIn
            };
            let endpoint = if registering {
                "/api/auth/register"
            } else {
                "/api/auth/login"
            };
            let request_failed = lang.pick("Erreur lors de la requête", "Request failed");
            match post_json_reporting_failure(endpoint, &credentials, request_failed).await {
                Ok(()) => {
                    password.set(String::new());
                    reload_current_page();
                }
                Err(failure) => {
                    refuse(failure, request, &credentials.password);
                    busy.set(false);
                }
            }
        });
    };

    let sign_out_error = RwSignal::new(None::<String>);
    let sign_out = move |_| {
        sign_out_error.set(None);
        spawn_local(async move {
            let failure = lang.pick("Déconnexion impossible", "Sign out failed");
            match post_empty_ignoring_response("/api/auth/logout", failure).await {
                Ok(()) => reload_current_page(),
                Err(message) => sign_out_error.set(Some(message)),
            }
        });
    };

    let open = move |_| {
        if let Some(dialog) = dialog.get_untracked() {
            open_modal(&dialog);
        }
    };

    let backdrop_close = move |event: leptos::ev::MouseEvent| {
        if event.target() == event.current_target() {
            close_dialog();
        }
    };

    let is_refused = move |field: AuthField| refused.with(|fields| fields.contains(&field));
    let aria_invalid = move |field: AuthField| is_refused(field).then_some("true");
    let described_by = move |field: AuthField| is_refused(field).then_some(ERROR_BANNER_ID);

    let signed_in = move || status.with(|s| s.authenticated && s.user.is_some());
    let display_name = move || {
        status.with(|s| {
            s.user
                .as_ref()
                .map(|u| u.username.clone())
                .unwrap_or_default()
        })
    };
    let display_role = move || {
        status.with(|s| {
            s.user
                .as_ref()
                .map(|u| text.role(&u.role))
                .unwrap_or_else(|| lang.pick("Membre", "Member"))
        })
    };

    view! {
        <button
            type="button"
            id="global-auth-btn"
            class="btn btn-ghost btn-settings"
            on:click=open
            aria-label=move || status.with(|s| text.button_name(s))
            title=move || status.with(|s| text.button_name(s))
        >
            <span id="auth-btn-icon"><Icon name=IconName::Account /></span>
            <span id="auth-btn-label">{move || status.with(|s| text.button(s))}</span>
        </button>
        <dialog id="auth-modal-dialog" class="book-modal-dialog" aria-labelledby="auth-modal-title" node_ref=dialog on:click=backdrop_close>
            <div class="modal-card modal-card-narrow">
                <div class="modal-header">
                    <h3 id="auth-modal-title" class="modal-title">
                        {move || text.title(register_mode.get())}
                    </h3>
                    <button
                        type="button"
                        class="btn-modal-close"
                        on:click=move |_| close_dialog()
                        aria-label=lang.pick("Fermer la boîte de dialogue", "Close dialog")
                    >
                        <Icon name=IconName::Close />
                    </button>
                </div>
                <div id="auth-modal-content" class="modal-body modal-body-stack">
                    <div id="auth-logged-out-view" hidden=signed_in>
                        <div id="auth-mode-indicator" class="auth-mode-indicator">
                            {move || text.indicator(register_mode.get())}
                        </div>
                        <form id="auth-login-form" on:submit=submit>
                            <div class="auth-field">
                                <label for=USERNAME_INPUT_ID class="meta-label">
                                    {lang.pick("Nom d'utilisateur :", "Username:")}
                                </label>
                                <input
                                    type="text"
                                    id=USERNAME_INPUT_ID
                                    class="sort-select"
                                    required=true
                                    minlength="3"
                                    maxlength="50"
                                    aria-invalid=move || aria_invalid(AuthField::Username)
                                    aria-describedby=move || described_by(AuthField::Username)
                                    autocomplete="username"
                                    placeholder=lang.pick("Ex. lecteur_alpha", "e.g. reader_alpha")
                                    prop:value=move || username.get()
                                    on:input=move |ev| username.set(event_target_value(&ev))
                                />
                            </div>
                            <div class="auth-field">
                                <label for=PASSWORD_INPUT_ID class="meta-label">
                                    {lang.pick("Mot de passe :", "Password:")}
                                </label>
                                <input
                                    type="password"
                                    id=PASSWORD_INPUT_ID
                                    class="sort-select"
                                    required=true
                                    minlength=PASSWORD_MIN_CHARS.to_string()
                                    maxlength=PASSWORD_MAX_CHARS.to_string()
                                    aria-invalid=move || aria_invalid(AuthField::Password)
                                    aria-describedby=move || described_by(AuthField::Password)
                                    autocomplete=move || if register_mode.get() { "new-password" } else { "current-password" }
                                    placeholder="••••••••"
                                    prop:value=move || password.get()
                                    on:input=move |ev| password.set(event_target_value(&ev))
                                />
                            </div>
                            <div
                                id=ERROR_BANNER_ID
                                role="alert"
                                class="form-error-banner"
                                hidden=move || error.with(Option::is_none)
                            >
                                {move || error.get().unwrap_or_default()}
                            </div>
                            <div class="dialog-actions">
                                <button
                                    type="button"
                                    id="auth-toggle-mode-btn"
                                    class="btn btn-ghost btn-compact-text"
                                    on:click=toggle_mode
                                >
                                    <span>{move || text.toggle(register_mode.get())}</span>
                                </button>
                                <button
                                    type="submit"
                                    id="auth-submit-btn"
                                    class="btn btn-primary"
                                    prop:disabled=move || busy.get()
                                >
                                    <span id="auth-submit-label">
                                        {move || {
                                            if busy.get() {
                                                lang.pick("Chargement...", "Loading...")
                                            } else {
                                                text.submit(register_mode.get())
                                            }
                                        }}
                                    </span>
                                </button>
                            </div>
                        </form>
                    </div>
                    <div
                        id="auth-logged-in-view"
                        class="auth-profile"
                        hidden=move || !signed_in()
                    >
                        <div class="auth-avatar"><Icon name=IconName::Account /></div>
                        <h4 id="auth-display-username" class="auth-username">
                            {display_name}
                        </h4>
                        <div class="auth-role">
                            <span id="auth-display-role" class="chip active">{display_role}</span>
                        </div>
                        <p class="auth-note">
                            {lang.pick(
                                "Vous êtes connecté. Vos identifiants peuvent être utilisés pour synchroniser votre liseuse via OPDS.",
                                "You are signed in. Your credentials can be used to sync your e-reader via OPDS.",
                            )}
                        </p>
                        <a href="/account" class="btn btn-ghost btn-block">
                            <span>{lang.pick("Mon compte", "My account")}</span>
                        </a>
                        <div
                            id="auth-signout-error"
                            role="alert"
                            class="form-error-banner"
                            hidden=move || sign_out_error.with(Option::is_none)
                        >
                            {move || sign_out_error.get().unwrap_or_default()}
                        </div>
                        <button
                            type="button"
                            class="btn btn-secondary btn-block"
                            on:click=sign_out
                        >
                            <span>{lang.pick("Se déconnecter", "Sign out")}</span>
                        </button>
                    </div>
                </div>
            </div>
        </dialog>
    }
}

#[cfg(test)]
mod tests {
    use super::{refused_fields, AuthField, AuthRequest};

    #[test]
    fn refusals_point_at_the_field_the_server_rejected() {
        assert_eq!(
            refused_fields(AuthRequest::SignIn, Some(401), "whatever"),
            vec![AuthField::Username, AuthField::Password]
        );
        assert_eq!(
            refused_fields(AuthRequest::Register, Some(409), "long-enough"),
            vec![AuthField::Username]
        );
        assert_eq!(
            refused_fields(AuthRequest::Register, Some(400), "short"),
            vec![AuthField::Password]
        );
        assert_eq!(
            refused_fields(AuthRequest::Register, Some(400), &"x".repeat(129)),
            vec![AuthField::Password]
        );
        assert_eq!(
            refused_fields(AuthRequest::Register, Some(400), "long-enough"),
            vec![AuthField::Username]
        );
        assert!(refused_fields(AuthRequest::SignIn, Some(429), "whatever").is_empty());
        assert!(refused_fields(AuthRequest::Register, Some(401), "long-enough").is_empty());
        assert!(refused_fields(AuthRequest::SignIn, None, "whatever").is_empty());
    }
}

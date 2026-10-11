use crate::browser::open_modal;
use crate::http::{get_json, post_empty_ignoring_response, post_json, post_json_ignoring_response};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize)]
struct AuthUser {
    username: String,
    role: String,
}

#[derive(Clone, Default, Deserialize)]
struct AuthStatus {
    #[serde(default)]
    authenticated: bool,
    #[serde(default)]
    users_exist: bool,
    user: Option<AuthUser>,
    #[serde(skip)]
    loaded: bool,
}

#[derive(Serialize)]
struct Credentials {
    username: String,
    password: String,
}

const DIALOG_STYLE: &str = "max-width: 440px; margin: auto; border-radius: var(--md-sys-shape-corner-extra-large);";
const ERROR_STYLE: &str = "padding: 0.65rem 0.85rem; margin-bottom: 1rem; border-radius: var(--md-sys-shape-corner-small); background: rgba(239, 68, 68, 0.15); color: #fca5a5; font-size: 0.85rem; border: 1px solid rgba(239, 68, 68, 0.3);";
const FIELD_STYLE: &str = "width: 100%; min-height: 44px; font-size: 1rem;";
const LABEL_STYLE: &str = "display: block; margin-bottom: 0.35rem; font-weight: 600;";

#[derive(Clone, Copy)]
struct AuthText {
    lang: Lang,
}

impl AuthText {
    fn button(self, status: &AuthStatus) -> String {
        match &status.user {
            _ if !status.loaded => self.lang.pick("Connexion", "Login").to_string(),
            Some(user) if status.authenticated => user.username.clone(),
            _ if status.users_exist => self.lang.pick("Connexion", "Sign in").to_string(),
            _ => self.lang.pick("Initialiser", "Initialize").to_string(),
        }
    }

    fn title(self, register: bool, users_exist: bool) -> &'static str {
        match (register, users_exist) {
            (false, _) => self.lang.pick("Espace Utilisateur", "User Account"),
            (true, true) => self.lang.pick("Créer un compte", "Create an account"),
            (true, false) => self.lang.pick("Initialiser l'administrateur", "Initialize Admin"),
        }
    }

    fn submit(self, register: bool, users_exist: bool) -> &'static str {
        match (register, users_exist) {
            (false, _) => self.lang.pick("Se connecter", "Sign in"),
            (true, true) => self.lang.pick("Créer le compte", "Create account"),
            (true, false) => self.lang.pick("Créer l'administrateur", "Create Admin"),
        }
    }

    fn toggle(self, register: bool, users_exist: bool) -> &'static str {
        match (register, users_exist) {
            (true, _) => self
                .lang
                .pick("Se connecter à un compte existant", "Sign in to existing account"),
            (false, true) => self.lang.pick("Créer un compte", "Create an account"),
            (false, false) => self.lang.pick("Initialiser l'administrateur", "Initialize Admin"),
        }
    }

    fn indicator(self, register: bool, users_exist: bool) -> &'static str {
        match (register, users_exist) {
            (false, _) => self.lang.pick(
                "Connectez-vous pour gérer votre bibliothèque et synchroniser vos liseuses.",
                "Sign in to manage your library and sync your e-readers.",
            ),
            (true, true) => self.lang.pick(
                "Créez un nouveau profil de lecture pour votre bibliothèque.",
                "Create a new reading profile for your library.",
            ),
            (true, false) => self.lang.pick(
                "Aucun utilisateur configuré. Créez le compte administrateur initial.",
                "No users configured. Create the initial administrator account.",
            ),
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

async fn refresh_status(
    status: RwSignal<AuthStatus>,
    register_mode: RwSignal<bool>,
    failure: &str,
) -> Result<(), String> {
    let mut fresh = get_json::<AuthStatus>("/api/auth/me", failure).await?;
    fresh.loaded = true;
    if !fresh.authenticated && !fresh.users_exist {
        register_mode.set(true);
    }
    status.set(fresh);
    Ok(())
}

#[island]
pub fn AuthMenu(lang: Lang) -> impl IntoView {
    let text = AuthText { lang };
    let status = RwSignal::new(AuthStatus::default());
    let register_mode = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let dialog = NodeRef::<leptos::html::Dialog>::new();

    let status_failure = lang.pick("Impossible de vérifier la session", "Could not check the session");

    Effect::new(move |_| {
        spawn_local(async move {
            if let Err(message) = refresh_status(status, register_mode, status_failure).await {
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
    };

    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let name = username.get_untracked().trim().to_string();
        let secret = password.get_untracked();
        if name.is_empty() || secret.is_empty() || busy.get_untracked() {
            return;
        }
        let registering = register_mode.get_untracked();
        let first_account = status.with_untracked(|s| s.loaded && !s.users_exist);
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            let credentials = Credentials { username: name, password: secret };
            let endpoint = if registering { "/api/auth/register" } else { "/api/auth/login" };
            let request_failed = lang.pick("Erreur lors de la requête", "Request failed");
            let outcome = match post_json::<_, serde_json::Value>(endpoint, &credentials, request_failed).await {
                Ok(_) if registering && first_account => {
                    post_json_ignoring_response("/api/auth/login", &credentials, request_failed).await
                }
                Ok(_) => Ok(()),
                Err(message) => Err(message),
            };
            match outcome {
                Ok(()) => {
                    password.set(String::new());
                    match refresh_status(status, register_mode, status_failure).await {
                        Ok(()) => close_dialog(),
                        Err(message) => error.set(Some(message)),
                    }
                }
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    let sign_out = move |_| {
        spawn_local(async move {
            let failure = lang.pick("Déconnexion impossible", "Sign out failed");
            match post_empty_ignoring_response("/api/auth/logout", failure).await {
                Ok(()) => match refresh_status(status, register_mode, status_failure).await {
                    Ok(()) => close_dialog(),
                    Err(message) => error.set(Some(message)),
                },
                Err(message) => error.set(Some(message)),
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

    let signed_in = move || status.with(|s| s.authenticated && s.user.is_some());
    let users_exist = move || status.with(|s| !s.loaded || s.users_exist);
    let display_name = move || status.with(|s| s.user.as_ref().map(|u| u.username.clone()).unwrap_or_default());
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
            aria-label=lang.pick("Connexion", "Login")
            title=lang.pick("Connexion", "Login")
        >
            <span id="auth-btn-icon" aria-hidden="true">"👤"</span>
            <span id="auth-btn-label">{move || status.with(|s| text.button(s))}</span>
        </button>
        <dialog id="auth-modal-dialog" class="book-modal-dialog" aria-labelledby="auth-modal-title" node_ref=dialog on:click=backdrop_close>
            <div class="modal-card" style=DIALOG_STYLE>
                <div class="modal-header">
                    <h3 id="auth-modal-title" class="modal-title">
                        {move || text.title(register_mode.get(), users_exist())}
                    </h3>
                    <button
                        type="button"
                        class="btn-modal-close"
                        on:click=move |_| close_dialog()
                        aria-label=lang.pick("Fermer la boîte de dialogue", "Close dialog")
                    >
                        <span aria-hidden="true">"✕"</span>
                    </button>
                </div>
                <div id="auth-modal-content" class="modal-body" style="flex-direction: column; padding: 1.5rem; gap: 1rem;">
                    <div id="auth-logged-out-view" style:display=move || if signed_in() { "none" } else { "block" }>
                        <div id="auth-mode-indicator" style="margin-bottom: 1rem; font-size: 0.9rem; color: var(--md-sys-color-on-surface-variant);">
                            {move || text.indicator(register_mode.get(), users_exist())}
                        </div>
                        <form id="auth-login-form" on:submit=submit>
                            <div style="margin-bottom: 1rem;">
                                <label for="auth-username-input" class="meta-label" style=LABEL_STYLE>
                                    {lang.pick("Nom d'utilisateur :", "Username:")}
                                </label>
                                <input
                                    type="text"
                                    id="auth-username-input"
                                    class="sort-select"
                                    style=FIELD_STYLE
                                    required=true
                                    minlength="3"
                                    maxlength="50"
                                    autocomplete="username"
                                    placeholder="Ex. lecteur_alpha"
                                    prop:value=move || username.get()
                                    on:input=move |ev| username.set(event_target_value(&ev))
                                />
                            </div>
                            <div style="margin-bottom: 1.25rem;">
                                <label for="auth-password-input" class="meta-label" style=LABEL_STYLE>
                                    {lang.pick("Mot de passe :", "Password:")}
                                </label>
                                <input
                                    type="password"
                                    id="auth-password-input"
                                    class="sort-select"
                                    style=FIELD_STYLE
                                    required=true
                                    minlength="6"
                                    autocomplete=move || if register_mode.get() { "new-password" } else { "current-password" }
                                    placeholder="••••••••"
                                    prop:value=move || password.get()
                                    on:input=move |ev| password.set(event_target_value(&ev))
                                />
                            </div>
                            <div
                                id="auth-error-banner"
                                role="alert"
                                style=ERROR_STYLE
                                style:display=move || if error.with(Option::is_some) { "block" } else { "none" }
                            >
                                {move || error.get().unwrap_or_default()}
                            </div>
                            <div style="display: flex; gap: 0.75rem; justify-content: flex-end; align-items: center; flex-wrap: wrap;">
                                <button
                                    type="button"
                                    id="auth-toggle-mode-btn"
                                    class="btn btn-ghost"
                                    style="min-height: 44px; font-size: 0.85rem;"
                                    on:click=toggle_mode
                                >
                                    <span>{move || text.toggle(register_mode.get(), users_exist())}</span>
                                </button>
                                <button
                                    type="submit"
                                    id="auth-submit-btn"
                                    class="btn btn-primary"
                                    style="min-height: 44px;"
                                    prop:disabled=move || busy.get()
                                >
                                    <span id="auth-submit-label">
                                        {move || {
                                            if busy.get() {
                                                lang.pick("Chargement...", "Loading...")
                                            } else {
                                                text.submit(register_mode.get(), users_exist())
                                            }
                                        }}
                                    </span>
                                </button>
                            </div>
                        </form>
                    </div>
                    <div
                        id="auth-logged-in-view"
                        style="text-align: center; padding: 0.75rem 0;"
                        style:display=move || if signed_in() { "block" } else { "none" }
                    >
                        <div style="font-size: 3rem; margin-bottom: 0.5rem;" aria-hidden="true">"👤"</div>
                        <h4 id="auth-display-username" style="font-size: 1.25rem; font-weight: 700; margin: 0 0 0.35rem 0; color: var(--md-sys-color-on-surface);">
                            {display_name}
                        </h4>
                        <div style="margin-bottom: 1.5rem;">
                            <span id="auth-display-role" class="chip active">{display_role}</span>
                        </div>
                        <p style="font-size: 0.875rem; color: var(--md-sys-color-on-surface-variant); margin-bottom: 1.5rem;">
                            {lang.pick(
                                "Vous êtes connecté. Vos identifiants peuvent être utilisés pour synchroniser votre liseuse via OPDS.",
                                "You are signed in. Your credentials can be used to sync your e-reader via OPDS.",
                            )}
                        </p>
                        <button
                            type="button"
                            class="btn btn-secondary"
                            on:click=sign_out
                            style="min-height: 44px; width: 100%; justify-content: center;"
                        >
                            <span>{lang.pick("Se déconnecter", "Sign out")}</span>
                        </button>
                    </div>
                </div>
            </div>
        </dialog>
    }
}

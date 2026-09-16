use crate::i18n::Language;
use leptos::prelude::*;

#[component]
pub fn AuthModal(#[prop(default = Language::Fr)] lang: Language) -> impl IntoView {
    let title = if lang == Language::Fr {
        "Espace Utilisateur"
    } else {
        "User Account"
    };
    let close_label = if lang == Language::Fr {
        "Fermer la boîte de dialogue"
    } else {
        "Close dialog"
    };
    let indicator = if lang == Language::Fr {
        "Connectez-vous pour gérer votre bibliothèque et synchroniser vos liseuses."
    } else {
        "Sign in to manage your library and sync your e-readers."
    };
    let username_label = if lang == Language::Fr {
        "Nom d'utilisateur :"
    } else {
        "Username:"
    };
    let password_label = if lang == Language::Fr {
        "Mot de passe :"
    } else {
        "Password:"
    };
    let create_account_label = if lang == Language::Fr {
        "Créer un compte"
    } else {
        "Create an account"
    };
    let signin_label = if lang == Language::Fr {
        "Se connecter"
    } else {
        "Sign in"
    };
    let logged_in_role = if lang == Language::Fr {
        "Membre"
    } else {
        "Member"
    };
    let logged_in_desc = if lang == Language::Fr {
        "Vous êtes connecté. Vos identifiants peuvent être utilisés pour synchroniser votre liseuse via OPDS."
    } else {
        "You are signed in. Your credentials can be used to sync your e-reader via OPDS."
    };
    let signout_label = if lang == Language::Fr {
        "Se déconnecter"
    } else {
        "Sign out"
    };

    view! {
        <dialog id="auth-modal-dialog" class="book-modal-dialog" onclick="if (event.target === this) this.close()">
            <div class="modal-card" style="max-width: 440px; margin: auto; border-radius: var(--md-sys-shape-corner-extra-large);">
                <div class="modal-header">
                    <h3 id="auth-modal-title" class="modal-title">{title}</h3>
                    <button
                        type="button"
                        class="btn-modal-close"
                        onclick="document.getElementById('auth-modal-dialog').close()"
                        aria-label={close_label}
                    >
                        <span aria-hidden="true">"✕"</span>
                    </button>
                </div>
                <div id="auth-modal-content" class="modal-body" style="flex-direction: column; padding: 1.5rem; gap: 1rem;">
                    <div id="auth-logged-out-view">
                        <div id="auth-mode-indicator" style="margin-bottom: 1rem; font-size: 0.9rem; color: var(--md-sys-color-on-surface-variant);">
                            {indicator}
                        </div>
                        <form id="auth-login-form" onsubmit="event.preventDefault(); window.handleAuthSubmit();">
                            <div style="margin-bottom: 1rem;">
                                <label for="auth-username-input" class="meta-label" style="display: block; margin-bottom: 0.35rem; font-weight: 600;">
                                    {username_label}
                                </label>
                                <input
                                    type="text"
                                    id="auth-username-input"
                                    class="sort-select"
                                    style="width: 100%; min-height: 44px; font-size: 1rem;"
                                    required=true
                                    minlength="3"
                                    maxlength="50"
                                    autocomplete="username"
                                    placeholder="Ex. lecteur_alpha"
                                />
                            </div>
                            <div style="margin-bottom: 1.25rem;">
                                <label for="auth-password-input" class="meta-label" style="display: block; margin-bottom: 0.35rem; font-weight: 600;">
                                    {password_label}
                                </label>
                                <input
                                    type="password"
                                    id="auth-password-input"
                                    class="sort-select"
                                    style="width: 100%; min-height: 44px; font-size: 1rem;"
                                    required=true
                                    minlength="6"
                                    autocomplete="current-password"
                                    placeholder="••••••••"
                                />
                            </div>
                            <div
                                id="auth-error-banner"
                                style="display: none; padding: 0.65rem 0.85rem; margin-bottom: 1rem; border-radius: var(--md-sys-shape-corner-small); background: rgba(239, 68, 68, 0.15); color: #fca5a5; font-size: 0.85rem; border: 1px solid rgba(239, 68, 68, 0.3);"
                            ></div>
                            <div style="display: flex; gap: 0.75rem; justify-content: flex-end; align-items: center; flex-wrap: wrap;">
                                <button
                                    type="button"
                                    id="auth-toggle-mode-btn"
                                    class="btn btn-ghost"
                                    style="min-height: 44px; font-size: 0.85rem;"
                                    onclick="window.toggleAuthMode()"
                                >
                                    <span>{create_account_label}</span>
                                </button>
                                <button
                                    type="submit"
                                    id="auth-submit-btn"
                                    class="btn btn-primary"
                                    style="min-height: 44px;"
                                >
                                    <span id="auth-submit-label">{signin_label}</span>
                                </button>
                            </div>
                        </form>
                    </div>
                    <div id="auth-logged-in-view" style="display: none; text-align: center; padding: 0.75rem 0;">
                        <div style="font-size: 3rem; margin-bottom: 0.5rem;" aria-hidden="true">"👤"</div>
                        <h4 id="auth-display-username" style="font-size: 1.25rem; font-weight: 700; margin: 0 0 0.35rem 0; color: var(--md-sys-color-on-surface);"></h4>
                        <div style="margin-bottom: 1.5rem;">
                            <span id="auth-display-role" class="chip active">{logged_in_role}</span>
                        </div>
                        <p style="font-size: 0.875rem; color: var(--md-sys-color-on-surface-variant); margin-bottom: 1.5rem;">
                            {logged_in_desc}
                        </p>
                        <button
                            type="button"
                            class="btn btn-secondary"
                            onclick="window.handleAuthLogout()"
                            style="min-height: 44px; width: 100%; justify-content: center;"
                        >
                            <span>{signout_label}</span>
                        </button>
                    </div>
                </div>
            </div>
        </dialog>
    }
}

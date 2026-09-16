use domain::{SmtpConfig, SmtpEncryption};
use leptos::prelude::*;

#[component]
pub fn SmtpPage(config: Option<SmtpConfig>, saved: bool) -> impl IntoView {
    let host_val = config.as_ref().map(|c| c.host.clone()).unwrap_or_else(|| "smtp.gmail.com".to_string());
    let port_val = config.as_ref().map(|c| c.port.to_string()).unwrap_or_else(|| "587".to_string());
    let username_val = config.as_ref().map(|c| c.username.clone()).unwrap_or_default();
    let password_val = config.as_ref().map(|c| c.password.clone()).unwrap_or_default();
    let encryption_val = config.as_ref().map(|c| c.encryption).unwrap_or(SmtpEncryption::StartTls);
    let sender_email_val = config.as_ref().map(|c| c.sender_email.clone()).unwrap_or_default();
    let sender_name_val = config.as_ref().and_then(|c| c.sender_name.clone()).unwrap_or_else(|| "Calibre Rust".to_string());

    let saved_banner = if saved {
        view! {
            <div class="alert-banner alert-success" role="status">
                <span aria-hidden="true">"✅ "</span>
                <span>"Configuration SMTP enregistrée avec succès !"</span>
            </div>
        }
        .into_any()
    } else {
        view! { <div style="display:none"></div> }.into_any()
    };

    let starttls_selected = encryption_val == SmtpEncryption::StartTls;
    let tls_selected = encryption_val == SmtpEncryption::Tls;
    let none_selected = encryption_val == SmtpEncryption::None;

    view! {
        <html lang="fr">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>"Configuration Email / SMTP • Paramètres"</title>
                <style>
                    {r#"
                    :root {
                        --md-sys-color-primary: #a8c7fa;
                        --md-sys-color-on-primary: #083063;
                        --md-sys-color-primary-container: #23477b;
                        --md-sys-color-on-primary-container: #d3e3fd;
                        --md-sys-color-surface: #111318;
                        --md-sys-color-surface-dim: #111318;
                        --md-sys-color-surface-bright: #37393e;
                        --md-sys-color-surface-container-lowest: #0c0e13;
                        --md-sys-color-surface-container-low: #191c20;
                        --md-sys-color-surface-container: #1d2024;
                        --md-sys-color-surface-container-high: #282a2f;
                        --md-sys-color-surface-container-highest: #33353a;
                        --md-sys-color-on-surface: #e2e2e9;
                        --md-sys-color-on-surface-variant: #c4c6d0;
                        --md-sys-color-outline: #8e9099;
                        --md-sys-color-outline-variant: #44474f;
                        --md-sys-color-secondary-container: #33435c;
                        --md-sys-color-on-secondary-container: #d2e4ff;

                        --bg-primary: var(--md-sys-color-surface);
                        --bg-surface: var(--md-sys-color-surface-container-low);
                        --bg-surface-elevated: var(--md-sys-color-surface-container-high);
                        --border-subtle: var(--md-sys-color-outline-variant);
                        --border-default: var(--md-sys-color-outline);
                        --border-focus: var(--md-sys-color-primary);
                        --text-primary: var(--md-sys-color-on-surface);
                        --text-secondary: var(--md-sys-color-on-surface-variant);
                        --text-muted: var(--md-sys-color-outline);
                        --accent: var(--md-sys-color-primary);
                        --accent-hover: #b8d3ff;
                        --accent-subtle: rgba(168, 199, 250, 0.14);
                        --accent-border: rgba(168, 199, 250, 0.32);
                        --danger: #f87171;
                        --success: #4ade80;
                        --warning: #facc15;

                        --radius-xs: 4px;
                        --radius-sm: 8px;
                        --radius-md: 12px;
                        --radius-lg: 16px;
                        --radius-xl: 28px;
                        --radius-full: 9999px;

                        --elevation-1: 0 1px 3px 1px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);
                        --elevation-2: 0 2px 6px 2px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);

                        --font: Roboto, Inter, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
                    }
                    * {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }
                    body {
                        background-color: var(--bg-primary);
                        color: var(--text-primary);
                        font-family: var(--font);
                        padding: 1.5rem;
                        line-height: 1.5;
                        min-height: 100vh;
                        display: flex;
                        flex-direction: column;
                    }
                    button:focus-visible,
                    input:focus-visible,
                    select:focus-visible,
                    a:focus-visible {
                        outline: 2px solid var(--md-sys-color-primary);
                        outline-offset: 2px;
                    }
                    .container {
                        max-width: 1000px;
                        margin: 0 auto;
                        width: 100%;
                        display: flex;
                        flex-direction: column;
                        gap: 1.5rem;
                    }
                    .header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        gap: 1rem;
                        padding-bottom: 1rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .brand-title {
                        font-size: 1.5rem;
                        font-weight: 800;
                        letter-spacing: -0.025em;
                    }
                    .btn {
                        min-height: 44px;
                        padding: 0.6rem 1.25rem;
                        border-radius: var(--radius-full);
                        font-size: 0.9rem;
                        font-weight: 600;
                        font-family: inherit;
                        cursor: pointer;
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        border: none;
                        text-decoration: none;
                        transition: background-color 0.2s, transform 0.1s, box-shadow 0.2s;
                    }
                    .btn:active {
                        transform: scale(0.98);
                    }
                    .btn-primary {
                        background-color: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                    }
                    .btn-primary:hover {
                        background-color: var(--accent-hover);
                        box-shadow: var(--elevation-1);
                    }
                    .btn-secondary {
                        background-color: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                    }
                    .btn-secondary:hover {
                        background-color: #3e506e;
                    }
                    .btn-ghost {
                        background: transparent;
                        color: var(--text-primary);
                        border: 1px solid var(--border-subtle);
                    }
                    .btn-ghost:hover {
                        background: var(--accent-subtle);
                        border-color: var(--accent-border);
                    }
                    .settings-nav-tabs {
                        display: flex;
                        gap: 0.5rem;
                        border-bottom: 2px solid var(--md-sys-color-outline-variant);
                        padding-bottom: 0.5rem;
                        overflow-x: auto;
                        -webkit-overflow-scrolling: touch;
                    }
                    .tab-item {
                        min-height: 44px;
                        padding: 0.6rem 1.25rem;
                        border-radius: var(--radius-sm);
                        font-size: 0.95rem;
                        font-weight: 600;
                        color: var(--md-sys-color-on-surface-variant);
                        text-decoration: none;
                        display: inline-flex;
                        align-items: center;
                        gap: 0.5rem;
                        transition: background-color 0.2s, color 0.2s;
                        white-space: nowrap;
                    }
                    .tab-item:hover {
                        background-color: var(--accent-subtle);
                        color: var(--text-primary);
                    }
                    .tab-item.active {
                        background-color: var(--md-sys-color-primary-container);
                        color: var(--md-sys-color-on-primary-container);
                    }
                    .alert-banner {
                        padding: 1rem 1.25rem;
                        border-radius: var(--radius-sm);
                        font-weight: 500;
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        font-size: 0.95rem;
                    }
                    .alert-success {
                        background: rgba(74, 222, 128, 0.15);
                        border: 1px solid rgba(74, 222, 128, 0.4);
                        color: #86efac;
                    }
                    .section-card {
                        background: var(--bg-surface);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-lg);
                        padding: 1.5rem;
                        box-shadow: var(--elevation-1);
                        display: flex;
                        flex-direction: column;
                        gap: 1.25rem;
                    }
                    .section-title {
                        font-size: 1.2rem;
                        font-weight: 700;
                        color: var(--text-primary);
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .guide-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
                        gap: 1rem;
                    }
                    .guide-card {
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-md);
                        padding: 1.25rem;
                        display: flex;
                        flex-direction: column;
                        gap: 0.75rem;
                    }
                    .guide-card-header {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .guide-badge {
                        display: inline-block;
                        padding: 0.2rem 0.6rem;
                        border-radius: var(--radius-full);
                        font-size: 0.75rem;
                        font-weight: 700;
                        text-transform: uppercase;
                    }
                    .badge-gmail {
                        background: rgba(239, 68, 68, 0.2);
                        color: #fca5a5;
                        border: 1px solid rgba(239, 68, 68, 0.4);
                    }
                    .badge-kindle {
                        background: rgba(245, 158, 11, 0.2);
                        color: #fcd34d;
                        border: 1px solid rgba(245, 158, 11, 0.4);
                    }
                    .badge-specs {
                        background: rgba(168, 199, 250, 0.2);
                        color: #a8c7fa;
                        border: 1px solid rgba(168, 199, 250, 0.4);
                    }
                    .guide-card h3 {
                        font-size: 1rem;
                        font-weight: 700;
                        color: var(--text-primary);
                    }
                    .guide-steps {
                        list-style-position: inside;
                        display: flex;
                        flex-direction: column;
                        gap: 0.45rem;
                        font-size: 0.875rem;
                        color: var(--text-secondary);
                        line-height: 1.45;
                    }
                    .guide-steps li strong {
                        color: var(--text-primary);
                    }
                    .guide-link {
                        color: var(--md-sys-color-primary);
                        text-decoration: underline;
                        text-underline-offset: 3px;
                        word-break: break-all;
                    }
                    .guide-link:hover {
                        color: var(--accent-hover);
                    }
                    .form-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
                        gap: 1rem;
                    }
                    .form-group {
                        display: flex;
                        flex-direction: column;
                        gap: 0.35rem;
                    }
                    .form-group.full-width {
                        grid-column: 1 / -1;
                    }
                    .form-group label {
                        font-size: 0.875rem;
                        font-weight: 600;
                        color: var(--text-primary);
                    }
                    .form-control {
                        width: 100%;
                        min-height: 44px;
                        padding: 0.75rem;
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-sm);
                        color: var(--text-primary);
                        font-size: 1rem;
                        font-family: inherit;
                        transition: border-color 0.2s, box-shadow 0.2s;
                    }
                    .form-control:focus {
                        border-color: var(--md-sys-color-primary);
                        outline: none;
                        box-shadow: 0 0 0 2px var(--accent-subtle);
                    }
                    .field-hint {
                        font-size: 0.8rem;
                        color: var(--text-muted);
                    }
                    .test-panel {
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-md);
                        padding: 1.25rem;
                        display: flex;
                        flex-direction: column;
                        gap: 1rem;
                    }
                    .test-row {
                        display: flex;
                        gap: 0.75rem;
                        align-items: center;
                        flex-wrap: wrap;
                    }
                    .test-input {
                        flex: 1;
                        min-width: 220px;
                    }
                    .test-status {
                        display: none;
                        padding: 0.75rem 1rem;
                        border-radius: var(--radius-sm);
                        font-size: 0.9rem;
                        font-weight: 500;
                        line-height: 1.4;
                    }
                    @media (max-width: 640px) {
                        body {
                            padding: 0.75rem;
                        }
                        .header {
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .btn-back {
                            width: 100%;
                        }
                        .form-grid {
                            grid-template-columns: 1fr;
                        }
                        .test-row {
                            flex-direction: column;
                            align-items: stretch;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ Paramètres"</h1>
                        <a href="/" class="btn btn-ghost btn-back">
                            <span aria-hidden="true">"← "</span>
                            <span>"Retour au Catalogue"</span>
                        </a>
                    </header>

                    <nav class="settings-nav-tabs" aria-label="Sections des paramètres">
                        <a href="/settings/devices" class="tab-item">
                            <span aria-hidden="true">"📱"</span>
                            <span>"Mes Liseuses"</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item active">
                            <span aria-hidden="true">"✉️"</span>
                            <span>"Configuration Email / SMTP"</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item">
                            <span aria-hidden="true">"🔌"</span>
                            <span>"Plugins"</span>
                        </a>
                    </nav>

                    {saved_banner}

                    <main style="display: flex; flex-direction: column; gap: 1.5rem;">
                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📖"</span>
                                "Guide d'Authentification Gmail & Amazon Kindle"
                            </h2>

                            <div class="guide-grid">
                                <div class="guide-card">
                                    <div class="guide-card-header">
                                        <span class="guide-badge badge-gmail">"Google / Gmail"</span>
                                        <h3>"Mot de passe d'application"</h3>
                                    </div>
                                    <p style="font-size: 0.85rem; color: var(--text-secondary);">
                                        "Depuis 2022, Google n'autorise plus le mot de passe standard pour les envois tiers. Vous devez créer un mot de passe d'application à 16 caractères."
                                    </p>
                                    <ol class="guide-steps">
                                        <li>"Activez la "<strong>"validation en 2 étapes"</strong>" sur votre compte Google."</li>
                                        <li>"Accédez à la page : "
                                            <a href="https://myaccount.google.com/apppasswords" target="_blank" rel="noopener noreferrer" class="guide-link">
                                                "myaccount.google.com/apppasswords"
                                            </a>
                                        </li>
                                        <li>"Nommez l'application (ex: "<em>"Calibre Rust"</em>") et cliquez sur "<strong>"Créer"</strong>"."</li>
                                        <li>"Copiez le mot de passe de "<strong>"16 lettres"</strong>" généré et collez-le dans le champ ci-dessous."</li>
                                    </ol>
                                </div>

                                <div class="guide-card">
                                    <div class="guide-card-header">
                                        <span class="guide-badge badge-kindle">"Amazon Kindle"</span>
                                        <h3>"Expéditeur Approuvé"</h3>
                                    </div>
                                    <p style="font-size: 0.85rem; color: var(--text-secondary);">
                                        "Amazon bloque silencieusement les e-mails non autorisés. Vous devez impérativement ajouter votre adresse Gmail à la liste blanche."
                                    </p>
                                    <ol class="guide-steps">
                                        <li>"Rendez-vous sur Amazon dans "<strong>"Gérer votre contenu et vos appareils"</strong>"."</li>
                                        <li>"Cliquez sur l'onglet "<strong>"Préférences"</strong>", puis déroulez "<strong>"Paramètres des documents personnels"</strong>"."</li>
                                        <li>"Sous "<em>"Liste des adresses e-mail approuvées"</em>", cliquez sur "<strong>"Ajouter une nouvelle adresse e-mail approuvée"</strong>"."</li>
                                        <li>"Ajoutez votre adresse e-mail expéditeur Gmail configurée ci-dessous."</li>
                                    </ol>
                                </div>

                                <div class="guide-card">
                                    <div class="guide-card-header">
                                        <span class="guide-badge badge-specs">"Spécifications"</span>
                                        <h3>"Paramètres Recommandés"</h3>
                                    </div>
                                    <p style="font-size: 0.85rem; color: var(--text-secondary);">
                                        "Configurations types pour une transmission optimale sans rejet :"
                                    </p>
                                    <ul class="guide-steps" style="list-style-type: disc;">
                                        <li>"Gmail : "<strong>"smtp.gmail.com"</strong>", Port "<strong>"587"</strong>" ("<strong>"STARTTLS"</strong>") ou 465 (TLS)."</li>
                                        <li>"Taille max pièce jointe : "<strong>"25 Mo"</strong>" (Gmail) / "<strong>"50 Mo"</strong>" (Amazon)."</li>
                                        <li>"Formats compatibles Kindle : "<strong>"EPUB"</strong>" et "<strong>"PDF"</strong>"."</li>
                                    </ul>
                                </div>
                            </div>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"⚙️"</span>
                                "Paramètres du Serveur SMTP"
                            </h2>

                            <form action="/settings/smtp" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="smtp_host">"Serveur SMTP (Hôte) *"</label>
                                        <input
                                            type="text"
                                            id="smtp_host"
                                            name="host"
                                            value={host_val}
                                            class="form-control"
                                            required
                                            placeholder="smtp.gmail.com"
                                        />
                                        <span class="field-hint">"ex: smtp.gmail.com"</span>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_port">"Port SMTP *"</label>
                                        <input
                                            type="number"
                                            id="smtp_port"
                                            name="port"
                                            value={port_val}
                                            class="form-control"
                                            required
                                            min="1"
                                            max="65535"
                                            placeholder="587"
                                        />
                                        <span class="field-hint">"587 pour STARTTLS, 465 pour TLS/SSL"</span>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_encryption">"Sécurité / Chiffrement *"</label>
                                        <select id="smtp_encryption" name="encryption" class="form-control">
                                            <option value="StartTls" selected=starttls_selected>"STARTTLS (Recommandé - Port 587)"</option>
                                            <option value="Tls" selected=tls_selected>"SSL / TLS (Port 465)"</option>
                                            <option value="None" selected=none_selected>"Aucun (Relais local non sécurisé)"</option>
                                        </select>
                                        <span class="field-hint">"Protocole de chiffrement TLS"</span>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_username">"Nom d'utilisateur / Identifiant *"</label>
                                        <input
                                            type="text"
                                            id="smtp_username"
                                            name="username"
                                            value={username_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                        <span class="field-hint">"Votre adresse Gmail complète"</span>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_password">"Mot de passe SMTP *"</label>
                                        <input
                                            type="password"
                                            id="smtp_password"
                                            name="password"
                                            value={password_val}
                                            class="form-control"
                                            required
                                            placeholder="•••• •••• •••• ••••"
                                            autocomplete="new-password"
                                        />
                                        <span class="field-hint">"Mot de passe d'application Google (16 caractères)"</span>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_sender_email">"Adresse e-mail expéditeur *"</label>
                                        <input
                                            type="email"
                                            id="smtp_sender_email"
                                            name="sender_email"
                                            value={sender_email_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                        <span class="field-hint">"Doit correspondre à l'adresse autorisée sur Amazon"</span>
                                    </div>

                                    <div class="form-group full-width">
                                        <label for="smtp_sender_name">"Nom d'affichage expéditeur (optionnel)"</label>
                                        <input
                                            type="text"
                                            id="smtp_sender_name"
                                            name="sender_name"
                                            value={sender_name_val}
                                            class="form-control"
                                            placeholder="Calibre Rust"
                                        />
                                        <span class="field-hint">"Nom visible par le destinataire de l'email"</span>
                                    </div>
                                </div>

                                <div style="margin-top: 1.5rem; display: flex; justify-content: flex-end;">
                                    <button type="submit" class="btn btn-primary" style="min-width: 220px;">
                                        <span aria-hidden="true">"💾 "</span>
                                        "Enregistrer la configuration"
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"🧪"</span>
                                "Tester la Connexion & l'Envoi SMTP"
                            </h2>

                            <div class="test-panel">
                                <p style="font-size: 0.9rem; color: var(--text-secondary);">
                                    "Envoyez un e-mail de test immédiat pour valider la communication réseau, l'authentification et le certificat TLS."
                                </p>

                                <div class="test-row">
                                    <div class="form-group test-input">
                                        <label for="test_recipient_input">"Adresse e-mail du destinataire"</label>
                                        <input
                                            type="email"
                                            id="test_recipient_input"
                                            class="form-control"
                                            placeholder="destinataire@example.com"
                                            value=""
                                        />
                                    </div>
                                    <div style="align-self: flex-end;">
                                        <button
                                            type="button"
                                            id="btn-run-smtp-test"
                                            class="btn btn-secondary"
                                            onclick="window.executeSmtpTest()"
                                        >
                                            <span aria-hidden="true">"📨 "</span>
                                            "Envoyer un e-mail de test"
                                        </button>
                                    </div>
                                </div>

                                <div id="smtp-test-result" class="test-status" role="alert"></div>
                            </div>
                        </section>
                    </main>
                </div>

                <script>
                    {r#"
                    window.executeSmtpTest = function() {
                        var btn = document.getElementById('btn-run-smtp-test');
                        var statusEl = document.getElementById('smtp-test-result');
                        var recipientInput = document.getElementById('test_recipient_input');
                        var senderEmailInput = document.getElementById('smtp_sender_email');

                        var recipient = recipientInput && recipientInput.value.trim() !== ''
                            ? recipientInput.value.trim()
                            : (senderEmailInput ? senderEmailInput.value.trim() : '');

                        if (!recipient) {
                            alert('Veuillez saisir une adresse e-mail destinataire pour le test.');
                            if (recipientInput) recipientInput.focus();
                            return;
                        }

                        var host = document.getElementById('smtp_host').value.trim();
                        var port = parseInt(document.getElementById('smtp_port').value.trim(), 10) || 587;
                        var encryption = document.getElementById('smtp_encryption').value;
                        var username = document.getElementById('smtp_username').value.trim();
                        var password = document.getElementById('smtp_password').value;
                        var senderEmail = senderEmailInput ? senderEmailInput.value.trim() : recipient;
                        var senderName = document.getElementById('smtp_sender_name').value.trim();

                        var payload = {
                            test_recipient: recipient,
                            override_config: {
                                host: host,
                                port: port,
                                encryption: encryption,
                                username: username,
                                password: password,
                                sender_email: senderEmail,
                                sender_name: senderName || null
                            }
                        };

                        if (btn) {
                            btn.disabled = true;
                            btn.innerHTML = '<span>⏳ Envoi du test en cours...</span>';
                        }
                        if (statusEl) {
                            statusEl.style.display = 'block';
                            statusEl.style.background = 'rgba(168, 199, 250, 0.15)';
                            statusEl.style.border = '1px solid rgba(168, 199, 250, 0.3)';
                            statusEl.style.color = '#a8c7fa';
                            statusEl.innerHTML = '⏳ Connexion au serveur SMTP et transmission du message...';
                        }

                        fetch('/api/settings/smtp/test', {
                            method: 'POST',
                            headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify(payload)
                        })
                        .then(function(res) {
                            return res.json().then(function(data) {
                                if (!res.ok) {
                                    throw new Error(data.error || 'Erreur lors du test SMTP');
                                }
                                return data;
                            });
                        })
                        .then(function(data) {
                            if (statusEl) {
                                statusEl.style.background = 'rgba(74, 222, 128, 0.15)';
                                statusEl.style.border = '1px solid rgba(74, 222, 128, 0.4)';
                                statusEl.style.color = '#86efac';
                                statusEl.innerHTML = '✅ <strong>Succès !</strong> ' + (data.message || 'La connexion SMTP et la livraison de test ont abouti avec succès.');
                            }
                        })
                        .catch(function(err) {
                            if (statusEl) {
                                statusEl.style.background = 'rgba(239, 68, 68, 0.15)';
                                statusEl.style.border = '1px solid rgba(239, 68, 68, 0.4)';
                                statusEl.style.color = '#fca5a5';
                                statusEl.innerHTML = '❌ <strong>Échec du test :</strong> ' + err.message;
                            }
                        })
                        .finally(function() {
                            if (btn) {
                                btn.disabled = false;
                                btn.innerHTML = '<span aria-hidden="true">📨 </span>Envoyer un e-mail de test';
                            }
                        });
                    };
                    "#}
                </script>
            </body>
        </html>
    }
}

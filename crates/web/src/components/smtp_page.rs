use crate::i18n::Language;
use domain::{SmtpConfig, SmtpEncryption};
use leptos::prelude::*;

#[component]
pub fn SmtpPage(
    config: Option<SmtpConfig>,
    saved: bool,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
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
                <span>{lang.smtp_saved_alert()}</span>
            </div>
        }
        .into_any()
    } else {
        view! { <div style="display:none"></div> }.into_any()
    };

    let starttls_selected = encryption_val == SmtpEncryption::StartTls;
    let tls_selected = encryption_val == SmtpEncryption::Tls;
    let none_selected = encryption_val == SmtpEncryption::None;

    let guide_summary_title = if lang == Language::Fr {
        "Guide d'Authentification Gmail & Amazon Kindle"
    } else {
        "Gmail & Amazon Kindle Setup Guide"
    };

    let guide_specs_title = if lang == Language::Fr { "Spécifications :" } else { "Specifications:" };
    let guide_specs_text = if lang == Language::Fr {
        "25 Mo (Gmail) / 50 Mo (Amazon) • Formats EPUB & PDF"
    } else {
        "25 MB (Gmail) / 50 MB (Amazon) • EPUB & PDF Formats"
    };

    let test_subtitle = if lang == Language::Fr {
        "Envoyez un e-mail de test immédiat pour valider la configuration."
    } else {
        "Send an immediate test email to validate your setup."
    };

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{format!("{} • {}", lang.tab_smtp(), lang.settings())}</title>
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
                        max-width: 900px;
                        margin: 0 auto;
                        width: 100%;
                        display: flex;
                        flex-direction: column;
                        gap: 1.25rem;
                    }
                    .header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        gap: 1rem;
                        padding-bottom: 0.75rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .brand-title {
                        font-size: 1.35rem;
                        font-weight: 800;
                        letter-spacing: -0.025em;
                    }
                    .header-actions {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .btn {
                        min-height: 44px;
                        padding: 0.55rem 1.15rem;
                        border-radius: var(--radius-full);
                        font-size: 0.875rem;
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
                        box-shadow: var(--elevation-1);
                    }
                    .btn-primary:hover {
                        background-color: var(--accent-hover);
                        box-shadow: var(--elevation-2);
                    }
                    .btn-secondary {
                        background-color: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                    }
                    .btn-secondary:hover {
                        background-color: var(--md-sys-color-primary-container);
                        color: var(--md-sys-color-on-primary-container);
                    }
                    .btn-ghost {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--text-primary);
                        border: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .btn-ghost:hover {
                        border-color: var(--md-sys-color-primary);
                        color: var(--md-sys-color-primary);
                    }
                    .settings-nav-tabs {
                        display: flex;
                        gap: 0.5rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        padding-bottom: 0.5rem;
                        overflow-x: auto;
                        -webkit-overflow-scrolling: touch;
                    }
                    .tab-item {
                        display: inline-flex;
                        align-items: center;
                        gap: 0.5rem;
                        padding: 0.5rem 1rem;
                        border-radius: var(--radius-full);
                        font-size: 0.875rem;
                        font-weight: 600;
                        text-decoration: none;
                        color: var(--text-secondary);
                        background: transparent;
                        border: 1px solid transparent;
                        transition: all 0.2s;
                        min-height: 44px;
                        white-space: nowrap;
                    }
                    .tab-item:hover {
                        background: var(--md-sys-color-surface-container);
                        color: var(--text-primary);
                    }
                    .tab-item.active {
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border-color: var(--accent-border);
                    }
                    .alert-banner {
                        padding: 0.75rem 1rem;
                        border-radius: var(--radius-md);
                        font-size: 0.875rem;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .alert-success {
                        background: rgba(74, 222, 128, 0.15);
                        border: 1px solid rgba(74, 222, 128, 0.4);
                        color: #86efac;
                    }
                    .guide-details {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-md);
                        padding: 0.5rem 1rem;
                        transition: all 0.2s;
                    }
                    .guide-details[open] {
                        background: var(--md-sys-color-surface-container);
                        padding-bottom: 0.85rem;
                        box-shadow: var(--elevation-1);
                    }
                    .guide-summary {
                        font-size: 0.875rem;
                        font-weight: 600;
                        cursor: pointer;
                        color: var(--md-sys-color-primary);
                        list-style: none;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                        user-select: none;
                        min-height: 40px;
                    }
                    .guide-summary::-webkit-details-marker {
                        display: none;
                    }
                    .guide-summary-arrow {
                        margin-left: auto;
                        font-size: 0.8rem;
                        transition: transform 0.2s;
                    }
                    .guide-details[open] .guide-summary-arrow {
                        transform: rotate(180deg);
                    }
                    .guide-content {
                        margin-top: 0.5rem;
                        padding-top: 0.5rem;
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                        display: grid;
                        grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
                        gap: 0.75rem;
                        font-size: 0.8rem;
                    }
                    .guide-col {
                        display: flex;
                        flex-direction: column;
                        gap: 0.25rem;
                    }
                    .guide-col strong {
                        color: var(--text-primary);
                    }
                    .guide-col p {
                        color: var(--text-secondary);
                    }
                    .guide-link {
                        color: var(--accent);
                        text-decoration: underline;
                        font-size: 0.8rem;
                    }
                    .section-card {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-lg);
                        padding: 1.5rem;
                        box-shadow: var(--elevation-1);
                    }
                    .section-title {
                        font-size: 1.15rem;
                        font-weight: 700;
                        margin-bottom: 1rem;
                        color: var(--text-primary);
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .form-grid {
                        display: grid;
                        grid-template-columns: repeat(2, 1fr);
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
                        font-size: 0.85rem;
                        font-weight: 600;
                        color: var(--text-primary);
                    }
                    .form-control {
                        width: 100%;
                        padding: 0.65rem 0.85rem;
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-sm);
                        color: var(--text-primary);
                        font-size: 1rem;
                        font-family: inherit;
                        min-height: 44px;
                        transition: border-color 0.2s, box-shadow 0.2s;
                    }
                    .form-control:focus {
                        border-color: var(--md-sys-color-primary);
                        outline: none;
                        box-shadow: 0 0 0 2px var(--accent-subtle);
                    }
                    .test-panel {
                        display: flex;
                        flex-direction: column;
                        gap: 0.85rem;
                    }
                    .test-row {
                        display: flex;
                        gap: 0.75rem;
                        align-items: flex-end;
                        flex-wrap: wrap;
                    }
                    .test-input {
                        flex: 1;
                        min-width: 240px;
                    }
                    .test-status {
                        display: none;
                        padding: 0.75rem 1rem;
                        border-radius: var(--radius-sm);
                        font-size: 0.85rem;
                    }
                    @media (max-width: 640px) {
                        body {
                            padding: 0.75rem;
                        }
                        .header {
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .header-actions {
                            justify-content: space-between;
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
                        <h1 class="brand-title">"⚙️ " {lang.settings()}</h1>
                        <div class="header-actions">
                            <a
                                href={format!("/set-language?lang={}&return_to=/settings/smtp", lang.toggle().as_str())}
                                class="btn btn-ghost"
                                title={if lang == Language::Fr { "Switch to English" } else { "Passer en Français" }}
                            >
                                <span aria-hidden="true">"🌐 "</span>
                                <span>{lang.toggle_label()}</span>
                            </a>
                            <a href="/" class="btn btn-ghost">
                                <span aria-hidden="true">"← "</span>
                                <span>{lang.reader_back()}</span>
                            </a>
                        </div>
                    </header>

                    <nav class="settings-nav-tabs" aria-label={lang.settings()}>
                        <a href="/settings/devices" class="tab-item">
                            <span aria-hidden="true">"📱 "</span>
                            <span>{lang.tab_devices()}</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item active">
                            <span aria-hidden="true">"✉️ "</span>
                            <span>{lang.tab_smtp()}</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item">
                            <span aria-hidden="true">"🔌 "</span>
                            <span>{lang.tab_plugins()}</span>
                        </a>
                        <a href="/settings/import" class="tab-item">
                            <span aria-hidden="true">"📚 "</span>
                            <span>{lang.tab_import()}</span>
                        </a>
                    </nav>

                    {saved_banner}

                    <details class="guide-details">
                        <summary class="guide-summary">
                            <span aria-hidden="true">"ℹ️ "</span>
                            <span>{guide_summary_title}</span>
                            <span class="guide-summary-arrow" aria-hidden="true">"▾"</span>
                        </summary>
                        <div class="guide-content">
                            <div class="guide-col">
                                <strong>"Google / Gmail :"</strong>
                                <p>{lang.smtp_gmail_tip()}</p>
                                <a href="https://myaccount.google.com/apppasswords" target="_blank" rel="noopener noreferrer" class="guide-link">
                                    "myaccount.google.com/apppasswords ↗"
                                </a>
                            </div>
                            <div class="guide-col">
                                <strong>"Amazon Kindle :"</strong>
                                <p>{lang.smtp_amazon_tip()}</p>
                            </div>
                            <div class="guide-col">
                                <strong>{guide_specs_title}</strong>
                                <p>{guide_specs_text}</p>
                            </div>
                        </div>
                    </details>

                    <main style="display: flex; flex-direction: column; gap: 1.25rem;">
                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"⚙️ "</span>
                                {lang.smtp_title()}
                            </h2>

                            <form action="/settings/smtp" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="smtp_host">{lang.smtp_host()}</label>
                                        <input
                                            type="text"
                                            id="smtp_host"
                                            name="host"
                                            value={host_val}
                                            class="form-control"
                                            required
                                            placeholder="smtp.gmail.com"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_port">{lang.smtp_port()}</label>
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
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_encryption">{lang.smtp_encryption()}</label>
                                        <select id="smtp_encryption" name="encryption" class="form-control">
                                            <option value="StartTls" selected=starttls_selected>"STARTTLS (Port 587)"</option>
                                            <option value="Tls" selected=tls_selected>"SSL / TLS (Port 465)"</option>
                                            <option value="None" selected=none_selected>"None"</option>
                                        </select>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_username">{lang.smtp_username()}</label>
                                        <input
                                            type="text"
                                            id="smtp_username"
                                            name="username"
                                            value={username_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_password">{lang.smtp_password()}</label>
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
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_sender_email">{lang.smtp_sender_email()}</label>
                                        <input
                                            type="email"
                                            id="smtp_sender_email"
                                            name="sender_email"
                                            value={sender_email_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                    </div>

                                    <div class="form-group full-width">
                                        <label for="smtp_sender_name">{lang.smtp_sender_name()}</label>
                                        <input
                                            type="text"
                                            id="smtp_sender_name"
                                            name="sender_name"
                                            value={sender_name_val}
                                            class="form-control"
                                            placeholder="Calibre Rust"
                                        />
                                    </div>
                                </div>

                                <div style="margin-top: 1.25rem; display: flex; justify-content: flex-end;">
                                    <button type="submit" class="btn btn-primary" style="min-width: 200px;">
                                        <span aria-hidden="true">"💾 "</span>
                                        {lang.smtp_save_btn()}
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"🧪 "</span>
                                {lang.smtp_test_title()}
                            </h2>

                            <div class="test-panel">
                                <p style="font-size: 0.85rem; color: var(--text-secondary);">
                                    {test_subtitle}
                                </p>

                                <div class="test-row">
                                    <div class="form-group test-input">
                                        <label for="test_recipient_input">{lang.smtp_test_recipient()}</label>
                                        <input
                                            type="email"
                                            id="test_recipient_input"
                                            class="form-control"
                                            placeholder="destinataire@example.com"
                                            value=""
                                        />
                                    </div>
                                    <div>
                                        <button
                                            type="button"
                                            id="btn-run-smtp-test"
                                            class="btn btn-secondary"
                                            onclick="window.executeSmtpTest()"
                                        >
                                            <span aria-hidden="true">"📨 "</span>
                                            {lang.smtp_test_btn()}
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
                            btn.innerHTML = '<span>⏳ Envoi en cours...</span>';
                        }
                        if (statusEl) {
                            statusEl.style.display = 'block';
                            statusEl.style.background = 'rgba(168, 199, 250, 0.15)';
                            statusEl.style.border = '1px solid rgba(168, 199, 250, 0.3)';
                            statusEl.style.color = '#a8c7fa';
                            statusEl.innerHTML = '⏳ Connexion SMTP en cours...';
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
                                statusEl.innerHTML = '✅ <strong>Succès !</strong> ' + (data.message || 'Connexion SMTP réussie.');
                            }
                        })
                        .catch(function(err) {
                            if (statusEl) {
                                statusEl.style.background = 'rgba(239, 68, 68, 0.15)';
                                statusEl.style.border = '1px solid rgba(239, 68, 68, 0.4)';
                                statusEl.style.color = '#fca5a5';
                                statusEl.innerHTML = '❌ <strong>Échec :</strong> ' + err.message;
                            }
                        })
                        .finally(function() {
                            if (btn) {
                                btn.disabled = false;
                                btn.innerHTML = '<span aria-hidden="true">📨 </span>Tester';
                            }
                        });
                    };
                    "#}
                </script>
            </body>
        </html>
    }
}

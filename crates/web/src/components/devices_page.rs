use crate::i18n::Language;
use domain::{Device, DeviceKind};
use leptos::prelude::*;

#[component]
pub fn DevicesPage(
    devices: Vec<Device>,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    let device_count = devices.len();

    let empty_title = if lang == Language::Fr {
        "Aucune liseuse enregistrée"
    } else {
        "No e-readers registered"
    };

    let empty_desc = if lang == Language::Fr {
        "Ajoutez un appareil ci-dessous pour lui expédier vos livres en un clic."
    } else {
        "Add a device below to send books with a single click."
    };

    let section_list_title = if lang == Language::Fr {
        "Liseuses Configurées"
    } else {
        "Configured E-Readers"
    };

    let section_add_title = if lang == Language::Fr {
        "Ajouter une Liseuse"
    } else {
        "Add an E-Reader"
    };

    let added_prefix = if lang == Language::Fr { "Ajoutée le " } else { "Added on " };
    let delete_confirm = if lang == Language::Fr {
        "Voulez-vous vraiment supprimer cette liseuse ?"
    } else {
        "Do you really want to delete this e-reader?"
    };

    let devices_list_view = if devices.is_empty() {
        view! {
            <div class="empty-state-card">
                <span class="empty-state-icon" aria-hidden="true">"📱"</span>
                <h3>{empty_title}</h3>
                <p>{empty_desc}</p>
            </div>
        }
        .into_any()
    } else {
        let items = devices
            .into_iter()
            .map(|device| {
                let id = device.id.to_string();
                let delete_url = format!("/api/devices/{id}/delete");
                let kind_badge_class = match device.kind {
                    DeviceKind::Kindle => "badge-kindle",
                    DeviceKind::Kobo => "badge-kobo",
                    DeviceKind::Generic => "badge-generic",
                };
                let kind_label = device.kind.to_string();
                let formatted_date = device.created_at.format("%d/%m/%Y").to_string();

                view! {
                    <div class="device-card" data-device-id={id.clone()}>
                        <div class="device-card-header">
                            <div class="device-title-row">
                                <h3 class="device-name">{device.name}</h3>
                                <span class={format!("device-kind-badge {kind_badge_class}")}>{kind_label}</span>
                            </div>
                            <span class="device-email">{device.email.to_string()}</span>
                            <span class="device-date">{format!("{added_prefix}{formatted_date}")}</span>
                        </div>
                        <div class="device-actions">
                            <form action={delete_url} method="post" onsubmit={format!("return confirm('{delete_confirm}');")}>
                                <button type="submit" class="btn btn-danger btn-sm" aria-label={lang.delete()}>
                                    <span aria-hidden="true">"🗑️ "</span>
                                    {lang.delete()}
                                </button>
                            </form>
                        </div>
                    </div>
                }
            })
            .collect::<Vec<_>>();

        view! {
            <div class="devices-grid">
                {items}
            </div>
        }
        .into_any()
    };

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>"Gestion des Liseuses • Paramètres"</title>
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
                        transition: all 0.2s;
                    }
                    .btn-primary {
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                        box-shadow: var(--elevation-1);
                    }
                    .btn-primary:hover {
                        background: var(--accent-hover);
                        box-shadow: var(--elevation-2);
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
                    .btn-danger {
                        background: rgba(248, 113, 113, 0.12);
                        color: var(--danger);
                        border: 1px solid rgba(248, 113, 113, 0.3);
                    }
                    .btn-danger:hover {
                        background: var(--danger);
                        color: #111318;
                    }
                    .btn-sm {
                        min-height: 44px;
                        padding: 0.4rem 0.9rem;
                        font-size: 0.825rem;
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
                        grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
                        gap: 1rem;
                        margin-bottom: 1rem;
                    }
                    .form-group {
                        display: flex;
                        flex-direction: column;
                        gap: 0.35rem;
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
                    .empty-state-card {
                        text-align: center;
                        padding: 2rem 1.5rem;
                        background: var(--md-sys-color-surface-container);
                        border-radius: var(--radius-md);
                        border: 1px dashed var(--md-sys-color-outline-variant);
                    }
                    .empty-state-icon {
                        font-size: 2.5rem;
                        display: block;
                        margin-bottom: 0.5rem;
                    }
                    .empty-state-card h3 {
                        font-size: 1.05rem;
                        margin-bottom: 0.25rem;
                        color: var(--text-primary);
                    }
                    .empty-state-card p {
                        font-size: 0.85rem;
                        color: var(--text-secondary);
                    }
                    .devices-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
                        gap: 1rem;
                    }
                    .device-card {
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-md);
                        padding: 1rem 1.25rem;
                        display: flex;
                        flex-direction: column;
                        justify-content: space-between;
                        gap: 0.85rem;
                    }
                    .device-title-row {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        gap: 0.5rem;
                        margin-bottom: 0.25rem;
                    }
                    .device-name {
                        font-size: 1rem;
                        font-weight: 700;
                        color: var(--text-primary);
                    }
                    .device-kind-badge {
                        font-size: 0.725rem;
                        font-weight: 700;
                        padding: 0.2rem 0.5rem;
                        border-radius: var(--radius-full);
                    }
                    .badge-kindle {
                        background: rgba(245, 158, 11, 0.2);
                        color: #fbbf24;
                        border: 1px solid rgba(245, 158, 11, 0.4);
                    }
                    .badge-kobo {
                        background: rgba(59, 130, 246, 0.2);
                        color: #93c5fd;
                        border: 1px solid rgba(59, 130, 246, 0.4);
                    }
                    .badge-generic {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--text-secondary);
                        border: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .device-email {
                        display: block;
                        font-size: 0.85rem;
                        color: var(--md-sys-color-primary);
                        font-family: monospace;
                        word-break: break-all;
                    }
                    .device-date {
                        display: block;
                        font-size: 0.75rem;
                        color: var(--text-muted);
                        margin-top: 0.25rem;
                    }
                    .device-actions {
                        display: flex;
                        justify-content: flex-end;
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                        padding-top: 0.5rem;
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
                        padding-bottom: 0.75rem;
                    }
                    .guide-summary {
                        font-size: 0.85rem;
                        font-weight: 600;
                        cursor: pointer;
                        color: var(--md-sys-color-primary);
                        list-style: none;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                        user-select: none;
                        min-height: 38px;
                    }
                    .guide-summary::-webkit-details-marker {
                        display: none;
                    }
                    .guide-summary-arrow {
                        margin-left: auto;
                        font-size: 0.75rem;
                        transition: transform 0.2s;
                    }
                    .guide-details[open] .guide-summary-arrow {
                        transform: rotate(180deg);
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
                                href={format!("/set-language?lang={}&return_to=/settings/devices", lang.toggle().as_str())}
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
                        <a href="/settings/devices" class="tab-item active">
                            <span aria-hidden="true">"📱 "</span>
                            <span>{format!("{} ({device_count})", lang.tab_devices())}</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item">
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

                    <main style="display: flex; flex-direction: column; gap: 1.25rem;">
                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📱 "</span>
                                {section_list_title}
                            </h2>
                            {devices_list_view}
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"＋ "</span>
                                {section_add_title}
                            </h2>

                            <form action="/api/devices/form" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="dev-name">{lang.device_name()}</label>
                                        <input
                                            type="text"
                                            id="dev-name"
                                            name="name"
                                            required
                                            placeholder="Ex: Kindle Paperwhite"
                                            class="form-control"
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label for="dev-email">{lang.device_email()}</label>
                                        <input
                                            type="email"
                                            id="dev-email"
                                            name="email"
                                            required
                                            placeholder="nom@kindle.com"
                                            class="form-control"
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label for="dev-kind">{lang.device_type()}</label>
                                        <select id="dev-kind" name="kind" class="form-control">
                                            <option value="kindle" selected>"Amazon Kindle (@kindle.com)"</option>
                                            <option value="kobo">"Kobo / Tolino"</option>
                                            <option value="generic">"Other"</option>
                                        </select>
                                    </div>
                                </div>

                                <button type="submit" class="btn btn-primary">
                                    <span aria-hidden="true">"✓ "</span>
                                    {lang.add_device_btn()}
                                </button>
                            </form>

                            <details class="guide-details" style="margin-top: 1rem;">
                                <summary class="guide-summary">
                                    <span aria-hidden="true">"💡 "</span>
                                    <span>{if lang == Language::Fr { "Astuce pour Amazon Kindle" } else { "Amazon Kindle Tip" }}</span>
                                    <span class="guide-summary-arrow" aria-hidden="true">"▾"</span>
                                </summary>
                                <p style="font-size: 0.8rem; color: var(--text-secondary); margin-top: 0.5rem;">
                                    {if lang == Language::Fr {
                                        "Autorisez votre adresse email expéditeur dans vos paramètres Amazon (Documents personnels)."
                                    } else {
                                        "Approve your sender email address in your Amazon Personal Document Settings."
                                    }}
                                </p>
                            </details>
                        </section>
                    </main>
                </div>
            </body>
        </html>
    }
}

use crate::assets::{APP_CSS_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use domain::{Device, DeviceKind};
use islands::DeleteButton;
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
                            <form action={delete_url} method="post">
                                <DeleteButton
                                    message=delete_confirm.to_string()
                                    label=lang.delete().to_string()
                                    class="btn btn-danger btn-sm".to_string()
                                    aria_label=Some(lang.delete().to_string())
                                />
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
                <title>{format!("{} • {}", lang.devices_page_title(), lang.settings())}</title>
                <script src=THEME_INIT_PATH></script>
                <script type="module" src=ISLANDS_BOOT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <style>
                    {r#"
                    .btn-danger {
                        background: rgba(248, 113, 113, 0.12);
                        color: var(--danger);
                        border: 1px solid rgba(248, 113, 113, 0.3);
                    }
                    .btn-danger:hover {
                        background: var(--danger);
                        color: #111318;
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

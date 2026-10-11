use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use domain::{Device, DeviceKind};
use islands::DeleteButton;
use crate::components::form_notice::ErrorNotice;
use crate::components::language_switch::language_switch_href;
use leptos::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceDraft {
    pub name: String,
    pub email: String,
    pub kind: String,
}

#[component]
pub fn DevicesPage(
    devices: Vec<Device>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/settings/devices".to_string())] return_to: String,
    #[prop(default = None)] error: Option<String>,
    #[prop(default = DeviceDraft::default())] draft: DeviceDraft,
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
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
            </head>
            <body>
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ " {lang.settings()}</h1>
                        <div class="header-actions">
                            <a
                                href={language_switch_href(lang, &return_to)}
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

                    <main class="page-main">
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

                            {error.map(|message| view! { <ErrorNotice message=message /> })}
                            <form action="/api/devices/form" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="dev-name">{lang.device_name()}</label>
                                        <input
                                            type="text"
                                            id="dev-name"
                                            name="name"
                                            value=draft.name.clone()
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
                                            value=draft.email.clone()
                                            required
                                            placeholder="nom@kindle.com"
                                            class="form-control"
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label for="dev-kind">{lang.device_type()}</label>
                                        <select id="dev-kind" name="kind" class="form-control">
                                            <option value="kindle" selected=draft.kind.is_empty() || draft.kind == "kindle">"Amazon Kindle (@kindle.com)"</option>
                                            <option value="kobo" selected=draft.kind == "kobo">"Kobo / Tolino"</option>
                                            <option value="generic" selected=draft.kind == "generic">"Other"</option>
                                        </select>
                                    </div>
                                </div>

                                <button type="submit" class="btn btn-primary">
                                    <span aria-hidden="true">"✓ "</span>
                                    {lang.add_device_btn()}
                                </button>
                            </form>

                            <details class="guide-details guide-details-spaced">
                                <summary class="guide-summary">
                                    <span aria-hidden="true">"💡 "</span>
                                    <span>{if lang == Language::Fr { "Astuce pour Amazon Kindle" } else { "Amazon Kindle Tip" }}</span>
                                    <span class="guide-summary-arrow" aria-hidden="true">"▾"</span>
                                </summary>
                                <p class="guide-note">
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

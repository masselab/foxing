use domain::{Device, DeviceKind};
use leptos::prelude::*;

#[component]
pub fn DevicesPage(devices: Vec<Device>) -> impl IntoView {
    let device_count = devices.len();

    let devices_list_view = if devices.is_empty() {
        view! {
            <div class="empty-state-card">
                <span class="empty-state-icon" aria-hidden="true">"📱"</span>
                <h3>"Aucune liseuse enregistrée"</h3>
                <p>"Ajoutez votre liseuse Amazon Kindle ou Kobo ci-dessous pour pouvoir lui expédier vos livres directement en 1 clic."</p>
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
                            <span class="device-email">{device.email}</span>
                            <span class="device-date">{format!("Ajoutée le {formatted_date}")}</span>
                        </div>
                        <div class="device-actions">
                            <form action={delete_url} method="post" onsubmit="return confirm('Voulez-vous vraiment supprimer cette liseuse ?');">
                                <button type="submit" class="btn btn-danger btn-sm" aria-label="Supprimer cette liseuse">
                                    <span aria-hidden="true">"🗑️ "</span>
                                    "Supprimer"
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
        <html lang="fr">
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
                        --danger-hover: #ef4444;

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
                        font-family: var(--font);
                        background-color: var(--md-sys-color-surface);
                        color: var(--md-sys-color-on-surface);
                        line-height: 1.5;
                        padding: 1.5rem;
                        -webkit-font-smoothing: antialiased;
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
                    }
                    .header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        margin-bottom: 1.5rem;
                        padding-bottom: 1.25rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        flex-wrap: wrap;
                        gap: 1rem;
                    }
                    .brand-title {
                        font-size: 1.45rem;
                        font-weight: 800;
                        color: var(--md-sys-color-on-surface);
                        letter-spacing: -0.025em;
                    }
                    .settings-nav-tabs {
                        display: flex;
                        gap: 0.5rem;
                        margin-bottom: 1.75rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        padding-bottom: 0.5rem;
                    }
                    .tab-item {
                        display: inline-flex;
                        align-items: center;
                        gap: 0.5rem;
                        padding: 0.65rem 1.25rem;
                        font-size: 0.95rem;
                        font-weight: 600;
                        color: var(--md-sys-color-on-surface-variant);
                        text-decoration: none;
                        border-radius: var(--radius-full);
                        min-height: 44px;
                        transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
                    }
                    .tab-item:hover {
                        color: var(--md-sys-color-on-surface);
                        background: var(--md-sys-color-surface-container-high);
                    }
                    .tab-item.active {
                        color: var(--md-sys-color-on-primary);
                        background: var(--md-sys-color-primary);
                    }
                    .btn {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        font-family: inherit;
                        font-size: 0.875rem;
                        font-weight: 600;
                        line-height: 1;
                        border-radius: var(--radius-full);
                        min-height: 44px;
                        padding: 0.625rem 1.35rem;
                        cursor: pointer;
                        text-decoration: none;
                        border: 1px solid transparent;
                        transition: all 0.2s cubic-bezier(0.2, 0, 0, 1);
                        white-space: nowrap;
                    }
                    .btn-primary {
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                        border-color: var(--md-sys-color-primary);
                        box-shadow: var(--elevation-1);
                    }
                    .btn-primary:hover {
                        background: var(--accent-hover);
                        border-color: var(--accent-hover);
                        box-shadow: var(--elevation-2);
                    }
                    .btn-ghost {
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface);
                        border-color: var(--md-sys-color-outline-variant);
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
                        min-height: 38px;
                        padding: 0.4rem 0.9rem;
                        font-size: 0.8rem;
                    }
                    .section-card {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-lg);
                        padding: 1.75rem;
                        margin-bottom: 2rem;
                        box-shadow: var(--elevation-1);
                    }
                    .section-title {
                        font-size: 1.25rem;
                        font-weight: 700;
                        margin-bottom: 0.5rem;
                        color: var(--md-sys-color-on-surface);
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }
                    .section-desc {
                        font-size: 0.9rem;
                        color: var(--md-sys-color-on-surface-variant);
                        margin-bottom: 1.5rem;
                        max-width: 70ch;
                    }
                    .form-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
                        gap: 1rem;
                        margin-bottom: 1.25rem;
                    }
                    .form-group {
                        display: flex;
                        flex-direction: column;
                        gap: 0.35rem;
                    }
                    .form-group label {
                        font-size: 0.875rem;
                        font-weight: 600;
                        color: var(--md-sys-color-on-surface);
                    }
                    .form-control {
                        width: 100%;
                        padding: 0.75rem;
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-sm);
                        color: var(--md-sys-color-on-surface);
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
                        color: var(--md-sys-color-outline);
                    }
                    .empty-state-card {
                        text-align: center;
                        padding: 2.5rem 1.5rem;
                        background: var(--md-sys-color-surface-container);
                        border-radius: var(--radius-md);
                        border: 1px dashed var(--md-sys-color-outline-variant);
                    }
                    .empty-state-icon {
                        font-size: 2.5rem;
                        display: block;
                        margin-bottom: 0.75rem;
                    }
                    .empty-state-card h3 {
                        font-size: 1.1rem;
                        margin-bottom: 0.35rem;
                        color: var(--md-sys-color-on-surface);
                    }
                    .empty-state-card p {
                        font-size: 0.875rem;
                        color: var(--md-sys-color-on-surface-variant);
                        max-width: 55ch;
                        margin: 0 auto;
                    }
                    .devices-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
                        gap: 1rem;
                    }
                    .device-card {
                        background: var(--md-sys-color-surface-container);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-md);
                        padding: 1.25rem;
                        display: flex;
                        flex-direction: column;
                        justify-content: space-between;
                        gap: 1rem;
                    }
                    .device-title-row {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        gap: 0.5rem;
                        margin-bottom: 0.35rem;
                    }
                    .device-name {
                        font-size: 1.05rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                    }
                    .device-kind-badge {
                        font-size: 0.75rem;
                        font-weight: 700;
                        padding: 0.2rem 0.55rem;
                        border-radius: var(--radius-full);
                        letter-spacing: 0.03em;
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
                        color: var(--md-sys-color-on-surface-variant);
                        border: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .device-email {
                        display: block;
                        font-size: 0.9rem;
                        color: var(--md-sys-color-primary);
                        font-family: monospace;
                        word-break: break-all;
                    }
                    .device-date {
                        display: block;
                        font-size: 0.75rem;
                        color: var(--md-sys-color-outline);
                        margin-top: 0.25rem;
                    }
                    .device-actions {
                        display: flex;
                        justify-content: flex-end;
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                        padding-top: 0.75rem;
                    }
                    .info-box {
                        background: var(--md-sys-color-surface-container);
                        border-left: 4px solid var(--md-sys-color-primary);
                        border-radius: var(--radius-sm);
                        padding: 1rem 1.25rem;
                        margin-top: 1rem;
                    }
                    .info-box h4 {
                        font-size: 0.9rem;
                        font-weight: 700;
                        margin-bottom: 0.35rem;
                        color: var(--md-sys-color-primary);
                    }
                    .info-box p {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-on-surface-variant);
                        line-height: 1.45;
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
                        <a href="/settings/devices" class="tab-item active">
                            <span aria-hidden="true">"📱"</span>
                            <span>{format!("Mes Liseuses ({device_count})")}</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item">
                            <span aria-hidden="true">"✉️"</span>
                            <span>"Configuration Email / SMTP"</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item">
                            <span aria-hidden="true">"🔌"</span>
                            <span>"Plugins"</span>
                        </a>
                    </nav>

                    <main>
                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📱"</span>
                                "Liseuses Configurées"
                            </h2>
                            <p class="section-desc">
                                "Vos liseuses apparaissent dans la fenêtre d'envoi d'ebook. Vous pouvez en sélectionner une directement pour lui faire parvenir vos livres sans fil."
                            </p>
                            {devices_list_view}
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"＋"</span>
                                "Ajouter une Liseuse"
                            </h2>
                            <p class="section-desc">
                                "Renseignez le nom et l'adresse de réception pour ajouter un appareil à votre liste."
                            </p>

                            <form action="/api/devices/form" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="dev-name">"Nom de l'appareil"</label>
                                        <input
                                            type="text"
                                            id="dev-name"
                                            name="name"
                                            required
                                            placeholder="Ex: Mon Kindle Paperwhite"
                                            class="form-control"
                                        />
                                        <span class="field-hint">"Nom repère pour l'identification"</span>
                                    </div>
                                    <div class="form-group">
                                        <label for="dev-email">"Adresse e-mail de réception"</label>
                                        <input
                                            type="email"
                                            id="dev-email"
                                            name="email"
                                            required
                                            placeholder="Ex: votre_compte@kindle.com"
                                            class="form-control"
                                        />
                                        <span class="field-hint">"Adresse Send-to-Kindle ou adresse de la liseuse"</span>
                                    </div>
                                    <div class="form-group">
                                        <label for="dev-kind">"Type d'appareil"</label>
                                        <select id="dev-kind" name="kind" class="form-control">
                                            <option value="kindle" selected>"Amazon Kindle (@kindle.com)"</option>
                                            <option value="kobo">"Kobo / Tolino"</option>
                                            <option value="generic">"Autre liseuse (Email)"</option>
                                        </select>
                                        <span class="field-hint">"Format adapté et icône personnalisée"</span>
                                    </div>
                                </div>

                                <button type="submit" class="btn btn-primary">
                                    <span aria-hidden="true">"✓ "</span>
                                    "Ajouter cette liseuse"
                                </button>
                            </form>

                            <div class="info-box">
                                <h4>"💡 Astuce pour Amazon Kindle :"</h4>
                                <p>
                                    "Pour que les livres envoyés soient acceptés par Amazon, assurez-vous d'avoir autorisé l'adresse email émettrice dans votre compte Amazon sous : "
                                    <em>"Gérer votre contenu et vos appareils &gt; Préférences &gt; Paramètres des documents personnels &gt; Liste des adresses e-mail approuvées"</em>.
                                </p>
                            </div>
                        </section>
                    </main>
                </div>
            </body>
        </html>
    }
}

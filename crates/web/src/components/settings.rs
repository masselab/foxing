use application::use_cases::PluginSummary;
use domain::PluginConfigFieldType;
use leptos::prelude::*;

#[component]
pub fn SettingsPage(plugins: Vec<PluginSummary>) -> impl IntoView {
    let plugin_cards = plugins
        .into_iter()
        .map(|plugin| {
            let id = plugin.metadata.id.clone();
            let action_url = format!("/api/plugins/{id}/config");
            let enabled = plugin.enabled;
            let fields = plugin.schema.fields;

            let rendered_fields = fields
                .into_iter()
                .map(|field| {
                    let field_name = field.name.clone();
                    let field_label = field.label.clone();
                    let field_desc = field.description.clone();

                    let input_element = match field.field_type {
                        PluginConfigFieldType::Boolean => {
                            let default_checked = field
                                .default_value
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            view! {
                                <div class="checkbox-wrapper">
                                    <input
                                        type="checkbox"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        checked=default_checked
                                    />
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::Secret => {
                            view! {
                                <div class="form-group">
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                    <input
                                        type="password"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control"
                                        placeholder="••••••••••••••••"
                                        autocomplete="off"
                                    />
                                    <span class="field-desc">{field_desc}</span>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::StringList => {
                            view! {
                                <div class="form-group">
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                    <textarea
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control textarea"
                                        rows="3"
                                        placeholder="Une valeur par ligne (ex: numéro de série à 16 caractères)"
                                    ></textarea>
                                    <span class="field-desc">{field_desc}</span>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::File => {
                            view! {
                                <div class="form-group">
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                    <textarea
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control textarea"
                                        rows="4"
                                        placeholder="Collez le contenu de la clé (Base64 ou texte)..."
                                    ></textarea>
                                    <span class="field-desc">{field_desc}</span>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::Number => {
                            view! {
                                <div class="form-group">
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                    <input
                                        type="number"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control"
                                    />
                                    <span class="field-desc">{field_desc}</span>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::Text => {
                            view! {
                                <div class="form-group">
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                    <input
                                        type="text"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control"
                                    />
                                    <span class="field-desc">{field_desc}</span>
                                </div>
                            }
                            .into_any()
                        }
                    };

                    view! {
                        <div class="field-item">
                            {input_element}
                        </div>
                    }
                })
                .collect::<Vec<_>>();

            view! {
                <div class="plugin-card">
                    <div class="plugin-header">
                        <div class="plugin-title-row">
                            <h2 class="plugin-name">{plugin.metadata.name}</h2>
                            <span class="plugin-version">{format!("v{}", plugin.metadata.version)}</span>
                        </div>
                        <p class="plugin-author">{format!("Par {}", plugin.metadata.author)}</p>
                        <p class="plugin-desc">{plugin.metadata.description}</p>
                    </div>

                    <form action={action_url} method="post">
                        <div class="plugin-toggle">
                            <div class="checkbox-wrapper">
                                <input
                                    type="checkbox"
                                    id={format!("{}_enable", id)}
                                    name="enabled"
                                    value="true"
                                    checked=enabled
                                />
                                <label for={format!("{}_enable", id)}>
                                    <strong>"Activer ce plugin"</strong>
                                </label>
                            </div>
                        </div>

                        <div class="plugin-fields">
                            {rendered_fields}
                        </div>

                        <button type="submit" class="btn btn-primary btn-save">
                            <span aria-hidden="true">"✓ "</span>
                            "Enregistrer la configuration"
                        </button>
                    </form>
                </div>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <html lang="fr">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>"Configuration des Plugins • Material Design 3"</title>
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
                        --success: #10b981;

                        --radius-xs: 4px;
                        --radius-sm: 8px;
                        --radius-md: 12px;
                        --radius-lg: 16px;
                        --radius-xl: 28px;
                        --radius-full: 9999px;

                        --elevation-1: 0 1px 3px 1px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);
                        --elevation-2: 0 2px 6px 2px rgba(0, 0, 0, 0.15), 0 1px 2px 0 rgba(0, 0, 0, 0.3);
                        --elevation-3: 0 4px 8px 3px rgba(0, 0, 0, 0.15), 0 1px 3px 0 rgba(0, 0, 0, 0.3);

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
                    textarea:focus-visible,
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
                        margin-bottom: 2rem;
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
                        transform: translateY(-1px);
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
                    .plugin-card {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-lg);
                        padding: 1.75rem;
                        margin-bottom: 2rem;
                        box-shadow: var(--elevation-1);
                    }
                    .plugin-header {
                        margin-bottom: 1.25rem;
                        padding-bottom: 1rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .plugin-title-row {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        margin-bottom: 0.35rem;
                    }
                    .plugin-name {
                        font-size: 1.25rem;
                        font-weight: 700;
                        color: var(--md-sys-color-on-surface);
                        letter-spacing: -0.015em;
                    }
                    .plugin-version {
                        font-size: 0.75rem;
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border: 1px solid var(--accent-border);
                        padding: 0.2rem 0.6rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                        letter-spacing: 0.05em;
                    }
                    .plugin-author {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-outline);
                        margin-bottom: 0.5rem;
                    }
                    .plugin-desc {
                        font-size: 0.95rem;
                        color: var(--md-sys-color-on-surface-variant);
                        line-height: 1.5;
                        max-width: 65ch;
                    }
                    .plugin-toggle {
                        margin-bottom: 1.25rem;
                    }
                    .checkbox-wrapper {
                        display: flex;
                        align-items: center;
                        gap: 0.6rem;
                        font-size: 1rem;
                    }
                    .checkbox-wrapper input[type="checkbox"] {
                        width: 20px;
                        height: 20px;
                        accent-color: var(--md-sys-color-primary);
                        cursor: pointer;
                    }
                    .form-group {
                        margin-bottom: 1rem;
                    }
                    .form-group label {
                        display: block;
                        font-size: 0.875rem;
                        font-weight: 600;
                        margin-bottom: 0.35rem;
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
                    .form-control.textarea {
                        resize: vertical;
                        min-height: 80px;
                        line-height: 1.5;
                    }
                    .field-desc {
                        display: block;
                        font-size: 0.8rem;
                        color: var(--md-sys-color-outline);
                        margin-top: 0.25rem;
                        max-width: 65ch;
                    }
                    .btn-save {
                        width: 100%;
                        margin-top: 0.5rem;
                    }
                    @media (min-width: 640px) {
                        .btn-save {
                            width: auto;
                        }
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
                        .form-control {
                            font-size: 1rem;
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
                        <a href="/settings/smtp" class="tab-item">
                            <span aria-hidden="true">"✉️"</span>
                            <span>"Configuration Email / SMTP"</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item active">
                            <span aria-hidden="true">"🔌"</span>
                            <span>"Plugins"</span>
                        </a>
                    </nav>

                    <main>
                        {plugin_cards}
                    </main>
                </div>
            </body>
        </html>
    }
}

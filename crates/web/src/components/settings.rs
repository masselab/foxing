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
                <title>"Configuration des Plugins • Ebook Server"</title>
                <style>
                    {r#"
                    :root {
                        --bg-primary: #0b0f19;
                        --bg-surface: #141c2e;
                        --bg-surface-elevated: #1e293b;
                        --border-subtle: #222f46;
                        --border-default: #334155;
                        --border-focus: #38bdf8;
                        --text-primary: #f8fafc;
                        --text-secondary: #94a3b8;
                        --text-muted: #64748b;
                        --accent: #38bdf8;
                        --accent-hover: #0284c7;
                        --accent-subtle: rgba(56, 189, 248, 0.12);
                        --accent-border: rgba(56, 189, 248, 0.28);
                        --success: #10b981;
                        --radius-xs: 4px;
                        --radius-sm: 8px;
                        --radius-md: 12px;
                        --radius-lg: 20px;
                        --radius-xl: 24px;
                        --radius-full: 9999px;
                        --shadow-sm: 0 1px 3px 0 rgba(0, 0, 0, 0.3);
                        --shadow-md: 0 4px 12px -2px rgba(0, 0, 0, 0.4), 0 2px 6px -1px rgba(0, 0, 0, 0.3);
                        --shadow-lg: 0 12px 24px -4px rgba(0, 0, 0, 0.5), 0 4px 10px -2px rgba(0, 0, 0, 0.4);
                        --font: Inter, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                    }
                    * {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }
                    body {
                        font-family: var(--font);
                        background-color: var(--bg-primary);
                        color: var(--text-primary);
                        line-height: 1.5;
                        padding: 1.5rem;
                        -webkit-font-smoothing: antialiased;
                    }
                    button:focus-visible,
                    input:focus-visible,
                    textarea:focus-visible,
                    a:focus-visible {
                        outline: 2px solid var(--accent);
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
                        border-bottom: 1px solid var(--border-subtle);
                        flex-wrap: wrap;
                        gap: 1rem;
                    }
                    .brand-title {
                        font-size: 1.45rem;
                        font-weight: 800;
                        color: var(--text-primary);
                        letter-spacing: -0.025em;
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
                        border-radius: var(--radius-sm);
                        min-height: 44px;
                        padding: 0.625rem 1.25rem;
                        cursor: pointer;
                        text-decoration: none;
                        border: 1px solid transparent;
                        transition: all 0.15s cubic-bezier(0.4, 0, 0.2, 1);
                        white-space: nowrap;
                    }
                    .btn-primary {
                        background: var(--accent);
                        color: #0b0f19;
                        border-color: var(--accent);
                        box-shadow: var(--shadow-sm);
                    }
                    .btn-primary:hover {
                        background: var(--accent-hover);
                        border-color: var(--accent-hover);
                        color: #ffffff;
                        transform: translateY(-1px);
                        box-shadow: var(--shadow-md);
                    }
                    .btn-ghost {
                        background: var(--bg-surface-elevated);
                        color: var(--text-primary);
                        border-color: var(--border-default);
                    }
                    .btn-ghost:hover {
                        border-color: var(--accent);
                        color: var(--accent);
                    }
                    .plugin-card {
                        background: var(--bg-surface);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-lg);
                        padding: 1.75rem;
                        margin-bottom: 2rem;
                        box-shadow: var(--shadow-sm);
                    }
                    .plugin-header {
                        margin-bottom: 1.25rem;
                        padding-bottom: 1rem;
                        border-bottom: 1px solid var(--border-subtle);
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
                        color: var(--text-primary);
                        letter-spacing: -0.015em;
                    }
                    .plugin-version {
                        font-size: 0.75rem;
                        background: var(--accent-subtle);
                        color: var(--accent);
                        border: 1px solid var(--accent-border);
                        padding: 0.15rem 0.5rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                        letter-spacing: 0.05em;
                    }
                    .plugin-author {
                        font-size: 0.85rem;
                        color: var(--text-muted);
                        margin-bottom: 0.5rem;
                    }
                    .plugin-desc {
                        font-size: 0.95rem;
                        color: var(--text-secondary);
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
                        accent-color: var(--accent);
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
                        color: var(--text-primary);
                    }
                    .form-control {
                        width: 100%;
                        padding: 0.75rem;
                        background: var(--bg-primary);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-sm);
                        color: var(--text-primary);
                        font-size: 1rem;
                        font-family: inherit;
                        transition: border-color 0.2s, box-shadow 0.2s;
                    }
                    .form-control:focus {
                        border-color: var(--accent);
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
                        color: var(--text-muted);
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
                        <h1 class="brand-title">"⚙️ Configuration des Plugins"</h1>
                        <a href="/" class="btn btn-ghost btn-back">
                            <span aria-hidden="true">"← "</span>
                            <span>"Retour au Catalogue"</span>
                        </a>
                    </header>
                    <main>
                        {plugin_cards}
                    </main>
                </div>
            </body>
        </html>
    }
}

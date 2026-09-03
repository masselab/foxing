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

                    <form action={action_url} method="post" class="plugin-config-form">
                        <div class="plugin-toggle">
                            <div class="checkbox-wrapper">
                                <input
                                    type="checkbox"
                                    id={format!("{}_enable", id)}
                                    name="enabled"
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

                        <button type="submit" class="btn-save">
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
                        --bg-color: #0f172a;
                        --card-bg: #1e293b;
                        --text-primary: #f8fafc;
                        --text-secondary: #94a3b8;
                        --accent: #38bdf8;
                        --accent-hover: #0284c7;
                        --border: #334155;
                        --success: #10b981;
                        --radius: 8px;
                    }
                    * {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }
                    body {
                        font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                        background-color: var(--bg-color);
                        color: var(--text-primary);
                        line-height: 1.5;
                        padding: 1.5rem;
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
                        padding-bottom: 1rem;
                        border-bottom: 1px solid var(--border);
                    }
                    .brand-title {
                        font-size: 1.5rem;
                        font-weight: 700;
                        color: var(--accent);
                    }
                    .btn-back {
                        display: inline-flex;
                        align-items: center;
                        background: var(--card-bg);
                        color: var(--text-primary);
                        text-decoration: none;
                        padding: 0.5rem 1rem;
                        border-radius: var(--radius);
                        border: 1px solid var(--border);
                        font-size: 0.9rem;
                        min-height: 44px;
                        transition: border-color 0.2s;
                    }
                    .btn-back:hover {
                        border-color: var(--accent);
                    }
                    .plugin-card {
                        background: var(--card-bg);
                        border: 1px solid var(--border);
                        border-radius: var(--radius);
                        padding: 1.5rem;
                        margin-bottom: 2rem;
                    }
                    .plugin-header {
                        margin-bottom: 1.25rem;
                        padding-bottom: 1rem;
                        border-bottom: 1px solid var(--border);
                    }
                    .plugin-title-row {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        margin-bottom: 0.25rem;
                    }
                    .plugin-name {
                        font-size: 1.25rem;
                        color: var(--text-primary);
                    }
                    .plugin-version {
                        font-size: 0.75rem;
                        background: rgba(56, 189, 248, 0.15);
                        color: var(--accent);
                        padding: 0.15rem 0.5rem;
                        border-radius: 4px;
                        font-weight: 600;
                    }
                    .plugin-author {
                        font-size: 0.85rem;
                        color: var(--text-secondary);
                        margin-bottom: 0.5rem;
                    }
                    .plugin-desc {
                        font-size: 0.95rem;
                        color: var(--text-secondary);
                    }
                    .plugin-toggle {
                        margin-bottom: 1.25rem;
                    }
                    .checkbox-wrapper {
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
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
                        font-size: 0.9rem;
                        font-weight: 600;
                        margin-bottom: 0.35rem;
                        color: var(--text-primary);
                    }
                    .form-control {
                        width: 100%;
                        padding: 0.75rem;
                        background: #090d16;
                        border: 1px solid var(--border);
                        border-radius: var(--radius);
                        color: var(--text-primary);
                        font-size: 1rem;
                        font-family: inherit;
                        transition: border-color 0.2s;
                    }
                    .form-control:focus-visible {
                        outline: 2px solid var(--accent);
                        border-color: var(--accent);
                    }
                    .form-control.textarea {
                        resize: vertical;
                        min-height: 80px;
                    }
                    .field-desc {
                        display: block;
                        font-size: 0.8rem;
                        color: var(--text-secondary);
                        margin-top: 0.25rem;
                    }
                    .btn-save {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        background: var(--accent);
                        color: #0f172a;
                        font-weight: 600;
                        border: none;
                        border-radius: var(--radius);
                        padding: 0.75rem 1.5rem;
                        font-size: 1rem;
                        min-height: 44px;
                        cursor: pointer;
                        transition: background-color 0.2s;
                        margin-top: 0.5rem;
                        width: 100%;
                    }
                    .btn-save:hover {
                        background: var(--accent-hover);
                    }
                    @media (min-width: 640px) {
                        .btn-save {
                            width: auto;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ Configuration des Plugins"</h1>
                        <a href="/" class="btn-back">"← Retour au Catalogue"</a>
                    </header>
                    <main>
                        {plugin_cards}
                    </main>
                </div>
            </body>
        </html>
    }
}

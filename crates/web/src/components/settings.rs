use crate::i18n::Language;
use application::use_cases::PluginSummary;
use domain::PluginConfigFieldType;
use leptos::prelude::*;

#[component]
pub fn SettingsPage(
    plugins: Vec<PluginSummary>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = None)] status: Option<String>,
) -> impl IntoView {
    let save_btn_label = lang.save();

    let page_title = if lang == Language::Fr {
        "Configuration des Plugins • Paramètres"
    } else {
        "Plugins Configuration • Settings"
    };

    let brand_title = if lang == Language::Fr {
        "Configuration des Plugins"
    } else {
        "Plugins Configuration"
    };

    let enable_label = if lang == Language::Fr {
        "Activer ce plugin"
    } else {
        "Enable this plugin"
    };

    let notification_view = match status.as_deref() {
        Some("installed") => Some(view! {
            <div class="alert alert-success" role="alert">
                <span aria-hidden="true">"✅ "</span>
                <span>{lang.plugins_success_installed()}</span>
            </div>
        }),
        Some("deleted") => Some(view! {
            <div class="alert alert-success" role="alert">
                <span aria-hidden="true">"🗑️ "</span>
                <span>{lang.plugins_success_deleted()}</span>
            </div>
        }),
        _ => None,
    };

    let upload_card = view! {
        <div class="plugin-card upload-card">
            <div class="plugin-header">
                <div class="plugin-title-row">
                    <h2 class="plugin-name">"📦 " {lang.plugins_upload_title()}</h2>
                </div>
                <p class="plugin-desc">{lang.plugins_upload_desc()}</p>
            </div>
            <form action="/api/plugins/upload" method="post" enctype="multipart/form-data">
                <div class="upload-row">
                    <input
                        type="file"
                        name="plugin_file"
                        id="plugin_file"
                        accept=".zip"
                        required
                        class="form-control file-input"
                    />
                    <button type="submit" class="btn btn-primary btn-upload">
                        <span aria-hidden="true">"⬆️ "</span>
                        {lang.plugins_upload_btn()}
                    </button>
                </div>
            </form>
        </div>
    };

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
                                        placeholder="Une valeur par ligne / One value per line"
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
                                        placeholder="Contenu de la clé / Key content..."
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
                        _ => {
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
                        <div class="field-container">
                            {input_element}
                        </div>
                    }
                })
                .collect::<Vec<_>>();

            let badge_element = if !plugin.can_delete {
                view! {
                    <span class="plugin-badge badge-system">{lang.plugins_badge_system()}</span>
                }
            } else {
                view! {
                    <span class="plugin-badge badge-custom">{lang.plugins_badge_custom()}</span>
                }
            };

            let delete_button = if plugin.can_delete {
                let delete_action = format!("/api/plugins/{id}/delete");
                let confirm_msg = lang.plugins_delete_confirm();
                Some(view! {
                    <form action={delete_action} method="post" onsubmit={format!("return confirm('{confirm_msg}')")}>
                        <button type="submit" class="btn btn-danger btn-delete">
                            <span aria-hidden="true">"🗑️ "</span>
                            {lang.plugins_delete_btn()}
                        </button>
                    </form>
                })
            } else {
                None
            };

            view! {
                <div class="plugin-card" data-plugin-id={id.clone()}>
                    <div class="plugin-header">
                        <div class="plugin-title-row">
                            <h2 class="plugin-name">{plugin.metadata.name}</h2>
                            <span class="plugin-version">{format!("v{}", plugin.metadata.version)}</span>
                            {badge_element}
                            <div class="header-spacer"></div>
                            {delete_button}
                        </div>
                        <p class="plugin-author">{format!("Par {}", plugin.metadata.author)}</p>
                        <p class="plugin-desc">{plugin.metadata.description}</p>
                    </div>

                    <form action={action_url} method="post">
                        <div class="plugin-toggle">
                            <div class="checkbox-wrapper">
                                <input
                                    type="checkbox"
                                    id={format!("{}_enabled", id)}
                                    name="enabled"
                                    checked=enabled
                                />
                                <label for={format!("{}_enabled", id)}>
                                    <strong>{enable_label}</strong>
                                </label>
                            </div>
                        </div>

                        <div class="plugin-fields">
                            {rendered_fields}
                        </div>

                        <div class="plugin-actions">
                            <button type="submit" class="btn btn-primary btn-save">
                                <span aria-hidden="true">"💾 "</span>
                                {save_btn_label}
                            </button>
                        </div>
                    </form>
                </div>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{page_title}</title>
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
                    textarea:focus-visible,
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
                    .plugin-card {
                        background: var(--md-sys-color-surface-container-low);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        border-radius: var(--radius-lg);
                        padding: 1.5rem;
                        margin-bottom: 1.5rem;
                        box-shadow: var(--elevation-1);
                    }
                    .plugin-header {
                        margin-bottom: 1rem;
                        padding-bottom: 0.75rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .plugin-title-row {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        margin-bottom: 0.25rem;
                    }
                    .plugin-name {
                        font-size: 1.15rem;
                        font-weight: 700;
                        color: var(--text-primary);
                    }
                    .plugin-version {
                        font-size: 0.75rem;
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border: 1px solid var(--accent-border);
                        padding: 0.2rem 0.6rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                    }
                    .plugin-author {
                        font-size: 0.8rem;
                        color: var(--text-muted);
                        margin-bottom: 0.35rem;
                    }
                    .plugin-desc {
                        font-size: 0.9rem;
                        color: var(--text-secondary);
                        line-height: 1.45;
                        max-width: 65ch;
                    }
                    .plugin-toggle {
                        margin-bottom: 1rem;
                    }
                    .checkbox-wrapper {
                        display: flex;
                        align-items: center;
                        gap: 0.6rem;
                        font-size: 0.95rem;
                    }
                    .checkbox-wrapper input[type="checkbox"] {
                        width: 20px;
                        height: 20px;
                        accent-color: var(--md-sys-color-primary);
                        cursor: pointer;
                    }
                    .form-group {
                        margin-bottom: 0.85rem;
                    }
                    .form-group label {
                        display: block;
                        font-size: 0.85rem;
                        font-weight: 600;
                        margin-bottom: 0.25rem;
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
                    .form-control.textarea {
                        resize: vertical;
                        min-height: 75px;
                    }
                    .field-desc {
                        display: block;
                        font-size: 0.775rem;
                        color: var(--text-muted);
                        margin-top: 0.2rem;
                    }
                    .plugin-actions {
                        margin-top: 1rem;
                        display: flex;
                        justify-content: flex-end;
                    }
                    .plugin-badge {
                        font-size: 0.725rem;
                        padding: 0.2rem 0.6rem;
                        border-radius: var(--radius-full);
                        font-weight: 700;
                        text-transform: uppercase;
                        letter-spacing: 0.04em;
                    }
                    .badge-system {
                        background: var(--md-sys-color-secondary-container);
                        color: var(--md-sys-color-on-secondary-container);
                        border: 1px solid var(--accent-border);
                    }
                    .badge-custom {
                        background: rgba(74, 222, 128, 0.15);
                        color: #4ade80;
                        border: 1px solid rgba(74, 222, 128, 0.35);
                    }
                    .header-spacer {
                        flex: 1;
                    }
                    .btn-danger {
                        background: #b3261e;
                        color: #ffffff;
                        box-shadow: var(--elevation-1);
                    }
                    .btn-danger:hover {
                        background: #dc2626;
                        box-shadow: var(--elevation-2);
                    }
                    .btn-delete {
                        padding: 0.4rem 0.9rem;
                        font-size: 0.8rem;
                    }
                    .btn-upload {
                        white-space: nowrap;
                    }
                    .alert {
                        padding: 0.85rem 1.25rem;
                        border-radius: var(--radius-md);
                        display: flex;
                        align-items: center;
                        gap: 0.6rem;
                        margin-bottom: 1.25rem;
                        font-size: 0.95rem;
                        font-weight: 500;
                    }
                    .alert-success {
                        background: rgba(74, 222, 128, 0.12);
                        color: #86efac;
                        border: 1px solid rgba(74, 222, 128, 0.3);
                    }
                    .upload-card {
                        border: 2px dashed var(--md-sys-color-outline-variant);
                        background: var(--md-sys-color-surface-container);
                    }
                    .upload-row {
                        display: flex;
                        gap: 0.75rem;
                        align-items: center;
                        flex-wrap: wrap;
                    }
                    .file-input {
                        flex: 1;
                        min-width: 200px;
                        cursor: pointer;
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
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ " {brand_title}</h1>
                        <div class="header-actions">
                            <a
                                href={format!("/set-language?lang={}&return_to=/settings/plugins", lang.toggle().as_str())}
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
                        <a href="/settings/smtp" class="tab-item">
                            <span aria-hidden="true">"✉️ "</span>
                            <span>{lang.tab_smtp()}</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item active">
                            <span aria-hidden="true">"🔌 "</span>
                            <span>{lang.tab_plugins()}</span>
                        </a>
                        <a href="/settings/import" class="tab-item">
                            <span aria-hidden="true">"📚 "</span>
                            <span>{lang.tab_import()}</span>
                        </a>
                    </nav>

                    <main>
                        {notification_view}
                        {upload_card}
                        {plugin_cards}
                    </main>
                </div>
            </body>
        </html>
    }
}

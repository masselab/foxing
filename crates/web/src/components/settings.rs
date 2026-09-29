use crate::assets::{APP_CSS_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use application::use_cases::PluginSummary;
use domain::PluginConfigFieldType;
use islands::DeleteButton;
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
                    <form action={delete_action} method="post">
                        <DeleteButton
                            message=confirm_msg.to_string()
                            label=lang.plugins_delete_btn().to_string()
                            class="btn btn-danger btn-delete".to_string()
                            aria_label=None
                        />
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
                <script src=THEME_INIT_PATH></script>
                <script type="module" src=ISLANDS_BOOT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <style>
                    {r#"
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
                    .btn-delete {
                        padding: 0.4rem 0.9rem;
                        font-size: 0.8rem;
                    }
                    .btn-upload {
                        white-space: nowrap;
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
                    .form-group {
                        margin-bottom: 0.85rem;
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

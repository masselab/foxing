use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use application::use_cases::PluginSummary;
use domain::PluginConfigFieldType;
use islands::DeleteButton;
use crate::components::language_switch::language_switch_href;
use leptos::prelude::*;

#[component]
pub fn SettingsPage(
    plugins: Vec<PluginSummary>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/settings/plugins".to_string())] return_to: String,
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
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
            </head>
            <body class="plugins-page">
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ " {brand_title}</h1>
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

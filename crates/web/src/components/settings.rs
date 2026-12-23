use crate::components::page_shell::PageShell;
use crate::components::settings_header::{SettingsFrame, SettingsTab};
use crate::i18n::Language;
use application::use_cases::{clear_secret_field_name, PluginSummary};
use domain::PluginConfigFieldType;
use islands::{DeleteButton, FilePicker, Icon, IconName};
use leptos::prelude::*;

#[component]
pub fn SettingsPage(
    plugins: Vec<PluginSummary>,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = "/settings/plugins".to_string())] return_to: String,
    #[prop(default = None)] status: Option<String>,
    #[prop(default = false)] upload_allowed: bool,
) -> impl IntoView {
    let save_btn_label = lang.save();

    let page_title = if lang == Language::Fr {
        "Configuration des Plugins • Paramètres"
    } else {
        "Plugins Configuration • Settings"
    };

    let enable_label = if lang == Language::Fr {
        "Activer ce plugin"
    } else {
        "Enable this plugin"
    };

    let notification_view = match status.as_deref() {
        Some("installed") => Some(view! {
            <div class="alert alert-success" role="alert">
                <Icon name=IconName::Check />
                <span>{lang.plugins_success_installed()}</span>
            </div>
        }),
        Some("deleted") => Some(view! {
            <div class="alert alert-success" role="alert">
                <Icon name=IconName::Trash />
                <span>{lang.plugins_success_deleted()}</span>
            </div>
        }),
        _ => None,
    };

    let upload_card = view! {
        <div class="plugin-card upload-card">
            <div class="plugin-header">
                <div class="plugin-title-row">
                    <h2 class="plugin-name"><Icon name=IconName::Package />{lang.plugins_upload_title()}</h2>
                </div>
                <p class="plugin-desc">
                    {if upload_allowed { lang.plugins_upload_desc() } else { lang.plugins_upload_disabled() }}
                </p>
            </div>
            {upload_allowed.then(|| view! {
            <form action="/api/plugins/upload" method="post" enctype="multipart/form-data">
                <div class="upload-row">
                    <FilePicker
                        lang=lang.island_lang()
                        input_id="plugin_file".to_string()
                        name="plugin_file".to_string()
                        accept=".zip".to_string()
                    />
                    <button type="submit" class="btn btn-primary btn-upload">
                        <Icon name=IconName::Upload />
                        {lang.plugins_upload_btn()}
                    </button>
                </div>
            </form>
            })}
        </div>
    };

    let plugin_cards = plugins
        .into_iter()
        .map(|plugin| {
            let id = plugin.metadata.id.clone();
            let action_url = format!("/api/plugins/{id}/config");
            let enabled = plugin.enabled;
            let fields = plugin.schema.fields;
            let stored = plugin.config;

            let rendered_fields = fields
                .into_iter()
                .map(|field| {
                    let field_name = field.name.clone();
                    let field_label = field.label.clone();
                    let field_desc = field.description.clone();
                    let stored_value = stored.values.get(&field_name);
                    let stored_text = stored.get_string(&field_name).unwrap_or_default();

                    let input_element = match field.field_type {
                        PluginConfigFieldType::Boolean => {
                            let checked = stored
                                .get_bool(&field_name)
                                .or_else(|| field.default_value.and_then(|v| v.as_bool()))
                                .unwrap_or(false);
                            view! {
                                <div class="checkbox-wrapper">
                                    <input
                                        type="checkbox"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        checked=checked
                                    />
                                    <label for={format!("{}_{}", id, field_name)}>{field_label}</label>
                                </div>
                            }
                            .into_any()
                        }
                        PluginConfigFieldType::Secret => {
                            let input_id = format!("{}_{}", id, field_name);
                            let clear_id = format!("{input_id}_clear");
                            let secret_set = stored_value.is_some_and(|value| {
                                value.as_str().is_some_and(|secret| !secret.is_empty())
                            });
                            view! {
                                <div class="form-group" data-secret-set={secret_set.to_string()}>
                                    <label for={input_id.clone()}>{field_label}</label>
                                    <input
                                        type="password"
                                        id={input_id}
                                        name={field_name.clone()}
                                        class="form-control"
                                        placeholder="••••••••••••••••"
                                        autocomplete="off"
                                    />
                                    <span class="field-desc">{field_desc}</span>
                                    {secret_set.then(|| view! {
                                        <span class="field-desc secret-stored">{lang.plugins_secret_stored()}</span>
                                        <div class="checkbox-wrapper">
                                            <input
                                                type="checkbox"
                                                id={clear_id.clone()}
                                                name={clear_secret_field_name(&field_name)}
                                            />
                                            <label for={clear_id}>{lang.plugins_secret_clear()}</label>
                                        </div>
                                    })}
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
                                    >{stored.get_string_list(&field_name).unwrap_or_default().join("\n")}</textarea>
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
                                        placeholder="Contenu du fichier / File content..."
                                    >{stored_text.clone()}</textarea>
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
                                        step="any"
                                        id={format!("{}_{}", id, field_name)}
                                        name={field_name.clone()}
                                        class="form-control"
                                        value={stored.get_number(&field_name).map(|number| number.to_string()).unwrap_or_default()}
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
                                        value={stored_text.clone()}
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

            let delete_action = format!("/api/plugins/{id}/delete");
            let confirm_msg = lang.plugins_delete_confirm();
            let delete_button = view! {
                <form action={delete_action} method="post">
                    <DeleteButton
                        message=confirm_msg.to_string()
                        label=lang.plugins_delete_btn().to_string()
                        class="btn btn-danger btn-delete".to_string()
                        aria_label=None
                    />
                </form>
            };

            view! {
                <div class="plugin-card" data-plugin-id={id.clone()}>
                    <div class="plugin-header">
                        <div class="plugin-title-row">
                            <h2 class="plugin-name">{plugin.metadata.name}</h2>
                            <span class="plugin-version">{format!("v{}", plugin.metadata.version)}</span>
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
                                {save_btn_label}
                            </button>
                        </div>
                    </form>
                </div>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <PageShell lang=lang title=page_title.to_string() body_class="plugins-page">
                <SettingsFrame lang=lang active=SettingsTab::Plugins return_to=return_to >

                    <main id="main" tabindex="-1">
                        {notification_view}
                        {upload_card}
                        {plugin_cards}
                    </main>
                </SettingsFrame>
        </PageShell>
    }
}

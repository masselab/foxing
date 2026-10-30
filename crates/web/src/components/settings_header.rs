use crate::components::site_header::{NavSection, SiteHeader};
use crate::i18n::Language;
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Devices,
    Smtp,
    Plugins,
    Import,
}

impl SettingsTab {
    const ALL: [SettingsTab; 4] = [Self::Devices, Self::Smtp, Self::Plugins, Self::Import];

    fn href(self) -> &'static str {
        match self {
            Self::Devices => "/settings/devices",
            Self::Smtp => "/settings/smtp",
            Self::Plugins => "/settings/plugins",
            Self::Import => "/settings/import",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Devices => "📱 ",
            Self::Smtp => "✉️ ",
            Self::Plugins => "🔌 ",
            Self::Import => "📚 ",
        }
    }

    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Devices => lang.tab_devices(),
            Self::Smtp => lang.tab_smtp(),
            Self::Plugins => lang.tab_plugins(),
            Self::Import => lang.tab_import(),
        }
    }
}

#[component]
pub fn SettingsHeader(
    lang: Language,
    heading: String,
    active: SettingsTab,
    return_to: String,
    #[prop(optional)] device_count: Option<usize>,
) -> impl IntoView {
    let tabs = SettingsTab::ALL
        .into_iter()
        .map(|tab| {
            let label = match (tab, device_count) {
                (SettingsTab::Devices, Some(count)) => format!("{} ({count})", tab.label(lang)),
                _ => tab.label(lang).to_string(),
            };
            let is_active = tab == active;
            let class = if is_active { "tab-item active" } else { "tab-item" };
            view! {
                <a href=tab.href() class=class aria-current=is_active.then_some("page")>
                    <span aria-hidden="true">{tab.icon()}</span>
                    <span>{label}</span>
                </a>
            }
        })
        .collect_view();

    view! {
        <SiteHeader lang=lang return_to=return_to active=NavSection::Settings />
        <h1 class="page-title">{heading}</h1>
        <nav class="settings-nav-tabs" aria-label=lang.settings()>
            {tabs}
        </nav>
    }
}

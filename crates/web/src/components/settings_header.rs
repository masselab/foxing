use crate::components::site_frame::{FrameWidth, SiteFrame};
use crate::components::site_header::NavSection;
use crate::i18n::Language;
use islands::{Icon, IconName};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Devices,
    Smtp,
    Plugins,
    Import,
    Users,
}

impl SettingsTab {
    const ALL: [SettingsTab; 5] = [
        Self::Devices,
        Self::Smtp,
        Self::Plugins,
        Self::Import,
        Self::Users,
    ];

    fn href(self) -> &'static str {
        match self {
            Self::Devices => "/settings/devices",
            Self::Smtp => "/settings/smtp",
            Self::Plugins => "/settings/plugins",
            Self::Import => "/settings/import",
            Self::Users => "/settings/users",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Devices => IconName::Device,
            Self::Smtp => IconName::Mail,
            Self::Plugins => IconName::Package,
            Self::Import => IconName::Library,
            Self::Users => IconName::Account,
        }
    }

    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Devices => lang.tab_devices(),
            Self::Smtp => lang.tab_smtp(),
            Self::Plugins => lang.tab_plugins(),
            Self::Import => lang.tab_import(),
            Self::Users => lang.tab_users(),
        }
    }
}

#[component]
pub fn SettingsFrame(
    lang: Language,
    active: SettingsTab,
    return_to: String,
    #[prop(optional)] device_count: Option<usize>,
    children: Children,
) -> impl IntoView {
    let tabs = SettingsTab::ALL
        .into_iter()
        .map(|tab| {
            let label = match (tab, device_count) {
                (SettingsTab::Devices, Some(count)) => format!("{} ({count})", tab.label(lang)),
                _ => tab.label(lang).to_string(),
            };
            let is_active = tab == active;
            let class = if is_active {
                "tab-item active"
            } else {
                "tab-item"
            };
            view! {
                <a href=tab.href() class=class aria-current=is_active.then_some("page")>
                    <Icon name=tab.icon() />
                    <span>{label}</span>
                </a>
            }
        })
        .collect_view();

    view! {
        <SiteFrame lang=lang return_to=return_to width=FrameWidth::Narrow active=NavSection::Settings>
            <h1 class="page-title">{lang.settings()}</h1>
            <nav class="settings-nav-tabs" aria-label=lang.settings()>
                {tabs}
            </nav>
            {children()}
        </SiteFrame>
    }
}

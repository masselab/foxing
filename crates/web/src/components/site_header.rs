use crate::components::language_switch::LanguageSwitch;
use crate::i18n::Language;
use islands::{AuthMenu, SignedInUser, ThemeToggle};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavSection {
    Library,
    Ereader,
    Settings,
}

impl NavSection {
    const ALL: [NavSection; 3] = [Self::Library, Self::Ereader, Self::Settings];

    fn href(self) -> &'static str {
        match self {
            Self::Library => "/",
            Self::Ereader => "/opds/portal",
            Self::Settings => "/settings/devices",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Library => "📚",
            Self::Ereader => "📖",
            Self::Settings => "⚙️",
        }
    }

    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Library => lang.brand(),
            Self::Ereader => lang.nav_ereader(),
            Self::Settings => lang.settings(),
        }
    }
}

#[component]
pub fn SiteHeader(
    lang: Language,
    return_to: String,
    #[prop(optional)] active: Option<NavSection>,
    #[prop(default = None)] signed_in: Option<SignedInUser>,
) -> impl IntoView {
    let links = NavSection::ALL
        .into_iter()
        .map(|section| {
            let is_active = Some(section) == active;
            view! {
                <a
                    href=section.href()
                    class=if is_active { "site-nav-link active" } else { "site-nav-link" }
                    aria-current=is_active.then_some("page")
                >
                    <span aria-hidden="true">{section.icon()}</span>
                    <span class="site-nav-label">{section.label(lang)}</span>
                </a>
            }
        })
        .collect_view();

    view! {
        <header class="site-header">
            <a href="/" class="site-brand" aria-label=lang.brand_home_aria()>
                <span aria-hidden="true">"📚"</span>
                <span class="site-brand-name">"Foxing"</span>
            </a>
            <nav class="site-nav" aria-label=lang.main_navigation_aria()>{links}</nav>
            <div class="site-tools">
                <AuthMenu lang=lang.island_lang() signed_in=signed_in />
                <ThemeToggle lang=lang.island_lang() />
                <LanguageSwitch lang=lang return_to=return_to />
            </div>
        </header>
    }
}

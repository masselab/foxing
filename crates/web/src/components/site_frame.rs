use crate::components::site_footer::SiteFooter;
use crate::components::site_header::{NavSection, SiteHeader};
use crate::i18n::Language;
use islands::{DeliveryToasts, SignedInUser};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameWidth {
    Wide,
    Narrow,
}

impl FrameWidth {
    fn class(self) -> &'static str {
        match self {
            Self::Wide => "container container-catalog",
            Self::Narrow => "container container-narrow",
        }
    }
}

#[component]
pub fn SiteFrame(
    lang: Language,
    return_to: String,
    width: FrameWidth,
    #[prop(optional)] active: Option<NavSection>,
    #[prop(default = None)] signed_in: Option<SignedInUser>,
    children: Children,
) -> impl IntoView {
    view! {
        <DeliveryToasts lang=lang.island_lang() />
        <div class=width.class()>
            <SiteHeader lang=lang return_to=return_to active=active signed_in=signed_in />
            {children()}
            <SiteFooter lang=lang />
        </div>
    }
}

use crate::components::page_shell::PageShell;
use crate::components::site_frame::{FrameWidth, SiteFrame};
use crate::i18n::Language;
use axum::http::StatusCode;
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageProblem {
    InvalidAddress,
    Forbidden,
    NotFound,
    TooLarge,
    Unreadable,
    Busy,
    ServerFault,
}

impl PageProblem {
    pub fn from_error_status(status: StatusCode) -> Option<Self> {
        let problem = match status {
            StatusCode::FORBIDDEN => Self::Forbidden,
            StatusCode::NOT_FOUND | StatusCode::GONE => Self::NotFound,
            StatusCode::PAYLOAD_TOO_LARGE => Self::TooLarge,
            StatusCode::UNPROCESSABLE_ENTITY => Self::Unreadable,
            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => Self::Busy,
            server if server.is_server_error() => Self::ServerFault,
            client if client.is_client_error() => Self::InvalidAddress,
            _ => return None,
        };
        Some(problem)
    }
}

#[component]
pub fn ErrorPage(
    lang: Language,
    status: StatusCode,
    problem: PageProblem,
    return_to: String,
) -> impl IntoView {
    let heading = lang.error_page_heading(problem);
    view! {
        <PageShell lang=lang title=format!("{heading} • Foxing") body_class="error-page">
            <SiteFrame lang=lang return_to=return_to width=FrameWidth::Narrow>
                <main id="main" tabindex="-1" class="error-main">
                    <section class="error-card" aria-labelledby="error-heading">
                        <p class="error-status">{lang.error_page_status(status.as_u16())}</p>
                        <h1 id="error-heading">{heading}</h1>
                        <p class="error-detail">{lang.error_page_detail(problem)}</p>
                        <a href="/" class="btn btn-primary">
                            <span aria-hidden="true">"← "</span>
                            <span>{lang.error_page_home()}</span>
                        </a>
                    </section>
                </main>
            </SiteFrame>
        </PageShell>
    }
}

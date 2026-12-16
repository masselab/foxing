use crate::components::form_notice::{ErrorNotice, SuccessNotice};
use crate::hardcover_links::LinkState;
use crate::i18n::Language;
use domain::HardcoverAccount;
use islands::{HardcoverLinkWatcher, Icon, IconName};
use leptos::prelude::*;

pub const ACCOUNT_HARDCOVER_CONNECT_PATH: &str = "/account/hardcover/connect";
pub const ACCOUNT_HARDCOVER_CANCEL_PATH: &str = "/account/hardcover/cancel";
pub const ACCOUNT_HARDCOVER_SYNC_PATH: &str = "/account/hardcover/sync";
pub const ACCOUNT_HARDCOVER_DISCONNECT_PATH: &str = "/account/hardcover/disconnect";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardcoverNotice {
    Synced,
    SyncFailed,
    Disconnected,
}

impl HardcoverNotice {
    pub fn code(self) -> &'static str {
        match self {
            Self::Synced => "hardcover-synced",
            Self::SyncFailed => "hardcover-sync-failed",
            Self::Disconnected => "hardcover-disconnected",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Synced, Self::SyncFailed, Self::Disconnected]
            .into_iter()
            .find(|notice| notice.code() == code)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HardcoverPanel {
    Disconnected,
    Linking(LinkState),
    Connected(Box<HardcoverAccount>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardcoverView {
    pub panel: HardcoverPanel,
    pub notice: Option<HardcoverNotice>,
}

#[component]
fn PostButton(
    action: &'static str,
    label: &'static str,
    #[prop(default = "btn btn-ghost btn-sm")] class: &'static str,
) -> impl IntoView {
    view! {
        <form action=action method="post">
            <button type="submit" class=class>{label}</button>
        </form>
    }
}

#[component]
pub fn HardcoverSection(view: HardcoverView, lang: Language) -> impl IntoView {
    let HardcoverView { panel, notice } = view;
    let notice = notice.map(|notice| match notice {
        HardcoverNotice::Synced => {
            view! { <SuccessNotice message=lang.hardcover_synced().to_string() /> }.into_any()
        }
        HardcoverNotice::Disconnected => {
            view! { <SuccessNotice message=lang.hardcover_disconnected().to_string() /> }.into_any()
        }
        HardcoverNotice::SyncFailed => {
            view! { <ErrorNotice message=lang.hardcover_sync_error().to_string() /> }.into_any()
        }
    });
    let body = match panel {
        HardcoverPanel::Disconnected => view! {
            <p class="field-desc">{lang.hardcover_intro()}</p>
            <PostButton action=ACCOUNT_HARDCOVER_CONNECT_PATH label=lang.hardcover_connect_btn() class="btn btn-primary user-form-submit" />
        }
        .into_any(),
        HardcoverPanel::Linking(LinkState::Failed(_)) => view! {
            <ErrorNotice message=lang.hardcover_link_failed().to_string() />
            <p class="field-desc">{lang.hardcover_intro()}</p>
            <PostButton action=ACCOUNT_HARDCOVER_CONNECT_PATH label=lang.hardcover_connect_btn() class="btn btn-primary user-form-submit" />
        }
        .into_any(),
        HardcoverPanel::Linking(LinkState::Waiting {
            user_code,
            verification_uri,
            verification_uri_complete,
        }) => {
            let link = verification_uri_complete.unwrap_or_else(|| verification_uri.clone());
            view! {
                <div class="hardcover-waiting">
                    <HardcoverLinkWatcher />
                    <p class="field-desc">{lang.hardcover_code_intro()}</p>
                    <p>
                        <a href=link target="_blank" rel="noopener noreferrer" class="meta-link">
                            {verification_uri}
                        </a>
                    </p>
                    <p><code class="app-password-secret">{user_code}</code></p>
                    <p class="field-desc">{lang.hardcover_code_wait()}</p>
                </div>
                <PostButton action=ACCOUNT_HARDCOVER_CANCEL_PATH label=lang.hardcover_cancel_btn() />
            }
            .into_any()
        }
        HardcoverPanel::Connected(account) => {
            let last_sync = match account.last_sync {
                Some(report) => {
                    let interrupted = (report.failed > 0)
                        .then(|| view! { <p class="field-desc">{lang.hardcover_sync_interrupted()}</p> });
                    view! {
                        <p class="field-desc">{lang.hardcover_last_sync(&report)}</p>
                        {interrupted}
                    }
                    .into_any()
                }
                None => view! { <p class="field-desc">{lang.hardcover_never_synced()}</p> }.into_any(),
            };
            view! {
                <p class="field-desc">{lang.hardcover_connected_as(&account.profile.username)}</p>
                {last_sync}
                <div class="hardcover-actions">
                    <PostButton action=ACCOUNT_HARDCOVER_SYNC_PATH label=lang.hardcover_sync_btn() />
                    <PostButton action=ACCOUNT_HARDCOVER_DISCONNECT_PATH label=lang.hardcover_disconnect_btn() class="btn btn-danger btn-sm" />
                </div>
            }
            .into_any()
        }
    };
    view! {
        <section class="section-card" id="hardcover">
            <h2 class="section-title">
                <Icon name=IconName::Read />
                {lang.hardcover_title()}
            </h2>
            {notice}
            {body}
        </section>
    }
}

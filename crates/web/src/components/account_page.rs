use crate::components::app_passwords_section::{AppPasswordsPanel, AppPasswordsSection};
use crate::components::form_notice::{ErrorNotice, FormRefusal, SuccessNotice, FORM_ERROR_ID};
use crate::components::hardcover_section::{HardcoverSection, HardcoverView};
use crate::components::page_shell::PageShell;
use crate::components::site_frame::{FrameWidth, SiteFrame};
use crate::components::users_page::{
    role_badge_class, ACCOUNT_PATH, PASSWORD_MAX_CHARS, PASSWORD_MIN_CHARS,
};
use crate::i18n::Language;
use domain::User;
use islands::{Icon, IconName};
use leptos::prelude::*;

pub const ACCOUNT_PASSWORD_PATH: &str = "/account/password";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountField {
    CurrentPassword,
    NewPassword,
    ConfirmPassword,
}

#[component]
pub fn AccountPage(
    user: User,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = ACCOUNT_PATH.to_string())] return_to: String,
    #[prop(default = false)] password_changed: bool,
    #[prop(default = None)] error: Option<FormRefusal<AccountField>>,
    #[prop(default = AppPasswordsPanel::default())] app_passwords: AppPasswordsPanel,
    #[prop(default = None)] hardcover: Option<HardcoverView>,
) -> impl IntoView {
    let marks = |field| FormRefusal::marks(error.as_ref(), field, FORM_ERROR_ID);
    let (current_marks, new_marks, confirm_marks) = (
        marks(AccountField::CurrentPassword),
        marks(AccountField::NewPassword),
        marks(AccountField::ConfirmPassword),
    );

    view! {
        <PageShell lang=lang title=lang.account_page_title().to_string()>
            <SiteFrame lang=lang return_to=return_to width=FrameWidth::Narrow>
                <h1 class="page-title">{lang.account_page_title()}</h1>
                <main id="main" tabindex="-1" class="page-main">
                    {password_changed.then(|| view! { <SuccessNotice message=lang.account_password_changed().to_string() /> })}
                    <section class="section-card">
                        <h2 class="section-title">
                            <Icon name=IconName::Account />
                            {user.username.clone()}
                            <span class=role_badge_class(user.role)>{lang.role_name(user.role)}</span>
                        </h2>
                        <p class="field-desc">{lang.account_opds_note()}</p>
                    </section>

                    <AppPasswordsSection panel=app_passwords username=user.username.clone() lang=lang />

                    {hardcover.map(|view| view! { <HardcoverSection view=view lang=lang /> })}

                    <section class="section-card">
                        <h2 class="section-title">{lang.account_change_password_title()}</h2>
                        {error.as_ref().map(|refusal| view! { <ErrorNotice message=refusal.message.clone() id=FORM_ERROR_ID /> })}
                        <form action=ACCOUNT_PASSWORD_PATH method="post">
                            <input type="hidden" name="username" value=user.username autocomplete="username" />
                            <div class="form-grid">
                                <div class="form-group">
                                    <label for="current-password">{lang.account_current_password()}</label>
                                    <input
                                        type="password"
                                        id="current-password"
                                        name="current_password"
                                        required
                                        autocomplete="current-password"
                                        aria-invalid=current_marks.aria_invalid()
                                        aria-describedby=current_marks.described_by()
                                        autofocus=current_marks.autofocus()
                                        class="form-control"
                                    />
                                </div>
                                <div class="form-group">
                                    <label for="new-password">{lang.account_new_password()}</label>
                                    <input
                                        type="password"
                                        id="new-password"
                                        name="new_password"
                                        required
                                        minlength=PASSWORD_MIN_CHARS
                                        maxlength=PASSWORD_MAX_CHARS
                                        autocomplete="new-password"
                                        aria-invalid=new_marks.aria_invalid()
                                        aria-describedby=new_marks.described_by()
                                        autofocus=new_marks.autofocus()
                                        class="form-control"
                                    />
                                </div>
                                <div class="form-group">
                                    <label for="confirm-password">{lang.account_confirm_password()}</label>
                                    <input
                                        type="password"
                                        id="confirm-password"
                                        name="confirm_password"
                                        required
                                        minlength=PASSWORD_MIN_CHARS
                                        maxlength=PASSWORD_MAX_CHARS
                                        autocomplete="new-password"
                                        aria-invalid=confirm_marks.aria_invalid()
                                        aria-describedby=confirm_marks.described_by()
                                        autofocus=confirm_marks.autofocus()
                                        class="form-control"
                                    />
                                </div>
                            </div>
                            <p class="field-desc">{lang.account_change_password_hint()}</p>
                            <button type="submit" class="btn btn-primary user-form-submit">
                                <Icon name=IconName::Check />
                                {lang.account_change_password_btn()}
                            </button>
                        </form>
                    </section>
                </main>
            </SiteFrame>
        </PageShell>
    }
}

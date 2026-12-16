use crate::components::form_notice::{ErrorNotice, FormRefusal, SuccessNotice, FORM_ERROR_ID};
use crate::components::page_shell::PageShell;
use crate::components::settings_header::{SettingsFrame, SettingsTab};
use crate::i18n::Language;
use domain::{User, UserRole};
use islands::{DeleteButton, Icon, IconName};
use leptos::prelude::*;
use uuid::Uuid;

pub const USERS_SETTINGS_PATH: &str = "/settings/users";
pub const ACCOUNT_PATH: &str = "/account";
pub const PASSWORD_MIN_CHARS: &str = "6";
pub const PASSWORD_MAX_CHARS: &str = "128";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserDraft {
    pub username: String,
    pub role: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserField {
    Username,
    Password,
    Role,
}

pub fn role_badge_class(role: UserRole) -> &'static str {
    match role {
        UserRole::Admin => "device-kind-badge badge-kobo",
        UserRole::Member => "device-kind-badge badge-generic",
    }
}

#[component]
fn RoleOptions(lang: Language, selected: UserRole) -> impl IntoView {
    [UserRole::Member, UserRole::Admin]
        .into_iter()
        .map(|role| {
            view! {
                <option value=role.to_string() selected=role == selected>{lang.role_name(role)}</option>
            }
        })
        .collect_view()
}

#[component]
fn UserCard(user: User, actor_id: Uuid, lang: Language) -> impl IntoView {
    let id = user.id.to_string();
    let is_self = user.id == actor_id;
    let created = format!(
        "{}{}",
        lang.users_created_on(),
        user.created_at.format("%d/%m/%Y")
    );
    let role_select_id = format!("user-role-{id}");
    let password_input_id = format!("user-password-{id}");
    let password_label = lang.users_new_password_label(&user.username);
    let delete_confirm = lang.users_delete_confirm(&user.username);
    let manage = if is_self {
        view! {
            <div class="device-actions">
                <a href=ACCOUNT_PATH class="btn btn-ghost btn-sm">
                    <Icon name=IconName::Account />
                    {lang.users_own_account_link()}
                </a>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="user-card-forms">
                <form action=format!("{USERS_SETTINGS_PATH}/{id}/role") method="post" class="user-inline-form">
                    <label for=role_select_id.clone() class="visually-hidden">{lang.role_label()}</label>
                    <select id=role_select_id name="role" class="form-control">
                        <RoleOptions lang=lang selected=user.role />
                    </select>
                    <button type="submit" class="btn btn-ghost btn-sm">{lang.users_change_role_btn()}</button>
                </form>
                <form action=format!("{USERS_SETTINGS_PATH}/{id}/password") method="post" class="user-inline-form">
                    <label for=password_input_id.clone() class="visually-hidden">{password_label}</label>
                    <input
                        type="password"
                        id=password_input_id
                        name="password"
                        required
                        minlength=PASSWORD_MIN_CHARS
                        maxlength=PASSWORD_MAX_CHARS
                        autocomplete="new-password"
                        placeholder=lang.account_new_password()
                        class="form-control"
                    />
                    <button type="submit" class="btn btn-ghost btn-sm">{lang.users_reset_password_btn()}</button>
                </form>
                <form action=format!("{USERS_SETTINGS_PATH}/{id}/delete") method="post" class="device-actions">
                    <DeleteButton
                        message=delete_confirm
                        label=lang.delete().to_string()
                        class="btn btn-danger btn-sm".to_string()
                        aria_label=Some(format!("{} {}", lang.delete(), user.username))
                    />
                </form>
            </div>
        }
        .into_any()
    };

    view! {
        <div class="device-card" data-user-id=id>
            <div class="device-card-header">
                <div class="device-title-row">
                    <h3 class="device-name">{user.username.clone()}</h3>
                    <span class=role_badge_class(user.role)>{lang.role_name(user.role)}</span>
                </div>
                {is_self.then(|| view! { <span class="device-kind-badge badge-generic">{lang.users_you()}</span> })}
                <span class="device-date">{created}</span>
            </div>
            {manage}
        </div>
    }
}

#[component]
pub fn UsersPage(
    users: Vec<User>,
    actor_id: Uuid,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = USERS_SETTINGS_PATH.to_string())] return_to: String,
    #[prop(default = None)] status: Option<String>,
    #[prop(default = None)] error: Option<FormRefusal<UserField>>,
    #[prop(default = UserDraft::default())] draft: UserDraft,
) -> impl IntoView {
    let marks = |field| FormRefusal::marks(error.as_ref(), field, FORM_ERROR_ID);
    let (username_marks, password_marks, role_marks) = (
        marks(UserField::Username),
        marks(UserField::Password),
        marks(UserField::Role),
    );
    let draft_role = if draft.role == UserRole::Admin.to_string() {
        UserRole::Admin
    } else {
        UserRole::Member
    };
    let notice = status.as_deref().and_then(|code| lang.users_notice(code));
    let cards = users
        .into_iter()
        .map(|user| view! { <UserCard user=user actor_id=actor_id lang=lang /> })
        .collect_view();

    view! {
        <PageShell lang=lang title=format!("{} • {}", lang.users_page_title(), lang.settings())>
            <SettingsFrame lang=lang active=SettingsTab::Users return_to=return_to>
                <main id="main" tabindex="-1" class="page-main">
                    {notice.map(|message| view! { <SuccessNotice message=message.to_string() /> })}
                    {error.as_ref().map(|refusal| view! { <ErrorNotice message=refusal.message.clone() id=FORM_ERROR_ID /> })}
                    <section class="section-card">
                        <h2 class="section-title">
                            <Icon name=IconName::Account />
                            {lang.users_list_title()}
                        </h2>
                        <div class="devices-grid users-grid">{cards}</div>
                    </section>

                    <section class="section-card">
                        <h2 class="section-title">
                            <Icon name=IconName::Add />
                            {lang.users_add_title()}
                        </h2>
                        <form action=USERS_SETTINGS_PATH method="post">
                            <div class="form-grid">
                                <div class="form-group">
                                    <label for="new-user-name">{lang.username_label()}</label>
                                    <input
                                        type="text"
                                        id="new-user-name"
                                        name="username"
                                        value=draft.username
                                        required
                                        minlength="3"
                                        maxlength="50"
                                        autocomplete="off"
                                        aria-invalid=username_marks.aria_invalid()
                                        aria-describedby=username_marks.described_by()
                                        autofocus=username_marks.autofocus()
                                        class="form-control"
                                    />
                                </div>
                                <div class="form-group">
                                    <label for="new-user-password">{lang.password_label()}</label>
                                    <input
                                        type="password"
                                        id="new-user-password"
                                        name="password"
                                        required
                                        minlength=PASSWORD_MIN_CHARS
                                        maxlength=PASSWORD_MAX_CHARS
                                        autocomplete="new-password"
                                        aria-invalid=password_marks.aria_invalid()
                                        aria-describedby=password_marks.described_by()
                                        autofocus=password_marks.autofocus()
                                        class="form-control"
                                    />
                                </div>
                                <div class="form-group">
                                    <label for="new-user-role">{lang.role_label()}</label>
                                    <select
                                        id="new-user-role"
                                        name="role"
                                        class="form-control"
                                        aria-invalid=role_marks.aria_invalid()
                                        aria-describedby=role_marks.described_by()
                                        autofocus=role_marks.autofocus()
                                    >
                                        <RoleOptions lang=lang selected=draft_role />
                                    </select>
                                </div>
                            </div>
                            <p class="field-desc">{lang.role_hint()}</p>
                            <p class="field-desc">{lang.users_add_hint()}</p>
                            <button type="submit" class="btn btn-primary user-form-submit">
                                <Icon name=IconName::Check />
                                {lang.users_add_btn()}
                            </button>
                        </form>
                    </section>
                </main>
            </SettingsFrame>
        </PageShell>
    }
}

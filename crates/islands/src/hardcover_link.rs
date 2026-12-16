use crate::browser::window;
use crate::http::get_json;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use std::time::Duration;

const POLL_EVERY: Duration = Duration::from_secs(3);
const LINK_STATE_URL: &str = "/api/hardcover/link";

#[derive(Deserialize)]
struct LinkView {
    state: String,
}

fn reload_account() {
    if let Some(window) = window() {
        let _ = window.location().reload();
    }
}

fn poll_link_state() {
    set_timeout(
        || {
            spawn_local(async {
                match get_json::<LinkView>(LINK_STATE_URL, "").await {
                    Ok(view) if view.state == "waiting" => poll_link_state(),
                    _ => reload_account(),
                }
            })
        },
        POLL_EVERY,
    );
}

#[island]
pub fn HardcoverLinkWatcher() -> impl IntoView {
    Effect::new(move |_| poll_link_state());
}

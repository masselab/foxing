use leptos::prelude::*;

#[derive(Clone, PartialEq)]
pub struct SendRequest {
    pub file_id: String,
    pub title: String,
    pub sequence: u64,
}

struct Bus {
    send_requests: ArcRwSignal<Option<SendRequest>>,
    sent_files: ArcRwSignal<Vec<String>>,
}

thread_local! {
    static BUS: Bus = Bus {
        send_requests: ArcRwSignal::new(None),
        sent_files: ArcRwSignal::new(Vec::new()),
    };
}

pub fn send_requests() -> ArcRwSignal<Option<SendRequest>> {
    BUS.with(|bus| bus.send_requests.clone())
}

pub fn sent_files() -> ArcRwSignal<Vec<String>> {
    BUS.with(|bus| bus.sent_files.clone())
}

pub fn request_send(file_id: String, title: String) {
    let requests = send_requests();
    let sequence =
        requests.with_untracked(|current| current.as_ref().map_or(0, |r| r.sequence + 1));
    requests.set(Some(SendRequest {
        file_id,
        title,
        sequence,
    }));
}

pub fn mark_sent(file_id: &str) {
    sent_files().update(|files| {
        if !files.iter().any(|known| known == file_id) {
            files.push(file_id.to_string());
        }
    });
}

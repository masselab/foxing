use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowedDelivery {
    pub delivery_id: String,
    pub file_id: String,
    pub book_title: String,
    pub recipient: String,
    pub recipient_email: String,
}

#[derive(Clone, PartialEq)]
pub struct SendRequest {
    pub file_id: String,
    pub title: String,
    pub sequence: u64,
}

struct Bus {
    send_requests: ArcRwSignal<Option<SendRequest>>,
    sent_files: ArcRwSignal<Vec<String>>,
    started_deliveries: ArcRwSignal<Option<FollowedDelivery>>,
}

thread_local! {
    static BUS: Bus = Bus {
        send_requests: ArcRwSignal::new(None),
        sent_files: ArcRwSignal::new(Vec::new()),
        started_deliveries: ArcRwSignal::new(None),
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

pub fn started_deliveries() -> ArcRwSignal<Option<FollowedDelivery>> {
    BUS.with(|bus| bus.started_deliveries.clone())
}

pub fn follow_delivery(delivery: FollowedDelivery) {
    started_deliveries().set(Some(delivery));
}

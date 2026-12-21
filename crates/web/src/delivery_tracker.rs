use moka::sync::Cache;
use serde::Serialize;
use std::time::Duration;
use uuid::Uuid;

const REMEMBERED_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const MOST_REMEMBERED: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeliveryProgress {
    Sending,
    Sent,
    Failed { status: u16 },
}

#[derive(Clone)]
struct TrackedDelivery {
    sender: Uuid,
    progress: DeliveryProgress,
}

#[derive(Clone)]
pub struct DeliveryTracker {
    deliveries: Cache<Uuid, TrackedDelivery>,
}

impl Default for DeliveryTracker {
    fn default() -> Self {
        Self {
            deliveries: Cache::builder()
                .max_capacity(MOST_REMEMBERED)
                .time_to_live(REMEMBERED_FOR)
                .build(),
        }
    }
}

impl DeliveryTracker {
    pub fn start(&self, sender: Uuid) -> Uuid {
        let id = Uuid::new_v4();
        self.deliveries.insert(
            id,
            TrackedDelivery {
                sender,
                progress: DeliveryProgress::Sending,
            },
        );
        id
    }

    pub fn finish(&self, id: Uuid, sender: Uuid, progress: DeliveryProgress) {
        self.deliveries
            .insert(id, TrackedDelivery { sender, progress });
    }

    pub fn progress_seen_by(&self, id: Uuid, viewer: Uuid) -> Option<DeliveryProgress> {
        self.deliveries
            .get(&id)
            .filter(|delivery| delivery.sender == viewer)
            .map(|delivery| delivery.progress)
    }
}

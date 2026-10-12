mod send_deadline;
mod shares;

pub use send_deadline::{deadline_body, detached_chunks};
pub use shares::{DocumentRenderGate, RenderReservation, StreamShare, StreamShareGate};

use crate::routes::reader_content::ReaderGrant;
use domain::SessionId;
use infrastructure::reader::ReaderLimits;
use std::time::Duration;
use uuid::Uuid;

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReaderClient {
    Session(SessionId),
    Account(Uuid),
    Grant(ReaderGrant),
    Anonymous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReaderQuotas {
    pub archive: ReaderLimits,
    pub render_budget_bytes: u64,
    pub render_share_bytes: u64,
    pub streams_per_client: usize,
    pub send_idle_timeout: Duration,
}

impl ReaderQuotas {
    pub const DEFAULT: Self = Self {
        archive: ReaderLimits::DEFAULT,
        render_budget_bytes: 192 * MIB,
        render_share_bytes: 48 * MIB,
        streams_per_client: 16,
        send_idle_timeout: Duration::from_secs(30),
    };
}

impl Default for ReaderQuotas {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone)]
pub struct ReaderGates {
    pub documents: DocumentRenderGate,
    pub streams: StreamShareGate,
    pub send_idle_timeout: Duration,
}

impl ReaderGates {
    pub fn new(quotas: &ReaderQuotas) -> Self {
        Self {
            documents: DocumentRenderGate::new(
                quotas.render_budget_bytes,
                quotas.render_share_bytes,
                quotas.archive.queue_timeout,
            ),
            streams: StreamShareGate::new(quotas.streams_per_client, quotas.archive.queue_timeout),
            send_idle_timeout: quotas.send_idle_timeout,
        }
    }
}

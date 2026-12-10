mod send_deadline;
mod shares;

pub use send_deadline::{deadline_body, detached_chunks, SendPace};
pub use shares::{
    DocumentRenderGate, MemoryBudget, RenderReservation, StreamShare, StreamShareGate,
    RENDER_UNIT_BYTES,
};

use infrastructure::reader::ReaderLimits;
use uuid::Uuid;

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReaderClient {
    Account(Uuid),
    Anonymous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReaderQuotas {
    pub archive: ReaderLimits,
    pub render_budget_bytes: u64,
    pub render_share_bytes: u64,
    pub streams_per_client: usize,
    pub send_pace: SendPace,
    pub media_send_pace: SendPace,
}

impl ReaderQuotas {
    pub const DEFAULT: Self = Self {
        archive: ReaderLimits::DEFAULT,
        render_budget_bytes: 192 * MIB,
        render_share_bytes: 48 * MIB,
        streams_per_client: 16,
        send_pace: SendPace::DEFAULT,
        media_send_pace: SendPace::MEDIA,
    };
}

impl Default for ReaderQuotas {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone)]
pub struct ReaderGates {
    pub memory: MemoryBudget,
    pub documents: DocumentRenderGate,
    pub streams: StreamShareGate,
    pub send_pace: SendPace,
    pub media_send_pace: SendPace,
}

impl ReaderGates {
    pub fn new(quotas: &ReaderQuotas) -> Self {
        let memory = MemoryBudget::new(quotas.render_budget_bytes);
        Self {
            documents: DocumentRenderGate::new(
                &memory,
                quotas.render_share_bytes,
                quotas.archive.queue_timeout,
            ),
            streams: StreamShareGate::new(
                &memory,
                quotas.streams_per_client,
                quotas.archive.queue_timeout,
            ),
            memory,
            send_pace: quotas.send_pace,
            media_send_pace: quotas.media_send_pace,
        }
    }
}

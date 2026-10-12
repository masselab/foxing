use super::ReaderClient;
use domain::DomainError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{AcquireError, OwnedSemaphorePermit, Semaphore};

const RENDER_UNIT_BYTES: u64 = 1024 * 1024;
const RENDER_COPIES: u64 = 3;

struct ShareTable {
    per_client: usize,
    holders: Mutex<HashMap<ReaderClient, Arc<Semaphore>>>,
}

impl ShareTable {
    fn new(per_client: usize) -> Arc<Self> {
        Arc::new(Self {
            per_client,
            holders: Mutex::new(HashMap::new()),
        })
    }

    fn semaphore_for(&self, client: &ReaderClient) -> Arc<Semaphore> {
        let mut holders = self.holders.lock().unwrap_or_else(PoisonError::into_inner);
        holders.retain(|_, semaphore| Arc::strong_count(semaphore) > 1);
        holders
            .entry(client.clone())
            .or_insert_with(|| Arc::new(Semaphore::new(self.per_client)))
            .clone()
    }
}

fn busy(queue_timeout: Duration) -> DomainError {
    DomainError::ServiceBusy {
        retry_after_seconds: queue_timeout.as_secs().max(1),
    }
}

fn closed(error: AcquireError) -> DomainError {
    DomainError::Internal(format!("Reader permits are closed: {error}"))
}

pub struct RenderReservation {
    _client_share: OwnedSemaphorePermit,
    _server_budget: OwnedSemaphorePermit,
}

#[derive(Clone)]
pub struct DocumentRenderGate {
    server_budget: Arc<Semaphore>,
    client_shares: Arc<ShareTable>,
    share_units: u32,
    queue_timeout: Duration,
}

impl DocumentRenderGate {
    pub fn new(budget_bytes: u64, share_bytes: u64, queue_timeout: Duration) -> Self {
        let total_units = units_of(budget_bytes);
        let share_units = units_of(share_bytes).min(total_units);
        Self {
            server_budget: Arc::new(Semaphore::new(total_units as usize)),
            client_shares: ShareTable::new(share_units as usize),
            share_units,
            queue_timeout,
        }
    }

    pub async fn reserve(&self, client: &ReaderClient, document_bytes: u64) -> Result<RenderReservation, DomainError> {
        let wanted = document_bytes
            .saturating_mul(RENDER_COPIES)
            .div_ceil(RENDER_UNIT_BYTES)
            .clamp(1, u64::from(self.share_units)) as u32;
        let client_share = self.client_shares.semaphore_for(client);
        let server_budget = self.server_budget.clone();
        tokio::time::timeout(self.queue_timeout, async move {
            let client_share = client_share.acquire_many_owned(wanted).await.map_err(closed)?;
            let server_budget = server_budget.acquire_many_owned(wanted).await.map_err(closed)?;
            Ok(RenderReservation {
                _client_share: client_share,
                _server_budget: server_budget,
            })
        })
        .await
        .map_err(|_| busy(self.queue_timeout))?
    }
}

fn units_of(bytes: u64) -> u32 {
    u32::try_from((bytes / RENDER_UNIT_BYTES).max(1)).unwrap_or(u32::MAX)
}

pub struct StreamShare {
    _client_share: OwnedSemaphorePermit,
}

#[derive(Clone)]
pub struct StreamShareGate {
    client_shares: Arc<ShareTable>,
    queue_timeout: Duration,
}

impl StreamShareGate {
    pub fn new(streams_per_client: usize, queue_timeout: Duration) -> Self {
        Self {
            client_shares: ShareTable::new(streams_per_client.max(1)),
            queue_timeout,
        }
    }

    pub async fn admit(&self, client: &ReaderClient) -> Result<StreamShare, DomainError> {
        let client_share = self.client_shares.semaphore_for(client);
        let permit = tokio::time::timeout(self.queue_timeout, client_share.acquire_owned())
            .await
            .map_err(|_| busy(self.queue_timeout))?
            .map_err(closed)?;
        Ok(StreamShare {
            _client_share: permit,
        })
    }
}

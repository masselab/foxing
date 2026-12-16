use super::ReaderClient;
use domain::DomainError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{AcquireError, OwnedSemaphorePermit, Semaphore};

pub const RENDER_UNIT_BYTES: u64 = 64 * 1024;
const RENDER_COPIES: u64 = 3;
const STREAM_HOLD_BYTES: u64 = 256 * 1024;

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

#[derive(Clone)]
pub struct MemoryBudget {
    permits: Arc<Semaphore>,
    units: u32,
}

impl MemoryBudget {
    pub fn new(bytes: u64) -> Self {
        let units = units_of(bytes);
        Self {
            permits: Arc::new(Semaphore::new(units as usize)),
            units,
        }
    }

    pub fn available_bytes(&self) -> u64 {
        self.permits.available_permits() as u64 * RENDER_UNIT_BYTES
    }

    pub async fn reserve_up_to(&self, bytes: u64) -> Result<OwnedSemaphorePermit, DomainError> {
        let units = units_of(bytes).min((self.units / 2).max(1));
        self.permits
            .clone()
            .acquire_many_owned(units)
            .await
            .map_err(closed)
    }
}

pub struct RenderReservation {
    client_share: OwnedSemaphorePermit,
    server_budget: OwnedSemaphorePermit,
}

impl RenderReservation {
    pub fn bytes(&self) -> u64 {
        self.client_share.num_permits() as u64 * RENDER_UNIT_BYTES
    }

    pub fn shrink_to(&mut self, bytes: u64) {
        let kept = bytes.div_ceil(RENDER_UNIT_BYTES).max(1) as usize;
        let released = self.client_share.num_permits().saturating_sub(kept);
        drop(self.client_share.split(released));
        drop(self.server_budget.split(released));
    }

    fn merge(&mut self, extra: RenderReservation) {
        self.client_share.merge(extra.client_share);
        self.server_budget.merge(extra.server_budget);
    }
}

#[derive(Clone)]
pub struct DocumentRenderGate {
    server_budget: Arc<Semaphore>,
    client_shares: Arc<ShareTable>,
    share_units: u32,
    queue_timeout: Duration,
}

impl DocumentRenderGate {
    pub fn new(server_budget: &MemoryBudget, share_bytes: u64, queue_timeout: Duration) -> Self {
        let share_units = units_of(share_bytes).min(server_budget.units);
        Self {
            server_budget: server_budget.permits.clone(),
            client_shares: ShareTable::new(share_units as usize),
            share_units,
            queue_timeout,
        }
    }

    pub async fn reserve(
        &self,
        client: &ReaderClient,
        document_bytes: u64,
    ) -> Result<RenderReservation, DomainError> {
        let wanted = document_bytes
            .saturating_mul(RENDER_COPIES)
            .div_ceil(RENDER_UNIT_BYTES)
            .clamp(1, u64::from(self.share_units)) as u32;
        self.acquire(client, wanted).await
    }

    pub async fn cover(
        &self,
        client: &ReaderClient,
        reservation: &mut RenderReservation,
        bytes: u64,
    ) -> Result<(), DomainError> {
        let needed = bytes
            .div_ceil(RENDER_UNIT_BYTES)
            .min(u64::from(self.share_units));
        let held = reservation.client_share.num_permits() as u64;
        if needed > held {
            reservation.merge(self.acquire(client, (needed - held) as u32).await?);
        }
        Ok(())
    }

    async fn acquire(
        &self,
        client: &ReaderClient,
        units: u32,
    ) -> Result<RenderReservation, DomainError> {
        let client_share = self.client_shares.semaphore_for(client);
        let server_budget = self.server_budget.clone();
        tokio::time::timeout(self.queue_timeout, async move {
            let client_share = client_share
                .acquire_many_owned(units)
                .await
                .map_err(closed)?;
            let server_budget = server_budget
                .acquire_many_owned(units)
                .await
                .map_err(closed)?;
            Ok(RenderReservation {
                client_share,
                server_budget,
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
    _server_budget: OwnedSemaphorePermit,
}

#[derive(Clone)]
pub struct StreamShareGate {
    server_budget: Arc<Semaphore>,
    client_shares: Arc<ShareTable>,
    queue_timeout: Duration,
}

impl StreamShareGate {
    pub fn new(
        server_budget: &MemoryBudget,
        streams_per_client: usize,
        queue_timeout: Duration,
    ) -> Self {
        Self {
            server_budget: server_budget.permits.clone(),
            client_shares: ShareTable::new(streams_per_client.max(1)),
            queue_timeout,
        }
    }

    pub async fn admit(&self, client: &ReaderClient) -> Result<StreamShare, DomainError> {
        let client_share = self.client_shares.semaphore_for(client);
        let server_budget = self.server_budget.clone();
        let hold_units = STREAM_HOLD_BYTES.div_ceil(RENDER_UNIT_BYTES) as u32;
        tokio::time::timeout(self.queue_timeout, async move {
            let client_share = client_share.acquire_owned().await.map_err(closed)?;
            let server_budget = server_budget
                .acquire_many_owned(hold_units)
                .await
                .map_err(closed)?;
            Ok(StreamShare {
                _client_share: client_share,
                _server_budget: server_budget,
            })
        })
        .await
        .map_err(|_| busy(self.queue_timeout))?
    }
}

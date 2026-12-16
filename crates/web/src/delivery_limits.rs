use crate::reader_limits::MemoryBudget;
use domain::DomainError;
use governor::clock::{Clock, DefaultClock};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

const SEND_MEMORY_COPIES: u64 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryLimits {
    pub sends_per_hour: NonZeroU32,
    pub concurrent_sends: usize,
    pub queue_timeout: Duration,
}

impl DeliveryLimits {
    pub const DEFAULT_SENDS_PER_HOUR: NonZeroU32 = NonZeroU32::new(20).unwrap();
}

impl Default for DeliveryLimits {
    fn default() -> Self {
        Self {
            sends_per_hour: Self::DEFAULT_SENDS_PER_HOUR,
            concurrent_sends: 2,
            queue_timeout: Duration::from_secs(60),
        }
    }
}

#[derive(Clone)]
pub struct DeliveryGate {
    per_account: Arc<DefaultKeyedRateLimiter<Uuid>>,
    sends: Arc<Semaphore>,
    queue_timeout: Duration,
}

pub struct DeliveryHold {
    _send: OwnedSemaphorePermit,
    _memory: OwnedSemaphorePermit,
}

impl DeliveryGate {
    pub fn new(limits: &DeliveryLimits) -> Self {
        Self {
            per_account: Arc::new(RateLimiter::keyed(Quota::per_hour(limits.sends_per_hour))),
            sends: Arc::new(Semaphore::new(limits.concurrent_sends.max(1))),
            queue_timeout: limits.queue_timeout,
        }
    }

    pub fn admit(&self, account: Uuid) -> Result<(), DomainError> {
        self.per_account.retain_recent();
        self.per_account
            .check_key(&account)
            .map_err(|not_until| DomainError::RateLimited {
                retry_after_seconds: not_until
                    .wait_time_from(DefaultClock::default().now())
                    .as_secs()
                    .max(1),
            })
    }

    pub async fn hold(
        &self,
        file_bytes: u64,
        memory: &MemoryBudget,
    ) -> Result<DeliveryHold, DomainError> {
        let sends = self.sends.clone();
        tokio::time::timeout(self.queue_timeout, async move {
            let send = sends
                .acquire_owned()
                .await
                .map_err(|e| DomainError::Internal(format!("Delivery permits are closed: {e}")))?;
            let memory = memory
                .reserve_up_to(file_bytes.saturating_mul(SEND_MEMORY_COPIES))
                .await?;
            Ok(DeliveryHold {
                _send: send,
                _memory: memory,
            })
        })
        .await
        .map_err(|_| DomainError::ServiceBusy {
            retry_after_seconds: self.queue_timeout.as_secs().max(1),
        })?
    }
}

use application::SyncHardcoverUseCase;
use domain::DeviceAuthorization;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::task::AbortHandle;
use uuid::Uuid;

pub const HARDCOVER_SYNC_INTERVAL: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkState {
    Waiting {
        user_code: String,
        verification_uri: String,
        verification_uri_complete: Option<String>,
    },
    Failed(String),
}

struct Attempt {
    id: u64,
    state: LinkState,
    task: Option<AbortHandle>,
}

#[derive(Default)]
pub struct HardcoverLinks {
    states: Mutex<HashMap<Uuid, Attempt>>,
    next_attempt: Mutex<u64>,
}

impl HardcoverLinks {
    fn states(&self) -> MutexGuard<'_, HashMap<Uuid, Attempt>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self, user_id: Uuid) -> Option<LinkState> {
        self.states()
            .get(&user_id)
            .map(|attempt| attempt.state.clone())
    }

    pub fn forget(&self, user_id: Uuid) {
        if let Some(task) = self
            .states()
            .remove(&user_id)
            .and_then(|attempt| attempt.task)
        {
            task.abort();
        }
    }

    fn start(&self, user_id: Uuid, authorization: &DeviceAuthorization) -> u64 {
        self.forget(user_id);
        let id = {
            let mut next = self
                .next_attempt
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            *next
        };
        self.states().insert(
            user_id,
            Attempt {
                id,
                state: LinkState::Waiting {
                    user_code: authorization.user_code.clone(),
                    verification_uri: authorization.verification_uri.clone(),
                    verification_uri_complete: authorization.verification_uri_complete.clone(),
                },
                task: None,
            },
        );
        id
    }

    fn attach(&self, user_id: Uuid, id: u64, task: AbortHandle) {
        match self.states().get_mut(&user_id) {
            Some(attempt) if attempt.id == id => attempt.task = Some(task),
            _ => task.abort(),
        }
    }

    fn settle(&self, user_id: Uuid, attempt: u64, failure: Option<String>) {
        let mut states = self.states();
        if states
            .get(&user_id)
            .is_some_and(|current| current.id == attempt)
        {
            match failure {
                Some(reason) => {
                    states.insert(
                        user_id,
                        Attempt {
                            id: attempt,
                            state: LinkState::Failed(reason),
                            task: None,
                        },
                    );
                }
                None => {
                    states.remove(&user_id);
                }
            }
        }
    }

    pub fn track(
        self: &Arc<Self>,
        sync: Arc<SyncHardcoverUseCase>,
        user_id: Uuid,
        authorization: DeviceAuthorization,
    ) {
        let attempt = self.start(user_id, &authorization);
        let links = Arc::clone(self);
        let task = tokio::spawn(async move {
            let outcome = sync.finish_link(user_id, &authorization).await;
            let failure = match outcome {
                Ok(_) => {
                    if let Err(error) = sync.sync_all().await {
                        tracing::warn!("Hardcover sync after linking failed: {error}");
                    }
                    None
                }
                Err(error) => Some(error.to_string()),
            };
            links.settle(user_id, attempt, failure);
        });
        self.attach(user_id, attempt, task.abort_handle());
    }
}

pub async fn run_periodic_sync(sync: Arc<SyncHardcoverUseCase>) {
    let mut ticker = tokio::time::interval(HARDCOVER_SYNC_INTERVAL);
    loop {
        ticker.tick().await;
        if let Err(error) = sync.sync_all().await {
            tracing::warn!("Hardcover sync failed: {error}");
        }
    }
}

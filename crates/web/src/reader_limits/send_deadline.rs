use axum::body::Body;
use bytes::{Buf, Bytes};
use domain::StaticByteStream;
use futures_util::{Stream, StreamExt};
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::Instant;

const DETACHED_CHUNK_BYTES: usize = 64 * 1024;

pub fn detached_chunks(content: Bytes) -> StaticByteStream {
    Box::pin(futures_util::stream::unfold(
        content,
        |mut rest| async move {
            if rest.is_empty() {
                return None;
            }
            let chunk = Bytes::copy_from_slice(&rest[..rest.len().min(DETACHED_CHUNK_BYTES)]);
            rest.advance(chunk.len());
            Some((Ok(chunk), rest))
        },
    ))
}

struct InFlight {
    body: StaticByteStream,
    _hold: Box<dyn Send>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendPace {
    pub idle_timeout: Duration,
    pub grace: Duration,
    pub min_bytes_per_second: u64,
}

impl SendPace {
    pub const DEFAULT: Self = Self {
        idle_timeout: Duration::from_secs(30),
        grace: Duration::from_secs(30),
        min_bytes_per_second: 128 * 1024,
    };

    pub const MEDIA: Self = Self {
        min_bytes_per_second: 16 * 1024,
        ..Self::DEFAULT
    };

    fn time_to_send(&self, bytes: u64) -> Duration {
        let millis = u128::from(bytes) * 1000 / u128::from(self.min_bytes_per_second.max(1));
        Duration::from_millis(u64::try_from(millis).unwrap_or(u64::MAX))
    }
}

struct Progress {
    last_poll: Instant,
    sent_bytes: u64,
}

struct SendState {
    in_flight: Mutex<Option<InFlight>>,
    progress: Mutex<Progress>,
    started: Instant,
    pace: SendPace,
}

impl SendState {
    fn deadline(&self) -> Instant {
        let progress = locked(&self.progress);
        let idle_deadline = progress.last_poll + self.pace.idle_timeout;
        let pace_deadline =
            self.started + self.pace.grace + self.pace.time_to_send(progress.sent_bytes);
        idle_deadline.min(pace_deadline)
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn deadline_body(body: StaticByteStream, hold: impl Send + 'static, pace: SendPace) -> Body {
    let started = Instant::now();
    let state = Arc::new(SendState {
        in_flight: Mutex::new(Some(InFlight {
            body,
            _hold: Box::new(hold),
        })),
        progress: Mutex::new(Progress {
            last_poll: started,
            sent_bytes: 0,
        }),
        started,
        pace,
    });
    let watchdog = tokio::spawn(release_when_late(Arc::downgrade(&state)));
    Body::from_stream(DeadlineStream {
        state,
        watchdog,
        finished: false,
    })
}

async fn release_when_late(state: Weak<SendState>) {
    loop {
        let Some(deadline) = state.upgrade().map(|live| live.deadline()) else {
            return;
        };
        tokio::time::sleep_until(deadline).await;
        let Some(live) = state.upgrade() else {
            return;
        };
        if Instant::now() >= live.deadline() {
            let late = locked(&live.in_flight).take();
            drop(late);
            return;
        }
    }
}

struct DeadlineStream {
    state: Arc<SendState>,
    watchdog: JoinHandle<()>,
    finished: bool,
}

impl Stream for DeadlineStream {
    type Item = Result<Bytes, io::Error>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.finished {
            return Poll::Ready(None);
        }
        locked(&this.state.progress).last_poll = Instant::now();
        let mut in_flight = locked(&this.state.in_flight);
        let Some(active) = in_flight.as_mut() else {
            this.finished = true;
            return Poll::Ready(Some(Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "The client did not read the response fast enough",
            ))));
        };
        let polled = active.body.poll_next_unpin(cx);
        match &polled {
            Poll::Ready(Some(Ok(chunk))) => {
                locked(&this.state.progress).sent_bytes += chunk.len() as u64;
            }
            Poll::Ready(None | Some(Err(_))) => {
                *in_flight = None;
                this.finished = true;
            }
            Poll::Pending => {}
        }
        polled
    }
}

impl Drop for DeadlineStream {
    fn drop(&mut self) {
        self.watchdog.abort();
    }
}

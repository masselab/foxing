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
    Box::pin(futures_util::stream::unfold(content, |mut rest| async move {
        if rest.is_empty() {
            return None;
        }
        let chunk = Bytes::copy_from_slice(&rest[..rest.len().min(DETACHED_CHUNK_BYTES)]);
        rest.advance(chunk.len());
        Some((Ok(chunk), rest))
    }))
}

struct InFlight {
    body: StaticByteStream,
    _hold: Box<dyn Send>,
}

struct SendState {
    in_flight: Mutex<Option<InFlight>>,
    deadline: Mutex<Instant>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn deadline_body(body: StaticByteStream, hold: impl Send + 'static, idle_timeout: Duration) -> Body {
    let state = Arc::new(SendState {
        in_flight: Mutex::new(Some(InFlight {
            body,
            _hold: Box::new(hold),
        })),
        deadline: Mutex::new(Instant::now() + idle_timeout),
    });
    let watchdog = tokio::spawn(release_when_idle(Arc::downgrade(&state)));
    Body::from_stream(DeadlineStream {
        state,
        watchdog,
        idle_timeout,
        finished: false,
    })
}

async fn release_when_idle(state: Weak<SendState>) {
    loop {
        let Some(deadline) = state.upgrade().map(|live| *locked(&live.deadline)) else {
            return;
        };
        tokio::time::sleep_until(deadline).await;
        let Some(live) = state.upgrade() else {
            return;
        };
        if Instant::now() >= *locked(&live.deadline) {
            let stalled = locked(&live.in_flight).take();
            drop(stalled);
            return;
        }
    }
}

struct DeadlineStream {
    state: Arc<SendState>,
    watchdog: JoinHandle<()>,
    idle_timeout: Duration,
    finished: bool,
}

impl Stream for DeadlineStream {
    type Item = Result<Bytes, io::Error>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.finished {
            return Poll::Ready(None);
        }
        *locked(&this.state.deadline) = Instant::now() + this.idle_timeout;
        let mut in_flight = locked(&this.state.in_flight);
        let Some(active) = in_flight.as_mut() else {
            this.finished = true;
            return Poll::Ready(Some(Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "The client stopped reading the response",
            ))));
        };
        let polled = active.body.poll_next_unpin(cx);
        if matches!(polled, Poll::Ready(None | Some(Err(_)))) {
            *in_flight = None;
            this.finished = true;
        }
        polled
    }
}

impl Drop for DeadlineStream {
    fn drop(&mut self) {
        self.watchdog.abort();
    }
}

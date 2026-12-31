//! Slow answers: a few bytes at a time, so that the other side keeps waiting. A held visitor costs
//! one connection and a few kilobytes here.

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};

use axum::body::Body;
use bytes::Bytes;
use futures_util::stream;
use tokio::sync::OwnedSemaphorePermit;

use crate::state::App;

const PIECES: usize = 20;

struct Held {
    app: Arc<App>,
    address: String,
    since: Instant,
    rest: Bytes,
    piece: usize,
    pause: Duration,
    _permit: OwnedSemaphorePermit,
}

impl Drop for Held {
    /// Runs when the answer is finished and when the other side hangs up.
    fn drop(&mut self) {
        let seconds = self.since.elapsed().as_secs();
        self.app.metrics.held_seconds.fetch_add(seconds, Relaxed);
        self.app.visitors.held(&self.address, seconds);
    }
}

pub fn body(app: &Arc<App>, address: &str, content: String, seconds: u32) -> Body {
    let content = Bytes::from(content);
    if seconds == 0 || content.is_empty() {
        return Body::from(content);
    }
    // Enough are waiting already: do not let them use up our connections.
    let Ok(permit) = app.slots.clone().try_acquire_owned() else {
        return Body::from(content);
    };
    let held = Held {
        app: app.clone(),
        address: address.into(),
        since: Instant::now(),
        piece: content.len().div_ceil(PIECES),
        rest: content,
        pause: Duration::from_secs(seconds.into()) / PIECES as u32,
        _permit: permit,
    };
    Body::from_stream(stream::unfold(held, |mut held| async move {
        if held.rest.is_empty() {
            return None;
        }
        tokio::time::sleep(held.pause).await;
        let size = held.piece.min(held.rest.len());
        let piece = held.rest.split_to(size);
        Some((Ok::<_, std::convert::Infallible>(piece), held))
    }))
}

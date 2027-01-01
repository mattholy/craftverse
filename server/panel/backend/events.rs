//! One latest-state notification per subscriber. Slow readers skip intermediate
//! changes and reconnects always start with the current authoritative snapshot.
use super::{Result, Shared, error};
use axum::{
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response, Sse, sse::Event},
};
use futures_util::stream;
use std::{convert::Infallible, sync::TryLockError, time::Duration};
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout_at},
};

struct Feed {
    panel: Shared,
    session: String,
    changes: watch::Receiver<()>,
    next_metrics: Instant,
    initial: bool,
}

impl Feed {
    fn authorize(&self) -> Result<bool> {
        let auth = self.panel.auth.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => "busy",
            TryLockError::Poisoned(_) => "failed",
        })?;
        match auth.state(&self.session) {
            "ready" => Ok(auth.token_enabled()),
            "change" => Err("denied"),
            _ => Err("auth"),
        }
    }

    async fn next(&mut self) -> Result<Event> {
        let full = self.initial
            || timeout_at(self.next_metrics, self.changes.changed())
                .await
                .is_ok();
        self.initial = false;
        // Password hashing holds the auth mutex off the simulation thread.
        // Wait without sending stale data or blocking the game.
        let token = loop {
            match self.authorize() {
                Err("busy") => sleep(Duration::from_millis(100)).await,
                result => break result?,
            }
        };
        let game = self.panel.game.lock().map_err(|_| "failed")?;
        let (name, data) = if full || self.changes.has_changed().unwrap_or(false) {
            self.changes.borrow_and_update();
            ("status", self.panel.status(&game, token)?)
        } else {
            ("metrics", game.players.metrics())
        };
        if self.next_metrics <= Instant::now() {
            self.next_metrics = Instant::now() + Duration::from_secs(1);
        }
        Event::default()
            .event(name)
            .json_data(data)
            .map_err(|_| "failed")
    }
}

pub(super) async fn serve(State(panel): State<Shared>, headers: HeaderMap) -> Response {
    let feed = Feed {
        session: panel.session_key(&headers).to_owned(),
        changes: panel.changes.subscribe(),
        panel,
        next_metrics: Instant::now(),
        initial: true,
    };
    if let Err(code) = feed.authorize() {
        return error(code);
    }
    let events = stream::unfold(Some(feed), |feed| async move {
        let mut feed = feed?;
        let (event, next) = match feed.next().await {
            Ok(event) => (event, Some(feed)),
            Err("auth" | "denied") => (Event::default().event("expired").data("{}"), None),
            Err(_) => return None,
        };
        Some((Ok::<_, Infallible>(event), next))
    });
    ([("x-accel-buffering", "no")], Sse::new(events)).into_response()
}

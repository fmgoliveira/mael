//! `WS /api/v1/events`: tells connected clients when to fetch `/changes`.
//!
//! Protocol: the client opens the socket and sends `{"token": "<access token>"}` as its first
//! text message. The server answers with `{"t":"state","state":N}` right away, then again after
//! every change (at most four per second) and `{"t":"account_status",...}` when an account's
//! sync status changes. A ping goes out every 30 seconds; a revoked device is disconnected.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use mael_proto::{AccountId, AccountStatus, EventsAuth, ServerEvent, State as ProtoState};
use mael_store::accounts::list_accounts;

use crate::state::AppState;

/// Close code for failed or revoked authentication.
const CLOSE_UNAUTHORIZED: u16 = 4401;
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const PING_EVERY: Duration = Duration::from_secs(30);
/// Minimum spacing between `state` events: four per second.
const MIN_GAP: Duration = Duration::from_millis(250);

/// The socket route. Authentication happens inside the socket, not with a header, because
/// browsers cannot set headers on WebSocket connections.
pub fn routes() -> Router<AppState> {
    Router::new().route("/events", get(upgrade))
}

async fn upgrade(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(8 * 1024)
        .on_upgrade(move |socket| session(state, socket))
}

async fn close(mut socket: WebSocket, code: u16, reason: &'static str) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        })))
        .await;
}

async fn send(socket: &mut WebSocket, event: &ServerEvent) -> bool {
    match serde_json::to_string(event) {
        Ok(json) => socket.send(Message::Text(json.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn statuses(state: &AppState, user_id: &str) -> HashMap<String, AccountStatus> {
    let Ok(mut conn) = state.store.pool().acquire().await else {
        return HashMap::new();
    };
    list_accounts(&mut conn, user_id)
        .await
        .map(|v| v.into_iter().map(|a| (a.id, a.status)).collect())
        .unwrap_or_default()
}

async fn session(state: AppState, mut socket: WebSocket) {
    // 1. Authenticate with the first message.
    let first = tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await;
    let token = match first {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<EventsAuth>(t.as_str()).ok(),
        _ => None,
    };
    let Some(auth) = token else {
        return close(socket, CLOSE_UNAUTHORIZED, "authentication required").await;
    };
    let Ok(ctx) = state.auth.authenticate(&auth.token).await else {
        return close(socket, CLOSE_UNAUTHORIZED, "invalid token").await;
    };

    // 2. Current state first, so the client can fetch what it missed while disconnected.
    let mut rx = state.store.subscribe();
    let mut known = statuses(&state, &ctx.user_id).await;
    let initial = *rx.borrow_and_update();
    if !send(
        &mut socket,
        &ServerEvent::State {
            state: ProtoState(initial),
        },
    )
    .await
    {
        return;
    }
    let mut last_sent = Instant::now();
    let mut dirty = false;
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING_EVERY, PING_EVERY);

    loop {
        let wait = MIN_GAP.saturating_sub(last_sent.elapsed());
        tokio::select! {
            changed = rx.changed() => {
                if changed.is_err() {
                    break;
                }
                dirty = true;
            }
            () = tokio::time::sleep(wait), if dirty => {
                let current = *rx.borrow_and_update();
                dirty = false;
                last_sent = Instant::now();
                if !state.auth.device_active(&ctx.device_id).await {
                    return close(socket, CLOSE_UNAUTHORIZED, "device revoked").await;
                }
                if !send(&mut socket, &ServerEvent::State { state: ProtoState(current) }).await {
                    break;
                }
                let now = statuses(&state, &ctx.user_id).await;
                for (id, status) in &now {
                    if known.get(id) != Some(status)
                        && !send(
                            &mut socket,
                            &ServerEvent::AccountStatus {
                                account_id: AccountId::new(id.clone()),
                                status: *status,
                            },
                        )
                        .await
                    {
                        return;
                    }
                }
                known = now;
            }
            msg = socket.recv() => match msg {
                None | Some(Err(_) | Ok(Message::Close(_))) => break,
                // Pongs and anything else the client sends are ignored.
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if !state.auth.device_active(&ctx.device_id).await {
                    return close(socket, CLOSE_UNAUTHORIZED, "device revoked").await;
                }
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

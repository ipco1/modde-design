//! The HTTP side: server facts, creating a room, files, and the WebSocket every member edits through.

use crate::assets::{AssetSource, hash_of_id};
use crate::auth::hash_token;
use crate::hub::{ApiError, Hub};
use crate::room_task::{ConnId, Join, OUTGOING_QUEUE, Outgoing, RoomCmd, RoomHandle};
use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use fc_core::access::Role;
use fc_sync::protocol::{
    self, Bye, ByeReason, ClientMessage, CreateRoom, CreatedRoom, Credential, MAX_MESSAGE_BYTES, MAX_QUEUED_SUBMITS,
    MAX_WELCOME_BYTES, PROTOCOL_VERSION, ServerInfo, ServerMessage,
};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot};

/// How long a new connection may stay silent before its first message.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// A ping this often keeps tunnels and proxies from closing a quiet connection.
const PING_EVERY: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct App {
    pub hub: Arc<Hub>,
    /// blake3 of the admin token; the token itself is not kept.
    pub admin_hash: Arc<String>,
    pub public_url: Option<String>,
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/.well-known/modde", get(server_info))
        .route("/rooms", post(create_room).layer(DefaultBodyLimit::max(MAX_WELCOME_BYTES)))
        .route("/rooms/{room}/ws", get(websocket))
        .route("/rooms/{room}/assets/{id}", put(put_asset).layer(DefaultBodyLimit::disable()).get(get_asset))
        .route("/join/{room}", get(join_page))
        .with_state(app)
}

impl axum::response::IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

async fn server_info(State(app): State<App>) -> axum::Json<ServerInfo> {
    axum::Json(ServerInfo {
        name: app.hub.env.name.clone(),
        protocol: PROTOCOL_VERSION,
        workspace_version: fc_core::model::FILE_VERSION,
        capabilities: app.hub.env.capabilities.clone(),
    })
}

/// `Authorization: Bearer <token>` is a member token; `Bearer session:<token>` is a signed-in session.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

fn credential_of(headers: &HeaderMap) -> Result<Credential, ApiError> {
    let token = bearer(headers).ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "send your member token as `Authorization: Bearer <token>`"))?;
    Ok(match token.strip_prefix("session:") {
        Some(session) => Credential::Session { token: session.to_owned() },
        None => Credential::Member { token: token.to_owned() },
    })
}

async fn create_room(State(app): State<App>, headers: HeaderMap, axum::Json(body): axum::Json<CreateRoom>) -> Result<axum::Json<CreatedRoom>, ApiError> {
    match bearer(&headers) {
        Some(token) if hash_token(token) == *app.admin_hash => {}
        _ => return Err(ApiError::new(StatusCode::UNAUTHORIZED, "creating a room needs this server's admin token")),
    }
    app.hub.create_room(body.workspace, body.owner_name.as_deref()).await.map(axum::Json)
}

// ---------------------------------------------------------------- files

async fn put_asset(State(app): State<App>, Path((room, id)): Path<(String, String)>, headers: HeaderMap, body: Body) -> Result<StatusCode, ApiError> {
    let hash = hash_of_id(&id).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "that is not a file id (32 hex characters of its blake3 hash, then an optional extension)"))?;
    if !matches!(app.hub.role_in(&room, credential_of(&headers)?).await?, Role::Owner | Role::Editor) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "only editors and owners can add files"));
    }
    let limits = &app.hub.env.capabilities;
    let assets = app.hub.env.assets.clone();
    let declared = headers.get(header::CONTENT_LENGTH).and_then(|value| value.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
    if declared > limits.max_asset_bytes {
        return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, format!("a file can be at most {} bytes here", limits.max_asset_bytes)));
    }
    let (existing_store, existing_room, existing_id) = (assets.clone(), room.clone(), id.clone());
    let there = tokio::task::spawn_blocking(move || existing_store.get(&existing_room, &existing_id)).await.map_err(internal)?.map_err(internal)?;
    if there.is_some() {
        return Ok(StatusCode::OK);
    }
    let (used_store, used_room) = (assets.clone(), room.clone());
    let used = tokio::task::spawn_blocking(move || used_store.used_bytes(&used_room)).await.map_err(internal)?.map_err(internal)?;
    let too_much_for_room = |size: u64| ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, format!("this room can hold {} bytes of files; adding {size} would pass that", limits.max_room_bytes));
    if used.saturating_add(declared) > limits.max_room_bytes {
        return Err(too_much_for_room(declared));
    }
    // Stream into a temporary file while hashing: a 500 MB video is never held in memory.
    let tmp = assets.upload_dir().join(crate::auth::random_token());
    let received = receive_file(body, &tmp, limits.max_asset_bytes).await;
    let (size, actual) = match received {
        Ok(done) => done,
        Err(error) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(error);
        }
    };
    if actual.get(..hash.len()) != Some(hash) {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "the file does not match the hash in its name"));
    }
    if used.saturating_add(size) > limits.max_room_bytes {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(too_much_for_room(size));
    }
    tokio::task::spawn_blocking(move || assets.put(&room, &id, &tmp)).await.map_err(internal)?.map_err(internal)?;
    Ok(StatusCode::CREATED)
}

/// Writes the body to `path`, at most `max` bytes. Returns its size and blake3 hash (hex).
async fn receive_file(body: Body, path: &std::path::Path, max: u64) -> Result<(u64, String), ApiError> {
    let mut file = tokio::fs::File::create(path).await.map_err(internal)?;
    let mut hasher = blake3::Hasher::new();
    let mut size = 0_u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| ApiError::new(StatusCode::BAD_REQUEST, format!("the upload was cut off: {error}")))?;
        size += chunk.len() as u64;
        if size > max {
            return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, format!("a file can be at most {max} bytes here")));
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(internal)?;
    }
    file.flush().await.map_err(internal)?;
    file.sync_all().await.map_err(internal)?;
    Ok((size, hasher.finalize().to_hex().to_string()))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    eprintln!("internal error: {error}");
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "the server could not do that")
}

async fn get_asset(State(app): State<App>, Path((room, id)): Path<(String, String)>, headers: HeaderMap) -> Result<Response, ApiError> {
    hash_of_id(&id).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "that is not a file id"))?;
    app.hub.role_in(&room, credential_of(&headers)?).await?;
    let assets = app.hub.env.assets.clone();
    let source = tokio::task::spawn_blocking(move || assets.get(&room, &id)).await.map_err(internal)?.map_err(internal)?;
    match source.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no such file"))? {
        AssetSource::Redirect(url) => Ok((StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, url)]).into_response()),
        AssetSource::File(path) => {
            let file = tokio::fs::File::open(&path).await.map_err(internal)?;
            let length = file.metadata().await.map_err(internal)?.len();
            let body = Body::from_stream(tokio_util::io::ReaderStream::new(file));
            // The name is the hash of the content, so the answer never changes.
            Ok((
                [
                    (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
                    (header::CONTENT_LENGTH, length.to_string()),
                    (header::CACHE_CONTROL, "private, max-age=31536000, immutable".to_owned()),
                ],
                body,
            )
                .into_response())
        }
    }
}

// ---------------------------------------------------------------- the join page

fn escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            '\'' => "&#39;".to_owned(),
            other => other.to_string(),
        })
        .collect()
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// A page an invite link can point at: it opens the app, or says where to get it.
async fn join_page(State(app): State<App>, Path(room): Path<String>, Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> Html<String> {
    let host = headers.get(header::HOST).and_then(|value| value.to_str().ok()).unwrap_or("localhost");
    let scheme = headers.get("x-forwarded-proto").and_then(|value| value.to_str().ok()).filter(|scheme| matches!(*scheme, "http" | "https")).unwrap_or("http");
    let server = app.public_url.clone().unwrap_or_else(|| format!("{scheme}://{host}"));
    let invite = query.get("invite").map_or("", String::as_str);
    let link = format!("fc://join?server={}&room={}&invite={}", percent_encode(&server), percent_encode(&room), percent_encode(invite));
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>Join on Modde</title>\
         <body style=\"font:16px system-ui;max-width:32rem;margin:4rem auto;padding:0 1rem\"><h1>You are invited to a Modde project</h1>\
         <p><a href=\"{link}\">Open in Modde</a></p>\
         <p>Nothing happens? Install Modde, then open this page again, or paste this link into the app:</p><p><code>{link}</code></p>",
        link = escape(&link)
    ))
}

// ---------------------------------------------------------------- the WebSocket

static NEXT_CONN: AtomicU64 = AtomicU64::new(1);

async fn websocket(State(app): State<App>, Path(room): Path<String>, upgrade: WebSocketUpgrade) -> Result<Response, ApiError> {
    let handle = app.hub.room(&room).await?.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no such room"))?;
    Ok(upgrade
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| connection(handle, socket)))
}

fn goodbye(reason: ByeReason, message: &str) -> Message {
    let bye = ServerMessage::Bye(Bye { reason, message: message.to_owned() });
    Message::Text(Utf8Bytes::from(protocol::to_text(&bye)))
}

/// The next message from the app, skipping pings. `None` when the connection ended; `Some(Err)` for one that is not
/// a valid message.
async fn next_message(stream: &mut futures_util::stream::SplitStream<WebSocket>) -> Option<Result<ClientMessage, String>> {
    loop {
        match stream.next().await? {
            Ok(Message::Text(text)) => return Some(protocol::parse_client(text.as_str())),
            Ok(Message::Binary(_)) => return Some(Err("messages are text".to_owned())),
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            Ok(Message::Close(_)) | Err(_) => return None,
        }
    }
}

async fn connection(room: RoomHandle, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let first = tokio::time::timeout(HELLO_TIMEOUT, next_message(&mut stream)).await;
    let hello = match first {
        Ok(Some(Ok(ClientMessage::Hello(hello)))) => hello,
        Ok(Some(Ok(_) | Err(_))) | Err(_) => {
            let _ = sink.send(goodbye(ByeReason::BadMessage, "the first message must be a valid hello")).await;
            let _ = sink.close().await;
            return;
        }
        Ok(None) => return,
    };
    let (tx, rx) = mpsc::channel(OUTGOING_QUEUE);
    let writer = tokio::spawn(write_loop(sink, rx));
    let conn: ConnId = NEXT_CONN.fetch_add(1, Ordering::Relaxed);
    let queued = Arc::new(AtomicUsize::new(0));
    let (reply, answer) = oneshot::channel();
    let join = Join { conn, hello, tx: tx.clone(), queued: queued.clone() };
    let joined = match room.tx.send(RoomCmd::Join { join: Box::new(join), reply }).await {
        Ok(()) => answer.await.unwrap_or_else(|_| Err(Bye { reason: ByeReason::ServerStopping, message: "the room is closing".into() })),
        Err(_) => Err(Bye { reason: ByeReason::ServerStopping, message: "the room is closing".into() }),
    };
    if let Err(bye) = joined {
        let _ = tx.send(Outgoing::Bye(bye)).await;
        drop(tx);
        let _ = tokio::time::timeout(Duration::from_secs(5), writer).await;
        return;
    }
    loop {
        match next_message(&mut stream).await {
            None => break,
            Some(Err(reason)) => {
                let _ = tx.send(Outgoing::Bye(Bye { reason: ByeReason::BadMessage, message: reason })).await;
                break;
            }
            Some(Ok(message)) => {
                if matches!(message, ClientMessage::Submit(_)) && queued.fetch_add(1, Ordering::Relaxed) >= MAX_QUEUED_SUBMITS {
                    let _ = tx.send(Outgoing::Bye(Bye { reason: ByeReason::BadMessage, message: "too many changes are waiting for the server".into() })).await;
                    break;
                }
                if room.tx.send(RoomCmd::Client { conn, message }).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = room.tx.send(RoomCmd::Leave { conn }).await;
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(5), writer).await;
}

/// Sends what the room queues, a ping now and then, and closes the socket after a `Bye`.
async fn write_loop(mut sink: futures_util::stream::SplitSink<WebSocket, Message>, mut queue: mpsc::Receiver<Outgoing>) {
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            outgoing = queue.recv() => match outgoing {
                Some(Outgoing::Text(text)) => {
                    if sink.send(Message::Text(Utf8Bytes::from(text.as_ref()))).await.is_err() {
                        break;
                    }
                }
                Some(Outgoing::Bye(bye)) => {
                    let _ = sink.send(goodbye(bye.reason, &bye.message)).await;
                    break;
                }
                None => break,
            },
            _ = ping.tick() => {
                if sink.send(Message::Ping(axum::body::Bytes::new())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = sink.close().await;
}

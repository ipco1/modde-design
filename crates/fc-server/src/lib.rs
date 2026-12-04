//! The live collaboration server for Modde (design: `docs/design/collab-server.md`).
//!
//! It serves rooms over WebSocket (`/rooms/<room>/ws`, the messages are `fc_sync::protocol`), creates a room from an
//! uploaded project, and stores files by content hash. It is the same program on a VPS, as a child process of the
//! app ("Host on this computer"), and as modde.design, which only swaps the three plug-ins in [`Plugins`]:
//!
//! | Plug-in | Job | Open implementation |
//! |:--|:--|:--|
//! | [`auth::Auth`] | credential → identity, invite links | [`auth::InviteAuth`] |
//! | [`store::RoomStore`] | snapshot, operation log, members | [`store::FolderStore`] |
//! | [`assets::AssetStore`] | files by hash | [`assets::FolderAssets`] |
//!
//! Start it with [`start`]; read its address from [`RunningServer`]. The binary prints the address as its first
//! line of standard output, a [`fc_sync::protocol::Listening`] object.

pub mod assets;
pub mod auth;
mod cli;
pub mod config;
mod http;
mod hub;
mod room_task;
pub mod store;

pub use cli::run_cli;
use fc_sync::protocol::{Listening, PROTOCOL_VERSION};
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use config::Config;

/// The three plug-ins that make a server self-hosted or modde.design.
pub struct Plugins {
    pub auth: Arc<dyn auth::Auth>,
    pub store: Arc<dyn store::RoomStore>,
    pub assets: Arc<dyn assets::AssetStore>,
}

impl Plugins {
    /// Invite links, a folder per room, files in the room's folder, all under `data_dir`.
    pub fn self_hosted(data_dir: &Path) -> io::Result<Plugins> {
        std::fs::create_dir_all(data_dir)?;
        Ok(Plugins {
            auth: Arc::new(auth::InviteAuth::open(data_dir.join("auth.json"))?),
            store: Arc::new(store::FolderStore::open(data_dir)?),
            assets: Arc::new(assets::FolderAssets::open(data_dir)?),
        })
    }
}

/// A server that is listening.
pub struct RunningServer {
    addr: SocketAddr,
    admin_token: String,
    admin_token_was_made_up: bool,
    public_url: Option<String>,
    hub: Arc<hub::Hub>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<io::Result<()>>,
}

/// Binds the address in `config` and starts serving.
pub async fn start(config: Config, plugins: Plugins) -> io::Result<RunningServer> {
    let admin_token_was_made_up = config.admin_token.is_none();
    let admin_token = config.admin_token.clone().unwrap_or_else(auth::random_token);
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    let addr = listener.local_addr()?;
    let env = Arc::new(room_task::Env {
        name: config.name.clone(),
        capabilities: config.capabilities.clone(),
        max_rooms: config.max_rooms,
        auth: plugins.auth,
        store: plugins.store,
        assets: plugins.assets,
    });
    let hub = Arc::new(hub::Hub::new(env));
    let app = http::App {
        hub: hub.clone(),
        admin_hash: Arc::new(auth::hash_token(&admin_token)),
        public_url: config.public_url.clone(),
    };
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, http::router(app)).with_graceful_shutdown(async move {
        let _ = stopped.await;
    });
    let task = tokio::spawn(async move { server.await });
    Ok(RunningServer { addr, admin_token, admin_token_was_made_up, public_url: config.public_url, hub, stop: Some(stop), task })
}

impl RunningServer {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Where the server answers on this computer, e.g. `http://127.0.0.1:41233`.
    pub fn url(&self) -> String {
        let ip = if self.addr.ip().is_unspecified() { std::net::Ipv4Addr::LOCALHOST.into() } else { self.addr.ip() };
        format!("http://{}", SocketAddr::new(ip, self.addr.port()))
    }

    /// What `POST /rooms` needs as its bearer token.
    pub fn admin_token(&self) -> &str {
        &self.admin_token
    }

    /// The line the binary prints once it listens.
    pub fn listening(&self) -> Listening {
        Listening {
            event: "listening".to_owned(),
            url: self.url(),
            port: self.addr.port(),
            public_url: self.public_url.clone(),
            admin_token: self.admin_token_was_made_up.then(|| self.admin_token.clone()),
            protocol: PROTOCOL_VERSION,
        }
    }

    /// Says goodbye to every member, saves every room and stops listening.
    pub async fn shutdown(mut self) {
        self.hub.shutdown().await;
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if tokio::time::timeout(Duration::from_secs(5), &mut self.task).await.is_err() {
            self.task.abort();
        }
    }
}

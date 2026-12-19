//! Agent of Manager for Nextcloud: the API server on a Unix socket, the
//! DSM gateway and the root helper, in one program.

#![forbid(unsafe_code)]

pub mod app;
pub mod auth;
pub mod cgi;
pub mod drift;
pub mod engine;
pub mod helper;
pub mod helper_client;
pub mod jobs;
pub mod localdsm;
pub mod openapi;
pub mod push;
pub mod remote;
pub mod safe_fs;
pub mod server;
pub mod state;
pub mod task_script;
pub mod zones;

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

/// Accepts connections only from the package's own account (and root).
pub struct PeerCheckedListener {
    inner: tokio::net::UnixListener,
    uid: u32,
}

impl PeerCheckedListener {
    pub fn new(inner: tokio::net::UnixListener) -> Self {
        Self { inner, uid: rustix::process::getuid().as_raw() }
    }
}

impl axum::serve::Listener for PeerCheckedListener {
    type Io = tokio::net::UnixStream;
    type Addr = tokio::net::unix::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            match self.inner.accept().await {
                Ok((stream, addr)) => match stream.peer_cred() {
                    Ok(cred) if cred.uid() == self.uid || cred.uid() == 0 => return (stream, addr),
                    _ => continue,
                },
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// Serves the API on the socket until the process is stopped.
pub async fn serve(app: Arc<app::App>, socket: &std::path::Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(socket);
    if let Some(dir) = socket.parent() {
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let listener = tokio::net::UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    axum::serve(PeerCheckedListener::new(listener), server::router(app)).await
}

//! The agent's side of the root helper: one request per connection.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use ncm_core::protocol::{Request, Response};

/// Socket of the helper (created by the root task).
pub fn socket_path() -> PathBuf {
    std::env::var_os("NCM_HELPER_SOCKET").map_or_else(|| PathBuf::from("/run/ncm-helper/helper.sock"), PathBuf::from)
}

#[derive(Debug, thiserror::Error)]
pub enum HelperError {
    #[error("helper not reachable: {0}")]
    Unreachable(String),
    #[error("helper answered badly: {0}")]
    Protocol(String),
    #[error("{code}")]
    Failed { code: String, log: String },
}

impl HelperError {
    pub fn code(&self) -> String {
        match self {
            Self::Unreachable(_) => "helper-unreachable".into(),
            Self::Protocol(_) => "helper-protocol".into(),
            Self::Failed { code, .. } => code.clone(),
        }
    }

    pub fn log(&self) -> String {
        match self {
            Self::Failed { log, .. } => log.clone(),
            other => other.to_string(),
        }
    }
}

/// Sends a request and waits up to `timeout` for the answer.
pub fn call(request: &Request, timeout: Duration) -> Result<serde_json::Value, HelperError> {
    let response = call_raw(request, timeout)?;
    if response.ok {
        Ok(response.data)
    } else {
        Err(HelperError::Failed { code: response.error, log: response.log })
    }
}

pub fn call_raw(request: &Request, timeout: Duration) -> Result<Response, HelperError> {
    let mut stream = UnixStream::connect(socket_path()).map_err(|e| HelperError::Unreachable(e.to_string()))?;
    stream.set_read_timeout(Some(timeout)).map_err(|e| HelperError::Unreachable(e.to_string()))?;
    stream.set_write_timeout(Some(Duration::from_secs(30))).map_err(|e| HelperError::Unreachable(e.to_string()))?;
    let mut line = serde_json::to_vec(request).map_err(|e| HelperError::Protocol(e.to_string()))?;
    line.push(b'\n');
    stream.write_all(&line).map_err(|e| HelperError::Unreachable(e.to_string()))?;
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    reader.read_line(&mut answer).map_err(|e| HelperError::Unreachable(e.to_string()))?;
    serde_json::from_str(&answer).map_err(|e| HelperError::Protocol(e.to_string()))
}

/// Async wrapper for the server.
pub async fn ask(request: Request, timeout: Duration) -> Result<serde_json::Value, HelperError> {
    tokio::task::spawn_blocking(move || call(&request, timeout))
        .await
        .map_err(|e| HelperError::Protocol(e.to_string()))?
}

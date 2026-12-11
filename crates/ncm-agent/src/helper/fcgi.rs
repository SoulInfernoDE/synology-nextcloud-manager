//! A minimal FastCGI client: asks the running PHP-FPM pool for its real
//! settings and memory use (the command line has other values).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const VERSION: u8 = 1;
const BEGIN_REQUEST: u8 = 1;
const END_REQUEST: u8 = 3;
const PARAMS: u8 = 4;
const STDIN: u8 = 5;
const STDOUT: u8 = 6;
const RESPONDER: u16 = 1;

fn record(kind: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in content.chunks(65_535).chain(std::iter::once(&[][..]).filter(|_| content.is_empty())) {
        let len = u16::try_from(chunk.len()).unwrap_or(u16::MAX);
        let pad = (8 - (chunk.len() % 8)) % 8;
        out.extend_from_slice(&[VERSION, kind, 0, 1]);
        out.extend_from_slice(&len.to_be_bytes());
        out.push(u8::try_from(pad).unwrap_or(0));
        out.push(0);
        out.extend_from_slice(chunk);
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    out
}

fn name_value(name: &str, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for len in [name.len(), value.len()] {
        if len < 128 {
            out.push(u8::try_from(len).unwrap_or(0));
        } else {
            let l = u32::try_from(len).unwrap_or(0) | 0x8000_0000;
            out.extend_from_slice(&l.to_be_bytes());
        }
    }
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(value.as_bytes());
    out
}

/// Runs `script` in the pool behind `socket` and returns the body.
pub fn request(socket: &str, script: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
    let mut msg = record(BEGIN_REQUEST, &[(RESPONDER >> 8) as u8, (RESPONDER & 0xff) as u8, 0, 0, 0, 0, 0, 0]);
    let mut params = Vec::new();
    for (k, v) in [
        ("SCRIPT_FILENAME", script),
        ("SCRIPT_NAME", "/ncm-probe.php"),
        ("REQUEST_METHOD", "GET"),
        ("SERVER_PROTOCOL", "HTTP/1.1"),
        ("GATEWAY_INTERFACE", "CGI/1.1"),
        ("REMOTE_ADDR", "127.0.0.1"),
        ("SERVER_NAME", "localhost"),
        ("QUERY_STRING", ""),
    ] {
        params.extend(name_value(k, v));
    }
    msg.extend(record(PARAMS, &params));
    msg.extend(record(PARAMS, &[]));
    msg.extend(record(STDIN, &[]));
    stream.write_all(&msg).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    loop {
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).map_err(|e| e.to_string())?;
        let len = usize::from(u16::from_be_bytes([header[4], header[5]]));
        let pad = usize::from(header[6]);
        let mut content = vec![0u8; len + pad];
        stream.read_exact(&mut content).map_err(|e| e.to_string())?;
        match header[1] {
            STDOUT => out.extend_from_slice(&content[..len]),
            END_REQUEST => break,
            _ => {}
        }
        if out.len() > 1 << 20 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    // Strip the CGI headers.
    Ok(text.split_once("\r\n\r\n").map_or(text.clone(), |(_, body)| body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_padded() {
        let r = record(PARAMS, b"abc");
        assert_eq!(r.len() % 8, 0);
        assert_eq!(&r[4..6], &[0, 3]);
        let empty = record(PARAMS, &[]);
        assert_eq!(empty.len(), 8);
    }

    #[test]
    fn long_values() {
        let v = "x".repeat(300);
        let nv = name_value("A", &v);
        assert_eq!(nv[0], 1);
        assert_eq!(nv[1] & 0x80, 0x80);
    }
}

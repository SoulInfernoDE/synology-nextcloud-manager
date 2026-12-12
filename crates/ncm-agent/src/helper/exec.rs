//! Running programs: always with an argument list, never through a shell,
//! with a time limit and capped output.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Most output kept per stream.
const CAP: usize = 256 * 1024;

/// How long to wait for the rest of the output once the program has ended.
/// A service it started may keep the output open for as long as it runs.
const DRAIN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == Some(0) && !self.timed_out
    }

    /// Both streams, for logs.
    pub fn text(&self) -> String {
        let mut t = self.stdout.clone();
        if !self.stderr.is_empty() {
            if !t.is_empty() {
                t.push('\n');
            }
            t.push_str(&self.stderr);
        }
        t
    }
}

/// How to run a program.
#[derive(Debug, Clone, Default)]
pub struct Run<'a> {
    pub program: &'a str,
    pub args: Vec<String>,
    pub cwd: Option<&'a str>,
    /// Run as this uid/gid (the helper runs as root).
    pub user: Option<(u32, u32)>,
    pub env: Vec<(String, String)>,
    pub stdin: Option<Vec<u8>>,
    pub timeout: Duration,
}

impl<'a> Run<'a> {
    pub fn new(program: &'a str, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self { program, args: args.into_iter().map(Into::into).collect(), timeout: Duration::from_secs(120), ..Self::default() }
    }

    #[must_use]
    pub fn timeout(mut self, seconds: u64) -> Self {
        self.timeout = Duration::from_secs(seconds);
        self
    }

    #[must_use]
    pub fn cwd(mut self, dir: &'a str) -> Self {
        self.cwd = Some(dir);
        self
    }

    #[must_use]
    pub fn user(mut self, uid: u32, gid: u32) -> Self {
        self.user = Some((uid, gid));
        self
    }

    #[must_use]
    pub fn stdin(mut self, data: Vec<u8>) -> Self {
        self.stdin = Some(data);
        self
    }

    pub fn run(&self) -> Output {
        let mut cmd = Command::new(self.program);
        cmd.args(&self.args)
            .env_clear()
            .env("PATH", "/usr/syno/sbin:/usr/syno/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LANG", "C.UTF-8")
            // A group of its own: the time limit ends its children too.
            .process_group(0)
            .stdin(if self.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        if let Some(dir) = self.cwd {
            cmd.current_dir(dir);
        }
        if let Some((uid, gid)) = self.user {
            // std drops the supplementary groups when it changes the uid as root.
            cmd.uid(uid).gid(gid).env("HOME", "/tmp");
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return Output { status: None, stderr: e.to_string(), ..Output::default() },
        };
        if let (Some(data), Some(mut input)) = (self.stdin.clone(), child.stdin.take()) {
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = input.write_all(&data);
            });
        }
        let out = Reader::start(child.stdout.take());
        let err = Reader::start(child.stderr.take());
        let start = Instant::now();
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s.code(),
                Ok(None) if start.elapsed() > self.timeout => {
                    let _ = rustix::process::kill_process_group(rustix::process::Pid::from_child(&child), rustix::process::Signal::KILL);
                    let _ = child.kill();
                    timed_out = true;
                    break child.wait().ok().and_then(|s| s.code());
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break None,
            }
        };
        let until = Instant::now() + DRAIN;
        Output { status, stdout: out.text(until), stderr: err.text(until), timed_out }
    }
}

/// Collects one output stream in the background.
struct Reader {
    buf: Arc<Mutex<Vec<u8>>>,
    ended: mpsc::Receiver<()>,
}

impl Reader {
    fn start(stream: Option<impl Read + Send + 'static>) -> Self {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let (done, ended) = mpsc::channel();
        if let Some(mut stream) = stream {
            let buf = Arc::clone(&buf);
            std::thread::spawn(move || {
                let mut chunk = [0u8; 8192];
                // Reads on after the cap, so the program never blocks.
                while let Ok(n @ 1..) = stream.read(&mut chunk) {
                    let mut b = buf.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = CAP.saturating_sub(b.len());
                    b.extend_from_slice(&chunk[..n.min(room)]);
                }
                let _ = done.send(());
            });
        }
        Self { buf, ended }
    }

    /// The output up to its end, or what arrived by `until`.
    fn text(&self, until: Instant) -> String {
        let _ = self.ended.recv_timeout(until.saturating_duration_since(Instant::now()));
        String::from_utf8_lossy(&self.buf.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

/// The JSON object a Synology tool prints after its log lines.
pub fn json_after_logs(text: &str) -> Option<serde_json::Value> {
    // The object starts at the beginning of a line; anything after it (other
    // log lines) is ignored.
    let start = if text.starts_with('{') { 0 } else { text.find("\n{")? + 1 };
    serde_json::Deserializer::from_str(&text[start..]).into_iter::<serde_json::Value>().next()?.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_with_arguments_not_a_shell() {
        let out = Run::new("/bin/echo", ["a;b", "$(id)"]).run();
        assert!(out.ok());
        assert_eq!(out.stdout.trim(), "a;b $(id)");
    }

    #[test]
    fn time_limit() {
        let out = Run::new("/bin/sleep", ["5"]).timeout(1).run();
        assert!(out.timed_out);
        assert!(!out.ok());
    }

    #[test]
    fn time_limit_ends_children_too() {
        // The shell's child keeps the output open after the shell is gone.
        let start = Instant::now();
        let out = Run::new("/bin/sh", ["-c", "echo started; sleep 20; echo late"]).timeout(1).run();
        assert!(out.timed_out);
        assert_eq!(out.stdout.trim(), "started");
        assert!(start.elapsed() < Duration::from_secs(8), "{:?}", start.elapsed());
    }

    #[test]
    fn a_service_left_running_does_not_hold_the_answer() {
        let start = Instant::now();
        let out = Run::new("/bin/sh", ["-c", "sleep 20 & echo ok"]).timeout(15).run();
        assert!(out.ok());
        assert_eq!(out.stdout.trim(), "ok");
        assert!(start.elapsed() < Duration::from_secs(8), "{:?}", start.elapsed());
    }

    #[test]
    fn reads_synology_output() {
        let text = "[Line 295] Exec WebAPI: x\n{\n \"success\" : true\n}\n";
        assert_eq!(json_after_logs(text).unwrap()["success"], true);
        let trailing = "{\n \"success\" : true\n}\n[Line 1] more log\n";
        assert_eq!(json_after_logs(trailing).unwrap()["success"], true);
    }
}

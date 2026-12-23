//! The log viewer: reads logs page by page, copies and empties Nextcloud's.
//!
//! The folder of Nextcloud's log belongs to the web server's account, which
//! could put links there. So every file is opened below an open folder
//! without following links, and only a regular file with a single name that
//! belongs to that account (or root) is read; only the account's own file is
//! emptied.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use ncm_api::{InstanceKind, LogFile, LogFiles, LogLine, LogPage};
use ncm_core::logs::Source;
use ncm_core::logview::{Filter, PAGE, is_copy, matches, render};
use ncm_core::protocol::InstanceRef;
use serde_json::{Value, json};

use super::exec::Run;
use super::{observe, ops, sys};
use crate::safe_fs;

const APACHE: &str = "/var/packages/WebStation/var/log/apache24_error_log";
const NGINX: &str = "/var/log/nginx/error.log";
const CHUNK: u64 = 1 << 20;
/// A longer line is read in pieces.
const MAX_LINE: u64 = 8 << 20;
/// Read for one page at most; the answer says where to go on.
const BUDGET: u64 = 64 << 20;

/// Nextcloud's log: its open folder, name and the account that writes it.
struct NcLog {
    dir: OwnedFd,
    name: String,
    owner: u32,
}

impl NcLog {
    fn open(&self, name: &str, write: bool) -> Result<std::fs::File, String> {
        let file = safe_fs::open_file_at(self.dir.as_fd(), OsStr::new(name), write).map_err(|e| missing(&e))?;
        let m = file.metadata().map_err(|e| e.to_string())?;
        let ours = m.uid() == self.owner || (m.uid() == 0 && !write);
        if ours && m.nlink() == 1 { Ok(file) } else { Err("log-refused".into()) }
    }
}

fn missing(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::NotFound { "log-missing".into() } else { "log-refused".into() }
}

fn nextcloud_log(i: &InstanceRef) -> Result<NcLog, String> {
    let code = "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode(['f'=>$CONFIG['logfile']??(($CONFIG['datadirectory']??'').'/nextcloud.log'),'t'=>$CONFIG['log_type']??'file']);";
    let out = observe::php_code(i, code, 30);
    let v: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("log-config")?;
    if !matches!(v["t"].as_str(), Some("file" | "owncloud")) {
        return Err("log-not-file".into());
    }
    let path = PathBuf::from(v["f"].as_str().unwrap_or_default());
    let name = path.file_name().and_then(OsStr::to_str).filter(|n| ncm_core::logview::valid_copy(n)).ok_or("log-refused")?.to_string();
    let parent = path.parent().filter(|p| p.is_absolute()).ok_or("log-refused")?;
    if i.kind == InstanceKind::Native {
        let owner = sys::user("http").ok_or("no-http-user")?.0;
        let real = std::fs::canonicalize(parent).map_err(|e| missing(&e))?;
        return Ok(NcLog { dir: safe_fs::open_dir_nofollow(&real).map_err(|e| missing(&e))?, name, owner });
    }
    // In a container: the folder of the NAS that is mounted there.
    let out = Run::new("/usr/local/bin/docker", ["inspect", "--format", "{{json .Mounts}}", &i.container]).timeout(30).run();
    let mounts: Vec<Value> = serde_json::from_str(out.stdout.trim()).map_err(|_| "log-missing")?;
    let (source, rest) = mount_of(&mounts, parent).ok_or("log-missing")?;
    let real = std::fs::canonicalize(source).map_err(|e| missing(&e))?;
    let root = safe_fs::open_dir_nofollow(&real).map_err(|e| missing(&e))?;
    let dir = safe_fs::open_dir_beneath(root, &rest).map_err(|e| missing(&e))?;
    Ok(NcLog { dir, name, owner: ncm_core::config::compose::WWW_DATA_UID })
}

/// The mounted folder that holds `path` of a container, and the rest below it.
fn mount_of(mounts: &[Value], path: &Path) -> Option<(PathBuf, PathBuf)> {
    mounts
        .iter()
        .filter_map(|m| {
            let to = Path::new(m.get("Destination")?.as_str()?);
            let rest = path.strip_prefix(to).ok()?;
            Some((to.components().count(), PathBuf::from(m.get("Source")?.as_str()?), rest.to_path_buf()))
        })
        .max_by_key(|(depth, ..)| *depth)
        .map(|(_, source, rest)| (source, rest))
}

fn web_log(id: &str, i: &InstanceRef) -> Option<(PathBuf, Source)> {
    match id {
        "apache" => Some((APACHE.into(), Source::Apache)),
        "nginx" => Some((NGINX.into(), Source::Nginx)),
        "php-fpm" if !i.php.is_empty() => Some((format!("/var/log/php{}-fpm.log", i.php.replace('.', "")).into(), Source::PhpFpm)),
        _ => None,
    }
}

/// The logs there are.
pub fn files(i: &InstanceRef) -> Result<Value, String> {
    let mut list = Vec::new();
    let mut add = |id: String, kind: &str, m: &std::fs::Metadata| {
        list.push(LogFile { id, kind: kind.into(), size: m.len(), modified: u64::try_from(m.mtime()).unwrap_or(0) });
    };
    let mut problem = String::new();
    match nextcloud_log(i) {
        Ok(log) => {
            match log.open(&log.name, false).and_then(|f| f.metadata().map_err(|e| e.to_string())) {
                Ok(m) => add("nextcloud".into(), "nextcloud", &m),
                Err(e) => problem = e,
            }
            let mut names: Vec<String> = safe_fs::names_in(log.dir.as_fd(), 4096)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|n| is_copy(&log.name, n) && !n.ends_with(".part"))
                .collect();
            names.sort_by(|a, b| b.cmp(a));
            for name in names.into_iter().take(200) {
                if let Ok(m) = log.open(&name, false).and_then(|f| f.metadata().map_err(|e| e.to_string())) {
                    let kind = if name == format!("{}.1", log.name) { "rotated" } else { "copy" };
                    add(format!("copy:{name}"), kind, &m);
                }
            }
        }
        Err(e) => problem = e.split(':').next().unwrap_or_default().to_string(),
    }
    for id in ["nginx", "apache", "php-fpm"] {
        if i.kind == InstanceKind::Native
            && let Some(m) = web_log(id, i).and_then(|(p, _)| std::fs::metadata(p).ok())
        {
            add(id.into(), id, &m);
        }
    }
    serde_json::to_value(LogFiles { files: list, problem }).map_err(|e| e.to_string())
}

/// One page of a log, the newest entry first.
pub fn read(i: &InstanceRef, id: &str, before: Option<u64>, level: u8, search: &str, names: bool) -> Result<Value, String> {
    let filter = Filter { level, search: search.trim().to_lowercase(), names, offset: ops::clock_offset() };
    let (mut file, source, packed) = if let Some((path, source)) = web_log(id, i) {
        (std::fs::File::open(path).map_err(|e| missing(&e))?, source, false)
    } else {
        let log = nextcloud_log(i)?;
        let name = id.strip_prefix("copy:").unwrap_or(&log.name);
        if id != "nextcloud" && !is_copy(&log.name, name) {
            return Err("log-refused".into());
        }
        (log.open(name, false)?, Source::Nextcloud, name.ends_with(".gz"))
    };
    let page = if packed {
        packed_page(&mut BufReader::new(MultiGzDecoder::new(BufReader::new(file))), before, source, &filter)
    } else {
        plain_page(&mut file, before, source, &filter, CHUNK, BUDGET)
    };
    serde_json::to_value(page.map_err(|e| format!("log-unreadable: {e}"))?).map_err(|e| e.to_string())
}

/// Reads backwards from `before` (or the end).
fn plain_page<F: Read + Seek>(
    file: &mut F,
    before: Option<u64>,
    source: Source,
    filter: &Filter,
    chunk: u64,
    budget: u64,
) -> io::Result<LogPage> {
    let len = file.seek(SeekFrom::End(0))?;
    let mut end = before.unwrap_or(len).min(len);
    let mut entries: Vec<LogLine> = Vec::new();
    let mut read = 0;
    while end > 0 && entries.len() < PAGE && read < budget {
        // A piece that starts at the start of a line.
        let mut size = chunk.min(end);
        let (buf, first) = loop {
            file.seek(SeekFrom::Start(end - size))?;
            let mut buf = vec![0; usize::try_from(size).unwrap_or(0)];
            file.read_exact(&mut buf)?;
            if size == end || size >= MAX_LINE {
                break (buf, 0);
            }
            match buf[..buf.len() - 1].iter().position(|b| *b == b'\n') {
                Some(p) => break (buf, p + 1),
                None => size = (size * 4).min(end).min(MAX_LINE),
            }
        };
        let mut stop = buf.len();
        while stop > first && entries.len() < PAGE {
            let body = if buf[stop - 1] == b'\n' { stop - 1 } else { stop };
            let start = buf[first..body].iter().rposition(|b| *b == b'\n').map_or(first, |p| first + p + 1);
            let line = String::from_utf8_lossy(&buf[start..body]);
            if matches(source, &line, filter) {
                entries.push(render(source, &line, filter));
            }
            stop = start;
        }
        read += (buf.len() - stop) as u64;
        end = end - size + stop as u64;
    }
    Ok(LogPage { entries, next: (end > 0).then_some(end) })
}

/// A packed file can only be read from its start: keeps the last matches.
fn packed_page<R: BufRead>(file: &mut R, before: Option<u64>, source: Source, filter: &Filter) -> io::Result<LogPage> {
    let mut last: VecDeque<(u64, String)> = VecDeque::new();
    let (mut at, mut more) = (0u64, false);
    let mut line = Vec::new();
    while before.is_none_or(|b| at < b) {
        line.clear();
        let n = file.by_ref().take(MAX_LINE).read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\n', '\r']);
        if matches(source, text, filter) {
            last.push_back((at, text.to_string()));
            if last.len() > PAGE {
                last.pop_front();
                more = true;
            }
        }
        at += n as u64;
    }
    let next = last.front().filter(|_| more).map(|(at, _)| *at);
    Ok(LogPage { entries: last.iter().rev().map(|(_, l)| render(source, l, filter)).collect(), next })
}

/// Empties Nextcloud's log, after a packed copy next to it if wanted. The
/// file stays the same one: owner, mode and Nextcloud's writing go on.
pub fn clear(i: &InstanceRef, backup: bool) -> Result<Value, String> {
    clear_log(&nextcloud_log(i)?, backup, ncm_core::now())
}

fn clear_log(log: &NcLog, backup: bool, now: u64) -> Result<Value, String> {
    let mut file = log.open(&log.name, true)?;
    let m = file.metadata().map_err(|e| e.to_string())?;
    let mut copy = String::new();
    let size = if backup && m.len() > 0 {
        copy = format!("{}-{now}.gz", log.name);
        let part = format!("{copy}.part");
        let done = pack(log, &mut file, &part, (m.uid(), m.gid()))
            .and_then(|n| safe_fs::rename_new_at(log.dir.as_fd(), OsStr::new(&part), OsStr::new(&copy)).map(|()| n));
        match done {
            Ok(n) => n,
            Err(e) => {
                let _ = safe_fs::unlink_at(log.dir.as_fd(), OsStr::new(&part));
                return Err(format!("log-copy-failed: {e}"));
            }
        }
    } else {
        m.len()
    };
    file.set_len(0).map_err(|e| format!("log-clear-failed: {e}"))?;
    Ok(json!({ "size": size, "copy": copy }))
}

/// Packs the open log and answers its size.
fn pack(log: &NcLog, file: &mut std::fs::File, name: &str, owner: (u32, u32)) -> io::Result<u64> {
    let out = safe_fs::create_new_at(log.dir.as_fd(), OsStr::new(name), 0o600)?;
    safe_fs::set_owner_mode(out.as_fd(), Some(owner), 0o600)?;
    let mut gz = GzEncoder::new(out, flate2::Compression::new(5));
    file.seek(SeekFrom::Start(0))?;
    // Reads to the end, entries that came meanwhile included.
    let size = io::copy(file, &mut gz)?;
    let mut out = gz.finish()?;
    out.flush()?;
    out.sync_all()?;
    Ok(size)
}

/// Deletes one copy.
pub fn delete(i: &InstanceRef, name: &str) -> Result<Value, String> {
    delete_copy(&nextcloud_log(i)?, name)
}

fn delete_copy(log: &NcLog, name: &str) -> Result<Value, String> {
    if !is_copy(&log.name, name) {
        return Err("log-refused".into());
    }
    log.open(name, false)?;
    safe_fs::unlink_at(log.dir.as_fd(), OsStr::new(name)).map_err(|e| missing(&e))?;
    Ok(json!({ "removed": name }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize) -> String {
        format!(
            "{{\"level\":{},\"time\":\"2026-12-10T10:00:00+00:00\",\"app\":\"a\",\"message\":\"entry {n} {}\"}}\n",
            n % 5,
            "x".repeat(n % 90)
        )
    }

    fn all(mut page: impl FnMut(Option<u64>) -> LogPage) -> Vec<String> {
        let (mut out, mut before) = (Vec::new(), None);
        loop {
            let p = page(before);
            assert!(p.entries.len() <= PAGE);
            out.extend(p.entries.into_iter().map(|e| e.message.split(' ').nth(1).unwrap().to_string()));
            let Some(next) = p.next else { return out };
            assert!(before.is_none_or(|b| next < b), "goes on");
            before = Some(next);
        }
    }

    fn log(dir: &Path) -> NcLog {
        let owner = std::fs::metadata(dir).unwrap().uid();
        NcLog { dir: safe_fs::open_dir_nofollow(dir).unwrap(), name: "nextcloud.log".into(), owner }
    }

    #[test]
    fn pages_hold_every_entry_once() {
        let text: String = (0..537).map(line).collect();
        let newest_first: Vec<String> = (0..537).rev().map(|n| n.to_string()).collect();
        let f = Filter::default();
        // Pieces smaller than a line, about a line and larger, small budgets too.
        for (chunk, budget) in [(7, 50), (120, 1000), (4096, 1 << 20)] {
            let got = all(|b| plain_page(&mut io::Cursor::new(&text), b, Source::Nextcloud, &f, chunk, budget).unwrap());
            assert_eq!(got, newest_first, "{chunk}");
        }
        let got = all(|b| packed_page(&mut io::Cursor::new(&text), b, Source::Nextcloud, &f).unwrap());
        assert_eq!(got, newest_first);
        // Only errors and worse, both ways alike.
        let f = Filter { level: 3, ..f };
        let wanted: Vec<String> = (0..537).rev().filter(|n| n % 5 >= 3).map(|n| n.to_string()).collect();
        assert_eq!(all(|b| plain_page(&mut io::Cursor::new(&text), b, Source::Nextcloud, &f, 300, 5000).unwrap()), wanted);
        assert_eq!(all(|b| packed_page(&mut io::Cursor::new(&text), b, Source::Nextcloud, &f).unwrap()), wanted);
        // An empty log, one without a last newline, one shorter than before.
        let page = |t: &str, b| plain_page(&mut io::Cursor::new(t), b, Source::Nextcloud, &Filter::default(), CHUNK, BUDGET).unwrap();
        assert_eq!(page("", None), LogPage { entries: Vec::new(), next: None });
        assert_eq!(page(line(1).trim_end(), Some(9999)).entries.len(), 1);
    }

    #[test]
    fn empties_the_same_file_after_a_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nextcloud.log");
        let text: String = (0..300).map(line).collect();
        std::fs::write(&path, &text).unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        // Nextcloud has it open meanwhile.
        let mut writer = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        let log = log(tmp.path());
        let r = clear_log(&log, true, 1_766_000_000).unwrap();
        assert_eq!(r, json!({ "size": text.len(), "copy": "nextcloud.log-1766000000.gz" }));
        writer.write_all(line(1).as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), line(1), "goes on at the start");
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode);
        let copy = tmp.path().join("nextcloud.log-1766000000.gz");
        assert_eq!(std::fs::metadata(&copy).unwrap().mode() & 0o777, 0o600);
        let mut back = String::new();
        MultiGzDecoder::new(std::fs::File::open(&copy).unwrap()).read_to_string(&mut back).unwrap();
        assert_eq!(back, text);
        // A copy that cannot be made leaves the log alone.
        assert!(clear_log(&log, true, 1_766_000_000).unwrap_err().starts_with("log-copy-failed"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), line(1));
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 2, "nothing half done stays");
        clear_log(&log, false, 1).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        delete_copy(&log, "nextcloud.log-1766000000.gz").unwrap();
        assert!(!copy.exists());
        assert_eq!(delete_copy(&log, "nextcloud.log").unwrap_err(), "log-refused");
        assert_eq!(delete_copy(&log, "nextcloud.log.1").unwrap_err(), "log-missing");
    }

    #[test]
    fn links_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("other");
        std::fs::write(&other, "keep me").unwrap();
        let path = tmp.path().join("nextcloud.log");
        std::os::unix::fs::symlink(&other, &path).unwrap();
        let log = log(tmp.path());
        assert_eq!(clear_log(&log, false, 1).unwrap_err(), "log-refused");
        std::fs::remove_file(&path).unwrap();
        std::fs::hard_link(&other, &path).unwrap();
        assert_eq!(clear_log(&log, false, 1).unwrap_err(), "log-refused");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep me");
    }

    #[test]
    fn finds_the_mounted_folder() {
        let m = [
            json!({ "Source": "/volume1/docker/nc/html", "Destination": "/var/www/html" }),
            json!({ "Source": "/volume1/nc-data", "Destination": "/var/www/html/data" }),
        ];
        let found = |p: &str| mount_of(&m, Path::new(p)).map(|(s, r)| (s.display().to_string(), r.display().to_string()));
        assert_eq!(found("/var/www/html/data"), Some(("/volume1/nc-data".into(), String::new())));
        assert_eq!(found("/var/www/html/logs"), Some(("/volume1/docker/nc/html".into(), "logs".into())));
        assert_eq!(found("/var/log"), None);
    }
}

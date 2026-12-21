//! A Redis or database the user runs in a container of their own: putting
//! single values into its settings on request.
//!
//! The values go where the service already gets its settings from: the start
//! command in the Compose file, or a configuration file of the NAS the
//! container reads. Everything else in those files stays byte for byte: the
//! edited file is parsed again and may differ in the command only.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

use crate::config::{blocks, guard};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnKind {
    Redis,
    Database,
}

/// Values in the order they are written, with the names the service uses.
pub type Values = Vec<(String, String)>;

/// Why the manager cannot put the values in; each is a locale key.
pub type Reason = &'static str;

/// File the manager adds to a folder of MariaDB settings.
pub const CNF_NAME: &str = "zz-nextcloud-manager.cnf";

/// What `docker inspect` says about the container, as far as it matters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnContainer {
    /// What runs before the command, from the image or the Compose file.
    pub entrypoint: Vec<String>,
    /// Arguments after the entrypoint.
    pub command: Vec<String>,
    /// Folder a relative path in the command starts from.
    pub workdir: String,
    /// Folders and files of the NAS: (path on the NAS, path inside).
    pub binds: Vec<(String, String)>,
    pub project: String,
    pub service: String,
    pub config_files: Vec<String>,
}

/// Where the values go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The start command of the service in this Compose file.
    Command { file: String },
    /// A block at the end of a configuration file the container reads.
    Block { file: String },
    /// A file of the manager's own in a folder the container reads.
    Own { file: String },
}

impl Place {
    pub fn file(&self) -> &str {
        match self {
            Self::Command { file } | Self::Block { file } | Self::Own { file } => file,
        }
    }
}

const REDIS_PROGRAMS: &[&str] = &["redis-server", "valkey-server"];

const REDIS_POLICIES: &[&str] =
    &["noeviction", "allkeys-lru", "volatile-lru", "allkeys-lfu", "volatile-lfu", "allkeys-random", "volatile-random", "volatile-ttl"];

/// The only database settings the manager puts into someone else's server.
const DATABASE_KEYS: &[&str] = &[
    "innodb_buffer_pool_size",
    "max_connections",
    "max_allowed_packet",
    "transaction_isolation",
    "tmp_table_size",
    "max_heap_table_size",
    "log_bin",
    "binlog_format",
    "skip_log_bin",
    "binlog_expire_logs_seconds",
    "slow_query_log",
    "log_queries_not_using_indexes",
    "character_set_server",
    "collation_server",
];

/// Reads the lines a guide shows (`key value` or `key = value`).
pub fn parse_lines(text: &str) -> Values {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(" = ").or_else(|| l.trim().split_once(' '))?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

/// Whether these are values the manager may set, and nothing else.
pub fn valid_values(kind: OwnKind, values: &Values) -> bool {
    if values.is_empty() || values.len() > 16 {
        return false;
    }
    match kind {
        OwnKind::Redis => values.iter().all(|(k, v)| match k.as_str() {
            "maxmemory" => {
                let digits = v.trim_end_matches(['k', 'm', 'g', 'b']);
                !digits.is_empty()
                    && digits.len() <= 12
                    && digits.bytes().all(|b| b.is_ascii_digit())
                    && ["", "kb", "mb", "gb"].contains(&&v[digits.len()..])
            }
            "maxmemory-policy" => REDIS_POLICIES.contains(&v.as_str()),
            _ => false,
        }),
        OwnKind::Database => {
            values.iter().all(|(k, _)| DATABASE_KEYS.contains(&k.as_str())) && guard::mariadb_cnf(&cnf_section(values)).is_ok()
        }
    }
}

fn cnf_section(values: &Values) -> String {
    let lines: String = values.iter().map(|(k, v)| format!("{k} = {v}\n")).collect();
    format!("[mysqld]\n{lines}")
}

/// `--innodb-buffer-pool-size` and `--innodb_buffer_pool_size` are the same.
fn option_name(word: &str) -> Option<String> {
    let name = word.strip_prefix("--")?.split('=').next()?;
    Some(name.to_ascii_lowercase().replace('_', "-"))
}

fn same_option(word: &str, key: &str) -> bool {
    option_name(word).is_some_and(|n| n == key.replace('_', "-"))
}

/// The words that add a value to a command.
fn option_words(kind: OwnKind, key: &str, value: &str) -> Vec<String> {
    match kind {
        OwnKind::Redis => vec![format!("--{key}"), value.to_string()],
        OwnKind::Database if key.starts_with("skip_") => vec![format!("--{}", key.replace('_', "-"))],
        OwnKind::Database => vec![format!("--{}={value}", key.replace('_', "-"))],
    }
}

/// One change of a list of words.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Edit {
    Replace(usize, String),
    Append(String),
}

/// What has to change in the words of a command: a value that is there is
/// replaced, one that is missing goes to the end.
fn edits(kind: OwnKind, words: &[String], values: &Values) -> Result<Vec<Edit>, Reason> {
    let mut out = Vec::new();
    for (key, value) in values {
        let mut found = false;
        for (i, word) in words.iter().enumerate().filter(|(_, w)| same_option(w, key)) {
            found = true;
            if let Some((name, _)) = word.split_once('=') {
                out.push(Edit::Replace(i, format!("{name}={value}")));
            } else if words.get(i + 1).is_some_and(|n| !n.starts_with("--")) {
                out.push(Edit::Replace(i + 1, value.clone()));
            } else if !key.starts_with("skip_") {
                return Err("own-problem-command");
            }
        }
        if !found {
            out.extend(option_words(kind, key, value).into_iter().map(Edit::Append));
        }
    }
    Ok(out)
}

fn edited(words: &[String], edits: &[Edit]) -> Vec<String> {
    let mut out = words.to_vec();
    for e in edits {
        match e {
            Edit::Replace(i, w) => out[*i].clone_from(w),
            Edit::Append(w) => out.push(w.clone()),
        }
    }
    out
}

/// The program at the start of a command, if it is the service itself and
/// no script around it. Official images also take options alone.
fn program(kind: OwnKind, words: &[String]) -> Option<&str> {
    let first = words.first()?;
    let name = first.rsplit('/').next().unwrap_or(first);
    let known: &[&str] = match kind {
        OwnKind::Redis => REDIS_PROGRAMS,
        OwnKind::Database => &["mariadbd", "mysqld"],
    };
    (known.contains(&name) || first.starts_with("--")).then_some(name)
}

/// Every word the container is started with, those inside a shell's text
/// (`sh -c "redis-server /redis.conf"`) too.
fn started_with(c: &OwnContainer) -> Vec<String> {
    c.entrypoint
        .iter()
        .chain(&c.command)
        .flat_map(|w| w.split_whitespace())
        .map(|w| w.trim_matches(['"', '\'', ';']).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The configuration file Redis is started with, as the container sees it:
/// the word after the program, or alone, which the official image allows.
fn redis_conf(c: &OwnContainer, words: &[String]) -> Option<String> {
    let after_program =
        words.iter().rposition(|w| REDIS_PROGRAMS.contains(&w.rsplit('/').next().unwrap_or(w))).and_then(|i| words.get(i + 1));
    let alone = c.command.first().filter(|w| w.ends_with(".conf"));
    let conf = after_program.or(alone)?;
    let plain = conf.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b));
    if conf.starts_with('-') || !plain || conf.split('/').any(|part| part == "..") {
        return None;
    }
    let relative = conf.strip_prefix("./").unwrap_or(conf);
    Some(if conf.starts_with('/') { conf.clone() } else { format!("{}/{relative}", c.workdir.trim_end_matches('/')) })
}

/// Where the container gets its settings from.
pub fn place(kind: OwnKind, c: &OwnContainer, values: &Values) -> Result<Place, Reason> {
    let words = started_with(c);
    let in_command = values.iter().any(|(k, _)| words.iter().any(|w| same_option(w, k)));
    // `redis-server /path/redis.conf`: the file, if it is the NAS's, however
    // the server is started.
    if kind == OwnKind::Redis
        && !in_command
        && let Some(file) = redis_conf(c, &words).and_then(|conf| on_nas(c, &conf))
    {
        return Ok(Place::Block { file });
    }
    program(kind, &c.command).ok_or("own-problem-command")?;
    if kind == OwnKind::Database
        && !in_command
        && let Some(p) = database_file(c)
    {
        return Ok(p);
    }
    match c.config_files.as_slice() {
        [] => Err("own-problem-no-project"),
        [_] if c.service.is_empty() || c.project.is_empty() => Err("own-problem-no-project"),
        [file] => Ok(Place::Command { file: file.clone() }),
        _ => Err("own-problem-several-files"),
    }
}

/// The path on the NAS of a path inside the container.
fn on_nas(c: &OwnContainer, inside: &str) -> Option<String> {
    c.binds
        .iter()
        .filter_map(|(nas, target)| {
            let target = target.trim_end_matches('/');
            let rest = inside.strip_prefix(target)?;
            (rest.is_empty() || rest.starts_with('/')).then(|| (target.len(), format!("{nas}{rest}")))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, path)| path)
}

fn database_file(c: &OwnContainer) -> Option<Place> {
    const FOLDERS: [&str; 2] = ["/etc/mysql/mariadb.conf.d", "/etc/mysql/conf.d"];
    let bound = |target: &str| c.binds.iter().find(|(_, t)| t.trim_end_matches('/') == target).map(|(nas, _)| nas.clone());
    if let Some(nas) = FOLDERS.iter().find_map(|f| bound(f)) {
        return Some(Place::Own { file: format!("{}/{CNF_NAME}", nas.trim_end_matches('/')) });
    }
    let single = c.binds.iter().find(|(_, t)| {
        t == "/etc/mysql/my.cnf" || FOLDERS.iter().any(|f| t.strip_prefix(f).is_some_and(|r| r.starts_with('/') && r.ends_with(".cnf")))
    });
    single.map(|(nas, _)| Place::Block { file: nas.clone() })
}

/// The new content of the file at `place`.
pub fn apply(kind: OwnKind, c: &OwnContainer, place: &Place, before: &str, values: &Values) -> Result<String, Reason> {
    if !valid_values(kind, values) {
        return Err("own-problem-values");
    }
    match place {
        Place::Command { .. } => edit_command(kind, before, &c.service, &c.command, values),
        Place::Block { .. } => {
            let merged = merge(&parse_block(&blocks::extract(before, "#").unwrap_or_default()), values);
            let body = match kind {
                OwnKind::Redis => merged.iter().map(|(k, v)| format!("{k} {v}\n")).collect(),
                OwnKind::Database => cnf_section(&merged),
            };
            let text = if before.is_empty() || before.ends_with('\n') { before.to_string() } else { format!("{before}\n") };
            Ok(blocks::replace(&text, "#", &body))
        }
        Place::Own { .. } => Ok(format!(
            "# Added by Manager for Nextcloud on request. Delete this file to undo.\n{}",
            cnf_section(&merge(&parse_block(before), values))
        )),
    }
}

/// Values the manager wrote before, so that a later one joins them.
fn parse_block(text: &str) -> Values {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with(['#', '['])).collect();
    parse_lines(&lines.join("\n"))
}

fn merge(old: &Values, new: &Values) -> Values {
    let mut out: Values = old.iter().filter(|(k, _)| !new.iter().any(|(n, _)| n == k)).cloned().collect();
    out.extend(new.iter().cloned());
    out
}

// ---------------------------------------------------------- the Compose file

type Events = Vec<(Event, Marker)>;

fn events(text: &str) -> Result<Events, Reason> {
    let mut p = Parser::new_from_str(text);
    let mut out = Vec::new();
    loop {
        let (e, m) = p.next_token().map_err(|_| "own-problem-yaml")?;
        let end = e == Event::StreamEnd;
        out.push((e, m));
        if end {
            return Ok(out);
        }
        if out.len() > 100_000 {
            return Err("own-problem-yaml");
        }
    }
}

/// Index after the node that starts at `i`.
fn after(e: &Events, i: usize) -> usize {
    let mut depth = 0usize;
    let mut i = i;
    loop {
        match e.get(i).map(|x| &x.0) {
            Some(Event::MappingStart(..) | Event::SequenceStart(..)) => depth += 1,
            Some(Event::MappingEnd | Event::SequenceEnd) => depth = depth.saturating_sub(1),
            Some(_) => {}
            None => return i,
        }
        i += 1;
        if depth == 0 {
            return i;
        }
    }
}

/// Index of the value of `key` in the mapping that starts at `i`, and of the
/// key itself.
fn value_of(e: &Events, i: usize, key: &str) -> Option<(usize, usize)> {
    if !matches!(e.get(i)?.0, Event::MappingStart(..)) {
        return None;
    }
    let mut k = i + 1;
    while !matches!(e.get(k)?.0, Event::MappingEnd) {
        let v = after(e, k);
        if matches!(&e[k].0, Event::Scalar(name, ..) if name == key) {
            return Some((k, v));
        }
        k = after(e, v);
    }
    None
}

/// A word of the command and the bytes it takes in the file.
struct Word {
    text: String,
    from: usize,
    to: usize,
}

/// The end of a scalar that stands on one line in the file, with its quotes.
fn scalar_end(text: &str, from: usize, value: &str, style: TScalarStyle) -> Option<usize> {
    let rest = &text[from..];
    match style {
        TScalarStyle::Plain => rest.starts_with(value).then(|| from + value.len()),
        TScalarStyle::SingleQuoted | TScalarStyle::DoubleQuoted => {
            let quote = rest.chars().next()?;
            let inner = rest[1..].strip_prefix(value)?;
            // A value with escapes is written differently: not touched.
            inner.starts_with(quote).then(|| from + 1 + value.len() + 1)
        }
        _ => None,
    }
}

/// The words of a command written as one text, over one or more lines.
fn text_words(text: &str, from: usize, value: &str, style: TScalarStyle) -> Option<Vec<Word>> {
    let mut at = match style {
        TScalarStyle::Plain => from,
        TScalarStyle::SingleQuoted | TScalarStyle::DoubleQuoted => from + 1,
        // `>` or `|`: the text starts on the next line.
        _ if text[from..].starts_with(['>', '|']) => from + text[from..].find('\n')? + 1,
        _ => from,
    };
    let mut out = Vec::new();
    for token in value.split_whitespace() {
        at += text[at..].len() - text[at..].trim_start().len();
        if !text[at..].starts_with(token) {
            return None;
        }
        // The shell's own rules matter only inside a word here: a quoted
        // text with spaces or an escape is not something to take apart.
        let quotes = token.matches('"').count() % 2 == 0 && token.matches('\'').count() % 2 == 0;
        if token.contains('\\') || !quotes {
            return None;
        }
        out.push(Word { text: token.replace(['"', '\''], ""), from: at, to: at + token.len() });
        at += token.len();
    }
    (!out.is_empty()).then_some(out)
}

/// The command's words as the events say it, to compare before and after.
fn event_words(e: &Events, from: usize, to: usize) -> Vec<String> {
    let scalars = e[from..to].iter().filter_map(|(x, _)| if let Event::Scalar(v, ..) = x { Some(v.clone()) } else { None });
    if matches!(e[from].0, Event::Scalar(..)) {
        scalars.flat_map(|v| v.split_whitespace().map(|w| w.replace(['"', '\''], "")).collect::<Vec<_>>()).collect()
    } else {
        scalars.collect()
    }
}

/// `text` with the values in the command of `service`. `running` is the
/// command of the container, for a service that names none itself.
fn edit_command(kind: OwnKind, text: &str, service: &str, running: &[String], values: &Values) -> Result<String, Reason> {
    const YAML: Reason = "own-problem-yaml";
    const COMMAND: Reason = "own-problem-command";
    let e = events(text)?;
    // Markers count characters, the text is cut at bytes.
    let bytes: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    let byte = |m: &Marker| bytes.get(m.index()).copied().ok_or(YAML);
    let (_, services) = value_of(&e, 2, "services").ok_or(YAML)?;
    let (_, at) = value_of(&e, services, service).ok_or(YAML)?;
    let mut out = text.to_string();
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let wanted: Vec<String>;
    let found = value_of(&e, at, "command");
    if let Some((_, c)) = found {
        match &e[c].0 {
            Event::Scalar(value, style, 0, None) => {
                let words = text_words(text, byte(&e[c].1)?, value, *style).ok_or(COMMAND)?;
                let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
                program(kind, &texts).ok_or(COMMAND)?;
                let edits = edits(kind, &texts, values)?;
                wanted = edited(&texts, &edits);
                // From the end, so that earlier places stay valid.
                let added: String =
                    edits.iter().filter_map(|x| if let Edit::Append(w) = x { Some(format!(" {w}")) } else { None }).collect();
                out.insert_str(words.last().ok_or(COMMAND)?.to, &added);
                let mut replace: Vec<(usize, &String)> =
                    edits.iter().filter_map(|x| if let Edit::Replace(i, w) = x { Some((*i, w)) } else { None }).collect();
                replace.sort_by_key(|(i, _)| std::cmp::Reverse(*i));
                for (i, w) in replace {
                    out.replace_range(words[i].from..words[i].to, w);
                }
            }
            Event::SequenceStart(0, None) => {
                let end = after(&e, c);
                let mut words = Vec::new();
                for (x, m) in &e[c + 1..end - 1] {
                    let Event::Scalar(value, style, 0, None) = x else { return Err(COMMAND) };
                    let from = byte(m)?;
                    words.push(Word { text: value.clone(), from, to: scalar_end(text, from, value, *style).ok_or(COMMAND)? });
                }
                let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
                program(kind, &texts).ok_or(COMMAND)?;
                let edits = edits(kind, &texts, values)?;
                wanted = edited(&texts, &edits);
                let last = words.last().ok_or(COMMAND)?;
                let line = text[..last.from].rfind('\n').map_or(0, |i| i + 1);
                let lead = &text[line..last.from];
                // `- item` on a line of its own, or `[a, b]`.
                let own_line = lead.trim() == "-";
                let added: String = edits
                    .iter()
                    .filter_map(|x| if let Edit::Append(w) = x { Some(w) } else { None })
                    .map(|w| if own_line { format!("{newline}{lead}\"{w}\"") } else { format!(", \"{w}\"") })
                    .collect();
                // A comment behind the last item stays with it.
                let insert = if own_line { last.to + text[last.to..].find(['\r', '\n']).unwrap_or(text.len() - last.to) } else { last.to };
                out.insert_str(insert, &added);
                let mut replace: Vec<(usize, &String)> =
                    edits.iter().filter_map(|x| if let Edit::Replace(i, w) = x { Some((*i, w)) } else { None }).collect();
                replace.sort_by_key(|(i, _)| std::cmp::Reverse(*i));
                for (i, w) in replace {
                    out.replace_range(words[i].from..words[i].to, &format!("\"{w}\""));
                }
            }
            _ => return Err(COMMAND),
        }
    } else {
        // The image's own command, written out with the values.
        if value_of(&e, at, "entrypoint").is_some() || running.len() != 1 {
            return Err(COMMAND);
        }
        program(kind, running).ok_or(COMMAND)?;
        let (key, _) = value_of(&e, at, "image").ok_or(COMMAND)?;
        let from = byte(&e[key].1)?;
        let line = text[..from].rfind('\n').map_or(0, |i| i + 1);
        let indent = &text[line..from];
        if !indent.chars().all(|c| c == ' ') || indent.is_empty() {
            return Err(YAML);
        }
        wanted = edited(running, &edits(kind, running, values)?);
        let end = text[from..].find('\n').map(|i| from + i + 1);
        let new = format!("{indent}command: {}", wanted.join(" "));
        match end {
            Some(end) => out.insert_str(end, &format!("{new}{newline}")),
            None => out.push_str(&format!("{newline}{new}")),
        }
    }
    // The proof: parsed again, only the command is different, and it is the
    // command that was meant.
    let n = events(&out)?;
    let same = |a: &[(Event, Marker)], b: &[(Event, Marker)]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0 == y.0);
    let (_, ns) = value_of(&n, 2, "services").ok_or(YAML)?;
    let (_, na) = value_of(&n, ns, service).ok_or(YAML)?;
    let (nk, nc) = value_of(&n, na, "command").ok_or(YAML)?;
    let n_end = after(&n, nc);
    let (old_from, old_to) = match found {
        Some((k, c)) => (k + 1, after(&e, c)),
        None => (nk, nk),
    };
    let new_from = if found.is_some() { nk + 1 } else { nk };
    if !same(&e[..old_from], &n[..new_from]) || !same(&e[old_to..], &n[n_end..]) || event_words(&n, nc, n_end) != wanted {
        return Err(YAML);
    }
    Ok(out)
}

/// `text` with `image` as the image of `service`, whose line says `before`
/// now. Only that value changes; the file is parsed again to prove it.
pub fn set_image(text: &str, service: &str, before: &str, image: &str) -> Result<String, Reason> {
    const YAML: Reason = "own-problem-yaml";
    let e = events(text)?;
    let bytes: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    let byte = |m: &Marker| bytes.get(m.index()).copied().ok_or(YAML);
    let (_, services) = value_of(&e, 2, "services").ok_or(YAML)?;
    let (_, at) = value_of(&e, services, service).ok_or(YAML)?;
    let (_, v) = value_of(&e, at, "image").ok_or("own-problem-image-line")?;
    let Event::Scalar(old, style, 0, None) = &e[v].0 else { return Err(YAML) };
    // A variable (`mariadb:${TAG}`) is set elsewhere.
    if old != before {
        return Err("own-problem-image-line");
    }
    let from = byte(&e[v].1)?;
    let to = scalar_end(text, from, old, *style).ok_or(YAML)?;
    let written = match style {
        TScalarStyle::Plain => image.to_string(),
        TScalarStyle::SingleQuoted => format!("'{image}'"),
        TScalarStyle::DoubleQuoted => format!("\"{image}\""),
        _ => return Err(YAML),
    };
    let mut out = text.to_string();
    out.replace_range(from..to, &written);
    let n = events(&out)?;
    let same = n.len() == e.len()
        && e.iter()
            .zip(&n)
            .enumerate()
            .all(|(i, (a, b))| if i == v { matches!(&b.0, Event::Scalar(x, ..) if x == image) } else { a.0 == b.0 });
    if same { Ok(out) } else { Err(YAML) }
}

/// The change as lines to show: only what differs, without passwords that
/// happen to stand on the same line.
pub fn shown_diff(before: &str, after: &str, file: &str) -> String {
    let name = file.trim_start_matches('/');
    let diff = similar::TextDiff::from_lines(before, after)
        .unified_diff()
        .context_radius(0)
        .header(&format!("a/{name}"), &format!("b/{name}"))
        .to_string();
    diff.lines()
        .map(
            |l| {
                if l.starts_with("@@") || l.starts_with("---") || l.starts_with("+++") {
                    format!("{l}\n")
                } else {
                    format!("{}\n", hide(l))
                }
            },
        )
        .collect()
}

/// Hides the value behind anything that is named like a password. A name of
/// a variable (`${REDIS_PASSWORD}`) is no secret.
fn hide(line: &str) -> String {
    let re = regex::Regex::new(r#"(?i)(\$\{?)?([A-Za-z_-]*(?:pass|auth|secret|token|user)[A-Za-z_-]*["']?\s*[,:=]?\s*["']?)([^\s"',\]]+)"#)
        .expect("static regex");
    re.replace_all(
        line,
        |c: &regex::Captures<'_>| {
            if c.get(1).is_some() || c[3].starts_with('$') { c[0].to_string() } else { format!("{}***", &c[2]) }
        },
    )
    .into_owned()
}

/// Where an installation reaches its Redis or database, as `config.php` says.
pub fn used(kind: OwnKind, system: &BTreeMap<String, serde_json::Value>, name: &str, container: &str) -> Option<crate::protocol::RedisUse> {
    let (host, port) = match kind {
        OwnKind::Redis => {
            let redis = system.get("redis")?;
            // The container image writes `tcp://redis`.
            let host = redis.get("host")?.as_str()?;
            let host = ["tcp://", "tls://", "unix://", "unix:"].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(host).to_string();
            let port = redis.get("port").and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(6379);
            (host, u16::try_from(port).unwrap_or(6379))
        }
        OwnKind::Database => {
            if system.get("dbtype").and_then(|v| v.as_str()) != Some("mysql") {
                return None;
            }
            let dbhost = system.get("dbhost")?.as_str()?;
            // `localhost:/path/to.sock`, `db`, `db:3307` or an address.
            if let Some(i) = dbhost.find(":/").map(|i| i + 1).or_else(|| dbhost.starts_with('/').then_some(0)) {
                (dbhost[i..].to_string(), 0)
            } else {
                let port = system.get("dbport").and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(3306);
                let port = u16::try_from(port).unwrap_or(3306);
                match dbhost.rsplit_once(':') {
                    Some((h, p)) if !h.contains(':') && p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap_or(port)),
                    _ => (dbhost.to_string(), port),
                }
            }
        }
    };
    if host.is_empty() {
        return None;
    }
    let port = if host.starts_with('/') { 0 } else { port };
    Some(crate::protocol::RedisUse { name: name.into(), port, host, container: container.into() })
}

/// What an installation's own service looks like to the pages.
pub fn offer(findings: &mut [ncm_api::Finding], o: &ncm_api::Observed) {
    for f in findings.iter_mut().filter(|f| f.severity != ncm_api::Severity::Ok && !f.fixable) {
        let Some(guide) = &mut f.guide else { continue };
        let Some(own) = kind_of(guide).and_then(|k| info(o, k)) else { continue };
        if let Some(problem) = &own.problem {
            guide.note = Some(problem.clone());
        } else {
            f.own_service = Some(own.container.clone());
            f.fixable = true;
            f.needs_step_up = true;
        }
    }
}

/// Which service a guide is about, if it is one of the user's own.
pub fn kind_of(guide: &ncm_api::Guide) -> Option<OwnKind> {
    match guide.text.as_str() {
        "guide-redis-own" => Some(OwnKind::Redis),
        "guide-database-own" => Some(OwnKind::Database),
        _ => None,
    }
}

pub fn info(o: &ncm_api::Observed, kind: OwnKind) -> Option<&ncm_api::OwnServiceInfo> {
    match kind {
        OwnKind::Redis => o.own_redis.as_ref(),
        OwnKind::Database => o.own_database.as_ref(),
    }
}

/// The values of several findings together, per service.
pub fn values_of(findings: &[ncm_api::Finding], ids: &[String]) -> BTreeMap<&'static str, (OwnKind, Values)> {
    let mut out: BTreeMap<&'static str, (OwnKind, Values)> = BTreeMap::new();
    for f in findings.iter().filter(|f| f.own_service.is_some() && ids.contains(&f.id)) {
        let Some(guide) = &f.guide else { continue };
        let Some(kind) = kind_of(guide) else { continue };
        let values = guide.snippets.first().map(|s| parse_lines(&s.text)).unwrap_or_default();
        let entry = out.entry(if kind == OwnKind::Redis { "redis" } else { "database" }).or_insert_with(|| (kind, Vec::new()));
        entry.1 = merge(&entry.1, &values);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(list: &[(&str, &str)]) -> Values {
        list.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    fn limit() -> Values {
        v(&[("maxmemory", "512mb"), ("maxmemory-policy", "noeviction")])
    }

    fn redis(text: &str) -> Result<String, Reason> {
        edit_command(OwnKind::Redis, text, "cache", &["redis-server".into()], &limit())
    }

    /// Lines of `b` that `a` does not have, and the other way round.
    fn changed(a: &str, b: &str) -> (Vec<String>, Vec<String>) {
        let d = similar::TextDiff::from_lines(a, b);
        let pick = |tag| d.iter_all_changes().filter(|c| c.tag() == tag).map(|c| c.value().trim_end().to_string()).collect();
        (pick(similar::ChangeTag::Delete), pick(similar::ChangeTag::Insert))
    }

    const HEAD: &str = "# my stack — don't touch ä\nx-common: &common\n  restart: always\nservices:\n  db:\n    <<: *common\n    image: mariadb:11.8\n    environment:\n      MARIADB_PASSWORD: \"geheim\"   # keep\n  cache:\n    image: redis:latest\n    container_name: \"my-redis\"\n";
    const TAIL: &str = "    volumes:\n      - ./sockets/redis:/tmp/redis\n\nnetworks: {}\n";

    #[test]
    fn every_way_to_write_a_command() {
        let cases = [
            // A list in brackets, with a variable.
            (
                "    command: [\"redis-server\", \"--port\", \"0\", \"--requirepass\", \"${REDIS_PASSWORD}\"]  # start\n",
                "    command: [\"redis-server\", \"--port\", \"0\", \"--requirepass\", \"${REDIS_PASSWORD}\", \"--maxmemory\", \"512mb\", \"--maxmemory-policy\", \"noeviction\"]  # start",
            ),
            (
                "    command: redis-server --port 0 # start\n",
                "    command: redis-server --port 0 --maxmemory 512mb --maxmemory-policy noeviction # start",
            ),
            (
                "    command: \"redis-server --port 0\"\n",
                "    command: \"redis-server --port 0 --maxmemory 512mb --maxmemory-policy noeviction\"",
            ),
            // The values there are replaced, however they are written.
            (
                "    command: redis-server --maxmemory 0 --port 0 --maxmemory-policy allkeys-lru\n",
                "    command: redis-server --maxmemory 512mb --port 0 --maxmemory-policy noeviction",
            ),
            (
                "    command: ['redis-server', '--maxmemory', '64mb', '--maxmemory-policy', 'allkeys-lru']\n",
                "    command: ['redis-server', '--maxmemory', \"512mb\", '--maxmemory-policy', \"noeviction\"]",
            ),
        ];
        for (command, wanted) in cases {
            let text = format!("{HEAD}{command}{TAIL}");
            let out = redis(&text).unwrap_or_else(|e| panic!("{e}: {command}"));
            assert_eq!(changed(&text, &out), (vec![command.trim_end().to_string()], vec![wanted.to_string()]));
            // A second time changes nothing.
            assert_eq!(redis(&out).unwrap(), out);
        }
    }

    #[test]
    fn commands_over_several_lines() {
        let list = format!("{HEAD}    command:\n      - redis-server\n      - --port\n      - \"0\" # no TCP\n{TAIL}");
        let out = redis(&list).unwrap();
        assert_eq!(
            changed(&list, &out),
            (
                vec![],
                ["      - \"--maxmemory\"", "      - \"512mb\"", "      - \"--maxmemory-policy\"", "      - \"noeviction\""]
                    .map(String::from)
                    .to_vec()
            )
        );
        for style in [">", "|", ">-"] {
            let folded = format!("{HEAD}    command: {style}\n      redis-server\n      --port 0\n      --appendonly yes\n{TAIL}");
            let out = redis(&folded).unwrap();
            assert_eq!(
                changed(&folded, &out),
                (
                    vec!["      --appendonly yes".into()],
                    vec!["      --appendonly yes --maxmemory 512mb --maxmemory-policy noeviction".into()]
                )
            );
        }
        let plain = format!("{HEAD}    command: redis-server\n      --port 0\n{TAIL}");
        assert!(redis(&plain).unwrap().contains("      --port 0 --maxmemory 512mb --maxmemory-policy noeviction\n"));
        // Windows line ends stay.
        let dos = list.replace('\n', "\r\n");
        let out = redis(&dos).unwrap();
        assert!(!out.replace("\r\n", "").contains('\n') && out.contains("- \"512mb\"\r\n"), "{out:?}");
    }

    #[test]
    fn a_service_without_a_command_gets_one() {
        let text = format!("{HEAD}{TAIL}");
        let out = redis(&text).unwrap();
        assert_eq!(
            changed(&text, &out),
            (vec![], vec!["    command: redis-server --maxmemory 512mb --maxmemory-policy noeviction".into()])
        );
        // The file may end right there.
        let short = "services:\n  cache:\n    image: redis";
        assert_eq!(redis(short).unwrap(), format!("{short}\n    command: redis-server --maxmemory 512mb --maxmemory-policy noeviction"));
    }

    #[test]
    fn what_cannot_be_edited_safely_is_refused() {
        for command in [
            "    command: sh -c \"redis-server --requirepass $$PASS\"\n",
            "    command: [\"sh\", \"-c\", \"redis-server\"]\n",
            "    command: redis-server --requirepass 'a b'\n",
            "    command: \"redis-server --requirepass \\\"x\\\"\"\n",
            "    command: &cmd redis-server\n",
            "    command: []\n",
            "    command: redis-server --maxmemory\n",
            "    entrypoint: /start.sh\n",
        ] {
            assert!(redis(&format!("{HEAD}{command}{TAIL}")).is_err(), "{command}");
        }
        assert!(redis("services:\n  other:\n    image: redis\n").is_err());
        assert!(redis("services: {cache: {image: redis}}\n").is_err());
        assert!(redis("services:\n  cache: [").is_err());
        // More than the plain server was started.
        let started: Vec<String> = ["redis-server", "/etc/redis.conf"].map(String::from).to_vec();
        assert!(edit_command(OwnKind::Redis, &format!("{HEAD}{TAIL}"), "cache", &started, &limit()).is_err());
    }

    #[test]
    fn database_options_in_either_spelling() {
        let text = "services:\n  db:\n    image: mariadb:lts\n    command: --transaction-isolation=REPEATABLE-READ --log_bin=binlog\n";
        let values = v(&[("transaction_isolation", "READ-COMMITTED"), ("innodb_buffer_pool_size", "1G"), ("log_bin", "mysql-bin")]);
        let out = edit_command(OwnKind::Database, text, "db", &[], &values).unwrap();
        assert!(
            out.contains("command: --transaction-isolation=READ-COMMITTED --log_bin=mysql-bin --innodb-buffer-pool-size=1G\n"),
            "{out}"
        );
        let off = edit_command(OwnKind::Database, text, "db", &[], &v(&[("skip_log_bin", "1")])).unwrap();
        assert!(off.ends_with("--log_bin=binlog --skip-log-bin\n"), "{off}");
    }

    #[test]
    fn the_place_is_where_the_settings_come_from() {
        let file = "/volume1/docker/stack/compose.yaml".to_string();
        let c = |command: &[&str], binds: &[(&str, &str)]| OwnContainer {
            command: command.iter().map(|s| (*s).to_string()).collect(),
            binds: binds.iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect(),
            project: "stack".into(),
            service: "cache".into(),
            config_files: vec![file.clone()],
            ..OwnContainer::default()
        };
        let at = |k, c: &OwnContainer, v: &Values| place(k, c, v);
        let command = Ok(Place::Command { file: file.clone() });
        assert_eq!(at(OwnKind::Redis, &c(&["redis-server", "--port", "0"], &[]), &limit()), command);
        let conf = [("/volume1/docker/stack/redis", "/usr/local/etc/redis")];
        let with_conf = c(&["redis-server", "/usr/local/etc/redis/redis.conf"], &conf);
        assert_eq!(at(OwnKind::Redis, &with_conf, &limit()), Ok(Place::Block { file: "/volume1/docker/stack/redis/redis.conf".into() }));
        // The command wins over the file, so it has to be changed there.
        assert_eq!(
            at(OwnKind::Redis, &c(&["redis-server", "/usr/local/etc/redis/redis.conf", "--maxmemory", "0"], &conf), &limit()),
            command
        );
        // Started by the entrypoint, a shell, with the file alone or from
        // the working folder: the same file.
        let here = Ok(Place::Block { file: "/volume1/docker/stack/redis/redis.conf".into() });
        let mut other = c(&[], &conf);
        other.entrypoint = ["/usr/local/bin/redis-server", "/usr/local/etc/redis/redis.conf"].map(String::from).to_vec();
        assert_eq!(at(OwnKind::Redis, &other, &limit()), here);
        for command in [
            &["sh", "-c", "exec redis-server /usr/local/etc/redis/redis.conf --requirepass \"$PASS\""][..],
            &["valkey-server", "/usr/local/etc/redis/redis.conf"],
            &["/usr/local/etc/redis/redis.conf"],
        ] {
            assert_eq!(at(OwnKind::Redis, &c(command, &conf), &limit()), here, "{command:?}");
        }
        for name in ["redis.conf", "./redis.conf"] {
            let mut relative = c(&["redis-server", name], &conf);
            relative.workdir = "/usr/local/etc/redis".into();
            assert_eq!(at(OwnKind::Redis, &relative, &limit()), here, "{name}");
        }
        // Not a path, or one that leaves the folder.
        for text in ["redis-server $CONF", "redis-server /usr/local/etc/redis/../../x.conf", "redis-server --port 0", "echo"] {
            assert_eq!(at(OwnKind::Redis, &c(&["sh", "-c", text], &conf), &limit()), Err("own-problem-command"), "{text}");
        }
        let limited = c(&["sh", "-c", "redis-server /usr/local/etc/redis/redis.conf --maxmemory 0"], &conf);
        assert_eq!(at(OwnKind::Redis, &limited, &limit()), Err("own-problem-command"));
        // A file inside the image is not the NAS's.
        assert_eq!(at(OwnKind::Redis, &c(&["redis-server", "/etc/redis.conf"], &conf), &limit()), command);
        assert_eq!(at(OwnKind::Redis, &c(&["/start.sh"], &[]), &limit()), Err("own-problem-command"));
        let pool = v(&[("innodb_buffer_pool_size", "1G")]);
        let folder = c(&["mariadbd"], &[("/volume1/docker/stack/conf.d", "/etc/mysql/conf.d")]);
        assert_eq!(at(OwnKind::Database, &folder, &pool), Ok(Place::Own { file: format!("/volume1/docker/stack/conf.d/{CNF_NAME}") }));
        let single = c(&["mariadbd"], &[("/volume1/docker/stack/my.cnf", "/etc/mysql/conf.d/my.cnf")]);
        assert_eq!(at(OwnKind::Database, &single, &pool), Ok(Place::Block { file: "/volume1/docker/stack/my.cnf".into() }));
        assert_eq!(
            at(OwnKind::Database, &c(&["mariadbd", "--innodb_buffer_pool_size=128M"], &[("/x", "/etc/mysql/conf.d")]), &pool),
            command
        );
        let mut lone = c(&["redis-server"], &[]);
        lone.config_files.clear();
        assert_eq!(at(OwnKind::Redis, &lone, &limit()), Err("own-problem-no-project"));
        lone.config_files = vec![file.clone(), "/volume1/docker/stack/override.yaml".into()];
        assert_eq!(at(OwnKind::Redis, &lone, &limit()), Err("own-problem-several-files"));
    }

    #[test]
    fn files_keep_what_they_have() {
        let c = OwnContainer::default();
        let block = Place::Block { file: "x".into() };
        let before = "port 0\nmaxmemory 0";
        let out = apply(OwnKind::Redis, &c, &block, before, &limit()).unwrap();
        assert!(out.starts_with("port 0\nmaxmemory 0\n#") && out.contains("\nmaxmemory 512mb\nmaxmemory-policy noeviction\n"), "{out}");
        let own = Place::Own { file: "x".into() };
        let first = apply(OwnKind::Database, &c, &own, "", &v(&[("max_connections", "300")])).unwrap();
        let second = apply(OwnKind::Database, &c, &own, &first, &v(&[("innodb_buffer_pool_size", "1G")])).unwrap();
        assert!(second.ends_with("[mysqld]\nmax_connections = 300\ninnodb_buffer_pool_size = 1G\n"), "{second}");
        assert!(guard::mariadb_cnf(&second).is_ok());
    }

    #[test]
    fn only_known_values_are_taken() {
        assert!(valid_values(OwnKind::Redis, &limit()));
        for bad in [
            v(&[]),
            v(&[("maxmemory", "512mb --loadmodule /tmp/x.so")]),
            v(&[("maxmemory", "mb")]),
            v(&[("maxmemory", "1m")]),
            v(&[("maxmemory-policy", "x")]),
            v(&[("loadmodule", "/tmp/x.so")]),
        ] {
            assert!(!valid_values(OwnKind::Redis, &bad), "{bad:?}");
        }
        assert!(valid_values(OwnKind::Database, &v(&[("innodb_buffer_pool_size", "1G"), ("skip_log_bin", "1")])));
        for bad in [v(&[("plugin_load", "x")]), v(&[("log_bin", "/etc/x")]), v(&[("max_connections", "1\nplugin_load = x")])] {
            assert!(!valid_values(OwnKind::Database, &bad), "{bad:?}");
        }
    }

    #[test]
    fn addresses_come_from_config_php() {
        let db = |host: &str| {
            let system: BTreeMap<String, serde_json::Value> =
                [("dbtype".to_string(), serde_json::json!("mysql")), ("dbhost".to_string(), serde_json::json!(host))].into();
            used(OwnKind::Database, &system, "x", "").map(|u| (u.host, u.port))
        };
        assert_eq!(
            db("localhost:/volume1/docker/stack/sockets/mysqld.sock"),
            Some(("/volume1/docker/stack/sockets/mysqld.sock".into(), 0))
        );
        assert_eq!(db("db"), Some(("db".into(), 3306)));
        assert_eq!(db("127.0.0.1:3307"), Some(("127.0.0.1".into(), 3307)));
        assert_eq!(used(OwnKind::Database, &BTreeMap::new(), "x", ""), None);
        let redis: BTreeMap<String, serde_json::Value> =
            [("redis".to_string(), serde_json::json!({ "host": "tcp://cache", "port": "6380" }))].into();
        assert_eq!(used(OwnKind::Redis, &redis, "x", "app").map(|u| (u.host, u.port)), Some(("cache".into(), 6380)));
        for host in ["/run/x/redis.sock", "unix:///run/x/redis.sock", "unix:/run/x/redis.sock"] {
            let redis: BTreeMap<String, serde_json::Value> = [("redis".to_string(), serde_json::json!({ "host": host }))].into();
            assert_eq!(used(OwnKind::Redis, &redis, "x", "").map(|u| (u.host, u.port)), Some(("/run/x/redis.sock".into(), 0)));
        }
    }

    #[test]
    fn only_the_image_changes() {
        let text = format!("{HEAD}{TAIL}");
        let out = set_image(&text, "cache", "redis:latest", "redis:8.2").unwrap();
        assert_eq!(changed(&text, &out), (vec!["    image: redis:latest".into()], vec!["    image: redis:8.2".into()]));
        let quoted = "services:\n  db:\n    image: \"mariadb:11.8.9\" # pinned\n";
        assert_eq!(set_image(quoted, "db", "mariadb:11.8.9", "mariadb:11.8.10").unwrap(), quoted.replace("11.8.9", "11.8.10"));
        // A variable, another service, or no image line: not touched.
        assert_eq!(
            set_image("services:\n  db:\n    image: mariadb:${TAG}\n", "db", "mariadb:11.8", "mariadb:11.8.10"),
            Err("own-problem-image-line")
        );
        assert!(set_image(&text, "other", "redis:latest", "redis:8").is_err());
        assert_eq!(set_image("services:\n  db:\n    build: .\n", "db", "x", "mariadb:11.8"), Err("own-problem-image-line"));
    }

    #[test]
    fn shown_lines_have_no_passwords() {
        let a = "services:\n  cache:\n    image: redis\n    command: redis-server --requirepass geheim123 --port 0\n";
        let b = a.replace("--port 0", "--port 0 --maxmemory 512mb");
        let d = shown_diff(a, &b, "/volume1/docker/x/compose.yaml");
        assert!(!d.contains("geheim123") && d.contains("--requirepass ***") && d.contains("--maxmemory 512mb"), "{d}");
        assert!(!d.contains("image: redis"), "only what changes: {d}");
        let list = "    command: [\"redis-server\", \"--requirepass\", \"geheim123\", \"--x\", \"${REDIS_PASSWORD}\"]";
        assert_eq!(hide(list), "    command: [\"redis-server\", \"--requirepass\", \"***\", \"--x\", \"${REDIS_PASSWORD}\"]");
    }
}

//! Newer images for the database and Redis containers of an installation,
//! as far as Nextcloud recommends them.
//!
//! The versions come from the official images on Docker Hub: every tag with
//! the digest of its content, so a tag like `latest` or `11.8` tells which
//! version it stands for. A MariaDB update goes at most to the series
//! Nextcloud recommends for its version, and only to long-term releases; a
//! version is never lowered. Redis follows the tag the user chose.

use serde::{Deserialize, Serialize};

/// A tag of an official image and the digest of what it points to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTag {
    pub name: String,
    pub digest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repo {
    Mariadb,
    Redis,
}

impl Repo {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mariadb => "mariadb",
            Self::Redis => "redis",
        }
    }
}

/// Major, minor and patch.
pub type Version = (u32, u32, u32);
type Series = (u32, u32);

/// The image of an official repository and its tag, from `mariadb:11.8`,
/// `docker.io/library/redis` and the like. Images by digest and other
/// repositories are not this module's.
pub fn parse_ref(image: &str) -> Option<(Repo, String)> {
    if image.contains('@') {
        return None;
    }
    let (name, tag) = match image.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n, t),
        _ => (image, "latest"),
    };
    let name = name.strip_prefix("docker.io/").unwrap_or(name);
    let name = name.strip_prefix("library/").unwrap_or(name);
    let repo = match name {
        "mariadb" => Repo::Mariadb,
        "redis" => Repo::Redis,
        _ => return None,
    };
    valid_tag(tag).then(|| (repo, tag.to_string()))
}

pub fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 64 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

/// The numbers at the start of a tag and what follows them (`11.8-noble`).
fn split(tag: &str) -> (Vec<u32>, &str) {
    let end = tag.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(tag.len());
    let numbers = tag[..end].split('.').filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
    (numbers, tag[end..].trim_start_matches('-'))
}

/// A version text like `11.8.9-MariaDB-ubu2404-log` or `8.2.1`.
pub fn version(text: &str) -> Option<Version> {
    let (n, _) = split(text);
    (n.len() >= 3).then(|| (n[0], n[1], n[2]))
}

fn series(v: Version) -> Series {
    (v.0, v.1)
}

pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// The MariaDB series Nextcloud recommends for its major version.
pub fn recommended_mariadb(nextcloud_major: u32) -> Option<Series> {
    match nextcloud_major {
        33..=35 => Some((11, 8)),
        36.. => Some((12, 3)),
        _ => None,
    }
}

/// Long-term releases of MariaDB; from 12 on, every `.3`.
pub fn lts(s: Series) -> bool {
    matches!(s, (10, 6) | (10, 11) | (11, 4) | (11, 8)) || (s.0 >= 12 && s.1 == 3)
}

/// The version a tag stands for now: its own number, or the one of the
/// numbered tag with the same content.
pub fn tag_version(tags: &[HubTag], tag: &str) -> Option<Version> {
    let (n, suffix) = split(tag);
    if n.len() == 3 && suffix.is_empty() {
        return Some((n[0], n[1], n[2]));
    }
    let digest = &tags.iter().find(|t| t.name == tag)?.digest;
    tags.iter().filter(|t| &t.digest == digest).filter_map(|t| plain(&t.name)).max()
}

/// `11.8.10`, nothing before or after.
fn plain(name: &str) -> Option<Version> {
    let (n, suffix) = split(name);
    (n.len() == 3 && suffix.is_empty()).then(|| (n[0], n[1], n[2]))
}

/// The newest numbered version of a series, with the same addition as the
/// tag in use (`-alpine`).
fn newest(tags: &[HubTag], s: Series, suffix: &str) -> Option<Version> {
    tags.iter()
        .filter_map(|t| {
            let (n, rest) = split(&t.name);
            (n.len() == 3 && rest == suffix && (n[0], n[1]) == s).then(|| (n[0], n[1], n[2]))
        })
        .max()
}

/// What an update would be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The image to use; the same as before if only its content is newer.
    pub image: String,
    pub to: Version,
    pub pull_only: bool,
    /// Another MariaDB series: its files are upgraded and cannot go back.
    pub major: bool,
}

/// The tags to ask Docker Hub for: the tag in use and the series that may
/// come into question. The newest tags are always asked for as well.
pub fn wanted_names(repo: Repo, tag: &str, running: Version, nextcloud_major: Option<u32>) -> Vec<String> {
    let mut names = vec![tag.to_string(), format!("{}.{}", running.0, running.1)];
    if repo == Repo::Mariadb
        && let Some(r) = nextcloud_major.and_then(recommended_mariadb)
    {
        names.push(format!("{}.{}", r.0, r.1));
    }
    names.dedup();
    names
}

/// The update for an image, if there is one within what Nextcloud
/// recommends. `running` is the version the server reports.
pub fn target(image: &str, running: Version, nextcloud_major: Option<u32>, tags: &[HubTag]) -> Option<Target> {
    let (repo, tag) = parse_ref(image)?;
    let name = &image[..image.len() - if image.ends_with(&format!(":{tag}")) { tag.len() + 1 } else { 0 }];
    let (numbers, suffix) = split(&tag);
    // `latest` and `lts` name no variant; `alpine` or `lts-noble` do.
    let suffix = if numbers.is_empty() {
        let word = suffix.split_once('-').map_or(suffix, |(first, _)| first);
        if matches!(word, "latest" | "lts") { suffix.split_once('-').map_or("", |(_, rest)| rest) } else { suffix }
    } else {
        suffix
    };
    let now = series(running);
    let limit = if repo == Repo::Mariadb { nextcloud_major.and_then(recommended_mariadb) } else { None };
    // Up to the recommended long-term series, never down from a newer one.
    let wanted = match limit {
        Some(r) if now < r && lts(r) => r,
        _ => now,
    };
    let pinned = |v: Version, exact: bool| {
        let t = if exact { show(v) } else { format!("{}.{}", v.0, v.1) };
        if suffix.is_empty() { format!("{name}:{t}") } else { format!("{name}:{t}-{suffix}") }
    };
    let found = if numbers.len() == 3 {
        let to = newest(tags, wanted, suffix)?;
        Target { image: pinned(to, true), to, pull_only: false, major: series(to) != now }
    } else {
        let points = tag_version(tags, &tag)?;
        let fits = match repo {
            // Redis keeps to what the user chose, newer content of the same tag.
            Repo::Redis => true,
            Repo::Mariadb => series(points) == wanted,
        };
        if fits {
            Target { image: image.to_string(), to: points, pull_only: true, major: series(points) != now }
        } else {
            // A tag that went past the recommendation (`latest`) or stays
            // below it: the series tag instead.
            let to = newest(tags, wanted, suffix)?;
            Target { image: pinned(to, false), to, pull_only: false, major: series(to) != now }
        }
    };
    let major = repo == Repo::Mariadb && found.major;
    (found.to > running).then_some(Target { major, ..found })
}

/// The finding about a service's image.
pub fn finding_id(service: ncm_api::ServiceKind) -> &'static str {
    match service {
        ncm_api::ServiceKind::Database => "upd.database_image",
        ncm_api::ServiceKind::Cache => "upd.cache_image",
    }
}

/// A button where the manager can change the image, else the reason.
pub fn offer(findings: &mut [ncm_api::Finding], o: &ncm_api::Observed) {
    for u in &o.service_updates {
        for f in findings.iter_mut().filter(|f| f.id == finding_id(u.service)) {
            match &u.problem {
                None => {
                    f.fixable = true;
                    f.needs_step_up = true;
                }
                Some(problem) => {
                    if let Some(g) = &mut f.guide {
                        g.note = Some(problem.clone());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(names: &[&str], digest: &str) -> Vec<HubTag> {
        names.iter().map(|n| HubTag { name: (*n).into(), digest: digest.into() }).collect()
    }

    fn hub() -> Vec<HubTag> {
        [
            t(&["latest", "13", "13.1", "13.1.2"], "d13"),
            t(&["lts", "12", "12.3", "12.3.4", "12.3.4-noble"], "d12"),
            t(&["11", "11.8", "11.8.10", "11.8-noble", "11.8.10-noble"], "d118"),
            t(&["11.8.9"], "d1189"),
            t(&["11.4", "11.4.14"], "d114"),
            t(&["10.11", "10.11.20"], "d1011"),
        ]
        .concat()
    }

    fn redis() -> Vec<HubTag> {
        [
            t(&["latest", "8", "8.12", "8.12.2", "alpine", "8.12.2-alpine"], "r812"),
            t(&["8.2", "8.2.13", "8.2.13-alpine", "8.2-alpine"], "r82"),
            t(&["8.2.1"], "r821"),
        ]
        .concat()
    }

    fn to(image: &str, running: &str, nc: u32, tags: &[HubTag]) -> Option<(String, String, bool, bool)> {
        target(image, version(running).unwrap(), Some(nc), tags).map(|t| (t.image, show(t.to), t.pull_only, t.major))
    }

    #[test]
    fn references() {
        assert_eq!(parse_ref("mariadb:11.8"), Some((Repo::Mariadb, "11.8".into())));
        assert_eq!(parse_ref("docker.io/library/redis"), Some((Repo::Redis, "latest".into())));
        assert_eq!(parse_ref("redis:8.2-alpine"), Some((Repo::Redis, "8.2-alpine".into())));
        for other in ["bitnami/redis:8", "mariadb@sha256:abc", "registry.example.test:5000/mariadb", "mariadb:$(x)"] {
            assert_eq!(parse_ref(other), None, "{other}");
        }
        assert_eq!(version("11.8.9-MariaDB-ubu2404-log"), Some((11, 8, 9)));
        assert_eq!(tag_version(&hub(), "lts"), Some((12, 3, 4)));
        assert_eq!(tag_version(&hub(), "11.8-noble"), Some((11, 8, 10)));
    }

    #[test]
    fn mariadb_up_to_the_recommendation() {
        let h = hub();
        // A fixed version: the newest of its series.
        assert_eq!(to("mariadb:11.8.9", "11.8.9", 35, &h), Some(("mariadb:11.8.10".into(), "11.8.10".into(), false, false)));
        // A series tag with newer content: the same tag, loaded again.
        assert_eq!(to("mariadb:11.8", "11.8.9", 35, &h), Some(("mariadb:11.8".into(), "11.8.10".into(), true, false)));
        // Below the recommendation: to the recommended series, in the same style.
        assert_eq!(to("mariadb:11.4", "11.4.14", 35, &h), Some(("mariadb:11.8".into(), "11.8.10".into(), false, true)));
        assert_eq!(to("mariadb:10.11.20", "10.11.20", 35, &h), Some(("mariadb:11.8.10".into(), "11.8.10".into(), false, true)));
        // `latest` went past the recommendation: the recommended series instead.
        assert_eq!(to("mariadb:latest", "11.8.9", 35, &h), Some(("mariadb:11.8".into(), "11.8.10".into(), false, false)));
        assert_eq!(to("redis:alpine", "8.2.1", 35, &redis()), Some(("redis:alpine".into(), "8.12.2".into(), true, false)));
        // Nextcloud 36 recommends 12.3.
        assert_eq!(to("mariadb:11.8", "11.8.10", 36, &h), Some(("mariadb:12.3".into(), "12.3.4".into(), false, true)));
        assert_eq!(to("mariadb:lts", "12.3.4", 35, &h), None, "newer than recommended stays, nothing newer");
        // Up to date, and the addition of a tag is kept.
        assert_eq!(to("mariadb:11.8", "11.8.10", 35, &h), None);
        assert_eq!(to("mariadb:11.8-noble", "11.8.9", 35, &h), Some(("mariadb:11.8-noble".into(), "11.8.10".into(), true, false)));
        // Never down, also not for an unknown Nextcloud.
        assert_eq!(to("mariadb:13.1", "13.1.2", 35, &h), None);
        assert_eq!(target("mariadb:11.8.9", (11, 8, 9), None, &h).map(|t| t.image), Some("mariadb:11.8.10".into()));
    }

    #[test]
    fn redis_follows_its_tag() {
        let r = redis();
        assert_eq!(to("redis:latest", "8.2.1", 35, &r), Some(("redis:latest".into(), "8.12.2".into(), true, false)));
        assert_eq!(to("redis:8.2", "8.2.1", 35, &r), Some(("redis:8.2".into(), "8.2.13".into(), true, false)));
        assert_eq!(to("redis:8.2.1", "8.2.1", 35, &r), Some(("redis:8.2.13".into(), "8.2.13".into(), false, false)));
        assert_eq!(to("redis:8.2-alpine", "8.2.1", 35, &r), Some(("redis:8.2-alpine".into(), "8.2.13".into(), true, false)));
        assert_eq!(to("redis:8", "8.12.2", 35, &r), None);
        assert_eq!(to("redis:unknown", "8.2.1", 35, &r), None, "a tag Docker Hub does not list");
    }
}

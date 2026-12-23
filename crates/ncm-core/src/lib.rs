//! Logic of Manager for Nextcloud without any system access: templates,
//! validation, generated configuration, checks and plans. Everything here
//! is a pure function of its inputs, so it is tested without a NAS.

#![forbid(unsafe_code)]

pub mod adopt;
pub mod advisor;
pub mod config;
pub mod guides;
pub mod images;
pub mod logs;
pub mod logview;
pub mod movepkg;
pub mod own_service;
pub mod pairing;
pub mod parts;
pub mod plan;
pub mod protocol;
pub mod rules;
pub mod secrets;
pub mod settings;
pub mod templates;
pub mod tz;
pub mod units;
pub mod validate;
pub mod versions;

/// Seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

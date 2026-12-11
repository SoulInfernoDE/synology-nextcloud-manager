//! Templates: starting profiles sized for the NAS.

use ncm_api::{Profile, SystemFacts, TemplateId, TemplateInfo};

use crate::units::format_size;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

/// All templates for this NAS.
pub fn all(facts: &SystemFacts) -> Vec<TemplateInfo> {
    [TemplateId::Recommended, TemplateId::Lean, TemplateId::ManyUsers]
        .into_iter()
        .map(|id| TemplateInfo {
            id,
            title: format!("template-{}", key(id)),
            description: format!("template-{}-why", key(id)),
            profile: build(id, facts),
        })
        .collect()
}

pub fn key(id: TemplateId) -> &'static str {
    match id {
        TemplateId::Recommended => "recommended",
        TemplateId::Lean => "lean",
        TemplateId::ManyUsers => "many-users",
        TemplateId::Custom => "custom",
    }
}

/// The template that fits the NAS best when nothing is chosen.
pub fn suggested(facts: &SystemFacts) -> TemplateId {
    if facts.memory_mb > 0 && facts.memory_mb < 3 * 1024 {
        TemplateId::Lean
    } else {
        TemplateId::Recommended
    }
}

/// A profile of the template, sized for the memory and processors of the NAS.
pub fn build(id: TemplateId, facts: &SystemFacts) -> Profile {
    let mut p = Profile { template: id, ..Profile::default() };
    let ram = if facts.memory_mb == 0 { 4 * GB } else { facts.memory_mb * MB };

    if let Some(version) = facts.php_versions.iter().max_by(|a, b| version_cmp(a, b)) {
        p.runtime.php_version = version.clone();
    }
    p.php.timezone = facts.timezone.clone();
    p.database.timezone = facts.timezone.clone();

    match id {
        TemplateId::Lean => {
            p.php.memory_limit = "512M".into();
            p.php.cli_memory_limit = "512M".into();
            p.php.upload_max_filesize = "4G".into();
            p.php.post_max_size = "4G".into();
            p.php.opcache_memory_mb = 128;
            p.php.opcache_interned_strings_mb = 16;
            p.php.apcu_shm_size = "32M".into();
            p.php.fpm = fpm(ram, 30, 64, 4, 20);
            p.database.buffer_pool_size = format_size(buffer_pool(ram, 16).min(256 * MB));
            p.database.log_file_size = "64M".into();
            p.database.log_buffer_size = "16M".into();
            p.database.max_connections = 100;
            p.database.tmp_table_size = "32M".into();
            p.cache.maxmemory = if ram < 2 * GB { "64mb".into() } else { "128mb".into() };
        }
        TemplateId::ManyUsers => {
            p.php.memory_limit = "2G".into();
            p.php.cli_memory_limit = "2G".into();
            p.php.upload_max_filesize = "50G".into();
            p.php.post_max_size = "50G".into();
            p.php.opcache_memory_mb = 512;
            p.php.opcache_interned_strings_mb = 64;
            p.php.apcu_shm_size = "256M".into();
            p.php.fpm = fpm(ram, 45, 80, 16, 200);
            p.database.buffer_pool_size = format_size(buffer_pool(ram, 8).min(4 * GB));
            p.database.max_connections = 500;
            p.cache.maxmemory = "1gb".into();
            p.cache.tcp_backlog = 65535;
        }
        TemplateId::Recommended | TemplateId::Custom => {
            p.php.fpm = fpm(ram, 40, 80, 8, 120);
            p.database.buffer_pool_size = format_size(buffer_pool(ram, 16).clamp(256 * MB, 2 * GB));
            p.cache.maxmemory = if ram < 8 * GB { "256mb".into() } else { "512mb".into() };
            if ram >= 8 * GB {
                p.cache.tcp_backlog = 65535;
            }
        }
    }
    p.web.max_request_workers = apache_workers(p.php.fpm.max_children);
    p
}

/// FPM workers: `share` percent of the memory, `per_worker` MB each.
fn fpm(ram: u64, share: u64, per_worker: u64, min: u32, max: u32) -> ncm_api::FpmSettings {
    let budget = ram / 100 * share;
    let children = u32::try_from(budget / (per_worker * MB)).unwrap_or(u32::MAX).clamp(min, max);
    let start = (children / 5).max(2);
    ncm_api::FpmSettings {
        mode: "dynamic".into(),
        max_children: children,
        start_servers: start,
        min_spare_servers: (children / 10).max(1),
        max_spare_servers: (children / 2).max(start),
    }
}

/// `ram / divisor`, rounded down to 128 MB.
fn buffer_pool(ram: u64, divisor: u64) -> u64 {
    let raw = ram / divisor;
    (raw / (128 * MB)).max(1) * (128 * MB)
}

/// Apache's worker MPM serves `ThreadsPerChild` (32) requests per process and
/// rounds `MaxRequestWorkers` down to a multiple of it. Enough for all FPM
/// workers plus a reserve for static files, at least 64.
pub fn apache_workers(fpm_children: u32) -> u32 {
    let wanted = fpm_children.saturating_add(fpm_children / 4).max(64);
    wanted.div_ceil(32) * 32
}

/// Compares versions like `8.2` and `8.10` numerically.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<u32> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    parts(a).cmp(&parts(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(memory_mb: u64) -> SystemFacts {
        SystemFacts {
            memory_mb,
            cpu_cores: 4,
            timezone: "Europe/Berlin".into(),
            php_versions: vec!["8.2".into(), "8.4".into()],
            ..SystemFacts::default()
        }
    }

    #[test]
    fn recommended_fits_twenty_gigabytes() {
        let p = build(TemplateId::Recommended, &facts(20 * 1024));
        assert_eq!(p.php.fpm.max_children, 102);
        assert_eq!(p.web.max_request_workers, 128);
        assert_eq!(p.database.buffer_pool_size, "1280M");
        assert_eq!(p.runtime.php_version, "8.4");
        assert_eq!(p.php.timezone, "Europe/Berlin");
    }

    #[test]
    fn lean_stays_small() {
        let p = build(TemplateId::Lean, &facts(1024));
        assert!(p.php.fpm.max_children <= 20);
        assert!(p.php.fpm.max_children >= 4);
        assert_eq!(p.cache.maxmemory, "64mb");
        assert_eq!(suggested(&facts(2048)), TemplateId::Lean);
        assert_eq!(suggested(&facts(8192)), TemplateId::Recommended);
    }

    #[test]
    fn apache_workers_are_multiples_of_32() {
        for children in [1, 20, 64, 102, 120, 200] {
            let w = apache_workers(children);
            assert_eq!(w % 32, 0);
            assert!(w >= children);
        }
    }

    #[test]
    fn fpm_spares_are_consistent() {
        for ram in [512, 1024, 4096, 20480, 65536] {
            for id in [TemplateId::Lean, TemplateId::Recommended, TemplateId::ManyUsers] {
                let f = build(id, &facts(ram)).php.fpm;
                assert!(f.min_spare_servers <= f.start_servers, "{ram} {id:?}");
                assert!(f.start_servers <= f.max_spare_servers, "{ram} {id:?}");
                assert!(f.max_spare_servers <= f.max_children, "{ram} {id:?}");
            }
        }
    }
}

//! What each Nextcloud major version needs. The table is a fallback: the
//! agent prefers `lib/versioncheck.php` of the installed Nextcloud.

use ncm_api::Severity;

/// Requirements of one major version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requirements {
    pub major: u32,
    pub php_min: (u32, u32),
    pub php_max: (u32, u32),
    pub mariadb_min: (u32, u32),
    pub postgresql_min: u32,
}

pub const TABLE: &[Requirements] = &[
    Requirements { major: 28, php_min: (8, 0), php_max: (8, 3), mariadb_min: (10, 3), postgresql_min: 12 },
    Requirements { major: 29, php_min: (8, 0), php_max: (8, 3), mariadb_min: (10, 3), postgresql_min: 12 },
    Requirements { major: 30, php_min: (8, 1), php_max: (8, 3), mariadb_min: (10, 6), postgresql_min: 12 },
    Requirements { major: 31, php_min: (8, 1), php_max: (8, 4), mariadb_min: (10, 6), postgresql_min: 13 },
    Requirements { major: 32, php_min: (8, 2), php_max: (8, 4), mariadb_min: (10, 6), postgresql_min: 14 },
    Requirements { major: 33, php_min: (8, 2), php_max: (8, 5), mariadb_min: (10, 11), postgresql_min: 14 },
    Requirements { major: 34, php_min: (8, 2), php_max: (8, 5), mariadb_min: (10, 11), postgresql_min: 14 },
    Requirements { major: 35, php_min: (8, 2), php_max: (8, 5), mariadb_min: (10, 11), postgresql_min: 14 },
];

pub fn requirements(major: u32) -> Option<Requirements> {
    TABLE.iter().copied().find(|r| r.major == major)
}

/// Major and minor of a version text like `10.11.6-MariaDB` or `8.4.28`.
pub fn major_minor(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

pub fn major(version: &str) -> Option<u32> {
    major_minor(version).map(|(m, _)| m)
}

/// Whether a PHP version fits a Nextcloud major version.
pub fn php_supported(nextcloud_major: u32, php: &str) -> Option<bool> {
    let r = requirements(nextcloud_major)?;
    let v = major_minor(php)?;
    Some(v >= r.php_min && v <= r.php_max)
}

/// A problem with the database version: (minimum, severity).
pub fn database_support(kind: &str, version: &str, nextcloud: Option<&str>) -> Option<(String, Severity)> {
    let current_major = nextcloud.and_then(major)?;
    let v = major_minor(version)?;
    let now = requirements(current_major)?;
    let next = requirements(current_major + 1);
    if kind.contains("postgres") {
        if v.0 < now.postgresql_min {
            return Some((now.postgresql_min.to_string(), Severity::Critical));
        }
        if next.is_some_and(|n| v.0 < n.postgresql_min) {
            return Some((next?.postgresql_min.to_string(), Severity::Warning));
        }
        return None;
    }
    if v < now.mariadb_min {
        return Some((format!("{}.{}", now.mariadb_min.0, now.mariadb_min.1), Severity::Critical));
    }
    if let Some(n) = next
        && v < n.mariadb_min {
            return Some((format!("{}.{}", n.mariadb_min.0, n.mariadb_min.1), Severity::Warning));
        }
    None
}

/// Reads the PHP bounds from `lib/versioncheck.php`:
/// `PHP_VERSION_ID < 80200` and `PHP_VERSION_ID >= 80500`.
pub fn parse_versioncheck(text: &str) -> Option<((u32, u32), (u32, u32))> {
    let re_min = regex::Regex::new(r"PHP_VERSION_ID\s*<\s*(\d)0(\d)00").ok()?;
    let re_max = regex::Regex::new(r"PHP_VERSION_ID\s*>=\s*(\d)0(\d)00").ok()?;
    let min = re_min.captures(text)?;
    let max = re_max.captures(text)?;
    let min = (min[1].parse().ok()?, min[2].parse().ok()?);
    let below: (u32, u32) = (max[1].parse().ok()?, max[2].parse().ok()?);
    let max = if below.1 == 0 { (below.0 - 1, 9) } else { (below.0, below.1 - 1) };
    Some((min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(major_minor("10.11.6-MariaDB-log"), Some((10, 11)));
        assert_eq!(major("35.0.3"), Some(35));
        assert_eq!(php_supported(35, "8.4.28"), Some(true));
        assert_eq!(php_supported(32, "8.1.2"), Some(false));
    }

    #[test]
    fn old_mariadb_warns_before_the_update() {
        assert_eq!(database_support("mysql", "10.6.12", Some("32.0.1")).map(|x| x.1), Some(Severity::Warning));
        assert_eq!(database_support("mysql", "10.6.12", Some("33.0.1")).map(|x| x.1), Some(Severity::Critical));
        assert_eq!(database_support("mysql", "11.8.9", Some("35.0.3")), None);
    }

    #[test]
    fn reads_versioncheck() {
        let text = "if (PHP_VERSION_ID < 80200) { … } if (PHP_VERSION_ID >= 80500) { … }";
        assert_eq!(parse_versioncheck(text), Some(((8, 2), (8, 4))));
    }
}

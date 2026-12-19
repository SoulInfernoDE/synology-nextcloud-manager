//! Sizes as PHP, MariaDB, Redis and Nextcloud write them.

/// Bytes of a PHP or MariaDB size like `512M`, `16G`, `128K`, `1024`.
/// `-1` and `0` mean "no limit" in PHP and give `None`.
pub fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || text == "-1" || text == "0" {
        return None;
    }
    let (number, unit) = split_number(text)?;
    let factor: u64 = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "k" | "kb" => 1 << 10,
        "m" | "mb" => 1 << 20,
        "g" | "gb" => 1 << 30,
        "t" | "tb" => 1 << 40,
        _ => return None,
    };
    number.checked_mul(factor)
}

fn split_number(text: &str) -> Option<(u64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let number = text[..end].parse().ok()?;
    Some((number, text[end..].trim()))
}

/// A size for display and config files: the largest whole unit (`1G`, `512M`).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [(u64, &str); 4] = [(1 << 40, "T"), (1 << 30, "G"), (1 << 20, "M"), (1 << 10, "K")];
    for (factor, unit) in UNITS {
        if bytes >= factor && bytes.is_multiple_of(factor) {
            return format!("{}{unit}", bytes / factor);
        }
    }
    bytes.to_string()
}

/// Checks a Nextcloud quota like `10 GB`, `500 MB`, `none` or `default`.
///
/// Nextcloud accepts more than it understands: `200,3 MB` (a decimal comma)
/// is stored and read as 200 bytes. Only a dot is accepted here.
pub fn valid_quota(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("default") {
        return true;
    }
    let re = regex::Regex::new(r"(?i)^\d+(\.\d+)? ?(b|kb|mb|gb|tb)$").expect("static regex");
    re.is_match(text)
}

/// A quota Nextcloud would misread, as it was most likely meant: a decimal
/// comma becomes a dot.
pub fn repaired_quota(text: &str) -> Option<String> {
    let dotted = text.trim().replace(',', ".");
    valid_quota(&dotted).then_some(dotted)
}

/// Redis memory like `512mb`, `1gb`, `0`.
pub fn parse_redis_size(text: &str) -> Option<u64> {
    let text = text.trim().to_ascii_lowercase();
    if text == "0" {
        return Some(0);
    }
    parse_size(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_php_sizes() {
        assert_eq!(parse_size("512M"), Some(512 << 20));
        assert_eq!(parse_size("16G"), Some(16 << 30));
        assert_eq!(parse_size("128k"), Some(128 << 10));
        assert_eq!(parse_size("1024"), Some(1024));
        assert_eq!(parse_size("-1"), None);
        assert_eq!(parse_size("1.5G"), None);
        assert_eq!(parse_size("G"), None);
    }

    #[test]
    fn writes_sizes() {
        assert_eq!(format_size(1 << 30), "1G");
        assert_eq!(format_size(513 << 20), "513M");
        assert_eq!(format_size(1000), "1000");
    }

    #[test]
    fn quotas_need_a_dot() {
        assert!(valid_quota("10 GB"));
        assert!(valid_quota("1.5 GB"));
        assert!(valid_quota("none"));
        assert!(!valid_quota("200,3 MB"));
        assert!(!valid_quota("lots"));
    }
}

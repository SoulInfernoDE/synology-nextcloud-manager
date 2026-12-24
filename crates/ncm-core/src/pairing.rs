//! Another NAS as a source: the address from a pairing code, the pinned
//! certificate and the request a paired NAS sends.
//!
//! The new NAS of a move pairs with the old one like an app does. The
//! agent has no TLS library of its own (the static builds carry no C code),
//! so it sends its requests with DSM's `curl` and pins the old NAS's public
//! key (`--pinnedpubkey`), taken from the certificate whose SHA-256 the
//! pairing code holds.

use sha2::{Digest, Sha256};

/// Path of the gateway below DSM's address (the project's own package).
pub const GATEWAY: &str = "/webman/3rdparty/NCManager/api.cgi";

/// Host and port of a pairing code's address, if it is the gateway of a
/// NAS over HTTPS.
pub fn api_address(url: &str) -> Option<(String, u16)> {
    let rest = url.strip_prefix("https://")?;
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    if !ncm_api::PACKAGES.iter().any(|p| ncm_api::gateway(p)[1..] == *path) {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => (h, p.parse::<u16>().ok()?),
        _ => (authority, 443),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let ok = !host.is_empty()
        && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
        && !host.starts_with('-')
        && port > 0;
    ok.then(|| (host.to_string(), port))
}

/// DSM's address as people type it (`nas.example.com`, `nas.example.com:5001`
/// or a full `https://` address) in one form, without a path.
pub fn base_address(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches('/');
    let authority = t.strip_prefix("https://").unwrap_or(t);
    if authority.contains('/') {
        return None;
    }
    let (host, port) = api_address(&format!("https://{authority}{GATEWAY}"))?;
    let host = if host.contains(':') { format!("[{host}]") } else { host };
    Some(if port == 443 { format!("https://{host}") } else { format!("https://{host}:{port}") })
}

/// Hosts that only work inside a browser session of Synology's relay.
pub fn relay_host(host: &str) -> bool {
    ["quickconnect.to", "quickconnect.cn"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// One DER element: tag, the whole element and its content.
fn element(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *input.first()?;
    let first = *input.get(1)?;
    let (len, head) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for b in input.get(2..2 + n)? {
            len = (len << 8) | usize::from(*b);
        }
        (len, 2 + n)
    };
    let end = head.checked_add(len)?;
    Some((tag, input.get(..end)?, input.get(head..end)?))
}

/// The `SubjectPublicKeyInfo` of an X.509 certificate (DER).
pub fn certificate_spki(der: &[u8]) -> Option<&[u8]> {
    let (tag, _, cert) = element(der)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, _, mut tbs) = element(cert)?;
    if tag != 0x30 {
        return None;
    }
    // [0] version (optional), serial, signature, issuer, validity, subject, key.
    let mut index = 0;
    while !tbs.is_empty() {
        let (tag, whole, _) = element(tbs)?;
        tbs = &tbs[whole.len()..];
        if index == 0 && tag == 0xa0 {
            continue;
        }
        if index == 5 {
            return (tag == 0x30).then_some(whole);
        }
        index += 1;
    }
    None
}

/// `curl --pinnedpubkey` value for a certificate (DER).
pub fn curl_pin(der: &[u8]) -> Option<String> {
    use base64::Engine;
    certificate_spki(der).map(|spki| format!("sha256//{}", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(spki))))
}

/// SHA-256 of a certificate (DER) as the pairing code carries it.
pub fn certificate_pin(der: &[u8]) -> String {
    hex::encode(Sha256::digest(der))
}

/// An id the other NAS gave (device, instance, job, package): plain
/// letters, digits and `-_`, so it is safe in a path.
pub fn valid_remote_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 96 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A self-signed P-256 certificate made with
    // `openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -subj /CN=nas.example.test`.
    const CERT: &str = "MIIBjDCCATGgAwIBAgIUdOtKxXdk5Sp7iY8drJH0TEiljd0wCgYIKoZIzj0EAwIwGzEZMBcGA1UEAwwQbmFzLmV4YW1wbGUudGVzdDAeFw0yNjEyMTgwMzQ0NDJaFw0zNjEyMTUwMzQ0NDJaMBsxGTAXBgNVBAMMEG5hcy5leGFtcGxlLnRlc3QwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAQlAPl47kv8kj35CiPjbUbViLAHBxYdRzSMUsgz3qeJzRLkwjCWTe+XnbaMgA7QHp50aFgZ0XSwCSBWappbWxWOo1MwUTAdBgNVHQ4EFgQUtG6hESBdvskUvA2F1KqkVZu+I9cwHwYDVR0jBBgwFoAUtG6hESBdvskUvA2F1KqkVZu+I9cwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNJADBGAiEA2r2pDF0A/W5V2NNvUhPC3kOOfnrQPpokYtgDmU6NonsCIQDggKbwMXhtub+JQ52RpmgbSKJgrkp+LxIE9JZmxeg/Kw==";

    fn der() -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(CERT).unwrap()
    }

    #[test]
    fn typed_addresses_get_one_form() {
        for (typed, base) in [
            ("nas.example.test", "https://nas.example.test"),
            (" https://nas.example.test:443/ ", "https://nas.example.test"),
            ("nas.example.test:5001", "https://nas.example.test:5001"),
            ("[2001:db8::1]:5001", "https://[2001:db8::1]:5001"),
        ] {
            assert_eq!(base_address(typed).as_deref(), Some(base), "{typed}");
        }
        for bad in ["", "http://nas.example.test", "nas.example.test/x", "a b", "user@nas.example.test", "nas.example.test:0"] {
            assert_eq!(base_address(bad), None, "{bad}");
        }
        assert!(relay_host("x.quickconnect.to") && !relay_host("quickconnect.to.example.test"));
    }

    #[test]
    fn addresses() {
        assert_eq!(api_address("https://nas.example.test:5001/webman/3rdparty/NCManager/api.cgi"), Some(("nas.example.test".into(), 5001)));
        assert_eq!(
            api_address("https://nas.example.test:5001/webman/3rdparty/manager-for-nextcloud/api.cgi"),
            Some(("nas.example.test".into(), 5001))
        );
        assert_eq!(api_address("https://nas.example.test:5001/webman/3rdparty/Other/api.cgi"), None);
        assert_eq!(api_address("https://192.0.2.4/webman/3rdparty/NCManager/api.cgi"), Some(("192.0.2.4".into(), 443)));
        assert_eq!(api_address("https://[2001:db8::1]:5001/webman/3rdparty/NCManager/api.cgi"), Some(("2001:db8::1".into(), 5001)));
        for bad in [
            "http://nas.example.test:5001/webman/3rdparty/NCManager/api.cgi",
            "https://nas.example.test:5001/other",
            "https://nas.example.test:99999/webman/3rdparty/NCManager/api.cgi",
            "https://nas example/webman/3rdparty/NCManager/api.cgi",
            "https://-x/webman/3rdparty/NCManager/api.cgi",
            "https://a@b/webman/3rdparty/NCManager/api.cgi",
        ] {
            assert_eq!(api_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn public_key_of_a_certificate() {
        let der = der();
        let spki = certificate_spki(&der).expect("spki");
        // The key info starts with the EC algorithm and holds the 65-byte point.
        assert_eq!(spki[0], 0x30);
        assert_eq!(spki.len(), 0x59 + 2);
        // As `openssl x509 -pubkey | openssl pkey -pubin -outform DER | sha256 | base64` gives it.
        assert_eq!(curl_pin(&der).unwrap(), "sha256//ujTcrS37V3oDGECrE8ANJBwG2i319d6U7/1s5oKCFNM=");
        assert_eq!(certificate_pin(&der).len(), 64);
        assert!(certificate_spki(&der[..40]).is_none());
        assert!(certificate_spki(b"\x30\x84\xff\xff\xff\xff").is_none());
        assert!(certificate_spki(&[]).is_none());
    }

    // DSM's own certificates are RSA: one made with `openssl req -newkey rsa:2048`.
    const RSA_CERT: &str = "MIIDBzCCAe+gAwIBAgIUFx8fRd3CGzwFV+q/me4vjePYPvEwDQYJKoZIhvcNAQELBQAwEzERMA8GA1UEAwwIc3lub2xvZ3kwHhcNMjYxMjE4MDM1OTQzWhcNMzYxMjE1MDM1OTQzWjATMREwDwYDVQQDDAhzeW5vbG9neTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCCAQoCggEBALEbssJlLtgtH+GUUYClbgCtnSUpNGUE1QHeBx2kkJcElnaRkc/I837YdDf226nKZRJywgouz6bPe794uNRspZqLHOGsX/n4dzE1i4Y+TNUa33rtsW+aHpMT55iaKlAmWlHOqA9W37MSa54yJUfDOZgj3EfmpPJh2T7Ahg7O/HPNHzhSO5agjQIJc8CYQ8rPaDhNfZdIMH/jksuEJhCHDYOXXFVYRTqaa6Gyv6kr+wg+FbuU1T2tXNC55MYA/cYW2Th+M5QgdT54YEu3dtgLpqWavtSM/ft2+DkHCVPzbHyih+cU/72+rBYJyLYZU1Ou5r3JpONTvfXDzjFoOEVIyx0CAwEAAaNTMFEwHQYDVR0OBBYEFJCBazzqkb/S9jzABwv9Q0Z1rePCMB8GA1UdIwQYMBaAFJCBazzqkb/S9jzABwv9Q0Z1rePCMA8GA1UdEwEB/wQFMAMBAf8wDQYJKoZIhvcNAQELBQADggEBAHEBMOV4OUSbXaLk9ULZ+E7M4x4Y4+tY34MzS3nf0xPkb6uhGDWuQzxDA/tVvwRAZbMOFZUG5oawMBIub0m1P3S579IMDjGFsTGCWRusAJ/m8uWfYmO9HUYxvstn+eE4MBHEBRDvk79glFi3Qi4Y2634Cqbtd54hn+8y8sxwRGIsbXHlp52PrKvoIFaSjS9wjduPLy85E+UpUU2Tm/wNeCegXM/xfS3gae1CU6+10AaK/DZnKvmSHCZxaKX5VTbe7wnOiDYez9uDL89xB8Z/mQBnH3eKKdlDBrkw5VgRrl9xznrNfrE+2cBHeqEsvf4c3s5d43cko2ew6Syc4+9s/V8=";

    #[test]
    fn public_key_of_an_rsa_certificate() {
        use base64::Engine;
        let der = base64::engine::general_purpose::STANDARD.decode(RSA_CERT).unwrap();
        assert_eq!(curl_pin(&der).unwrap(), "sha256//TvIm9tLH+9Nqb8JmHW5I3SuSEwT82YShnDxR9i5i9xU=");
    }

    #[test]
    fn remote_ids() {
        assert!(valid_remote_id("move-export-1766-AbC_1"));
        assert!(!valid_remote_id("../x"));
        assert!(!valid_remote_id(""));
        assert!(!valid_remote_id("a/b"));
    }
}

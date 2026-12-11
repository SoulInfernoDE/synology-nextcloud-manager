//! nginx rules for a Web Station nginx service.
//!
//! Web Station includes `/usr/local/etc/nginx/conf.d/<service id>/user.conf`
//! inside the service's `server` block, after its own `location` for PHP
//! files. A syntax error there stops DSM's nginx, which also serves DSM
//! itself, so the helper tests every change with `nginx -t` and goes back to
//! the backup when the test fails.
//!
//! The rules follow Nextcloud's admin manual, adapted for this context:
//! - Everything is nested in `location ^~ /`. A `^~` prefix match ends the
//!   search for regular expressions, so Web Station's own PHP location (which
//!   would hand *every* `.php` file to PHP-FPM) is never used for Nextcloud.
//! - No `server`, `map` or `upstream` blocks (not allowed in this context).
//! - Protected folders use `(?:$|/)`, so `/config` without a slash is denied too.
//! - Only Nextcloud's entry points reach PHP-FPM, with `try_files` against
//!   path-info tricks.
//! - Every location with `add_header` repeats all security headers and HSTS,
//!   because nginx drops inherited headers there.
//! - `acme-challenge` and `pki-validation` stay reachable.
//! - `fastcgi_intercept_errors off`: Web Station's error page profile would
//!   otherwise turn Nextcloud's own 401 (WebDAV sign-in) into a 404 page.

use ncm_api::Profile;

use crate::units::{format_size, parse_size};

/// Path of the include file of a service.
pub fn user_conf_path(service_id: &str) -> Option<String> {
    valid_service_id(service_id).then(|| format!("/usr/local/etc/nginx/conf.d/{service_id}/user.conf"))
}

/// Web Station's service ids are UUIDs.
pub fn valid_service_id(id: &str) -> bool {
    id.len() == 36
        && id.chars().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() }
        })
}

fn headers(hsts: bool) -> String {
    let mut out = String::from(
        "add_header Referrer-Policy \"no-referrer\" always;\n\
         add_header X-Content-Type-Options \"nosniff\" always;\n\
         add_header X-Frame-Options \"SAMEORIGIN\" always;\n\
         add_header X-Permitted-Cross-Domain-Policies \"none\" always;\n\
         add_header X-Robots-Tag \"noindex, nofollow\" always;\n",
    );
    if hsts {
        out.push_str("add_header Strict-Transport-Security \"max-age=15768000; includeSubDomains\" always;\n");
    }
    out
}

fn indent(text: &str, level: usize) -> String {
    let pad = "    ".repeat(level);
    text.lines()
        .map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// The include file for a native nginx service.
pub fn native_user_conf(p: &Profile, fpm_socket: &str) -> String {
    let body_size = parse_size(&p.php.upload_max_filesize).map_or_else(|| "0".to_string(), format_size);
    let timeout = p.web.timeout_seconds;
    let h = headers(p.web.hsts);
    let mut inner = String::new();
    inner.push_str(&format!(
        "client_max_body_size {body_size};\nclient_body_timeout {cbt}s;\nfastcgi_buffers 64 4K;\n\
         fastcgi_hide_header X-Powered-By;\n\n",
        cbt = p.web.client_body_timeout
    ));
    inner.push_str(&h);
    inner.push_str("\nlocation = /robots.txt {\n    allow all;\n    log_not_found off;\n    access_log off;\n}\n\n");
    inner.push_str(
        "location ^~ /.well-known {\n\
         \x20   location = /.well-known/carddav { return 301 /remote.php/dav/; }\n\
         \x20   location = /.well-known/caldav  { return 301 /remote.php/dav/; }\n\
         \x20   location /.well-known/acme-challenge    { try_files $uri $uri/ =404; }\n\
         \x20   location /.well-known/pki-validation    { try_files $uri $uri/ =404; }\n\
         \x20   return 301 /index.php$request_uri;\n}\n\n",
    );
    inner.push_str(
        "location ~ ^/(?:build|tests|config|lib|3rdparty|templates|data)(?:$|/) { return 404; }\n\
         location ~ ^/(?:\\.(?!well-known)|autotest|occ|issue|indie|db_|console) { return 404; }\n\
         location ~ ^/(?:composer\\.json|composer\\.lock|package\\.json|package-lock\\.json|core/shipped\\.json)$ { return 404; }\n\n",
    );
    inner.push_str(&format!(
        "location ~ \\.php(?:$|/) {{\n\
         \x20   rewrite ^/(?!index|remote|public|cron|core\\/ajax\\/update|status|ocs\\/v[12]|updater\\/.+|ocs-provider\\/.+|.+\\/richdocumentscode(_arm64)?\\/proxy) /index.php$request_uri;\n\
         \x20   fastcgi_split_path_info ^(.+?\\.php)(/.*)$;\n\
         \x20   set $path_info $fastcgi_path_info;\n\
         \x20   try_files $fastcgi_script_name =404;\n\
         \x20   include fastcgi_params;\n\
         \x20   fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;\n\
         \x20   fastcgi_param PATH_INFO $path_info;\n\
         \x20   fastcgi_param HTTPS on;\n\
         \x20   fastcgi_param modHeadersAvailable true;\n\
         \x20   fastcgi_param front_controller_active true;\n\
         \x20   fastcgi_pass unix:{socket};\n\
         \x20   fastcgi_intercept_errors off;\n\
         \x20   fastcgi_request_buffering on;\n\
         \x20   fastcgi_max_temp_file_size 0;\n\
         \x20   fastcgi_read_timeout {timeout}s;\n\
         \x20   fastcgi_send_timeout {timeout}s;\n\
         \x20   fastcgi_connect_timeout 60s;\n}}\n\n",
        socket = fpm_socket,
    ));
    // Static files: long caching, but the headers must be repeated.
    inner.push_str(&format!(
        "location ~ \\.(?:css|js|mjs|svg|gif|ico|jpg|png|webp|wasm|tflite|map|ogg|flac)$ {{\n\
         \x20   try_files $uri /index.php$request_uri;\n\
         {h2}\
         \x20   add_header Cache-Control \"public, max-age=15778463\" always;\n\
         \x20   access_log off;\n}}\n\n",
        h2 = indent(&h, 1),
    ));
    inner.push_str(&format!(
        "location ~ \\.(otf|woff2?)$ {{\n\
         \x20   try_files $uri /index.php$request_uri;\n\
         {h2}\
         \x20   add_header Cache-Control \"public, max-age=604800\" always;\n\
         \x20   access_log off;\n}}\n\n",
        h2 = indent(&h, 1),
    ));
    inner.push_str("location /remote {\n    return 301 /remote.php$request_uri;\n}\n\n");
    inner.push_str("location / {\n    try_files $uri $uri/ /index.php$request_uri;\n}\n");

    let mut out = String::from(
        "# Written by Manager for Nextcloud for this Web Station service.\n\
         # Changes here are overwritten; use the app instead.\n\
         index index.php index.html /index.php$request_uri;\n\
         gzip on;\ngzip_vary on;\ngzip_comp_level 4;\ngzip_min_length 256;\n\
         gzip_types text/css application/javascript application/json image/svg+xml text/javascript application/wasm;\n\n",
    );
    out.push_str("location ^~ / {\n");
    out.push_str(&indent(&inner, 1));
    out.push_str("}\n");
    out
}

/// Paths a check from outside must not be able to read (expect 403/404).
pub fn protected_paths() -> &'static [&'static str] {
    &[
        "/config/config.php",
        "/config",
        "/data/nextcloud.log",
        "/lib/base.php",
        "/3rdparty/autoload.php",
        "/occ",
        "/console.php",
        "/.htaccess",
        "/composer.json",
        "/core/shipped.json",
        "/build/",
        "/templates/",
    ]
}

/// Counts braces outside quotes and comments; the result must be balanced
/// and never go below zero (an extra `}` would close the server block).
pub fn braces_balanced(text: &str) -> bool {
    let mut depth: i64 = 0;
    for line in text.lines() {
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for c in line.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match (quote, c) {
                (_, '\\') => escaped = true,
                (None, '#') => break,
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), _) if c == q => quote = None,
                (None, '{') => depth += 1,
                (None, '}') => {
                    depth -= 1;
                    if depth < 0 {
                        return false;
                    }
                }
                _ => {}
            }
        }
    }
    depth == 0
}

/// Directives that must never appear in a service include.
pub fn forbidden_directives(text: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    for (word, name) in [
        ("server {", "server"),
        ("server{", "server"),
        ("map ", "map"),
        ("upstream ", "upstream"),
        ("ssl_protocols", "ssl_protocols"),
        ("ssl_ciphers", "ssl_ciphers"),
        ("alias ", "alias"),
    ] {
        if text.lines().any(|l| {
            let l = l.trim_start();
            !l.starts_with('#') && l.starts_with(word)
        }) && !found.contains(&name)
        {
            found.push(name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf() -> String {
        native_user_conf(&Profile::default(), "/run/php-fpm/php-00000000-0000-0000-0000-000000000000.sock")
    }

    #[test]
    fn rules_are_safe() {
        let c = conf();
        assert!(braces_balanced(&c), "{c}");
        assert!(forbidden_directives(&c).is_empty());
        assert!(c.contains("location ^~ / {"));
        assert!(c.contains("(?:$|/)"));
        assert!(c.contains("try_files $fastcgi_script_name =404;"));
        assert!(c.contains("fastcgi_request_buffering on;"));
        assert!(c.contains("fastcgi_intercept_errors off;"));
        assert!(c.contains("acme-challenge"));
        assert!(c.contains("client_max_body_size 16G;"));
        assert!(c.contains("client_body_timeout 300s;"));
        assert!(!c.contains("X-XSS-Protection"));
        assert!(!c.contains("X-Download-Options"));
    }

    #[test]
    fn every_location_with_headers_repeats_hsts() {
        let c = conf();
        // Count locations with Cache-Control: each must also send HSTS.
        for block in c.split("location ").skip(1) {
            let body: String = block.lines().take_while(|l| !l.trim().starts_with('}')).collect::<Vec<_>>().join("\n");
            if body.contains("Cache-Control") {
                assert!(body.contains("Strict-Transport-Security"), "{body}");
                assert!(body.contains("X-Content-Type-Options"), "{body}");
            }
        }
    }

    #[test]
    fn brace_counter() {
        assert!(braces_balanced("a { b { } } # }"));
        assert!(!braces_balanced("}\n{"));
        assert!(!braces_balanced("a {"));
        assert!(braces_balanced("return 301 \"}\";"));
    }

    #[test]
    fn finds_forbidden_blocks() {
        assert_eq!(forbidden_directives("server {\nlisten 80;\n}"), vec!["server"]);
        assert_eq!(forbidden_directives("# server {"), Vec::<&str>::new());
        assert_eq!(forbidden_directives("location /x { alias /p/; }"), Vec::<&str>::new());
        assert_eq!(forbidden_directives("alias /p;"), vec!["alias"]);
    }

    #[test]
    fn service_ids() {
        assert!(valid_service_id("d7ba399c-49f8-4383-b3d4-8ae8e7dceac9"));
        assert!(!valid_service_id("../../etc/passwd"));
        assert!(user_conf_path("x/../y").is_none());
    }
}

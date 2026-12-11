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
    id.len() == 36 && id.chars().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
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
    text.lines().map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") }).collect::<Vec<_>>().join("\n") + "\n"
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

/// One statement of an nginx file: its words, and whether it opens a block.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Statement { line: usize, words: Vec<String>, block: bool },
    Close { line: usize },
}

/// Splits nginx text into statements the way nginx reads it: quotes only
/// at the start of a word, `\` escapes the next character, `#` starts a
/// comment at the start of a word.
fn items(text: &str) -> Result<Vec<Item>, String> {
    fn end_word(words: &mut Vec<String>, word: &mut String, in_word: &mut bool) {
        if *in_word {
            words.push(std::mem::take(word));
            *in_word = false;
        }
    }
    let mut out = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    let mut line = 1;
    let mut start_line = 1;
    let mut comment = false;
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
            comment = false;
        }
        if comment {
            continue;
        }
        if let Some(q) = quote {
            if c == '\\' {
                word.push(c);
                if let Some(n) = chars.next() {
                    word.push(n);
                }
            } else if c == q {
                quote = None;
                words.push(std::mem::take(&mut word));
                in_word = false;
            } else {
                word.push(c);
            }
            continue;
        }
        match c {
            _ if c.is_whitespace() => end_word(&mut words, &mut word, &mut in_word),
            '#' if !in_word => comment = true,
            '"' | '\'' if !in_word => {
                if words.is_empty() {
                    start_line = line;
                }
                quote = Some(c);
                in_word = true;
            }
            ';' | '{' => {
                end_word(&mut words, &mut word, &mut in_word);
                if words.is_empty() {
                    return Err(format!("line {line}: empty statement"));
                }
                out.push(Item::Statement { line: start_line, words: std::mem::take(&mut words), block: c == '{' });
            }
            '}' => {
                end_word(&mut words, &mut word, &mut in_word);
                if !words.is_empty() {
                    return Err(format!("line {line}: statement without ;"));
                }
                out.push(Item::Close { line });
            }
            _ => {
                if !in_word && words.is_empty() {
                    start_line = line;
                }
                in_word = true;
                word.push(c);
                if c == '\\'
                    && let Some(n) = chars.next()
                {
                    if n == '\n' {
                        line += 1;
                    }
                    word.push(n);
                }
            }
        }
    }
    if quote.is_some() || in_word || !words.is_empty() {
        return Err(format!("line {line}: unterminated statement"));
    }
    Ok(out)
}

/// Problems of a service include: everything that is not a directive the
/// generator writes, with the argument forms it uses. Empty = safe.
///
/// Missing on purpose: `root`, `alias`, `include` (other than
/// `fastcgi_params`), logs with paths, `load_module`, `proxy_pass`,
/// scripting modules, `server`, `map`, `upstream`, `if` and any
/// `fastcgi_param` that sets PHP values.
pub fn unsafe_directives(text: &str) -> Vec<String> {
    let items = match items(text) {
        Ok(i) => i,
        Err(e) => return vec![e],
    };
    let re = |p: &str| regex::Regex::new(p).expect("static regex");
    let size = re(r"^[0-9]{1,12}[kKmMgG]?$");
    let time = re(r"^[0-9]{1,7}(ms|s|m|h)?$");
    let on_off = |a: &str| a == "on" || a == "off";
    let token = re(r"^[^\s;{}'\x22`]{1,400}$");
    let path_like = re(r"^[A-Za-z0-9_./$=-]{1,200}$");
    let header = re(r"^[A-Za-z0-9-]{1,64}$");
    let mime = re(r"^[a-z0-9.+-]{1,64}/[a-z0-9.+-]{1,64}$");
    let socket = re(r"^unix:/run/php-fpm/php-[0-9a-f-]{36}\.sock$");
    let var = re(r"^\$[a-z_]{1,32}$");
    let mut problems = Vec::new();
    let mut depth = 0usize;
    for item in &items {
        let (line, words, block) = match item {
            Item::Close { line } => {
                if depth == 0 {
                    problems.push(format!("line {line}: unbalanced }}"));
                }
                depth = depth.saturating_sub(1);
                continue;
            }
            Item::Statement { line, words, block } => (*line, words, *block),
        };
        let name = words[0].as_str();
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let n = args.len();
        if args.iter().any(|a| a.chars().any(char::is_control) || a.contains("${")) {
            problems.push(format!("line {line}: {name}: argument"));
            continue;
        }
        let ok = match name {
            "location" => {
                block
                    && match args.as_slice() {
                        [m, pattern] => ["=", "~", "~*", "^~"].contains(m) && token.is_match(pattern),
                        [pattern] => pattern.starts_with('/') && token.is_match(pattern),
                        _ => false,
                    }
            }
            _ if block => false,
            "index" => n >= 1 && args.iter().all(|a| path_like.is_match(a)),
            "gzip" | "gzip_vary" | "log_not_found" | "fastcgi_intercept_errors" | "fastcgi_request_buffering" => n == 1 && on_off(args[0]),
            "gzip_comp_level" => n == 1 && args[0].len() == 1 && args[0].chars().all(|c| c.is_ascii_digit()),
            "gzip_min_length" | "client_max_body_size" | "fastcgi_max_temp_file_size" => n == 1 && size.is_match(args[0]),
            "gzip_types" => n >= 1 && args.iter().all(|a| mime.is_match(a)),
            "client_body_timeout" | "fastcgi_read_timeout" | "fastcgi_send_timeout" | "fastcgi_connect_timeout" => {
                n == 1 && time.is_match(args[0])
            }
            "fastcgi_buffers" => n == 2 && args[0].chars().all(|c| c.is_ascii_digit()) && size.is_match(args[1]),
            "fastcgi_hide_header" => n == 1 && header.is_match(args[0]),
            "add_header" => (n == 2 || (n == 3 && args[2] == "always")) && header.is_match(args[0]),
            "allow" => args == ["all"],
            "access_log" => args == ["off"],
            "return" => {
                (n == 1 || n == 2)
                    && args[0].len() == 3
                    && args[0].chars().all(|c| c.is_ascii_digit())
                    && (n == 1 || (args[1].starts_with('/') && token.is_match(args[1])))
            }
            "try_files" => n >= 2 && args.iter().all(|a| path_like.is_match(a)),
            "rewrite" => {
                (n == 2 || (n == 3 && ["last", "break", "redirect", "permanent"].contains(&args[2])))
                    && token.is_match(args[0])
                    && args[1].starts_with('/')
                    && path_like.is_match(args[1])
            }
            "fastcgi_split_path_info" => n == 1 && token.is_match(args[0]),
            "set" => n == 2 && var.is_match(args[0]) && var.is_match(args[1]),
            "include" => args == ["fastcgi_params"],
            "fastcgi_param" => {
                n == 2
                    && ["SCRIPT_FILENAME", "PATH_INFO", "HTTPS", "modHeadersAvailable", "front_controller_active"].contains(&args[0])
                    && path_like.is_match(args[1])
            }
            "fastcgi_pass" => n == 1 && socket.is_match(args[0]),
            _ => false,
        };
        if !ok {
            problems.push(format!("line {line}: {name} not allowed"));
        }
        if block {
            depth += 1;
            if depth > 4 {
                problems.push(format!("line {line}: nesting"));
            }
        }
    }
    if depth != 0 {
        problems.push("unclosed block".into());
    }
    problems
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
        assert!(unsafe_directives(&c).is_empty(), "{:?}", unsafe_directives(&c));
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
    fn only_generated_directives() {
        for bad in [
            "server {\nlisten 80;\n}",
            "location /x { alias / ; }",
            "location /x { root /; }",
            "alias /p;",
            "include /etc/shadow;",
            "include fastcgi_params ; include /tmp/x;",
            "access_log /etc/cron.d/x;",
            "error_log /tmp/x debug;",
            "load_module /tmp/x.so;",
            "content_by_lua_block { os.execute('id') }",
            "perl_modules /tmp;",
            "js_import /tmp/x.js;",
            "location / { proxy_pass http://unix:/var/run/docker.sock:/; }",
            "fastcgi_pass unix:/var/run/docker.sock;",
            "fastcgi_param PHP_VALUE \"auto_prepend_file=/tmp/x\";",
            "fastcgi_param PHP_ADMIN_VALUE open_basedir=/;",
            "map $x $y { }",
            "if ($x) { return 403; }",
            "location / { return 404; ",
            "}",
            "add_header X \"unterminated;",
            "location /x { try_files ${uri} =404; }",
            "location /x { return 404; } }",
        ] {
            assert!(!unsafe_directives(bad).is_empty(), "{bad}");
        }
        assert!(unsafe_directives("# server {\nlocation = /x { return 404; }").is_empty());
        assert!(unsafe_directives("add_header X-Robots-Tag \"noindex; nofollow\" always;").is_empty());
    }

    #[test]
    fn service_ids() {
        assert!(valid_service_id("d7ba399c-49f8-4383-b3d4-8ae8e7dceac9"));
        assert!(!valid_service_id("../../etc/passwd"));
        assert!(user_conf_path("x/../y").is_none());
    }
}

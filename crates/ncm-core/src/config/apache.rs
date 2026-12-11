//! Apache 2.4 of Web Station: the manager's block in `sites-enabled/user.conf`.
//!
//! Apache loads `user.conf` after Synology's `httpd-mpm.conf` and the file
//! survives package updates, so it is the place for:
//! - `ServerName` (no AH00558 at every start),
//! - `MaxRequestWorkers` as a multiple of `ThreadsPerChild` (Synology sets the
//!   old alias `MaxClients 150`, which Apache rounds down to 128),
//! - long timeouts for uploads,
//! - redirects of `/favicon.ico` and touch icons to Nextcloud's theming app
//!   (Nextcloud ships no such files, so every browser causes a 404 and AH00128).

use ncm_api::Profile;

/// The file Web Station's Apache includes and leaves alone.
pub const USER_CONF: &str = "/usr/local/etc/apache24/sites-enabled/user.conf";

/// Body of the managed block.
pub fn user_conf_block(p: &Profile) -> String {
    let workers = p.web.max_request_workers.clamp(32, 512);
    let server_limit = workers.div_ceil(32).max(4);
    let mut out = format!(
        "ServerName localhost\n\
         <IfModule mpm_worker_module>\n    ServerLimit {server_limit}\n    MaxRequestWorkers {workers}\n</IfModule>\n\
         TimeOut {timeout}\n\
         <IfModule reqtimeout_module>\n    RequestReadTimeout header=20-40,MinRate=500 body=0\n</IfModule>\n",
        timeout = p.web.timeout_seconds,
    );
    if p.web.favicon_redirects {
        out.push_str(&format!(
            "<If \"%{{DOCUMENT_ROOT}} == '{root}'\">\n    \
             RedirectMatch 301 \"^/favicon\\.ico$\" \"/index.php/apps/theming/favicon\"\n    \
             RedirectMatch 301 \"^/apple-touch-icon(-precomposed)?\\.png$\" \"/index.php/apps/theming/icon\"\n\
             </If>\n",
            root = escape(&p.paths.webroot),
        ));
    }
    out
}

fn escape(path: &str) -> String {
    path.replace(['\\', '\'', '"'], "")
}

/// Apache messages of level *info* that Web Station logs like errors
/// (`LogLevel info` is fixed in its template).
pub fn harmless_message(message: &str) -> bool {
    ["AH00128", "AH00558", "AH01276", "AH00094", "AH00489", "AH00490", "AH00493"]
        .iter()
        .any(|code| message.contains(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_has_the_fixes() {
        let p = Profile::default();
        let b = user_conf_block(&p);
        assert!(b.contains("ServerName localhost"));
        assert!(b.contains("MaxRequestWorkers 128"));
        assert!(b.contains("ServerLimit 4"));
        assert!(b.contains("TimeOut 3600"));
        assert!(b.contains("body=0"));
        assert!(b.contains("'/volume1/web/nextcloud'"));
        assert!(b.contains("/index.php/apps/theming/favicon"));
    }

    #[test]
    fn large_worker_counts_raise_the_server_limit() {
        let mut p = Profile::default();
        p.web.max_request_workers = 256;
        let b = user_conf_block(&p);
        assert!(b.contains("ServerLimit 8"));
    }

    #[test]
    fn known_info_messages() {
        assert!(harmless_message("AH00128: File does not exist: /volume1/web/nextcloud/favicon.ico"));
        assert!(!harmless_message("AH01071: Got error 'PHP message: PHP Fatal error'"));
    }
}

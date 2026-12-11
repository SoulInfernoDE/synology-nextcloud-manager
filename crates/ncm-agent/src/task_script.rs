//! The script of the DSM task that runs the root helper.
//!
//! An administrator creates the task once (DSM asks for the password). DSM
//! keeps the script inside the task, so the package account cannot change
//! what runs as root. The script trusts exactly one program: the one whose
//! SHA-256 the administrator approved, or one signed with the release key
//! (so signed package updates need no new approval). It copies the
//! package's program to a root-only folder, checks the copy and runs it.

use crate::helper::tasks::HELPER_TASK;
use crate::state::PACKAGE;

/// Version of the script; a newer package asks to renew the task.
pub const SCRIPT_VERSION: u32 = 1;

/// ECDSA P-256 public key of release signatures (PEM); DSM's OpenSSL 1.1.1
/// verifies it with `openssl dgst -sha256`. Release builds sign the
/// program; `ncmanager.sig` lies next to it.
pub const RELEASE_KEY: &str = include_str!("../share/release-signing.pem");

const TEMPLATE: &str = r#"#!/bin/sh
# Root helper of Manager for Nextcloud (task script @VERSION@).
# DSM keeps this script in the task. It checks the package's program and
# runs a root-only copy of it; nothing else is read from the package.
PKG='@PKG@'
TRUSTED='@SHA256@'
RUN=/run/ncm-helper
PATH=/usr/syno/sbin:/usr/syno/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
umask 077
mkdir -p "$RUN"
GID=$(awk -F: -v g="$PKG" '$1 == g { print $3 }' /etc/group)
[ -n "$GID" ] || exit 1
chown "root:$GID" "$RUN"
chmod 750 "$RUN"
cat > "$RUN/release.pem" <<'NCM_KEY'
@KEY@NCM_KEY
START=$(date +%s)
# The package may ask a running script to end (after a new script was saved).
restart_requested() {
  M="/var/packages/$PKG/var/run/helper-restart"
  [ -f "$M" ] && [ "$(stat -c %Y "$M")" -gt "$START" ]
}
state() {
  printf '{"state":"%s","sha256":"%s","script":@VERSION@,"time":%s}\n' "$1" "$2" "$(date +%s)" > "$RUN/task.json"
  chgrp "$GID" "$RUN/task.json"
  chmod 640 "$RUN/task.json"
}
while :; do
  if restart_requested; then
    state stopped ""
    exit 0
  fi
  if [ ! -d "/var/packages/$PKG" ]; then
    synowebapi --exec api=SYNO.Core.EventScheduler method=delete version=1 task_name='"@TASK@"' >/dev/null 2>&1
    rm -rf "$RUN"
    exit 0
  fi
  BIN="/var/packages/$PKG/target/bin/ncmanager"
  if [ -f "$BIN" ] && cp "$BIN" "$RUN/ncm.new"; then
    rm -f "$RUN/ncm.sig"
    [ -f "$BIN.sig" ] && cp "$BIN.sig" "$RUN/ncm.sig"
    SUM=$(sha256sum "$RUN/ncm.new" | cut -d' ' -f1)
    OK=0
    [ "$SUM" = "$TRUSTED" ] && OK=1
    if [ "$OK" = 0 ] && [ -s "$RUN/ncm.sig" ] && openssl dgst -sha256 -verify "$RUN/release.pem" -signature "$RUN/ncm.sig" "$RUN/ncm.new" >/dev/null 2>&1; then
      OK=1
    fi
    if [ "$OK" = 1 ]; then
      mv -f "$RUN/ncm.new" "$RUN/ncm"
      chmod 700 "$RUN/ncm"
      state running "$SUM"
      "$RUN/ncm" helper --package "$PKG" --socket "$RUN/helper.sock"
      state stopped "$SUM"
      sleep 2
      continue
    fi
    rm -f "$RUN/ncm.new"
    state needs_approval "$SUM"
  else
    state missing ""
  fi
  sleep 30
done
"#;

/// The script for a trusted program hash.
pub fn script(trusted_sha256: &str) -> String {
    // Only a real SHA-256 goes into the script; anything else trusts nothing.
    let hash = if trusted_sha256.len() == 64 && trusted_sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        trusted_sha256.to_ascii_lowercase()
    } else {
        "none".into()
    };
    TEMPLATE
        .replace("@VERSION@", &SCRIPT_VERSION.to_string())
        .replace("@PKG@", PACKAGE)
        .replace("@SHA256@", &hash)
        .replace("@TASK@", HELPER_TASK)
        .replace("@KEY@", RELEASE_KEY)
}

/// State the task script reports.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct TaskState {
    pub state: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub script: u32,
    #[serde(default)]
    pub time: u64,
}

pub fn read_state() -> Option<TaskState> {
    let dir = crate::helper_client::socket_path();
    let path = dir.parent()?.join("task.json");
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_is_filled() {
        let s = script("ab12; rm -rf /");
        assert!(s.contains("TRUSTED='none'"));
        let good = "a".repeat(64);
        assert!(script(&good).contains(&format!("TRUSTED='{good}'")));
        assert!(!s.contains('@'));
        assert!(s.contains("BEGIN PUBLIC KEY"));
        assert!(s.contains(&format!("PKG='{PACKAGE}'")));
    }

    #[test]
    fn script_is_valid_shell() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("task.sh");
        std::fs::write(&path, script("00")).unwrap();
        let out = std::process::Command::new("sh").arg("-n").arg(&path).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

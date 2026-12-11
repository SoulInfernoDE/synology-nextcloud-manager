//! The script of the DSM task that runs the root helper.
//!
//! An administrator creates the task once (DSM asks for the password). DSM
//! keeps the script inside the task, so the package account cannot change
//! what runs as root. The script trusts a program signed with the release
//! key first (so signed package updates need no new approval), else only
//! the one whose SHA-256 the administrator approved. It copies the
//! package's program to a root-only folder, checks the copy and runs it.
//!
//! Signed programs have a version floor: the script stores the version of
//! the last signed program it accepted in a root-only file and refuses
//! older signed builds, so an old release with known flaws cannot be put
//! back in place.

use crate::helper::tasks::HELPER_TASK;
use crate::state::PACKAGE;

/// Version of the script; a newer package asks to renew the task.
pub const SCRIPT_VERSION: u32 = 2;

/// ECDSA P-256 public key of release signatures (PEM); DSM's OpenSSL 1.1.1
/// verifies it with `openssl dgst -sha256`. Release builds sign the
/// program; `ncmanager.sig` lies next to it.
pub const RELEASE_KEY: &str = include_str!("../share/release-signing.pem");

/// Root-only folder of the helper on the system partition; the version
/// floor lives there (see `helper::files::home`).
pub const FLOOR_DIR: &str = "/usr/local/etc/ncmanager";

/// Shell functions of the version floor (POSIX sh, BusyBox ash).
pub const VERSION_FUNCTIONS: &str = r#"# x.y.z from a version text ("ncmanager 1.2.3" or "1.2.3-rc1"); empty if none.
plain_version() {
  pv=${1#ncmanager }
  pv=${pv%%[-+ ]*}
  case "$pv" in
    *[!0-9.]* | .* | *. | *..* | *[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]*) pv= ;;
  esac
  case "$pv" in
    *.*.*.*) pv= ;;
    *.*.*) ;;
    *) pv= ;;
  esac
  printf '%s' "$pv"
}
# True if version $1 >= version $2 (both x.y.z).
version_ge() {
  va=$1
  vb=$2
  for _ in 1 2 3; do
    xa=${va%%.*}
    xb=${vb%%.*}
    [ "$xa" -gt "$xb" ] && return 0
    [ "$xa" -lt "$xb" ] && return 1
    va=${va#*.}
    vb=${vb#*.}
  done
  return 0
}
# A signed program ($1, already verified) is accepted only if its version is
# not below the one stored in $2; the stored version then moves up.
version_floor_ok() {
  NEWV=$(plain_version "$("$1" version 2>/dev/null | head -n 1)")
  OLDV=$(plain_version "$(cat "$2" 2>/dev/null)")
  [ -n "$NEWV" ] || return 1
  if [ -n "$OLDV" ] && ! version_ge "$NEWV" "$OLDV"; then
    return 1
  fi
  if [ -z "$OLDV" ] || ! version_ge "$OLDV" "$NEWV"; then
    printf '%s\n' "$NEWV" > "$2.tmp" && chmod 600 "$2.tmp" && mv -f "$2.tmp" "$2" || return 1
  fi
  return 0
}
"#;

const TEMPLATE: &str = r#"#!/bin/sh
# Root helper of Manager for Nextcloud (task script @VERSION@).
# DSM keeps this script in the task. It checks the package's program and
# runs a root-only copy of it; nothing else is read from the package.
PKG='@PKG@'
TRUSTED='@SHA256@'
RUN=/run/ncm-helper
KEEP='@FLOOR_DIR@'
FLOOR="$KEEP/helper-version"
PATH=/usr/syno/sbin:/usr/syno/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
umask 077
mkdir -p "$RUN" "$KEEP"
chown root:root "$KEEP"
chmod 700 "$KEEP"
GID=$(awk -F: -v g="$PKG" '$1 == g { print $3 }' /etc/group)
[ -n "$GID" ] || exit 1
chown "root:$GID" "$RUN"
chmod 750 "$RUN"
cat > "$RUN/release.pem" <<'NCM_KEY'
@KEY@NCM_KEY
@FUNCTIONS@
START=$(date +%s)
# The package may ask a running script to end (after a new script was saved).
restart_requested() {
  M="/var/packages/$PKG/var/run/helper-restart"
  [ -f "$M" ] && [ "$(stat -c %Y "$M")" -gt "$START" ]
}
state() {
  printf '{"state":"%s","sha256":"%s","signed":%s,"script":@VERSION@,"time":%s}\n' "$1" "$2" "${3:-false}" "$(date +%s)" > "$RUN/task.json"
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
    SIGNED=false
    REFUSED=needs_approval
    # The release signature comes first; a signed program must not be older
    # than the last signed one accepted. The approved hash is the fallback
    # for builds without a signature.
    if [ -s "$RUN/ncm.sig" ] && openssl dgst -sha256 -verify "$RUN/release.pem" -signature "$RUN/ncm.sig" "$RUN/ncm.new" >/dev/null 2>&1; then
      SIGNED=true
      chmod 700 "$RUN/ncm.new"
      if version_floor_ok "$RUN/ncm.new" "$FLOOR"; then
        OK=1
      else
        REFUSED=too_old
      fi
    elif [ "$SUM" = "$TRUSTED" ]; then
      OK=1
    fi
    if [ "$OK" = 1 ]; then
      mv -f "$RUN/ncm.new" "$RUN/ncm"
      chmod 700 "$RUN/ncm"
      state running "$SUM" "$SIGNED"
      "$RUN/ncm" helper --package "$PKG" --socket "$RUN/helper.sock"
      state stopped "$SUM" "$SIGNED"
      sleep 2
      continue
    fi
    rm -f "$RUN/ncm.new"
    state "$REFUSED" "$SUM" "$SIGNED"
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
        .replace("@FUNCTIONS@", VERSION_FUNCTIONS.trim_end())
        .replace("@VERSION@", &SCRIPT_VERSION.to_string())
        .replace("@PKG@", PACKAGE)
        .replace("@SHA256@", &hash)
        .replace("@TASK@", HELPER_TASK)
        .replace("@FLOOR_DIR@", FLOOR_DIR)
        .replace("@KEY@", RELEASE_KEY)
}

/// Whether `bin` carries a valid release signature in `<bin>.sig` (DER, as
/// `openssl dgst -sha256 -sign` writes it), the check the task script makes.
pub fn release_signed(bin: &std::path::Path) -> bool {
    let mut sig_path = bin.as_os_str().to_owned();
    sig_path.push(".sig");
    let (Ok(data), Ok(sig)) = (std::fs::read(bin), std::fs::read(&sig_path)) else { return false };
    verify_release(RELEASE_KEY, &data, &sig)
}

fn verify_release(key_pem: &str, data: &[u8], der: &[u8]) -> bool {
    use p256::ecdsa::signature::Verifier;
    use p256::pkcs8::DecodePublicKey;
    let Ok(key) = p256::ecdsa::VerifyingKey::from_public_key_pem(key_pem) else { return false };
    let Ok(sig) = p256::ecdsa::Signature::from_der(der) else { return false };
    key.verify(data, &sig).is_ok()
}

/// State the task script reports.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct TaskState {
    pub state: String,
    #[serde(default)]
    pub sha256: String,
    /// The program carried a valid release signature.
    #[serde(default)]
    pub signed: bool,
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
        assert!(s.contains(&format!("KEEP='{FLOOR_DIR}'")));
        assert!(s.contains("version_floor_ok()"));
    }

    #[test]
    fn signature_comes_before_the_hash() {
        let s = script(&"a".repeat(64));
        let sig = s.find("openssl dgst -sha256 -verify").unwrap();
        let hash = s.find("elif [ \"$SUM\" = \"$TRUSTED\" ]").unwrap();
        let floor = s.find("version_floor_ok \"$RUN/ncm.new\" \"$FLOOR\"").unwrap();
        assert!(sig < floor && floor < hash);
    }

    #[test]
    fn script_is_valid_shell() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("task.sh");
        std::fs::write(&path, script("00")).unwrap();
        let out = std::process::Command::new("sh").arg("-n").arg(&path).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        if let Some(bb) = ["/bin/busybox", "/usr/bin/busybox"].into_iter().find(|p| std::path::Path::new(p).exists()) {
            let out = std::process::Command::new(bb).arg("ash").arg("-n").arg(&path).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
    }

    /// Runs `code` after the script's version functions with `sh`, and
    /// with BusyBox's ash (DSM's shell) where it is installed: both agree.
    fn sh(code: &str) -> (bool, String) {
        let full = format!("{VERSION_FUNCTIONS}\n{code}");
        let run = |cmd: &mut std::process::Command| {
            let out = cmd.output().unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
        };
        let result = run(std::process::Command::new("sh").arg("-c").arg(&full));
        if let Some(bb) = ["/bin/busybox", "/usr/bin/busybox"].into_iter().find(|p| std::path::Path::new(p).exists()) {
            assert_eq!(run(std::process::Command::new(bb).arg("ash").arg("-c").arg(&full)), result, "{code}");
        }
        result
    }

    #[test]
    fn versions_are_read_strictly() {
        for (text, want) in [
            ("ncmanager 0.1.0", "0.1.0"),
            ("1.10.2", "1.10.2"),
            ("ncmanager 2.0.0-rc.1", "2.0.0"),
            ("ncmanager 1.2", ""),
            ("1.2.3.4", ""),
            ("1..3", ""),
            ("x.y.z", ""),
            ("1.2.3; rm -rf /", ""),
            ("99999999999.0.0", ""),
            ("", ""),
        ] {
            assert_eq!(sh(&format!("plain_version '{text}'")).1, want, "{text}");
        }
    }

    #[test]
    fn versions_compare_by_number() {
        for (a, b, ge) in [
            ("1.0.0", "1.0.0", true),
            ("1.10.0", "1.9.9", true),
            ("0.2.0", "0.10.0", false),
            ("2.0.0", "1.99.99", true),
            ("1.2.3", "1.2.4", false),
            ("1.3.0", "1.2.9", true),
        ] {
            assert_eq!(sh(&format!("version_ge {a} {b}")).0, ge, "{a} >= {b}");
        }
    }

    #[test]
    fn version_floor_refuses_older_programs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let program = |name: &str, version: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n[ \"$1\" = version ] && echo 'ncmanager {version}'\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let floor = dir.path().join("helper-version");
        let f = floor.to_string_lossy().into_owned();
        let check = |p: &str| sh(&format!("version_floor_ok '{p}' '{f}'")).0;
        let read = || std::fs::read_to_string(&floor).unwrap_or_default().trim().to_string();
        // First signed program: accepted, its version becomes the floor.
        assert!(check(&program("a", "0.3.0")));
        assert_eq!(read(), "0.3.0");
        // Same and newer: accepted, the floor moves up.
        assert!(check(&program("b", "0.3.0")));
        assert!(check(&program("c", "0.10.1")));
        assert_eq!(read(), "0.10.1");
        // Older: refused, the floor stays.
        assert!(!check(&program("d", "0.9.9")));
        assert_eq!(read(), "0.10.1");
        // No readable version: refused.
        assert!(!check(&program("e", "garbage")));
        assert_eq!(std::fs::metadata(&floor).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn release_signatures_are_checked() {
        use p256::ecdsa::signature::Signer;
        use p256::pkcs8::EncodePublicKey;
        let key = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let pem = key.verifying_key().to_public_key_pem(p256::pkcs8::LineEnding::LF).unwrap();
        let sig: p256::ecdsa::Signature = key.sign(b"program");
        let der = sig.to_der();
        assert!(verify_release(&pem, b"program", der.as_bytes()));
        assert!(!verify_release(&pem, b"trojan", der.as_bytes()));
        assert!(!verify_release(RELEASE_KEY, b"program", der.as_bytes()));
        assert!(!verify_release(&pem, b"program", b"not der"));
        // Without a .sig file nothing is signed.
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("ncmanager");
        std::fs::write(&bin, "program").unwrap();
        assert!(!release_signed(&bin));
        std::fs::write(dir.path().join("ncmanager.sig"), der.as_bytes()).unwrap();
        assert!(!release_signed(&bin), "signed with another key than the release key");
    }

    #[test]
    fn upgrades_keep_the_helper_task() {
        // DSM runs preuninst on upgrades too; only a real removal retires the helper.
        let script = include_str!("../../../packaging/synology/scripts/preuninst");
        let guard = script.find("SYNOPKG_PKG_STATUS").expect("upgrade guard");
        let retire = script.find("retire").expect("retire");
        assert!(guard < retire && script.contains("\"UPGRADE\" ] && exit 0"));
    }
}

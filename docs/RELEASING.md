# Releases and signatures

[Deutsch](RELEASING.de.md)

## Version numbers

`0.x.y` pre-releases until the manager has run on many systems for a long
time; then `1.0.0`. The SPK version is `x.y.z-BBBB` with a build number.
Workspace, `ui/views`, `ui/app` and `crates/ncm-app` carry the same version.

## What a release contains

| File | Content |
|---|---|
| `NCManager-<version>-<build>-noarch.spk` | DSM package for x86_64, aarch64 and armv7 |
| `ncmanager_<version>_amd64.deb`, `_arm64.deb`, `.rpm`, `.AppImage` | Linux app (x86_64 and aarch64) |
| `ncmanager-<version>-windows-x64-setup.exe`, `-windows-x64.msi` | Windows app |
| `ncmanager-<version>-macos-universal.dmg` | macOS app (not notarised) |
| `ncmanager-<version>-android-universal.apk` | Android app |
| `SHA256SUMS.txt`, `SHA256SUMS.txt.sig` | Checksums and their signature |
| `release-signing.pem` | Public release key |

## How it is built

`.github/workflows/release.yml` runs on a `v*` tag: tests and checks, the
three static agent builds, the SPK, the desktop apps on Linux, Windows and
macOS, and the Android APK. The publish job needs
`docs/release-notes/<tag>.md` and signs the checksums.

GitHub sometimes finds no hosted runner for a job (macOS above all) and
cancels it. `.github/workflows/retry-runner.yml` then reruns the failed jobs
of that Release run, at most three times, but only when no failed job ever
got a runner; a real build error is left for a person to look at.

Secrets of the repository:

| Secret | Use |
|---|---|
| `RELEASE_SIGNING_KEY` | ECDSA P-256 private key (PEM): signs every agent binary in the SPK and `SHA256SUMS.txt` |
| `ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD` | PKCS#12 keystore (base64) for the APK |

The public half of the release key is built into the agent
(`crates/ncm-agent/share/release-signing.pem`). The root helper's boot task
accepts a new package binary without a new approval only if its signature
checks out with this key.

## Verifying a download

```bash
openssl dgst -sha256 -verify release-signing.pem \
  -signature SHA256SUMS.txt.sig SHA256SUMS.txt
sha256sum --ignore-missing -c SHA256SUMS.txt
```

## Before 1.0.0

Every version before 1.0.0 is published as a pre-release (beta). 1.0.0 comes
only when all of these are true:

- [ ] At least three months of 0.x releases without a known data-loss or
      security bug open.
- [ ] Reports from real installations on x86_64 and ARM models, with Apache,
      nginx and the container way, including adopted older installations.
- [ ] Two DSM updates and one Nextcloud major update survived on real systems
      with the drift check and the update flow.
- [ ] Undo tested on real systems for every fix type.
- [ ] Desktop apps tested on Linux, Windows and macOS, the Android app on at
      least two devices, including pairing and remote changes.
- [ ] Screen reader test (NVDA or Orca, TalkBack) and a test with people who
      are not administrators.
- [ ] Second security review of the root helper and the API after the 0.x
      changes; no open finding above “low”.
- [ ] The database password no longer appears on the command line during the
      first installation.
- [ ] Translations complete for every released language; release notes and
      README up to date.
- [ ] Signing keys backed up, and a restore tested.

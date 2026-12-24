<h1 align="center">Manager for Nextcloud on Synology DSM</h1>
<p align="center">
  <img src="assets/logo.svg" width="128" alt="Manager for Nextcloud logo: a cloud with a gear and a check mark">
</p>
<p align="center">
  <a href="README.de.md">Deutsch</a>
</p>

*Independent project. Not affiliated with or endorsed by Synology Inc. or
Nextcloud GmbH. “Nextcloud” is a trademark of Nextcloud GmbH, “Synology” and
“DSM” are trademarks of Synology Inc.*

A package for Synology DSM 7.2 and newer that **sets up, runs and maintains
Nextcloud** for people who are not administrators. It checks an installation,
explains every finding in plain words and fixes it with one click: with a
preview of every change, a backup before it and an undo button after it.

> **Status: 0.x pre-release.** Tested mostly on a virtual DSM 7.4. The update of
> Nextcloud has worked once on a real NAS; much else is still untested there. Please make a backup before you let it change an
> existing installation. Feedback from testers is very welcome, as an
> [issue](https://github.com/SoulInfernoDE/synology-nextcloud-manager/issues).

## What it does

- **Install** Nextcloud in a wizard, either
  - **with Web Station** (recommended): Apache or nginx with PHP-FPM, MariaDB
    and Redis in Container Manager, connected through local sockets only, or
  - **fully in Container Manager** with the official image.
- **Adopt** an existing installation without changing anything: even values
  and parts the settings page does not show stay as found. **Improvements**
  are then listed by importance, each applied on its own with a preview of
  exactly that change, or kept. A guide helps when nothing is found yet:
  search again, name the folder, or set up a new Nextcloud.
- **Overview with a traffic light** and finding cards in the groups
  Performance, Database, Security, Logs, After DSM updates and Expert.
- **Fix** with a plan: you see a diff of every file and setting, the manager
  keeps a backup and can undo the whole plan later.
- **Settings page as target state** for every installation, adopted ones
  included: for each setting you see what it is now, what you want and what
  the manager recommends. Saving the target changes nothing; the overview
  shows what is not applied yet, and checks compare with your target, so a
  choice of your own is a note, not a warning. PHP limits, time zone (DSM's
  zone group, Berlin and Amsterdam count as the same), phone region,
  maintenance window, log, folders, trusted domains, background jobs and
  MariaDB (buffer pool, connections, isolation, logs; a database of your own
  is never changed, the page gives the lines for its configuration).
- **Redis as you like it:** file locking, shared cache, sign-in sessions and
  the local cache switch on their own, with the Redis database number of
  your choice and "noeviction" with room to spare, so no file lock is ever
  thrown out. Redis runs in a container of the manager, as the SynoCommunity
  package (the manager adds a socket, a password and a fitting memory limit)
  or as your own Redis: a container from your own Compose project or another
  server, which the manager never changes. DSM's own Redis servers are recognized and never
  used.
- **Update** Nextcloud one major version at a time with maintenance mode,
  database dump, permission handling, repair steps and a file check. A long
  upgrade is not cut off: 24 hours count only as a safety net.
- **Drift check:** a regular check notices settings that were reset and offers
  to put them back. After an update of DSM, the PHP package or Nextcloud it is
  a thorough one, and a new problem appears as a message on the DSM desktop.
- **Regular configuration backup:** every few days everything but the data
  folder, encrypted for a public key whose secret half only you have.
- **Move package** for a move to a new NAS: everything an installation in
  Web Station, or in containers the manager set up, needs to run there
  exactly as before (config.php with its secrets, Web Station service,
  portal and PHP profile, the manager's containers and settings, the program folder with every app, a database
  dump and checksums of the data folder), encrypted with a passphrase that
  is never stored. The installation keeps running meanwhile. The data
  folder itself moves with Snapshot Replication, rsync or Hyper Backup. The
  new NAS can pair with the old one (like an app, certificate pinned) and
  fetch the package itself. On
  the new NAS the manager checks the package (every part opened and
  compared) and what that NAS still needs, and sets the installation up
  from it with the same folders, address and secrets: first as a trial in
  maintenance mode, then from the final state, which stops the old NAS
  (maintenance mode, background jobs off) and goes online on the new one;
  the old NAS can be brought back.
- **Diagnostic report** with masked names, addresses and secrets, ready to
  attach to a forum post, and a viewer that shows what is in it.
- **Desktop and Android apps** (Linux, Windows, macOS, Android) that pair with
  the NAS by QR code and use it remotely through DSM's own HTTPS port.
- **Embeddable:** OpenAPI 3.1 document, a Rust client crate and a Svelte
  component package, so other apps can show the same pages.
- English and German; every text comes from a locale catalog.

## Screenshots

| Overview | Finding with preview |
|---|---|
| ![Overview with traffic light](docs/screenshots/en/overview.png) | ![Plan with diff](docs/screenshots/en/plan.png) |
| **Installation wizard** | **Undo** |
| ![Installation wizard](docs/screenshots/en/install.png) | ![Changes and undo](docs/screenshots/en/backups.png) |
| **Settings of an installation** | |
| ![Settings with Redis source and roles](docs/screenshots/en/settings.png) | |

## Requirements

- Synology DSM 7.2 or newer on x86_64, aarch64 (ARMv8) or armv7.
- For the Web Station way: **Web Station**, a **PHP 8.3 or 8.4** package and
  **Container Manager** (for MariaDB and Redis).
- For the container way: **Container Manager**.
- A host name with a DNS entry pointing to the NAS and a certificate in DSM
  (for example from DSM's Let's Encrypt function).

## Installation

1. Download `NCManager-<version>-<build>-noarch.spk` from the
   [releases](https://github.com/SoulInfernoDE/synology-nextcloud-manager/releases).
   Check it against `SHA256SUMS.txt` if you like (see [Releases and
   signatures](docs/RELEASING.md#verifying-a-download)).
2. In DSM open **Package Center › Manual Install** and choose the file. DSM
   warns that the package is not signed by Synology; this is normal for
   third-party packages.
3. Open **Manager for Nextcloud** from the main menu.
4. The first time, the manager asks you to **allow changes**: DSM asks for your
   password once and creates a boot task that starts a small root helper. The
   helper only accepts a fixed list of tasks and checks the package binary
   (hash or release signature) before every start.

The manager runs as its own package user and never as root. Only members of
the `administrators` group can use it.

## Apps

The desktop and Android apps connect in one of two ways:

- **Pairing:** in the DSM window open *Devices and remote access*, switch on
  remote access and choose *Pair a device*. The Android app scans the QR code;
  on a computer copy the pairing text into the app. The short code works too,
  the app then asks for the address of the NAS. The app creates a key on the device (Android Keystore or the
  system keyring) and signs every request with it.
- **DSM account:** sign in with your DSM administrator account and
  2-step code.

Both use DSM's HTTPS port and pin its certificate. Remote access is off until
you switch it on, and paired devices expire when unused.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Security and threat model](docs/SECURITY.md)
- [Failure modes (FMEA)](docs/FMEA.md)
- [Pitfalls on DSM](docs/PITFALLS.md)
- [API and embedding](docs/API.md)
- [Testing](docs/TESTING.md)
- [Accessibility](docs/ACCESSIBILITY.md)
- [Releases and signatures](docs/RELEASING.md)
- [Changes](CHANGELOG.md)

Planned: moving an installation to another database type
(`occ db:convert-type`) from the settings page.

## Building

Requirements: Rust (see `rust-toolchain.toml`), Node.js (see `.nvmrc`) and
`rust-lld` for the static musl builds. The client and the apps also need a C
compiler (aws-lc, the TLS library).

```bash
npm ci
npm run build                               # web interface (ui/app)
tools/build-binaries.sh target/spk-bin      # agent for x86_64, aarch64, armv7 (musl)
packaging/build-spk.sh target/spk-bin dist  # dist/NCManager-<version>-<build>-noarch.spk
```

The apps are built with Tauri 2: `npm run app:build` for the desktop and
`npm run android:build` for Android. The CI workflows in `.github/workflows`
show the full setup.

Tests:

```bash
cargo test --workspace
npm run check
node tools/check-i18n.mjs
```

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).

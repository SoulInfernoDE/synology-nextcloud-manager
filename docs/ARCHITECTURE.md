# Architecture

[Deutsch](ARCHITECTURE.de.md)

## Parts

```
 DSM window (Svelte)          Desktop / Android app (Tauri 2)
        │  SynoToken                    │  signed requests (ECDSA P-256)
        ▼                               ▼
 /webman/3rdparty/NCManager/api.cgi  ◄──┘  (DSM's own HTTPS port)
        │  ncmanager cgi: checks origin, client header, DSM session, admin group
        ▼
 agent.sock (0600, peer uid checked)
        │
 ncmanager serve  ── runs as package user NCManager
   engine: check · plan · apply · undo · install · update · drift
        │  typed line-JSON requests
        ▼
 /run/ncm-helper/helper.sock (0660 root:NCManager)
        │
 ncmanager helper ── runs as root, started by a DSM boot task
   Web Station API · files · PHP profiles · Apache/nginx · Docker compose ·
   occ · sysctl · scheduled tasks · backups
```

One static binary (`ncmanager`, musl) takes all roles: `serve`, `cgi`,
`helper`, `retire`, `task-script`, `openapi`, `call` and `version`. The SPK
carries one binary per processor family (x86_64, aarch64, armv7) and picks the
right one at start.

### Crates and packages

| Path | Purpose |
|---|---|
| `crates/ncm-api` | API types (serde, utoipa), header names, the signing scheme |
| `crates/ncm-core` | Pure logic without I/O: rules, plans, config generators, validation, masking, helper protocol |
| `crates/ncm-agent` | The binary: HTTP server, CGI gateway, engine, jobs, root helper |
| `crates/ncm-client` | Rust client for other programs (sign-in, pairing, signed requests, pinning) |
| `crates/ncm-mockdsm` | A mock NAS for contract tests |
| `crates/ncm-app` | Tauri 2 app for desktop and Android |
| `crates/tauri-plugin-ncm-keystore` | Android Keystore keys for the app |
| `ui/views` | `@ncmanager/views`: all pages as Svelte 5 components |
| `ui/app` | The app frame used for the DSM window and the Tauri app |
| `locales/<lang>/manager.ftl` | Fluent catalogs, English is the base and fallback |
| `packaging/synology` | SPK control files, scripts, DSM integration |

## Requests

**DSM window.** The browser sends the SynoToken and `x-ncm-client:
dsm-window`. `api.cgi` runs `ncmanager cgi`, which

1. refuses requests whose `Origin` does not match the DSM host,
2. asks DSM's `authenticate.cgi` who is signed in,
3. checks that the user is in `administrators`,
4. forwards the request to `agent.sock` with gateway headers
   (`x-ncm-gw-user`, `-admin`, `-remote`, `-lang`, `-url`).

The CGI always answers HTTP 200; the real status is in `x-ncm-status`, because
DSM replaces error bodies of third-party CGIs.

**Apps.** A paired device signs `NCM1\nMETHOD\npath\ntime\nnonce\nsha256(body)`
with its key and sends `x-ncm-device`, `-time`, `-nonce` and `-signature`. The
agent checks the signature, the clock (±300 s) and a nonce cache against
replays. Apps that sign in with a DSM account use the same gateway as the DSM
window. Both are refused while remote access is off.

**Step-up.** Changes (apply, restore, install, update, pairing, settings)
need a fresh password check (5 minutes) through DSM's own login API, limited
to 5 attempts per 15 minutes.

## Plans, backups and undo

1. **Observe:** the helper reads config.php through `occ`, the PHP profile,
   the FPM pool (by a FastCGI probe), the CLI PHP, the web server blocks,
   Docker containers, sysctl and logs. Secrets are masked before they leave
   the helper.
2. **Check:** `ncm_core::rules::check` turns the observation and the profile
   (the wanted values) into findings with severity, group and a fix.
3. **Plan:** `ncm_core::plan` turns the chosen findings into steps. Each step
   is a typed helper request; the plan shows a diff of every file and value.
4. **Apply:** the agent runs the plan as a job. Before the first change the
   helper writes a backup manifest (files, PHP profiles, config.php). Web
   server blocks are tested (`httpd -t`, `nginx -t`) before reload, and a
   failed test restores the old file.
5. **Undo:** a restore puts every file and profile of the manifest back.

Jobs are stored on disk and can be resumed from the failed step.

## Target state and recommendations

Each installation has a **target** (its profile): what the user wants. The
manager computes a **recommendation** for the same installation (the
suggested template on the installation's structure) and reads the **current**
values. For every setting of the settings page it reports all three and
whether the target is applied, whether it is the user's own choice and
whether the recommendation changed since the target was saved.

- Adopting an installation changes nothing. The target is the installation
  as it is, and `Profile::kept` holds what a plan would otherwise write
  differently: PHP values without a field of their own (`php_ini`, empty =
  not set), `open_basedir` as found, Nextcloud values that are not set
  (`nextcloud_unset`) and the parts the manager leaves alone (PHP's command
  line, the web server block, kernel values, the DSM task, the settings of
  database and Redis). Generators and plans honour it. A test plans every
  area for adopted installations (a hand-made production-like setup, a fresh
  one, the manager's own project) and expects no step.
- Improvements are the settings whose target differs from the
  recommendation, with their importance (`advised` for stability and data
  safety, `useful` for speed and room, `optional` for taste; a value larger
  than recommended is `optional`). Each is applied alone: the recommendation
  goes into a copy of the target, and the plan for its area shows exactly
  that change; the target is stored only when the plan is applied. "Keep"
  stores the recommendation of that moment (`kept_choices`), so the setting
  is offered again only when the recommendation changes. A check about a
  setting (`Finding::settings`) is fixed the same way.
- The parts and the collected PHP and Nextcloud values are compared with what
  is in effect, whoever wrote it (`parts.rs`): the live kernel values and all
  of `/etc/sysctl.conf`, the DSM task's command, PHP's loaded extensions, the
  limits in the web server's own file, Nextcloud's defaults. Each value that
  differs is named (`SettingState::differences`); without any there is no
  improvement (`in_place`), and a plan writes only those. A value that lives
  in a part left as found hands that part over when it is changed.
- Every open finding has a fix or a guide (`guides.rs`, `Finding::guide`).
  The agent plans each fix once during the check; one that would change
  nothing is not offered. Asking for a single fix hands over the part it
  lives in for this plan. A test asks for every plan of an adopted
  installation.
- A new target is compared with the stored one: a problem that was there
  before is a warning, only a new one is refused (`target_validation`).
- PHP's command line reads `php.ini` and every `*.ini` of `cli/conf.d` by
  name, the last value wins. The helper reads them all (`php_cli_files`: only
  settings the manager knows, secrets masked) and never changes another file.
  `config/cli_ini.rs` writes into the manager's file only what the others do
  not set, judged without its own file so that nothing goes and comes back,
  and names each value that changes with its source (`Change::values`). A
  single setting changes its own line only (`Surroundings::cli`). Extensions
  another file loads are dropped again by the helper at the write.
- Targets saved before 0.4.0 get `kept` once at the next check: the values a
  plan would write differently stay as found, and so do the parts the
  manager did not set up itself.
- A database the user runs (a MariaDB container of another project) has a
  target and checks like any other setting, but plans never change it; the
  settings report carries `database_managed` and the target as `[mysqld]`
  lines for the user's own configuration, and such targets are not counted
  as "not applied".
- Saving a target changes nothing on the NAS; settings whose target is not
  applied are counted on the overview and applied through the usual plan.
- Checks compare with the target. When the installation has the user's
  target and that target differs from the recommendation, the check is a
  note ("set by you"), not a warning, unless the validation calls the target
  unsafe or impossible on this NAS.
- Targets live in the manager's state with the installation, survive package
  and DSM updates and are what the drift check compares with.
- The regular check (`drift.rs`) is quick, and thorough when DSM, the PHP
  package or Nextcloud differ from the versions at the last thorough check
  that worked (`deep_seen`, per installation). They are remembered only after
  success and in normal operation: no maintenance, no update halfway, database
  and Redis answering. After the start the agent looks for a change of DSM or
  PHP for about two hours, then the schedule takes over. New problems are told
  once (`reported`); a solved one counts as new when it returns, one DSM did
  not take is told with the next check.
- Time zones with the same current rules (the POSIX TZ string of the zone
  file) count as the same, so a target of Europe/Berlin is applied when DSM
  writes Europe/Amsterdam. Web Station loads DSM's zone after every PHP
  profile, so PHP's zone must match DSM's; containers get the zone as `TZ`
  and MariaDB follows it with `default_time_zone = SYSTEM`.

## Settings page

The settings page edits a copy of the installation's profile and sends it
with the areas that changed (`php`, `nextcloud`, `background_jobs`,
`redis`, `database`). The plan for these areas changes only what the page shows: the
PHP values inside the current Web Station profile (extensions,
`open_basedir` and workers stay), the shown Nextcloud keys, the background
job mode with its DSM task, and the Redis source and roles. A Redis switch
runs in a fixed order: prepare the new Redis (container project, package
block or nothing for an external one) and check the connection as
Nextcloud's PHP would, set the `redis` entry and the roles in config.php,
remove roles and entries no longer wanted, change PHP (extension and
sessions), check again. The profile is stored when the plan is applied; the
previous one is kept per plan, and undo puts it back.

## Managed areas

The manager writes only into marked blocks or its own files:

- Apache `user.conf` of the Web Station service, between
  `# BEGIN Manager for Nextcloud` and `# END …`,
- nginx `user.conf` of the service (security rules, FastCGI settings),
- the Web Station PHP profile,
- `zz-nextcloud-manager.ini` for the CLI PHP,
- a sysctl block, scheduled tasks named after the instance,
- a Docker compose project with the marker file `.ncmanager-project`.
  Database and Redis fixes are only offered for projects with this marker.

## Root helper

The helper is started by a DSM boot task (EventScheduler, user root). The
task script

1. copies the package binary to `/run/ncm-helper/ncm`,
2. accepts it only if its SHA-256 equals the approved hash or if
   `openssl dgst -sha256 -verify` succeeds with the release key built into
   the script,
3. starts `ncm helper` and restarts it when it exits with 75 (new package
   version or restart request).

The task is created in the admin's browser session with DSM's password
confirmation. The helper accepts only the requests in
`ncm_core::protocol::Request`; `precheck` checks paths, names and values, and
the helper resolves paths again before it writes.

## Secrets

Database, Redis and SMTP passwords are stored in
`/usr/local/etc/ncmanager/secrets.json` (root, 0600). Plans and backups
contain placeholders `@@NCM_SECRET:<name>@@`; the helper fills them in when it
writes and masks them when it reads.

## Move packages

A move package (`ncm_core::movepkg`) is written by the helper alone
(`MoveExport`): it reads `config.php` and the stored secrets, walks the
webroot and the data folder on directory handles without following links,
and pipes the dump straight into the encryption, so no part exists in clear
on a disk. The age library encrypts each part with the passphrase (scrypt,
work factor 2^18, about 256 MiB of memory to open; age's own choice follows
the speed of the writing NAS and could ask more than a small target has).
The package folder is created 0700 and becomes `root:administrators` 0750
(files 0640) only when it is complete; a failure removes it. The agent
keeps the folders it got (`state.json`, `move_packages`) and asks the helper
for each manifest (`MovePackageInfo`); `MovePackageDelete` removes only the
known files of a folder with a manifest.

`MoveInspect` reads a package back the way the import will: it opens every
part with the passphrase, counts and hashes the encrypted bytes while they
are read, compares them with the manifest and the manifest with its copy in
`config.age`, and goes through the program archive by the import's rules
(regular files, folders, relative links that stay inside). It answers a
summary without secret values; the agent adds the checks against this NAS
(`ncm_core::movepkg::target_checks`). `MovePackageRead` gives pieces of the
package files for a copy to another NAS.

**Import** (`helper/moveimport.rs`). Every part is read from the
encrypted package inside the helper (`MoveImport { part }`), so secrets,
`config.php`, the PHP profile and the dump never pass the agent. Project
files and the PHP profile get their secret values back as placeholders and
go through the manager's own writes with their allowlists; the program
archive is unpacked on directory handles by the import rules (regular
files, folders, relative links that stay inside; anything else stops the
import), as root with the web server's group and the archive's modes. The
dump goes into the database of the manager's container through
`docker exec -i … mariadb`, only if it is empty. What an import made (the
webroot's device and inode, the PHP profile, the database) is recorded in
`/usr/local/etc/ncmanager/move-imports.json`, root only; a later import may
replace exactly that and nothing else.

**Another NAS as a source** (`remote.rs`). The static agent carries no TLS
library (no C code in the builds), so it sends requests to the old NAS with
DSM's `curl`: `--proto =https -k --pinnedpubkey sha256//…`. `-k` leaves out
the CA and host name checks, the pinned public key is still enforced; the
key is taken from the certificate whose SHA-256 the pairing code carries
(`ncm_core::pairing::curl_pin`, a small DER reader). Requests are signed
like the apps sign them. The device key lies in
`var/move-sources/<id>.key` (0600, the package user) and is removed with
the source. Fetched pieces are written by the helper (`MovePackageWrite`),
appended only at the size a file has, in pieces of 2 MiB.

## Data on the NAS

| Path | Content |
|---|---|
| `/var/packages/NCManager/var/state.json` | instances, profiles, devices, settings |
| `/var/packages/NCManager/var/jobs/` | jobs |
| `/var/packages/NCManager/var/audit.jsonl` | audit log (also sent to syslog) |
| `/usr/local/etc/ncmanager/` | secrets, backups (root only) |
| `/run/ncm-helper/` | helper binary and socket |
| `<chosen folder>/ncm-move-<time>/` | move packages (root:administrators, encrypted parts) |

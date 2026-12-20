# API and embedding

[Deutsch](API.de.md)

Other programs can use the manager in three ways: over the HTTP API, with the
Rust client crate or by embedding the Svelte views.

## HTTP API

The API is described in [`openapi.json`](openapi.json) (OpenAPI 3.1). A test
keeps the file in step with the code; the running agent serves the same
document at `/api/v1/openapi.json`.

Base URL on the NAS:

```
https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi/api/v1/…
```

Every request carries `x-ncm-client: dsm-window` (browser in DSM) or
`x-ncm-client: app`. The gateway always answers HTTP 200 and sends the real
status in `x-ncm-status`; errors are JSON:

```json
{ "code": "plan-expired", "message": "error-plan-expired" }
```

`message` is a key of the locale catalogs, so a client can show the error in
its own language.

### Signing in

| Way | How |
|---|---|
| DSM window | DSM session cookie and `X-SYNO-TOKEN`; the user must be in `administrators` |
| DSM account from an app | Sign in at DSM's `auth.cgi`, then send the session like the DSM window (needs remote access on) |
| Paired device | Sign each request, see below (needs remote access on) |

A paired device sends

```
x-ncm-device:    <device id>
x-ncm-time:      <unix seconds>
x-ncm-nonce:     <random, 16–64 characters of A–Z a–z 0–9 - _>
x-ncm-signature: <ECDSA P-256 signature, r‖s (64 bytes), base64url>
```

over the text `NCM1\n<METHOD>\n<path with query>\n<time>\n<nonce>\n<hex sha256 of the body>`
(`ncm_api::canonical_request`).

### Pairing

1. An administrator calls `POST /api/v1/devices/pairing` (after step-up). The
   answer holds a one-time code and a QR payload
   `{"v":1,"url":…,"pin":…,"code":…}`; `pin` is the SHA-256 of DSM's
   certificate (DER, hex).
2. The device creates a P-256 key and calls `POST /api/v1/pair` with the code,
   a name and its public key (SEC1 uncompressed, base64url).
3. From then on it signs its requests.

The pairing code names all addresses of the NAS in the order to try them
(`addresses`: local network, then internet) and further certificates
(`pins`). `GET /api/v1/connection` gives a signed-in app the same, so it can
keep them current.

`PUT /api/v1/push` signs the calling device up for messages with its token of
Google's push service; `GET` answers the key of the NAS to subscribe to,
`DELETE` ends it and `POST /api/v1/push/test` tries it.
`POST /api/v1/push/check` nudges without a message and answers 409 if Google
no longer knows the sign-up. The NAS only nudges the device;
`GET /api/v1/messages?after=<id>` has what is new.

### Changes

Changes need a step-up: `POST /api/v1/auth/step-up` with the DSM password
(and 2-step code). Then:

1. `POST /api/v1/instances/{id}/check` → findings
2. `POST /api/v1/instances/{id}/plan` with `{"findings":["perf.php-memory",…]}`
   (`["*"]` means every fixable finding) → plan with diff
3. `POST /api/v1/instances/{id}/apply` with `{"plan":"<id>"}` → job
4. `GET /api/v1/jobs/{id}` until it is done; `POST /api/v1/instances/{id}/restore`
   undoes a plan.

### Settings and Redis

- `GET /api/v1/redis` lists the Redis servers of the NAS with `usable` and
  notes (locale keys); DSM's own servers are listed but never usable.
  `used_by` names the installations that use a server now, `project` the
  Compose project of a container. `package_source` tells whether
  SynoCommunity is a package source (`null`: DSM did not answer).
- `POST /api/v1/package-sources/synocommunity` adds SynoCommunity to Package
  Center's package sources (step-up; `{"added": false}` if it was there).
- `PUT /api/v1/redis/password` with `{"password": …}` stores the password
  of an external Redis (step-up; never returned).
- `POST /api/v1/instances/{id}/plan` with `{"profile": …, "areas": ["php",
  "nextcloud", "background_jobs", "redis", "database"]}` plans only those
  areas; the profile is stored when the plan is applied and restored by
  undo.
- `POST /api/v1/instances/{id}/plan` with `"only": [setting keys]` plans a
  single improvement: only those settings' values change, everything else
  stays as it is on the NAS even where the target differs.
- `POST /api/v1/instances/{id}/plan` with `{"own_php_profile": true}` plans
  only a PHP profile of its own for the installation (a copy of the one it
  shares with other websites, which `profile_shared_with` of the web service
  lists).
- `POST /api/v1/instances/{id}/keep` with `{"key": …}` keeps the current
  value of a setting; it is not offered as an improvement again until the
  recommendation changes (`kept` in the settings report).
- `POST /api/v1/validate?instance=…` checks a profile as the new target of an
  installation: problems its stored target has already are warnings.
- Findings without `fixable` and settings of a database the user runs carry a
  `guide`: `text` (locale key, with `args`), `snippets` to copy, `page`.
- `POST /api/v1/instances/discover` takes an optional `{"path": …}`, a
  folder on a volume to look at besides the usual places.
- Findings carry `settings`: the settings they are about; fixing them means
  taking those settings' recommendation (area `system` covers PHP's command
  line, the web server block, kernel values, HSTS and the settings of
  database and Redis).
- `GET /api/v1/instances/{id}/settings` gives every setting with `current`,
  `target`, `recommended`, `importance` (`advised`, `useful`, `optional`)
  and `current_higher`, plus `database_managed` and `database_snippet`
  (the target as `[mysqld]` lines for a database of the user's own).

### Move packages

- `POST /api/v1/move/passphrase` gives a random passphrase (eight groups of
  six letters, 240 bits); it is not stored anywhere.
- `POST /api/v1/instances/{id}/move-packages` with
  `{"target_dir": "/volume1/backup", "passphrase": …}` makes a move package
  (step-up, job `move-export`, Web Station installations only). The target
  is a folder on a volume outside the webroot and the data folder; the
  package gets its own folder `ncm-move-<time>` in it. A passphrase of the
  user's own has at least 20 characters. The job and the audit log never
  hold the passphrase, so a stopped job is not resumed: make a new package.
- `GET /api/v1/instances/{id}/move-packages` lists the packages with `size`,
  `kind` (`trial`), `nextcloud_version`, `exists` and `complete` (every part
  there with its size).
- `DELETE /api/v1/instances/{id}/move-packages/{name}` removes a package
  (step-up): its known files and the folder, nothing else.

- `GET /api/v1/instances/{id}/move-packages/{name}/files/{file}?offset=N`
  gives a piece (up to 4 MiB, base64) of `manifest.json` or a part, with
  the file's `size` and `eof`; other names are refused. A NAS that copies a
  package reads it piece by piece and checks it with the manifest.
- `POST /api/v1/move/inspect` with `{"dir": "/volume1/backup/ncm-move-…",
  "passphrase": …}` checks a package on this NAS (job `move-inspect`, nothing
  changes): every part is opened, its size and SHA-256 compared with the
  manifest, the program archive is read by the rules the import applies.
  The job's `result` is a `MoveInspection`: versions, address, folders,
  web server, counts and the names (never the values) of the secrets, plus
  `checks` against this NAS (PHP version, Web Station, Apache, the Redis
  package, nginx rules of the user's own, Container Manager, volumes, room, a webroot or address already used, architecture,
  data folder and certificate to bring along). A wrong passphrase fails the
  job with `move-passphrase`.

**Fetching from the old NAS.** The new NAS pairs with the old one like a
device and uses the endpoints above there:

- `POST /api/v1/move/sources` with `{"pairing": "<the pairing code's JSON>"}`
  (step-up): the agent reads the old NAS's certificate, compares its SHA-256
  with the code's `pin`, makes a P-256 key of its own and pairs with
  `purpose: "move"` (at most seven days on the old NAS). `GET` lists the
  sources, `DELETE /api/v1/move/sources/{id}` (step-up) asks the old NAS to
  revoke the device (a device may always revoke itself) and removes the key.
- `GET /api/v1/move/sources/{id}/instances` and
  `GET /api/v1/move/sources/{id}/instances/{inst}/move-packages` read the old
  NAS. `POST /api/v1/move/sources/{id}/step-up` passes the old NAS's
  password (and 2-step code) through; then
  `POST /api/v1/move/sources/{id}/instances/{inst}/move-packages` makes a
  package there and `GET /api/v1/move/sources/{id}/jobs/{job}` follows it.
- `POST /api/v1/move/sources/{id}/fetch` with
  `{"instance": …, "name": "ncm-move-…", "target_dir": "/volume1/backup"}`
  (step-up) copies the package in pieces into `target_dir/name` (job
  `move-fetch`; a stopped copy goes on where it stopped).
  `GET /api/v1/move/received` lists fetched packages.

**Other folders.** `POST /api/v1/move/inspect` and `POST /api/v1/move/import`
take `"path_map": {"/volume1": "/volume2", "/volume1/web/nc": "/volume1/web/cloud"}`:
folders of the old NAS and where they are here (on volumes, outside `@`/`#`
folders, at most 16). The checks use the folders here; the import moves them
in the target, `config.php`, the project files, the PHP profile, the command
line settings and blocks, and renames the data folder's storage
(`local::<folder>/` in `oc_storages`). A PHP profile whose name is taken here
gets `-moved` appended; the target follows the name.

**Database in the MariaDB 10 package.** `POST /api/v1/move/import` takes an
optional `"database_root_password"`: the password of MariaDB's `root` on this
NAS. Only the database step gets it, to make the database and its user if the
installation's account cannot sign in yet; like the passphrase it is never
stored. Errors: `move-database-login` (no password given),
`move-database-root-password`, `move-database-password-policy`,
`move-database-user-exists`, `move-database-not-empty`.

**Container installations.** Packages are also made for container
installations whose Compose project the manager wrote
(`move-docker-foreign` otherwise). `MoveInspection.backend` is then
`container`, and `app_port` is the port on the loopback address the reverse
proxy leads to. The import job has steps of its own: project, image, program,
configuration, database and Redis containers, database, app, reverse proxy.
Errors: `move-image-older`, `move-image-too-new`, `move-image-unreadable`,
`move-app-timeout`.

**Discarding a trial.** `trial` in an installation's summary says that a
trial import set it up. `POST /api/v1/instances/{id}/move-discard` (step-up)
removes it (job `move-discard`) and forgets the installation. The helper
refuses with `move-trial-live` (final state), `move-trial-online` (not in
maintenance mode), `move-trial-data-inside`, `move-folder-changed` and
`move-not-trial`; a stopped removal goes on when it is started again.

`GET /api/v1/move/unfinished` lists trial imports that stopped before they
were finished; `POST /api/v1/move/unfinished/discard` with `{"path": …}`
(step-up) removes what one made. An import for an installation that is in use
is refused with `move-installation-live`. The result of an import holds
`leftovers`: external storages and settings that still name folders of the
old NAS (names and counts, no values).

**Regular backups.** `POST /api/v1/move/key` answers a new key pair
(`secret_key`, `recipient`); neither is stored. `PUT
/api/v1/instances/{id}/backup-plan` (step-up) sets the plan: `enabled`,
`target_dir`, `recipient` (a public post-quantum age key, `age1pq1…`),
`every_days` (1 to 30), `hour` (0 to 23, the NAS's time zone), `keep` (1 to
50). `GET` answers the plan with `last_at`, `last_try` and `last_error`,
`DELETE` (step-up) ends it and leaves the backups, `POST …/backup-plan/run`
(step-up) makes one now (job `config-backup`). Such packages have `scheduled`
and `public_key` set; inspect and import take the secret key
(`AGE-SECRET-KEY-PQ-1…`) in `passphrase`.

**The final state and the switch.** `POST
/api/v1/instances/{id}/move-packages` with `"final_state": true` switches
maintenance mode on and the installation's background job tasks off before
the package is made (both are switched back if it fails). The installation
then counts as moved (`moved_at` in its summary): plans, updates, undo and a
second final state are refused with `move-instance-moved`.
`POST /api/v1/instances/{id}/move-back` (step-up) is the way back:
maintenance mode off, the tasks on again, not moved any more.

**Setting up from a package.** `POST /api/v1/move/import` with
`{"dir": …, "passphrase": …}` (step-up, job `move-import`) sets the
installation up from a checked package with the same folders and address:
the data folder must already be here (a trial only reports differences, a
final state must match), then the manager's secrets, project files and
containers, the PHP profile, PHP's command line settings and the manager's
blocks, the program folder, `config/*.php`, the database, Web Station's
service and portal, hardened permissions. Database and Redis in a Compose
project of the user's own are not started by the manager (check
`move-check-own-containers`): the user brings that project without its
database folder and starts it; the database step waits for it and needs the
database empty. A trial stays in maintenance mode
without a background job task; a final state goes online with its task. The
installation is adopted with the package's target. An import may run again
over an earlier one: only the webroot, the PHP profile and the database that
an import made are replaced.

A package folder holds `manifest.json` (format, versions, architecture, the
size and SHA-256 of each part; no names, paths or secrets) and four parts in
the age format, encrypted with the passphrase (scrypt, work factor 2^18):
`config.age` (stored target, `config/*.php`, the manager's secrets, Web
Station service, portal and PHP profile, the manager's project files, PHP
command line settings and blocks, background job tasks, app list, a copy of
the manifest), `program.tar.age` (the webroot without `config.php` and
data), `database.sql.age` (the dump) and `inventory.age` (files and bytes per
folder at the top of the data folder, checksums of up to 200 files). Every
part opens with `age -d` and the passphrase.

## Rust client

`crates/ncm-client` wraps sign-in, pairing, signing, certificate pinning and
the calls above.

```rust
use std::sync::Arc;
use ncm_client::{Client, SoftwareKey};

let key = Arc::new(SoftwareKey::generate());
let (client, _answer) = Client::pair(&qr_payload, "My tool", key.clone()).await?;
let saved = client.saved();             // store this and the key
let client = Client::device(&saved, key)?;
for instance in client.instances().await? {
    println!("{} {}", instance.id, instance.name);
}
```

Your own key store (hardware keys, keyring) implements the `Signer` trait.
`examples/remote.rs` shows the whole flow against a NAS.

## Svelte views

`@ncmanager/views` holds every page as a Svelte 5 component without an app
frame. Use the whole manager:

```svelte
<script lang="ts">
  import { ManagerShell, DsmTransport } from '@ncmanager/views';
  const transport = new DsmTransport('/webman/3rdparty/NCManager/api.cgi');
</script>

<ManagerShell {transport} language="de" />
```

or single views (`Overview`, `GroupPage`, `InstallWizard`, `UpdatePage`,
`BackupsPage`, `DevicesPage`, …) inside your own frame with
`provideState`. A `Transport` sends requests; the package ships
`DsmTransport` for DSM and `DemoTransport` with sample data. The Tauri app
brings its own transport that signs in Rust.

Texts come from `locales/<lang>/manager.ftl`; the views load them through
`i18n`. Colours follow the CSS variables in `styles.css` and the light and
dark themes.

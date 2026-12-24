# Security and threat model

[Deutsch](SECURITY.de.md)

Report vulnerabilities privately through GitHub's *Report a vulnerability*
button on the repository's Security tab, not in public issues.

## Assets

- Root access to the NAS (the helper runs as root).
- The Nextcloud installation, its data and its configuration.
- Secrets: database, Redis and SMTP passwords, Nextcloud's `secret` and
  `passwordsalt`, device keys, the release signing key.
- The availability of the web server, which often serves other sites too.

## Trust boundaries

| Boundary | Who is on the other side | Control |
|---|---|---|
| Browser → `api.cgi` | Any page the admin visits | Origin check, `x-ncm-client` header, SynoToken, DSM session, `administrators` group |
| App → `api.cgi` | Network, lost devices | TLS with certificate pin, ECDSA P-256 signature over method, path with query, time, nonce and body, ±300 s, nonce cache, device expiry, remote access off by default |
| Caller → change | A signed-in admin or device | Step-up: DSM password (and 2-step code) at most 5 minutes old, 5 attempts per 15 minutes, for every change |
| Agent → helper | The package user `NCManager` | Socket 0660 root:NCManager with peer check; typed requests only; paths, users, modes and every written file checked by the helper itself |
| Helper → files and programs | Users who can write into the web root (`http`) | No symlinks followed, files opened relative to directory handles, temp files created exclusively, ownership set on open files |
| Package update → helper | Whoever can replace the package binary | Boot task accepts the binary only by the approved hash or a release signature, never an older signed version |
| Nextcloud → web | Internet | Web server rules deny `config/`, `data/`, `lib/`, `3rdparty/`, dot files and every PHP file but the entry points |

## Threats and measures (STRIDE)

| Threat | Example | Measure |
|---|---|---|
| Spoofing | Another page calls the API with the admin's cookies | Origin and custom header checks; the DSM session is confirmed by DSM itself |
| Spoofing | A captured request is sent again | Nonce cache and time window |
| Tampering | The agent asks the helper to write a web server directive that runs a program as root | The helper checks every file against an allowlist of directives and keys per file type, before writing |
| Tampering | A PHP ini value loads code into a root process | PHP checks run as `http`; ini keys that load code or files are refused |
| Tampering | A symlink in the web root redirects a root chown | Directory-handle walk without following links |
| Tampering | A downgrade to an older signed build | Version floor in the boot task |
| Repudiation | Who changed what | Audit log with user or device, also sent to syslog |
| Information disclosure | Secrets in plans, errors, reports or `occ` output | Placeholders in plans and backups; the helper replaces every stored secret in any output; `occ` calls that print secrets are refused; reports masked before shortening |
| Information disclosure | Secrets on the command line | Values are passed through stdin or the environment; one exception during the first install (see below) |
| Denial of service | A broken config stops the web server | `httpd -t` / `nginx -t` before reload, automatic roll-back, undo |
| Denial of service | Request floods | Rate limit 20/s (burst 60), body size limit |
| Elevation of privilege | Compromised agent becomes root | Typed protocol without shell or free commands; checked paths, uids and modes; content allowlists |

## Security review of 0.1.0

The API, the root helper and the web server rules were reviewed before the
first release. The review found that the helper checked where it wrote, but
not enough what it wrote, so a compromised package user could have become
root in several ways, and one way (a PHP ini value) was reachable through the
API without a fresh password check. All findings were fixed before the
release:

| Finding | Fix |
|---|---|
| PHP CLI check ran as root with user-controlled ini values | Runs as `http`; dangerous ini keys refused; every change needs step-up |
| File contents (compose, sysctl, Apache, nginx, MariaDB, Redis) not validated | Allowlists per file type in the helper |
| Folder creation could take over existing system folders | Create-only, no `@` folders, fixed owners and modes |
| Atomic writes followed symlinks | Exclusive temp files, ownership set on the open file |
| Permission walk followed swapped directories | Walk with directory handles |
| Instance paths could select another user for `occ` | Owner checked without following links, must be `http` |
| Secrets could return in error messages or `occ` output | Central replacement of stored secrets, `occ` argument checks |
| Redis and SMTP passwords on the command line | Passed through stdin |
| Older signed builds accepted | Version floor |
| Query string not signed, some settings without step-up | Fixed |

The end-to-end run on a test DSM after these fixes found three more points,
also fixed before the release:

| Finding | Fix |
|---|---|
| The MariaDB data folder was readable for group 999, which on DSM is `synopkgs` with every package user in it | The folder is created 0700 |
| The command line PHP check added its own settings, so a reset CLI ini went unnoticed | The check reads the plain settings |
| An existing helper kept its old task script without the version floor | The manager asks to confirm the helper once more |

## Changes in 0.2.0

The settings page widens what the helper writes, so its allowlists grew by
exactly these points, nothing more:

| Area | What is allowed now | What stays refused |
|---|---|---|
| PHP `session.save_path` | `unix://` with a socket below a volume or the SynoCommunity package's socket; `tcp://` with a checked host name or address; only the parameters `persistent`, `database`, `timeout`, `read_timeout`, `weight` and `auth`, each once; `auth` only as the placeholder of the manager's two Redis secrets or plain characters | other parameters (`prefix`, …), other secrets, DSM's `/run/synocached.sock`, paths with `..` or `@` folders |
| SynoCommunity package's `redis.conf` | one marked block at the end with `unixsocket` (only the package's own socket), `unixsocketperm`, `requirepass`, `maxmemory`, `maxmemory-policy` | everything else (`loadmodule`, `dir`, `dbfilename`, `rename-command`, `bind`, …) |
| Folder of that file | the package's own folder only, the file written without following a link in its place (the folder belongs to the package user `sc-redis`) | any other folder below `@appdata` |
| `occ` | `background:ajax`, `background:webcron`, `config:system:delete` | as before |
| Helper requests | `RedisCheck` (connects as `http` or in the app container; the password goes in on standard input), `RedisSources`, `PackageRestart` (only `redis`), `CronDisable` (only tasks named like the manager's) | other packages, other tasks |
| Secrets | `redis_external_password` (letters, digits and `- . _ ~`, so it cannot change the session URL) | control characters, placeholders |

DSM's own Redis servers (`synocached` for the web interface and the one of
Virtual Machine Manager) are recognized by their process and socket and are
never offered; the helper refuses their sockets in every request.

## Changes in 0.2.1

| Helper request | What it does | What stays refused |
|---|---|---|
| `AddSynoCommunity` | adds one package source whose name and address are fixed in the helper; needs the password confirmation and is in the audit log; installs nothing | every other source |
| `TakeRedisPassword` | reads `redis.password` from an installation's `config.php` and keeps it as `redis_external_password`, only if none is stored; the value never leaves the helper | returning or logging the value, replacing a stored password |
| `RedisSources` | also gets the Redis addresses from `config.php` and compares them with the folders, ports and names of the containers | changing a container that does not belong to the manager |

## Changes in 0.4.3

| Helper request | What it does | What stays refused |
|---|---|---|
| `WebStation::PhpProfile` with `managed` | lays the manager's values onto the profile as Web Station has it: PHP values outside `managed`, extensions, description and switches stay as they are, unmasked; the values the manager writes pass the same allowlist as before | keys in `managed` that are no ini names, more than 200 of them; a profile value of the manager outside the allowlist |
| `WebStation::OwnPhpProfile` | copies a PHP profile under a new name and gives it to one service, only if that service still uses the profile, holds a Nextcloud (`occ`) and the name is free; an nginx configuration of the manager gets the new pool's socket through the usual checked write (`nginx -t`, reload, roll back) | other services, names that exist or are no profile names; on a failure the copy is removed and the service keeps its profile |

The observation now carries the stored profile for plans, with the session
password masked and masked names in the description.

## Changes in 0.5.0

A move package holds every secret of an installation and its whole
database. What protects it:

| Helper request | What it does | What stays refused |
|---|---|---|
| `MoveExport` | writes a package into a new folder below a folder on a volume: the clear manifest and four parts encrypted with age (scrypt) while they are written; reads only below the installation's webroot and data folder, without following links; the passphrase is used and forgotten | a target inside the webroot or the data folder, `@` and `#` folders, an existing package folder, passphrases shorter than 20 characters or with line breaks, the final state (maintenance mode) until the switch is built |
| `MovePackageInfo` | reads the clear manifest of a package folder and compares the sizes of its parts | folders whose name is not `ncm-move-<digits>` |
| `MovePackageDelete` | removes the known files of a folder with a valid manifest, then the folder if it is empty | anything else in the folder, folders without a manifest |

- The passphrase is not stored: not in the job, not in the audit log, not
  in the state. A stopped job is not resumed. The manager can make one
  (240 bits) or take one of the user's own.
- The agent sees the manifest and counts only; file and user names of the
  data folder stay in the encrypted inventory.
- The package is readable for DSM administrators, so they can copy it; a
  DSM administrator can do as much anyway. Making and deleting a package
  need the password confirmation and are in the audit log.

## Changes in 0.5.1

| Helper request | What it does | What stays refused |
|---|---|---|
| `MoveInspect` | opens every part of a package folder with the passphrase, compares size and SHA-256 with the manifest and the manifest with its encrypted copy, reads the program archive by the import's rules; answers names and counts, never a secret value | folders that are not package folders, short passphrases; the summary leaves out every value of `config.php` but folders, address and trusted domains |
| `MovePackageRead` | a piece of up to 4 MiB of `manifest.json` or a part | other files, longer pieces |

- The package content is treated as untrusted: an archive entry that leaves
  the program folder (absolute path, `..`, a link pointing outside, a
  special file) is counted as refused and shown as a problem.
- Reading pieces of a package is in the audit log; the pieces are the
  encrypted files as they lie on the disk.

## Changes in 0.5.2

The new NAS of a move becomes a paired device of the old one.

| Point | Measure |
|---|---|
| Who the new NAS talks to | Only the NAS whose certificate the pairing code names: its public key is pinned for every request (`curl --pinnedpubkey`); a different key stops the pairing and every request |
| How long the old NAS trusts it | At most seven days (`purpose: "move"`), also while it is used; the new NAS revokes itself when the old NAS is forgotten |
| What it may do on the old NAS | What a paired device may: reading needs nothing more, every change (making a package) needs the old NAS's own password confirmation, which the new NAS passes through and does not store |
| The device key | Made on the new NAS, a file only the package user reads, removed with the source |
| What crosses the network | The encrypted parts and the manifest; the passphrase stays on the NAS where it was typed in |
| Resuming | A stopped job that copies or makes a move package needs the password confirmation again (found and fixed in this version) |
| Helper request `MovePackageWrite` | Appends a piece of at most 2 MiB to a package file, only at the size the file has, without following links; the folder is made below an existing folder; only the package's file names |

## Changes in 0.5.3

| Helper request | What it does | What stays refused |
|---|---|---|
| `MoveImport` | sets one part of an installation up from a package (data check, secrets, project files, PHP profile, PHP command line, blocks, program, config, database); everything is read from the encrypted package inside the helper | a secret of the same name with another value; an existing PHP profile, webroot or non-empty database that no earlier import of the same webroot made; archive entries other than regular files, folders and relative links inside; project files, PHP and block values outside the allowlists; folders outside volumes or in `@`/`#` folders |

- The package's content is untrusted input: whoever knows the passphrase
  could have made it. The same checks as the manager's own writes apply.
- The record of what an import made is the helper's own file; the agent
  cannot name another folder or database to replace.
- The PHP profile drops the fields Web Station sets itself (`uuid`,
  `enable`, owner) and gets this NAS's backend number.

## Changes in 0.5.4

| Helper request | What it does | What stays refused |
|---|---|---|
| `MoveExport` with `kind: final` | switches maintenance mode on and the DSM tasks that run the installation's `cron.php` off, then writes the package; on a failure both are switched back | as before |
| `MoveBack` | maintenance mode off and those tasks on again | other installations' tasks |

While an installation counts as moved, the agent refuses every change to
it until it is brought back, so the old NAS cannot go on serving by
accident while the new one is live.

## Changes in 0.5.5

A Compose project of the user's own (database and Redis not in the
manager's project) is never started from a package: its compose file could
run anything as root. The user brings and starts it; the import only fills
its empty database through the socket that `config.php` names.

## Changes in 0.5.6

- Folders moved by the user's map stay on volumes and outside `@`/`#`
  folders; a folder is matched only where its name ends, and nothing is
  moved twice. Everything the map produces passes the same allowlists as
  before.
- The storage rename is one `UPDATE` of exactly the data folder's storage
  row, with the folders quoted for SQL and the table prefix limited to
  letters, digits and `_`.

## Changes in 0.5.7

- An nginx service set up from a package gets the manager's rules, written
  from the target and tested with `nginx -t`, before its portal exists: nginx
  ignores `.htaccess`, so without them `config/` and `data/` would be served.
  nginx rules of the old NAS are never taken over from a package.
- The manager's block of the Redis package passes the same allowlist as
  before (socket, password, memory). A block that is already here is not
  written over.

## Changes in 0.5.8

- The password of MariaDB 10's `root` comes from the user for one import. It
  reaches only the database step, goes to MariaDB's client through the
  environment and is neither stored nor logged; a resumed import does not
  have it. The manager uses none of the package's ways around that password.
- With it the helper makes exactly one account (`@localhost`) that may use
  exactly one database. An account of that name or a database with tables
  stops the import; nothing that exists is changed. Names are limited to
  plain characters, values are quoted, and the SQL goes through standard
  input, never a command line.

## Changes in 0.6.0

- Only Compose projects that carry the manager's marker are packed, and the
  compose file and `.env` pass the same allowlists on the new NAS as the
  manager's own writes before `docker compose` reads them.
- The image's Nextcloud version is read in a throwaway container without
  network and without any folder of the NAS, and with PHP in place of the
  image's own start script.
- The database connection of a container installation is read from the
  package's `config.php` as text; no PHP of the package runs for it.
- A reverse proxy rule of the same address that leads somewhere else stops
  the import; one that already leads to the installation's port is kept.

## Changes in 0.6.1

- Regular backups hold every secret of an installation, so they are
  encrypted for a public key (age, ML-KEM-768 with X25519). The secret key is
  made on request, shown once and never stored or logged: neither the manager
  nor someone who takes over the NAS later can open earlier backups with what
  is on it.
- Setting the plan needs step-up, because whoever sets the key can read every
  later backup; the audit log keeps the folder and the end of the key.
- The helper takes a public key only without a passphrase and never for the
  final state of a move. Only packages this plan made are removed, and only
  after a new one is complete.

## Changes in 0.6.2

- Discarding a trial is decided by the helper's own record (root only), not
  by the request: which folders, by device and inode, which profile, project
  and database, and whether it was a trial. The final state, an installation
  outside maintenance mode, or folders that were replaced are refused.
- Before anything is removed, the data folder must lie apart from every
  folder that goes, with links resolved. Folders are removed on directory
  handles; links in them are removed, never followed.
- In a project folder only the manager's own files go; what else is in it
  stays, and so does the folder. Secrets stay, since other installations may
  use them.

## Changes in 0.6.3

- The root helper itself puts a message on the DSM desktop of every
  administrator when a move package was made. A taken over agent can neither
  leave that out nor change the text: it is part of the package, and only the
  installation's name and the folder are filled in, limited to plain
  characters.
- The package does not register texts for DSM's mails (`sysnotify`): that is
  reserved for packages signed by Synology, and the manager does not work
  around it.
- The agent can ask for one message only, that a regular backup failed, and
  for that at most once in ten minutes.

## Changes in 0.6.4

- The helper itself refuses every writing part of an import for a program
  folder an earlier import made that is in use by now: not a trial, and not
  in maintenance mode. The agent also never offers it.
- Settings that still name old folders are listed by app and key with a
  count; their values stay in the database.

## Changes in 0.6.7

- The helper may add one entry, `redis`, to the list of extensions of an
  installed PHP package (`misc/extension_list.json`). The folder is resolved
  and must be the package's own below `@appstore`; links are not followed; a
  list in an unknown format, or a package without the module, is refused.
  The entry is fixed, nothing in it comes from the request. Undo takes out
  this entry only and never brings back an older file.

## Changes in 0.6.9

- An update of DSM, PHP or Nextcloud is noticed from files DSM has anyway
  (`/etc.defaults/VERSION`, the PHP package's `INFO`) and from Nextcloud's own
  version. There is no hook into DSM's update, no new boot task and no
  additional right. What follows is a check that only reads.
- The agent can ask for one more message, that new problems were found. The
  text is fixed; it takes names of installations and a number, limited to
  plain characters, and goes out at most once in ten minutes.

## Changes in 0.6.11

- An app that signs in with a DSM account pairs itself unless the user
  switches it off. It uses the same steps as the pairing code: remote access
  on, the password confirmed again (step-up), a one-time code, and a key that
  stays in the password store of the device. Without that store nothing is
  paired and no key is written anywhere else.
- DSM's session of the sign-in stays in the app's memory until it closes (the
  helper's DSM task needs it); it is never saved.
- "Disconnect" revokes the device's own pairing. Without a network the key is
  deleted locally and the pairing on the NAS ends by its lifetime.

## Changes in 0.6.12

- The manager changes a Redis or database container of the user's own only on
  request, for named values, after a preview and the password. The helper
  accepts a fixed list of settings (memory limit and policy of Redis; memory,
  connections, isolation, logs and character set of MariaDB), never paths,
  modules or passwords.
- It finds the container itself, by the address in `config.php`; the agent
  cannot name one. In a Compose file only the command of that service may
  differ after the edit; the file is parsed again to prove it.
- Compose runs as root and would carry out whatever a Compose file says. So
  the helper starts the service only if Compose's own hash says that the file
  describes the running container, and if the image is the one in use. It
  starts this one service without its dependencies, downloads nothing and
  builds nothing.
- The file is written in place, so owner, mode and DSM's access list stay.
  Files everyone may write to are refused. Passwords in changed lines are
  hidden in the preview.
- The pairing code and `GET /api/v1/connection` (signed-in callers only) name
  DSM's addresses and the SHA-256 of its certificates. An app sends nothing to
  an address whose certificate is neither trusted by the system nor one of
  these. A request moves to the next address only if no connection came about.

## Changes in 0.6.13

- Messages for Android devices are kept on the NAS. What goes through Google's
  push service is a request without any content, signed with a key of this NAS
  (VAPID, RFC 8292; `push.pem`, readable for the package account only). Google
  learns the address of the NAS, the app installation and the time.
- The device's token is checked and becomes part of one fixed address
  (`fcm.googleapis.com`); a caller cannot make the NAS send anywhere else. It
  reaches `curl` through standard input, not the command line.
- Only a paired device can sign up, for itself only. Revoking the device or
  switching off remote access ends its messages.
- On the device only Google's services may wake the receiver. It looks at
  nothing in the nudge; a job fetches the messages with a signed request over
  TLS, with the pinned certificates of the pairing. The lock screen shows no
  details if the device hides them.
- The app contains no Google library and no Google project.

## Changes in 0.6.15

- A `redis.conf` that everyone may write is now accepted for "Put in". It is
  only read by Redis inside its container, and the preview shows the change.
  Compose files that everyone may write stay refused, as Compose carries them
  out as root.
- Pairing with the short code asks for the address. The code holds no
  fingerprint, so a certificate the device does not know is shown and has to
  be confirmed before the code is sent.

## Changes in 0.6.16

- The Android app may ask for the camera, only when the user chooses to scan.
  The pictures are read in the app's own page by `jsQR`, shipped with the app;
  none is stored or sent. Only a text with the form of a pairing code is used,
  the same as if it had been pasted. The camera stops after that, on cancel and
  in the background.

## Changes in 0.6.18

- The helper reads the tags of the official images `mariadb` and `redis` from
  `hub.docker.com` with DSM's `curl`, without an account or token. Names are
  checked, and only these two repositories can be asked for.
- It loads images only of these two repositories (`docker pull`), for the
  container an installation reaches at the address in `config.php`. The
  Compose file may differ in that service's image line only; the file is
  parsed again to prove it, and Compose's hash must say the file describes the
  running container. If the container does not start, file and image name go
  back.
- A MariaDB upgrade to another series follows a dump of the database and is
  not undone: its files cannot go back.

## Changes in 0.6.21

| Helper request | What it does | What stays refused |
|---|---|---|
| `LogFiles`, `LogRead` | list and read, page by page, Nextcloud's log, files next to it whose name starts with the log's, and the fixed logs of nginx, Apache and PHP-FPM; masked, unless the agent asks for names after the password confirmation (in the audit log) | any other path; links, files with a second name (hard links) and files of other accounts than the web server's or root; arguments of functions in stack traces are never returned |
| `LogClear` | empties Nextcloud's log through the open file, by default after a packed copy (0600, same owner) in the same folder; needs the password | files that do not belong to the web server's account; the logs of DSM; emptying when the copy failed |
| `LogDelete` | deletes one copy next to the log; needs the password | the log itself, any other file |

The folder of the log belongs to the web server's account. All of this works
on the open folder without following links, so that account cannot point the
helper at a file of someone else.

## Changes in 0.6.24

The program can be built for a second package (`NCM_PACKAGE`), for
SynoCommunity. That build differs in three points: it runs as `sc-<package>`,
has a runtime folder of its own (`/run/ncm-helper-community`), and does not
create the root task itself. The wizard of Package Center does that; the
script of the task belongs to root, lies in the package's `scripts` folder and
starts only the program whose SHA-256 it was built with.

The report viewer unpacks reports in the browser (at most 100 MB) and shows
them as text only; nothing of a report is run or loaded.

## Known limits

- There is one stored password for a Redis of the user's own. Two
  installations that use two such servers with different passwords are not
  supported yet.

- During the first installation the database password is passed to
  `occ maintenance:install` on the command line for a few seconds.
- The helper trusts DSM's own tools (`synowebapi`, `synoshare`,
  `synosystemctl`, Docker). A compromised DSM is out of scope.
- A DSM administrator can always become root on the NAS; the manager does not
  try to limit administrators, it limits what a stolen device or a bug in the
  unprivileged agent can do.

## Checks in every build

`cargo deny check` (advisories, licenses, sources), `npm audit`, property
tests of the helper's input checks, API fuzzing against the OpenAPI document,
and `clippy -D warnings`.

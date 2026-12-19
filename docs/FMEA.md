# Failure mode and effects analysis (FMEA)

[Deutsch](FMEA.de.md)

Scale 1–10 for **S**everity, **O**ccurrence and **D**etection (10 = not
detected). RPN = S × O × D, rated after the listed measures. Values describe
a typical DSM 7.2 NAS with one Nextcloud installation.

## Installation

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| I1 | Download of Nextcloud is damaged or replaced | Foreign code runs as the web server | Network error, mirror compromised | SHA-256 from the official checksum file is checked before unpacking; mismatch stops the job | 9 | 2 | 2 | 36 |
| I2 | Installation stops halfway | Half installed instance, folders left | Lost network, full disk, container pull fails | Jobs are stored per step and can be resumed from the failed step; the overview shows “not installed completely” | 5 | 4 | 2 | 40 |
| I3 | Data folder inside the web root | Files reachable over HTTP | User chooses a wrong path | Validation refuses data inside the program folder; web server rules deny `data/` too | 9 | 2 | 2 | 36 |
| I4 | Data folder not in a shared folder | Hyper Backup does not see it | New folder directly on a volume | A new folder directly on a volume becomes a shared folder | 6 | 3 | 3 | 54 |
| I5 | Foreign Docker project changed | Another app breaks | Same folder or container names | Marker file `.ncmanager-project`; database and Redis fixes only for marked projects | 8 | 2 | 2 | 32 |
| I6 | Admin password left on disk | Account taken over | Stored in a job for resume | Install jobs never store the password; the Docker way keeps the initial password only as a root-only secret | 8 | 1 | 3 | 24 |
| I7 | Database password visible in the process list | Local users could read it | `occ maintenance:install` takes it as an argument | Visible only for the seconds of the first install; DSM has no untrusted shell users by default. Known limit | 6 | 2 | 6 | 72 |

## Checks and fixes

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| F1 | Web server config does not load after a change | Nextcloud and other web services down | Syntax error, conflicting directive | `httpd -t` / `nginx -t` before reload; failed test restores the old file | 9 | 2 | 1 | 18 |
| F2 | PHP profile value breaks FPM | Nextcloud answers 502 | Web Station writes values unquoted (`&` in a value) | Values are quoted; a FastCGI probe after the change; undo restores the profile | 8 | 2 | 2 | 32 |
| F3 | config.php setting wrong after occ | Nextcloud error page | Wrong value, extension missing in CLI PHP | `BackupConfig` before occ steps; CLI PHP gets APCu and Redis before the cache settings | 8 | 2 | 2 | 32 |
| F4 | Undo incomplete | Old state cannot be restored | A changed area is not in the backup | Every step type writes its target into the manifest first; tests cover profile, ini, web server block, sysctl and config.php | 7 | 2 | 3 | 42 |
| F5 | Plan applied to a changed system | Fix overwrites newer manual changes | Time between preview and apply | Plans expire after one hour; steps replace whole managed blocks or single values, so manual changes outside them stay; undo restores the state before apply | 6 | 3 | 4 | 72 |
| F6 | Wrong instance changed | Another installation altered | Several installations on one NAS | Every request carries the instance id; paths come from the stored instance, not from the client | 8 | 1 | 2 | 16 |
| F7 | Permission fix locks out Nextcloud | 403 or update failure | Wrong owner, wrong mode | root:http with 750/640, data owned by http; update flow loosens and tightens rights around the updater | 7 | 2 | 2 | 28 |
| F9 | Fix for one installation breaks another | `occ` of the other installation fails | Shared CLI ini per PHP version | The CLI ini holds nothing installation-specific; CLI settings are written before maintenance mode | 7 | 2 | 2 | 28 |
| F10 | Undo leaves services on the new configuration | Containers keep running with changed settings | Restored files are only read on start | Undo restarts the affected containers and re-applies kernel values | 6 | 2 | 2 | 24 |
| F14 | A target cannot work on this NAS | The change runs but nothing changes, the setting stays "not applied" | Web Station forces DSM's zone on PHP | The validation refuses such targets with the reason and where to change DSM's zone | 4 | 2 | 1 | 8 |
| F11 | A Redis switch stops halfway | Nextcloud cannot reach its cache, pages fail | New Redis not ready, PHP without the redis extension | The new Redis is started and checked before config.php changes; the PHP profile gets the extension; maintenance mode during the switch; the job resumes from the failed step; undo | 8 | 2 | 2 | 32 |
| F12 | The SynoCommunity package gets a password | Other apps using that Redis lose access | Manager's block in the package's config | The settings page says so before the change; undo removes the block and restarts the package | 5 | 2 | 3 | 30 |
| F13 | DSM's own Redis used for Nextcloud | DSM's web interface slows down or loses its cache | User picks the wrong server | `synocached` and Virtual Machine Manager's Redis are recognized and never offered; the helper refuses their sockets | 7 | 1 | 1 | 7 |
| F15 | Redis full or evicting | With an evicting policy a file lock can be thrown out and two writes collide; with "noeviction" writes fail when full | Locks and sessions carry an expiry time like the cache | "noeviction" by default, memory sized by RAM, warning at 80 %, problem at 95 %, evicting policies reported while locks or sessions are in Redis | 7 | 2 | 2 | 28 |
| F16 | Adopting or a single fix changes values the user did not choose | Tuned values lowered, activities deleted, a global web server block or a kernel block written, another data folder for a container | Generated values for keys the adoption did not read; whole areas written for one finding | Adopting keeps everything as found (`kept`), tested to give no step; improvements and fixes change one setting, previewed; no "fix all" | 8 | 1 | 2 | 16 |
| F17 | An update stops halfway | Nextcloud stays in maintenance mode, the database half migrated | A fixed one-hour limit on the updater, `occ upgrade` and the dump | Long work may run 24 hours as a safety net only; the agent waits longer than the helper | 8 | 2 | 2 | 32 |
| F18 | A PHP change removes the user's own profile values | Uploads, sessions or extensions behave differently after an unrelated change | Web Station replaces a profile on update; the manager sent only its own values | The helper reads the profile and changes only the manager's values; a profile shared with other websites is named, a profile of its own is offered | 7 | 2 | 2 | 28 |
| F8 | Recommendations too large for the NAS | Memory pressure, swapping | Template ignores RAM | Templates are sized by installed RAM; validation caps workers and caches | 6 | 3 | 3 | 54 |
| F19 | A change of one part of the PHP profile drops the others | PHP falls back to 128M, uploads and Redis sessions fail | Web Station drops what an update leaves out; the request named no PHP value, so the helper took it for a whole profile (0.4.5 to 0.6.7) | Every change says so itself (`keep`) and is laid onto the profile Web Station has; a test applies `open_basedir` alone; a check finds lost values | 8 | 1 | 2 | 16 |

## Updates and drift

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| U1 | Nextcloud update fails | Instance stays in maintenance mode | Updater error, app incompatibility | Database dump first, one major version at a time, maintenance mode finding with a fix | 8 | 3 | 2 | 48 |
| U2 | PHP version too old for the next major | Update breaks the site | Package not updated | Blocker shown before the update starts | 7 | 3 | 1 | 21 |
| U3 | DSM update resets PHP profile or web server files | Slower or broken site | DSM rewrites its config | Drift check on a schedule, thorough after an update of DSM, PHP or Nextcloud and made up for when it fails; a message names new problems; drift finding offers to re-apply | 6 | 5 | 2 | 60 |
| U4 | `@eaDir` folders in the program folder | Integrity check fails | DSM indexing | Finding and removal in the update flow | 4 | 6 | 2 | 48 |
| U5 | Manager update replaces the helper binary | Helper runs old code or does not start | Package update | Helper exits on a new binary; task script accepts signed releases automatically, other builds need a new approval | 5 | 4 | 2 | 40 |

## Access and security

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| S1 | Non-admin uses the manager | Changes by unauthorised users | Session of a normal DSM user | Gateway checks the `administrators` group on every request | 9 | 1 | 2 | 18 |
| S2 | Cross-site request from another page | Change without the user knowing | Browser sends DSM cookies | Origin check, custom client header, SynoToken, step-up for changes | 9 | 1 | 2 | 18 |
| S3 | Stolen phone used | Remote changes | Paired device lost | Device keys in the Android Keystore, revoke in the DSM window, expiry when unused, step-up for changes | 8 | 2 | 3 | 48 |
| S4 | Replay of a signed request | Repeated change | Captured traffic | Nonce cache, ±300 s window, TLS with certificate pinning | 7 | 1 | 2 | 14 |
| S5 | Compromised package user | Root access | Bug in the agent | Helper accepts only typed requests with checked paths and values; no shell, no free commands | 10 | 2 | 4 | 80 |
| S6 | Secrets in a diagnostic report | Passwords or addresses published | User posts the report | Masking of secrets, user names, host names and private addresses before shortening; canary tests | 8 | 2 | 3 | 48 |
| S8 | Database files readable by other packages | Data disclosure | Group 999 is `synopkgs` on DSM | Data folder 0700 | 8 | 1 | 2 | 16 |
| S7 | Pairing code guessed | Foreign device paired | Short code | One-time code, 10 minutes, attempt limit, only while remote access is on | 8 | 1 | 2 | 16 |

## Operation

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| O1 | Helper not running after reboot | Manager can only show data | Task disabled or binary rejected | Overview shows the helper state and how to repair it | 4 | 3 | 1 | 12 |
| O5 | Helper missing after a package update and a restart | Manager can only show data | DSM runs `preuninst` on upgrades too, which removed the boot task (0.1.0) | `preuninst` keeps the task on upgrades; a test checks the script | 6 | 1 | 2 | 12 |
| O2 | Agent crashes | Window shows an error | Bug | DSM restarts the package service; state is written atomically | 4 | 2 | 2 | 16 |
| O3 | State file damaged | Settings lost | Power loss while writing | Write to a temporary file, fsync, rename | 5 | 1 | 3 | 15 |
| O4 | Package removed | Nextcloud keeps running without the manager | Uninstall | `retire` removes the boot task and the helper; Nextcloud, its data and its background job task stay, so it keeps running | 3 | 3 | 2 | 18 |

## Move

| ID | Failure mode | Effect | Cause | Measures | S | O | D | RPN |
|---|---|---|---|---|---|---|---|---|
| M6 | Passphrase lost | The package cannot be opened | Not kept | The installation is unchanged, a new package can be made at any time; the page asks to confirm the passphrase was kept | 4 | 3 | 1 | 12 |
| M7 | Package gets into the wrong hands | Every secret and the whole database | The package lies on a shared folder, is copied or backed up | age with scrypt; generated passphrase of 240 bits or at least 20 characters; secrets only in encrypted parts; the page asks to delete the package after the move; making and deleting in the audit log; a message on the DSM desktop of every administrator for each package made | 9 | 2 | 4 | 72 |
| M12 | A link or special file in the webroot or data folder | Root reads a file outside the installation into the package | Planted by `http` | Walk on directory handles without following links; links and special files are counted, not read | 8 | 1 | 1 | 8 |
| M20 | Package half written | A package that cannot be used | Disk full, dump fails | The folder stays 0700 until it is complete; a failure removes it; the list shows `complete` by the sizes in the manifest | 4 | 3 | 1 | 12 |
| M3 | Package copied incompletely or changed | Import of a broken or foreign package | Copy stopped, disk error, tampering | The check opens every part, compares size and SHA-256 with the manifest and the manifest with its encrypted copy; age refuses a changed byte | 8 | 2 | 1 | 16 |
| M22 | Package holds entries that leave the program folder | Root would write outside the webroot on import | Changed package | The check reads the archive by the import's rules and shows refused entries as a problem | 9 | 1 | 1 | 9 |
| M23 | The new NAS is taken over during a move | Requests to the old NAS as a paired device | Bug or break-in on the new NAS | Seven days at most; every change on the old NAS needs its own password; the old NAS lists and revokes the device; audit log on both sides | 8 | 1 | 3 | 24 |
| M24 | A machine in between poses as the old NAS | Package or password goes to the wrong place | Changed DNS, a foreign NAS answers | The certificate's SHA-256 from the pairing code is compared, its public key pinned for every request | 9 | 1 | 1 | 9 |
| M25 | A copy stops halfway | Incomplete package on the new NAS | Network, old NAS switched off | The copy goes on where it stopped (append only at the size there); complete only when every size matches the manifest; the check compares the checksums | 4 | 3 | 1 | 12 |
| M19 | The import writes over something of this NAS | Another website, profile or database broken | Same name, folder or database | Nothing existing is written over; only what an earlier import of the same webroot made (helper's own record) is replaced; secrets of another value stop the import | 8 | 2 | 1 | 16 |
| M26 | A trial is mistaken for the live installation | Users work on the new NAS while the old one still serves | Trial left online | A trial stays in maintenance mode and gets no background job task | 7 | 2 | 2 | 28 |
| M1 | Both NAS serve at the same time | Data drifts apart | Maintenance mode switched off on the old NAS, DNS half switched | The final state switches maintenance mode on and the tasks off; the installation counts as moved and the manager changes nothing on it until the way back, which warns about the new NAS's changes | 9 | 2 | 3 | 54 |
| M2 | Data folder incomplete at the switch | Files missing that the database knows | Last copy forgotten or stopped | The final import compares counts per folder and sample checksums and stops on any difference | 9 | 3 | 2 | 54 |
| M15 | A trial is taken for the final state | The last changes are missing | Mix-up | The kind is in the encrypted manifest; only a final state goes online, a trial stays in maintenance mode | 8 | 2 | 1 | 16 |
| M16 | Background jobs run on both NAS | Double mails, jobs on the wrong data | Task left on | The final state stops the old NAS's tasks; the new NAS's task is made only with the final import | 5 | 2 | 2 | 20 |
| M27 | Own database containers not started on the new NAS | Import stops at the database | Compose project of the user's own | The check names the project before the import; the database step waits for it and says what to start | 4 | 3 | 1 | 12 |
| M3 | Wrong folder map | Nextcloud sees an empty storage, shares orphaned | Volume or share named differently | The check uses the folders here; the import moves every place a folder is named and renames the data folder's storage, so Nextcloud keeps the same storage (tested: a scan finds nothing new or removed) | 9 | 2 | 2 | 36 |
| M28 | nginx serves closed folders after a move | `config.php` or data readable from outside | nginx ignores `.htaccess`, rules missing on the new NAS | The import writes and tests the manager's rules before the portal is made; if that fails, the import stops without an address | 10 | 1 | 1 | 10 |
| M29 | The import changes a database of another program in the MariaDB 10 package | Another website broken | Same name of database or user | Nothing existing is changed: an account of that name or a database with tables stops the import before anything is made; only a database an earlier import of the same webroot filled is emptied | 8 | 2 | 1 | 16 |
| M30 | The app container starts before its data is there | The image installs a new Nextcloud or updates against an empty database | Wrong order, an earlier trial still running | The import stops the project first, then starts database and Redis alone, fills the database and starts the app last; the order is tested | 9 | 2 | 1 | 18 |
| M31 | Two Compose projects use one database folder | Database refuses to start or is damaged | Project folder renamed during a move, project name not | Project and containers are renamed with the folder; a test compares the result with the file the manager writes itself | 9 | 1 | 2 | 18 |
| M32 | Secret key of the regular backups lost | No backup can be opened | Not kept, or kept only on the NAS | Saving needs the confirmation that the key is kept; the page says it is stored nowhere and belongs apart from the NAS; a new key pair can be set at any time for later backups | 8 | 3 | 3 | 72 |
| M33 | Regular backups stop unnoticed | The newest backup is old when it is needed | Folder gone, volume full | The page shows the last backup and the reason of a failure; it is tried again after six hours; the first failure is also shown on the DSM desktop; earlier backups are removed only after a new one | 7 | 3 | 3 | 63 |
| M34 | Discarding a trial removes something of value | Data or a live installation lost | Wrong installation, folder replaced, trial went live | Only what the helper recorded, by device and inode; the data folder is checked to lie apart; final state and installations outside maintenance mode are refused; password and confirmation needed | 10 | 1 | 1 | 10 |
| M35 | An old package is imported over the live installation | Everything since the move is lost | Wrong package chosen | Once the final state is online, its folder counts as taken for every package; the helper also refuses on its own while the installation is not in maintenance mode | 10 | 1 | 1 | 10 |
| M21 | Dump not consistent | Tables of different moments | Writes during the dump | `--single-transaction`; the final state for the switch is taken in maintenance mode (later version) | 6 | 2 | 3 | 36 |

## Highest remaining risks

1. **S5 (80):** the root helper is the biggest target. It is kept small and
   typed, and its input checks are covered by property tests.
2. **M32 (72):** without the secret key no regular backup can be opened; it is
   shown once and has to be kept apart from the NAS.
3. **M7 (72):** a move package holds every secret; it is encrypted, but its
   safety rests on the passphrase and on deleting the package after the move.
4. **I7 (72):** the database password is briefly visible during the first
   installation.
5. **F5 (72):** a manual change made between preview and apply inside a
   managed block is overwritten. Undo brings it back.
6. **U3 (60):** DSM updates keep changing the environment; the drift check
   finds this, but needs to be kept up to date with new DSM versions.

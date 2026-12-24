# Testing

[Deutsch](TESTING.de.md)

## Automatic tests

```bash
cargo test --workspace          # unit, property and contract tests
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check                # advisories, licenses, sources
npm run check                   # svelte-check without warnings
npm audit
npm run licenses                # licenses of the npm packages
node tools/check-i18n.mjs       # catalogs complete and every key used exists
```

| Area | Where | What |
|---|---|---|
| Rules, plans, generators | `crates/ncm-core/src/**` | Unit tests for every finding, plan step and generated file (Apache, nginx, PHP, compose, cron, sysctl, occ) |
| Adoption | `crates/ncm-core/tests/adopt.rs` | Adopting changes nothing: every area planned for an adopted hand-made production-like setup, a fresh one and the manager's own project gives no step; one recommendation taken changes only that value |
| Property tests | `crates/ncm-core/tests/fuzz.rs` | Parsers never panic; masking hides mails, addresses and host names even after shortening; managed blocks are idempotent; the helper refuses paths outside volumes, occ commands outside the list and cron tasks that run anything but `cron.php`; generated nginx rules keep the deny rules |
| Agent | `crates/ncm-agent/src/**` | Authentication, signatures, replay cache, rate limits, step-up, jobs, state files, OpenAPI document up to date |
| Diagnostic report | `crates/ncm-agent/src/helper/ops.rs` | The sanitizer of the report script on DSM-like files: shortened names and domains without their ending in descriptions are replaced and the check stays clean |
| Move package | `crates/ncm-core/src/movepkg.rs`, `crates/ncm-agent/src/helper/movepkg.rs` | Parts open only with the passphrase and are never written over; the program archive leaves out `config.php`, the data folder, `@eaDir` and links that leave the folder, and keeps Nextcloud's relative links; the inventory counts per top folder, finds `.ncdata` or `.ocdata` and samples checksums; the helper refuses targets inside the installation, short passphrases and the final state; the check opens every part, finds a changed byte, a wrong passphrase and archive entries the import refuses, and its summary holds no secret value |
| Another NAS as source | `crates/ncm-core/src/pairing.rs`, `crates/ncm-agent/src/remote.rs`, `contract.rs::a_new_nas_fetches_a_package_from_the_old_one` | The public key of a real certificate equals what `openssl` gives; addresses other than the gateway over HTTPS are refused; two mock NAS pair (code used once, seven days at most on both sides), the old NAS's password is passed through, a package is made there and copied in pieces byte for byte, appends only at the size there, the source revokes itself; no passphrase or password in jobs, state or audit log |
| Import | `crates/ncm-agent/src/helper/moveimport.rs`, `contract.rs::a_trial_import_*` | Programs unpack by the rules with their links; `..`, absolute links, links out, special files, hard links and `config.php` stop the import; a planted link in the webroot is not followed and nothing is written over; the job runs every part in order, a trial stays in maintenance mode without a task and is adopted, and may run again; the final state stops maintenance and tasks on the old NAS, marks it moved (changes refused), its import needs equal data and goes online with its task, and the way back needs the password |
| API contract | `crates/ncm-mockdsm/tests/contract.rs` | The real agent against a mock NAS (helper and DSM password check simulated); every answer is validated against `docs/openapi.json` |
| API fuzzing | `contract.rs::api_fuzzing` | 600 random requests (methods, paths, bodies, headers) against the gateway; no 5xx, every error is an `ApiError` |

The contract tests cover sign-in rules (admin, non-admin, 2-step code,
attempt limits), the gateway checks (origin, client header, open routes),
the check → plan → apply → undo cycle, pairing and signed requests, and
replayed or revoked devices.

## End-to-end on a virtual DSM

Every release is tested on a virtual DSM 7.4 (x86_64) with Web Station,
PHP 8.4 and Container Manager. Scenarios:

1. **Install the package** and allow the helper (password confirmation,
   boot task). Install a newer signed build: the helper takes it without a
   new approval.
2. **Adopt an existing native installation** (Apache) with the recommended
   values, apply all fixes, check the web server answers (`status.php` 200,
   `config/` 404), then **undo** and compare.
3. **Drift:** delete the CLI ini, the sysctl block and the Apache block as a
   DSM update would; the drift check finds all three and the re-apply fixes
   them.
4. **New native installation with nginx:** wizard, download with checksum,
   resume after a failed step. Afterwards `config/`, `lib/`, `3rdparty/`,
   `occ`, `console.php`, `.htaccess`, `composer.json`, `build/`,
   `templates/` and `data/` answer 404, WebDAV 401, the login page 200, and
   all security headers plus HSTS are present.
5. **New installation in Container Manager** behind DSM's reverse proxy:
   status, login, WebDAV and `config/` as above.
6. **Update** Nextcloud by one minor version with database dump; all steps
   done, instance back out of maintenance mode.
7. **Diagnostic report:** download through the DSM window, check that no
   name, address, mail or secret of the test system is in it.
8. **Remote access:** HTTPS with certificate pinning, DSM sign-in, step-up,
   pairing, signed requests; a used pairing code and a revoked device are
   refused.

9. **Several installations on one PHP version:** applying the full profile to
   each in turn keeps the others working; undo of a container plan restarts
   the containers with the old settings.

10. **Settings page on an adopted installation** whose database project
    belongs to someone else: APCu → Redis container in a project of its own
    (with sessions), undo; container → SynoCommunity package (socket,
    password, memory block), undo restores the package's own settings;
    sessions off and on; another Redis server over TCP without password
    (the old password leaves config.php); no Redis at all, undo; PHP,
    Nextcloud and background job values, undo. After each step the site
    answers 200, the login 200 and WebDAV 401, and Redis holds keys in the
    chosen database numbers.

11. **Package update and restart:** from 0.1.0 to 0.2.0 the old package
    removes the helper's task; the manager notices and asks to confirm the
    helper once. An update within 0.2.0 keeps the task, and after a restart
    of DSM the helper starts on its own and every installation answers 200.

12. **Target state and time zones:** adopted "as it is", a smaller PHP
    memory than recommended is a note ("set by you"), a target not applied
    yet is counted on the overview and stays a warning; Europe/Berlin counts
    as applied while DSM writes Europe/Amsterdam, Europe/London is refused
    with the reason, an unknown zone is refused; save, apply and undo bring
    back the target from before the save; a zone change on a managed
    installation also writes `TZ` for the containers and restarts them.

13. **First sign-in, own Redis and package source:** with no installation
    stored, the page shows while the search runs, and a second search joins
    the first. An installation whose Redis comes from a Compose project of
    the user is adopted as "Your own Redis" with the password from
    `config.php`, a target saved by 0.2.0 is corrected, and the password is
    in no answer. SynoCommunity is removed from the package sources,
    noticed, added once and not twice.

14. **Review, database and Redis memory:** a found installation is gone
    through with "keep" as default and only advised changes selected; a
    larger PHP memory than recommended is "nothing to do". The database part
    applies to the manager's container (config, restart) and offers only the
    lines for a database of another project (no step, not counted as not
    applied). Redis reports 80 %/95 % and an evicting policy.

15. **Adopting changes nothing:** each installation on the test system is
    adopted as it is and every area is planned: no step. Taking only the
    open_basedir recommendation changes only that line. A search in a named
    folder finds an installation there; a target saved by 0.3.0 gets what it
    keeps at the next check without any change on the NAS. A target saved
    with the database host `localhost` learns the socket from `dbhost`, and
    PHP's current socket stays as found until the recommendation is taken.

16. **Memory against the NAS:** a `memory_limit` above the NAS's memory or
    `-1` is a warning and an advised improvement; OPcache, APCu, the PHP
    workers, the database buffer and Redis together are reported from 75 %
    of the memory. The updater, long `occ` commands and the dump before an
    update run with a 24-hour limit; the agent waits ten minutes longer.

17. **PHP profile changed, not replaced:** a value the manager does not set
    (`max_file_uploads`), an extra extension and a description of one's own
    in the Web Station profile stay after a PHP change; the preview shows
    only the changed line. A profile shared with another service is named in
    the preview; "a profile of its own" copies it under `NC-<name>`, gives it
    to the Nextcloud service only and changes no value. An improvement
    adjusted to another value (OPcache 192 instead of 256) plans that value;
    a value the checks refuse is named before any preview.

18. **A tidy `open_basedir`:** with a socket folder in the list, its
    subfolders for MariaDB and Redis are not added; Open vSwitch's
    `ovs-system` is not listed; a complete list counts as "only if needed",
    and the improvement names only the folders added and removed.

19. **A single improvement on an old target:** with a target holding APCu
    128M and `max_input_time` 3600 while the profile has 513M and -1, fixing
    `memory_limit` plans only `memory_limit`; the settings page shows the two
    as not applied and "set the target to the current state" makes them
    match. A time zone the profile does not set is not added.

20. **Move package:** on a Web Station installation made by the manager
    (service, portal, own PHP profile, MariaDB and Redis project), a package
    is written in about 20 seconds for 800 MB of program files; the folder
    and its parts belong to `root:administrators` (0750/0640). An
    independent program with the age library checks every checksum, refuses
    a wrong passphrase and finds `config.php` with `instanceid`,
    `passwordsalt`, `secret` and the database password, Web Station service,
    portal and profile, the project files, the blocks, the background job
    task, 51 apps, the program with its 121 relative links and without
    `config.php`, a consistent dump and the inventory. Nextcloud is not in
    maintenance mode afterwards, no dump lies in clear on a disk, and the
    passphrase is in no file of the manager. Removing a package with a
    foreign file in its folder leaves that file and the folder.

21. **Checking a package:** a package copied to another folder is opened
    in about 15 seconds for 825 MB; the summary shows all 28,759 files and
    121 links, nothing refused, the names of four secrets and none of their
    values. A wrong passphrase, one changed byte in the dump and a missing
    part each fail with their own message. Pieces of the manifest read
    through the helper give the file back unchanged; a path with `..` is
    refused. Checked by the agent on the NAS the package came from, the
    webroot in use is a problem and the address in use a warning, every
    other check fits; the passphrase is in no file of the manager.

22. **Fetching between two NAS:** a second test DSM (a clone of the first)
    is the new NAS. Driven by a small program that runs the agent's own code
    as root (only the password confirmations of the HTTP routes left out):
    the public key of DSM's RSA certificate is pinned and accepted by `curl`,
    a wrong pin is refused, signed requests pass DSM's nginx and the CGI
    gateway, 825 MB are copied in 48 seconds in pieces and the copy opens
    with the passphrase on the new NAS with every file and link. Forgetting
    the old NAS revokes the device there through the real gateway, without
    a password.

23. **Trial import between two NAS:** on the second test DSM the
    installation is removed except its data folder (as if copied with
    rsync). The trial import of a package from the first DSM takes about 70
    seconds: data folder equal, containers healthy, profile and blocks, 825
    MB of program, `config.php`, database, service and portal. Afterwards
    version, users, apps and `instanceid`/`passwordsalt`/`secret` equal the
    old NAS; through the new portal `status.php` and the login answer 200,
    `config/config.php` 404, WebDAV 401, and Nextcloud's integrity check is
    clean. A second import over the first replaces program, configuration
    and database and finds the service in place.

24. **The switch between two NAS:** the final state on the first DSM
    switches maintenance mode on and its `cron.php` task off. After the data
    folder is copied over again, the final import on the second DSM finds it
    equal, goes online and makes its task: maintenance mode off,
    `status.php` and the login 200, `config/config.php` 404, WebDAV 401, a
    clean integrity check, `cron.php` runs. The way back on the first DSM
    switches maintenance mode off and the task on again.

25. **Own database containers:** the production-like installation of the
    test DSM (native, MariaDB and Redis in a Compose project not made by the
    manager, data folder inside that project) moves to the second DSM, where
    the project was started with an empty database folder. The check names
    the own project, the import starts no compose file and fills the
    database; afterwards users, apps, web answers and the integrity check
    equal the old NAS.

26. **Other folders:** program, data and project folder of a package get
    other folders on the second DSM. `config.php`, the compose files and the
    PHP profile's `open_basedir` name only the new folders, the profile gets
    `-moved` because its name was taken, the data folder's storage is
    renamed with the same numeric id, a scan finds nothing new or removed,
    web answers and the integrity check are as before. A run stopped after
    the service but before the portal gets the portal on the next run.

27. **nginx and the Redis package:** an nginx installation is set up a second
    time on the test DSM from its package, with other folders and another
    address. The new service is an nginx one with the manager's rules and the
    imported PHP profile's socket; `config/`, `data/` and `occ` answer 404,
    the sign-in page 200, WebDAV 401, and 503 during the trial. Users, apps
    and the integrity check equal the first installation. The Redis package
    gets the manager's block and answers with the password taken over; the
    Apache block and the command line settings stay as they were.

28. **MariaDB 10 package:** an installation whose database runs in Synology's
    package is set up from its package next to an empty MariaDB 10. Without
    and with a wrong root password the import stops at the database and makes
    nothing; with the right one it makes one account that may use one
    database, fills it, and users, apps, web answers and the integrity check
    equal the source, a file scan finds nothing new or removed. Importing
    again needs no root password. An account of the same name with another
    password stops the import and its database stays. The database password
    holds a quote and a backslash; neither password is in a log or the state.

29. **Container installation:** one the manager set up is moved on the test
    DSM into another project folder and another data folder. Project and
    containers are named after the new folder; database and Redis start
    before the app; the reverse proxy rule is made anew. Users, apps, web
    answers and the integrity check equal the source, a file scan finds
    nothing new or removed, and importing again over the running trial
    works. The final state switches maintenance mode on and the task off on
    the source; its import stops while the data folder is older, then goes
    online with a task for the new container. The way back gives the source
    its task and address again.

30. **Regular backups:** for an installation in Web Station and one in
    containers, three backups by a plan that keeps two leave the two newest.
    Only the secret key opens them, not another one and not the public key;
    it is in neither the state nor a job. With the target folder gone the
    failure is noted and the earlier backups stay. Both installations keep
    running.

31. **Discarding a trial:** for an nginx installation with the manager's own
    project, one with a Compose project of the user's own and one in
    containers, a trial is imported and discarded. Web Station's services,
    portals and profiles are as before, program, project and database folder
    are gone, and every file of the data folder has the same checksum. The
    user's own containers keep running with an empty database, and importing
    twice works there although the manager does not know the root password.
    An installation no trial made and a trial outside maintenance mode are
    refused by the helper itself.

32. **Messages in DSM:** the built package installs over an older one (Package
    Center refuses a package that asks for a worker reserved for Synology).
    The installed program makes a package, and every administrator gets one
    message, without the passphrase. A regular backup that works gives one
    message, two failures in a row give one together.

33. **Stopped and repeated imports:** an import without a running database
    stops, is listed, was in maintenance mode all along and is discarded
    without a trace. After trial and final state, the old trial and the final
    package are refused, also in maintenance mode, and the helper asked
    directly refuses every writing part; what was written after the move is
    still there. An external storage and a setting with a folder of the old
    NAS are listed, a setting with a folder of a similar name is not.

34. **Nothing is recommended twice:** an adopted installation with its own
    lines in `/etc/sysctl.conf` (with and without spaces) and the right DSM
    task gets no card and no finding for them, and taking the part anyway
    plans nothing. With one value removed, card and finding name that value,
    the block holds only it, and the lines of the user's own are unchanged.

35. **A file of the user's own for PHP's command line:** with a
    `user_settings.ini` that loads APCu and Redis and allows 20G, the memory
    is a warning that names the file. The preview says 20G, the file and the
    new value, writes this one line, and `occ` runs without "already loaded".
    The next plan is empty and the user's file is unchanged. Without the file
    the missing extensions are found and come back; a move package holds them.

36. **A fix or a guide:** an adopted installation with a Redis and database of
    the user's own and the quota `200,3 MB`: every finding has one of the two,
    each button leads to a preview with that change, and the quota is applied
    as `200.3 MB`. Before, the quota had blocked every other preview.

37. **The extension `redis` in Web Station:** with Synology's original list
    the finding has a button; afterwards Web Station's own API lists `redis`,
    all other entries are unchanged, and a second run changes nothing. Undo
    brings back the original byte for byte, and leaves a list alone that an
    update replaced in the meantime.

38. **A PHP profile keeps its values:** `open_basedir` applied alone leaves
    all 21 values of the profile as they were. A profile whose values are
    gone is found, and the fix brings them back from the target. A profile
    saved without `redis` makes the website answer 500; the fix changes the
    extension and the list only, and the website answers again.

39. **After an update:** with another version of DSM or of the PHP package
    remembered, the installed package checks thoroughly by itself after its
    start, and not again after the next one. In maintenance mode or without a
    database it waits and makes up for it. A problem made on purpose gives one
    message on the desktop, the next check none, and one more when the problem
    was solved and returns. Nothing on the NAS is changed.

40. **Light and dark in the desktop app (Linux):** with the desktop set to
    dark and the theme "Mint-Y-Dark-Aqua" the app starts dark, with a light
    desktop light. It does so with an older settings portal, without one (by
    the theme's name) and as an AppImage, which sets a theme of its own. A
    switch while it runs is followed in both directions.

41. **The app pairs itself:** signing in with a DSM account lists the device
    with its name; a restart of the app connects without a password, and
    "Disconnect" takes it off the list. Without a password store the sign-in
    still works and the devices page says why it is not paired.
42. **Language of the apps:** a German desktop gets German, and a desktop
    without a language gets DSM's, also when DSM is set to "like the browser".
43. **Expert page:** every field changes only its value in the JSON text; an
    emptied optional field is gone from it. Applied values arrive in
    Nextcloud.

44. **Values for a service of the user's own:** for a Redis and a database in
    a Compose project that is not the manager's, the preview shows only the
    command of the service. Applied, the values are in effect; undo gives the
    same file byte for byte, with the same access list. A value the service
    does not start with ends with the old file and a running service. A
    Compose file with other changes is refused with the reason. The reason
    stands at the finding; after an update of the manager the findings are
    made anew within a minute.
45. **Address from the internet:** the pairing code lists the local address
    first and the internet address last. If nobody answers at the first
    address, the app pairs at the next one. A paired app learns a changed
    address at its next start.

46. **Messages on Android:** switched on in the app, a test message arrives
    with the app open, in the background and closed. A new problem of the
    regular check gives one message with the name and the number, in the
    language of the device. While the NAS cannot be reached, the device says
    that there is something new, and shows it once the NAS answers. After
    switching off or revoking, nothing arrives. If Google drops the sign-up,
    the device signs up again by itself: on a test message at once, otherwise
    two minutes after switching on or at the next start. Google delivers 20
    nudges in a row to a device, then one every three minutes: many test
    messages arrive late.

47. **Scanning on Android:** the app scans the QR code of the DSM window and is
    paired. A foreign code is named as such and scanning goes on. Without the
    permission the page says where to give it. The camera is off after that, on
    cancel, with the back key and in the background.

48. **Nextcloud's database checks:** with `log_queries_not_using_indexes` on, the
    database page calls "Slow query ratio" a false alarm, with the slow query
    log on or off, and offers to end it. Switched off without a restart, it
    becomes an old count after enough queries; after a restart it is gone. The
    read rates are called harmless.

49. **Images of the database and Redis:** a newer patch of MariaDB is offered
    and applied; the container runs with it, the Compose file differs in the
    image line only, and undo brings the old image back. `latest` beyond the
    recommendation becomes the recommended series. A step to another series
    backs up first and needs `MARIADB_AUTO_UPGRADE`. "Update Nextcloud" takes
    them along.

50. **Log viewer:** lists the log of Nextcloud and those of the web server and
    reads them. Emptying makes a packed copy that equals the old log, keeps
    owner and inode, and Nextcloud writes on. The copy can be read, searched
    and deleted; a link next to the log is refused.

51. **Report viewer:** opens a report of the NAS and one from a file, shows
    versions, setup checks and errors, lists settings, and the search says that
    the name of the administrator is not in it. Other files are refused.

Test addresses use `example.test`; no real system is involved.

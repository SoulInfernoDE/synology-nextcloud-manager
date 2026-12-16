# Pitfalls of Nextcloud on Synology DSM

[Deutsch](PITFALLS.de.md)

What the manager knows about DSM 7.2 and why it does what it does. All
paths are DSM defaults; `cloud.example.com` stands for your address.

## Web Station

- **Service root is share-relative.** The Web Station API wants
  `web/nextcloud`, not `/volume1/web/nextcloud`; an absolute path gives error
  1020. An empty description gives 1001, missing folder rights 1022.
- **PHP profile values are written unquoted** into the generated ini. A value
  with `&`, `;` or `=` (for example a Redis `session.save_path` with a
  password) breaks the pool. The manager quotes such values.
- **Synology's PHP profiles default to `output_buffering`** on. Nextcloud
  29.0.8 and newer need it off.
- **The FPM pool and the CLI PHP are separate.** Extensions and limits in the
  Web Station profile do not apply to `occ` and `cron.php`. The manager writes
  `zz-nextcloud-manager.ini` for the CLI PHP (APCu with `apc.enable_cli`, Redis, memory limit).
- **`open_basedir`** must contain the program folder, the data folder and
  `/tmp`; a missing colon glues two folders together and breaks both.
  Web Station adds a `[PATH=<root>]` section per service in
  `conf.d/service-<id>.ini` with the service root in front of the profile's
  value; that section is what Nextcloud requests get.
- **An update of a PHP profile replaces it:** PHP values, extensions and the
  description left out of the update are gone afterwards, an omitted
  description becomes empty. The manager reads the profile and changes only
  its own values.
- **One PHP profile can serve several services.** A change of the profile
  changes all of them. Giving a service another profile needs
  `apply_permission: true` (otherwise 1022); Web Station picks the uuid of a
  new profile itself, and removing a profile takes `uuids` as a list.
- **Time zone:** the PHP packages set `Europe/Amsterdam` unless the profile
  says otherwise.

## Apache (httpd 2.4 package)

- Web Station sets `MaxRequestWorkers 150`, which Apache rounds down to 128
  with the default `ServerLimit`. The manager sets both together.
- Test with `httpd24 -t -f /usr/local/etc/apache24/conf/httpd24.conf` before
  `synosystemctl reload pkg-apache24`.
- Apache reads Nextcloud's `.htaccess`, so the security rules ship with
  Nextcloud itself.

## nginx

- nginx ignores `.htaccess`. Without own rules `config/`, `data/`, `lib/`,
  `3rdparty/` and `occ` are reachable. The manager writes the rules from the
  Nextcloud admin manual into the service's `user.conf` inside
  `location ^~ /`.
- With Web Station's error pages, `fastcgi_intercept_errors on` turns
  Nextcloud's 401 into a 404, so WebDAV clients cannot sign in. The manager
  switches it off for the service.
- Test with `nginx -t` before `synosystemctl reload nginx`.

## Database and cache in Container Manager

- MariaDB and Redis listen on Unix sockets in the project folder only; no TCP
  port is published.
- With `skip_networking` the official image's `healthcheck.sh --connect`
  always fails. Use `--su-mysql --no-connect --innodb_initialized`.
- Redis in a compose network must not bind to `127.0.0.1` when Nextcloud runs
  in another container; bind to `* -::*` and protect it with a password.
- `vm.overcommit_memory = 1` lets Redis save in the background when memory is
  tight.
- Synology's own MariaDB 10 package stays at 10.11; when Nextcloud drops it,
  updates stop. A move to a container is offered.

## Redis on DSM

- DSM runs its own Redis for the web interface (`synocached`, socket
  `/run/synocached.sock`); Virtual Machine Manager brings another one. Both
  belong to DSM and must never hold Nextcloud's data.
- A socket path does not tell whose Redis it is: compare it with the folders
  the containers mount. Nextcloud's container image writes the host as
  `tcp://redis`.
- `SYNO.Core.Package.Feed` (`list`, `add`, `delete`) wants `list` as JSON
  inside a string. It takes the same address with and without the final
  slash for two sources, so compare host names.
- Nextcloud gives file locks and sessions an expiry time like cache
  entries. With `volatile-*` or `allkeys-*` a full Redis may throw out a
  lock; `noeviction` refuses writes instead. Give Redis room and watch it.
- The SynoCommunity package `redis` listens on `127.0.0.1:6379` without a
  password and without a socket, with at most 64 MB and the policy
  `noeviction`: when it is full, Nextcloud's writes fail. Its configuration
  is `/var/packages/redis/var/redis.conf`; later lines win, so a block at the
  end can add a socket, a password and fitting memory settings.
- PHP-FPM needs the `redis` extension in the Web Station profile; the
  command line loads it from its own ini. Without it `occ` works and every
  page fails with 500.
- Nextcloud cannot keep its data in Redis: files, users and shares stay in
  MariaDB, MySQL or PostgreSQL. `dbindex` only picks one of Redis's 16
  databases.

## Time zones

- DSM has groups, not cities: "Amsterdam, Berlin, Rome, Stockholm, Vienna"
  is stored as `timezone="Amsterdam"` and `/etc/localtime` →
  `Europe/Amsterdam`. Europe/Berlin has the same rules since 1977.
- Web Station writes `/run/php-fpm/conf.d/timezone.ini` with DSM's zone at
  boot and loads it after every PHP profile: PHP-FPM always runs in DSM's
  zone, whatever the profile says. The command line reads its own
  `timezone.ini`, which a later file can override.
- Named zones in MariaDB need its time zone tables; `TZ` for the container
  and `default_time_zone = SYSTEM` need none.

## Package updates

- DSM runs `preuninst` and `postuninst` of the old package on an update too
  (`SYNOPKG_PKG_STATUS=UPGRADE`). Anything that removes tasks or data there
  must check for it.

## Task Scheduler

- A task cannot run as `http`. Background jobs run as a root task with
  `sudo -u http php -f cron.php`.
- Tasks live in `/usr/syno/etc/synoschedule.d/root/<id>.task`; the command
  is base64 there.

## DSM updates

- DSM and package updates rewrite PHP profiles, `user.conf` files and
  sysctl. The drift check compares the managed values on a schedule and
  after start.
- DSM's indexer creates `@eaDir` folders inside the program folder; the
  integrity check of Nextcloud then fails. The manager removes them in the
  update flow.

## Permissions

- Recommended: owner `root:http`, folders 750, files 640; `apps/`,
  `config/`, `themes/` and `updater/` owned by `http`, because Nextcloud
  writes there. The data folder belongs to `http` and is left alone.
- The Nextcloud updater needs write access to the whole program folder. The
  update flow opens it, runs the updater and tightens it again.

## Reverse proxy and HTTPS

- Behind DSM's reverse proxy or a portal, Nextcloud needs
  `overwriteprotocol = https` and the proxy in `trusted_proxies`; trusting a
  whole network lets clients fake their address.
- HSTS is set in the Web Station portal or the reverse proxy, not in
  Nextcloud.

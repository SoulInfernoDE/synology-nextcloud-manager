# Changes

[Deutsch](CHANGELOG.de.md)

All versions before 1.0.0 are pre-releases.

## 0.2.0

- New settings page for every installation, adopted ones included: PHP
  limits, time zone, phone region, maintenance window, log, folders, trusted
  domains, the address for links and background jobs (DSM task, webcron or
  AJAX). The database type is shown; moving to another type is planned.
- Redis roles switch on their own: file locking, shared cache, sign-in
  sessions and the local cache, with a selectable Redis database number.
- Redis sources: a container of the manager (a project of its own when the
  database project belongs to someone else), the SynoCommunity package (the
  manager adds a socket, a password and memory settings in a marked block)
  or another Redis server with its own password. DSM's `synocached` and
  Virtual Machine Manager's Redis are recognized and never offered.
- A Redis switch starts and checks the new Redis, then changes config.php,
  then PHP, then checks again; undo restores files, PHP profile and the
  stored settings, and stops containers the switch created.
- Fixed: package updates removed the helper's boot task, so the helper was
  missing after the next restart. After updating from 0.1.0, confirm the
  helper once more if the manager asks for it.
- Fixed: plans no longer set an unchanged Redis password again, and a Redis
  without password removes the old one from config.php.

## 0.1.0

- First pre-release: installation wizard, adoption, checks with fixes,
  preview, backup and undo, updates, drift check, diagnostic report, root
  helper, desktop and Android apps, API, Rust client and Svelte views.

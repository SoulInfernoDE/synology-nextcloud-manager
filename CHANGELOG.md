# Changes

[Deutsch](CHANGELOG.de.md)

All versions before 1.0.0 are pre-releases.

## 0.6.25

- Fixed: the Android app of 0.6.24 did not build, so 0.6.24 was never published.
  0.6.25 brings all of its changes.

## 0.6.24

- New: **a viewer for the diagnostic report.** It shows versions, warnings of the
  setup checks and errors in the log at a glance, then everything by subject
  with plain names, settings as lists instead of raw text. Stand-ins for names
  and addresses are marked, and a search over the whole report shows whether
  your name is still in it before you share it.
- The viewer also opens reports others sent you. The file is read on your
  device only.
- The apps find the manager under a second package name, in preparation for a
  package at SynoCommunity.

## 0.6.23

- Improved: **"More log messages" stands at the end of the "Logs" page.** The
  entries of the log viewer scroll in a box of their own, so what follows stays
  within reach.

## 0.6.22

- Improved: **the logos on the expert page in the dark theme.** The tiles behind
  them are toned down instead of bright white, and all logos are a little
  larger. Their colours stay the original ones.

## 0.6.21

- New: **a log viewer** on the "Logs" page. It shows the log of Nextcloud and
  those of nginx, Apache and PHP by day, the newest entry first, with level,
  app and message; an entry opens for the request, the place in the code and
  the calls before it. You can search and show only warnings or errors.
- Names, addresses and paths are hidden until you ask for them with your
  password.
- New: **empty the log of Nextcloud** with one button, by default after a packed
  copy next to it. The file stays the same one, so Nextcloud goes on writing.
  If the copy cannot be made, nothing is emptied.
- The viewer also opens the copies, those made by hand
  (`nextcloud.log.old`, `.gz`) and Nextcloud's own older file, and deletes them
  on request.

## 0.6.20

- New: **logos next to the headings of the expert page,** in their original
  colours and one size: PHP, Redis, Apache or nginx, Nextcloud, and for the
  database the one this Nextcloud uses (MariaDB, MySQL, PostgreSQL or SQLite).

## 0.6.19

- **Log messages say when and what:** the last and the first time, how many in
  the last 24 hours, the text of the newest entry, its meaning where known, and
  whether it is about this Nextcloud or another website of the NAS. Until now
  the manager did not read the times at all.
- New: **"Done" tidies up.** One message or all of them are hidden; if the same
  comes again, it appears again. The log files stay as they are.
- Messages without a new entry for a week, harmless ones and those of other
  websites are no findings any more, only listed below.
- More messages of nginx are explained, and "How to" names the place of the
  full lines instead of blaming an app.
- Fixed: **passed checks are called by what is right,** no longer by the problem
  they looked for ("occ and background jobs lack …"), and can be opened to read
  what was checked.
- New: **the apps say when their version and the package's differ**, and which
  of the two to update.

## 0.6.18

- New: **the manager updates the database and Redis containers.** A finding
  on the database and performance pages names a newer image, with a button:
  preview, password, the image is loaded, and the container starts again with
  it. If it does not come up, the old image and file come back.
- **MariaDB goes at most to the series Nextcloud recommends** for the
  installed version (11.8 for Nextcloud 33 to 35, 12.3 for 36), only to
  long-term releases, and never down. A tag like `latest` that went further is
  replaced by the recommended series. A step to another series backs up the
  database first and needs `MARIADB_AUTO_UPGRADE`; it cannot be undone.
  Redis follows the tag in use.
- **"Update Nextcloud" can update both in the same run**, before Nextcloud.
- This works for the manager's own containers and for a Compose project of
  your own; the Compose file changes in the image line only. The versions come
  from Docker Hub, read without an account, at most twice a day.
- Fixed: when the database did not answer during a check (for example right
  after its container was recreated), its findings were missing without a
  word. The check now says so.

## 0.6.17

- New: **the database page explains the results of Nextcloud's own database
  checks.** A table names what Nextcloud reports and says what it means:
  harmless, a false alarm, an old count, or really slow.
- **"Slow query ratio" gets its reason and a button.** With
  `log_queries_not_using_indexes`, MariaDB counts every query without an index
  as slow, however fast it was. The manager now notices that also while the
  slow query log is off, says so, and can end it ("Put in" for a database you
  run yourself).
- After that setting was switched off, the old count stays until the database
  restarts. The manager compares several checks and tells an old count from
  queries that really are slow.
- Fixed: the recommended value "slow query log off" left that setting on, so
  the false alarm stayed.

## 0.6.16

- New: **the Android app scans the pairing code.** Choose "Scan QR code", point
  the camera at the code in the manager's window in DSM, and the phone is
  paired. Nothing has to be typed, and the code brings the addresses for home
  and for the internet along.
- The code is read on the phone itself; no picture is kept or sent, and no
  Google library is involved. Android asks for the camera only when you scan.
  Without it the pairing text or the short code can be entered as before.
- The camera stops as soon as the code is read, when you cancel, and when the
  app goes to the background.

## 0.6.15

- Fixed: **the button "Put in" was missing after an update of the manager.**
  The pages showed the findings of the old version until the next regular
  check, which can take a day. The manager now checks again by itself right
  after its own update.
- **If the manager cannot put a value in, the reason stands right at the
  finding**, no longer only under "How to". That includes the case that it
  finds no container at the address in `config.php`, where it used to say
  nothing. If the installation is not taken over yet, the page says that too.
- "Put in" now also works for a Redis that gets its `redis.conf` through the
  entrypoint, a shell command or a relative path, for Valkey, for a
  `redis.conf` that everyone may write, as DSM often has it, and for an
  address written as `unix://`.
- Fixed: **the short pairing code from the window in DSM did not work in the
  app** ("The request was not valid"), because it does not say where the NAS
  is. The app now asks for the address with it. A new button in DSM copies the
  whole pairing text; with that, nothing has to be typed.
- The app takes the address as copied from the browser, also with a path or
  without `https://`, and says what is wrong with one it cannot use.
- Copying also works where DSM is opened without encryption.

## 0.6.14

- Fixed: **an Android device could stop getting messages shortly after they
  were switched on**, without anyone noticing. Google's push service sometimes
  forgets a new sign-up, mostly when the app was removed and installed again
  just before. The app now looks once, two minutes after switching on, and at
  every start whether the sign-up still holds, and signs up again by itself if
  not.
- The test message also signs the device up again if needed, instead of only
  saying that it is not signed up any more.

## 0.6.13

- New: **messages on your Android device.** A paired phone or tablet tells you
  when the regular check finds a new problem or a regular backup fails, also
  while the app is closed. Switch it on in the app under "Devices and remote
  access"; a test message shows at once whether it works.
- **Nothing to set up and no account:** your NAS wakes the device through
  Google's push service with a key of its own and without saying why. The app
  then asks your NAS directly over the paired connection. Google sees that and
  when there is something new, never what it is. The app does not ask on a
  schedule, so it costs neither battery nor data.
- If the NAS cannot be reached from where you are, the device says that there
  is something new and fetches it later.
- The list of devices shows which ones get messages. Revoking a device ends
  them too.
- Devices without Google services cannot be woken. The messages on the DSM
  desktop stay as they are.
- Fixed: **the Android app never got a connection to the NAS**, in any version
  so far. It stopped at the check of the certificate.
- Fixed: the Android app called itself version 1.0.

## 0.6.12

- New: **"Put in" for a Redis or database you run yourself.** Where the
  manager only showed lines to copy, it can now put exactly these values into
  your container's settings: into the start command in your Compose file, or
  into the settings file the container reads. You see the change first, it
  needs your password, it can be undone, and everything else in the file stays
  as it is. The service then starts again; if it does not come up with the new
  values, the file goes back and it runs as before.
- If the manager cannot do that safely, it says why, for example because the
  Compose file has changes the container does not have yet, or a newer image
  would be started too. The lines to copy are still there.
- On the settings page, values for your own database can be applied the same
  way. "Apply the wanted state" on the expert page leaves your own services
  alone.
- New: **the pairing code contains the address from the internet.** Apps try
  the local network first and use that address when the NAS is not there, for
  pairing and for every later connection. The address comes from DSM
  (external access or DDNS) and can be changed on the devices page. Apps that
  are paired already learn it at their next start in the local network.
- Apps also learn when DSM's certificate was renewed, so they need not be
  paired again for that.
- Fixed: an update of the package could end the root helper in the middle of
  a change. It now finishes first.

## 0.6.11

- New: **signing in with a DSM account now pairs the app**, so it stays
  connected without your password and appears under "Devices", marked as this
  device. You can switch this off when you sign in, and pair later on the
  devices page. "Disconnect" also removes the pairing on the NAS. The key
  stays in the password store of the computer or phone, as with the pairing
  code.
- Fixed: **the apps were English although DSM and the system are German.** An
  app that names no language was told "English" by the NAS. The apps now
  follow the language of the computer or phone, then DSM's.
- New: **the expert page has about 85 fields instead of 9**, in groups and
  with a search: PHP, processes, caches, database, Redis, general settings of
  Nextcloud, sessions, sharing and retention, previews, logs, web server and
  background jobs. Values Nextcloud decides itself show what is in effect
  now, and the manager leaves them alone until you choose one.
- Fixed: a value changed on the expert page had no effect if the adopted
  installation did not set it before. Parts the manager leaves as found now
  say so on the expert page and can be handed over there.
- Fixed: **"Logs" did nothing when clicked** if two messages in the logs looked
  the same in their shortened form. Lists elsewhere had the same weakness.
  If a page ever fails to show again, it says so instead of staying silent.
- Fixed: pairing with a code never finished in the desktop app on Linux.

## 0.6.10

- Fixed: **the desktop app on Linux did not notice a dark desktop.** Its web
  view only recognises a theme whose name ends in "-dark"; Linux Mint's
  "Mint-Y-Dark-Aqua", for example, counted as light. The app now asks the
  desktop itself for its light or dark setting, and goes by the theme where
  the desktop has no such setting.
- New: with "Automatic" the app **follows when the system switches between
  light and dark** while it is open; so does the window in DSM.
- Fixed: the page for connecting to a NAS was always light, on every system.
  It now uses the same setting as the rest.

## 0.6.9

- New: **after an update of DSM, the PHP package or Nextcloud the next
  regular check is a thorough one**, for each installation on its own. Small
  updates count too, and so does an update of Nextcloud made outside the
  manager. If DSM or PHP changed, the check comes soon after the restart
  (from ten minutes on, once database and Redis answer) instead of hours
  later. A restart without a change starts nothing.
- New: **a message on the DSM desktop when the regular check finds a new
  problem**, once per problem, several together in one. It names the
  installation and the number only. What you chose or decided to keep is not
  reported, nor what was there before this version.
- The check only reads: nothing is changed or fixed by itself, and it needs no
  additional rights in DSM. With "Never" nothing runs.
- Fixed: a check that failed right after a DSM update was not made up for.
- Fixed: one interrupted job kept the regular check from ever running again.

## 0.6.8

- Fixed: **a change of `open_basedir` alone removed all PHP values of the
  Web Station profile** (memory limit, upload size, Redis sessions and so
  on). This affected versions 0.4.5 to 0.6.7 when only the improvement
  "Folders PHP may open (open_basedir)" was applied. "Undo" always brought
  the values back. The manager now never replaces an existing profile, it
  only changes it.
- New: **a check finds a PHP profile that lost its values**, and the fix
  writes the ones your target remembers.
- New: **a check finds a PHP profile without `redis`** although Nextcloud
  uses Redis: every page then ends in "Internal Server Error". It happens
  when the profile is saved in Web Station while its list has no `redis`.
  The fix switches `redis` on in the profile and adds it to the list; all
  other values stay.

## 0.6.7

- New: **offer the extension `redis` in Web Station again.** After an update
  of the PHP package Web Station no longer lists `redis`, and saving the PHP
  profile there would drop it. The finding has a button now: it adds the one
  entry to the package's list, with preview, backup and undo. Web Station
  shows `redis` at once, keeps it when saving, and nothing restarts. The next
  PHP update may remove it again; a check tells you.

## 0.6.6

- New: **nobody is left alone with a finding.** Each one has a button that
  really changes something, or a guide "How to do it" with the steps and
  lines to copy: for a Redis or database you run yourself, for messages of
  Nextcloud, for logs and updates. Improvements for your own database have it
  too.
- New: a default quota Nextcloud misreads (such as `200,3 MB`) can be
  corrected; you enter what you meant.
- Fixed: **a wrong value found when adopting blocked every other change**,
  among them such a quota. Only problems you enter newly are refused now.
- Fixed: some buttons led to an empty preview, for example for HTTPS, the
  local cache or a missing DSM task on an adopted installation. They work
  now.
- New: **the preview for PHP's command line names what it replaces.** If a
  file of your own in `cli/conf.d` (such as `user_settings.ini`) already sets
  a value, the preview shows old and new value and the file the old one comes
  from, for example `memory_limit: 20G (from user_settings.ini) → 2G`. Before,
  it compared with the manager's own file only and was silent about that.
- What your files set already is not written again: extensions, a time zone
  with the same rules, and more APCu memory than needed. Your files are only
  read, never changed. If a file PHP reads later sets a value otherwise, the
  preview says so.
- Changing one value, such as the memory for occ, writes just this value and
  leaves the rest of PHP's command line as found.
- New check: **occ and background jobs may take more memory than the NAS
  has** (`memory_limit` of the command line), with the file that says so.
- If a file of your own goes away, a check finds what is missing, and the
  manager can set it. Move packages bring along what your files added.
- Fixed: if the ini file that loaded APCu or Redis for occ is gone, the check
  itself failed and said nothing useful. It now finds the missing extensions,
  and the manager can set them.
- Such a memory limit above the NAS's memory stays a warning after adopting,
  until you decide to keep it. Warnings in a preview now also show when there
  is nothing to change.

## 0.6.5

- Fixed: **improvements no longer recommend what is there already.** Kernel
  values, the DSM task, PHP for occ and the web server were compared with the
  manager's own block only, so lines of your own did not count. The manager
  now looks at what is really in effect, whoever wrote it. A card appears
  only when something is missing, and names each value: now and recommended.
- A change of kernel values writes only what is missing. Lines of your own in
  `/etc/sysctl.conf` stay and are not repeated.
- "More PHP values" and "More Nextcloud values" name each value too, and leave
  out what is Nextcloud's default anyway. The preview contains exactly what
  the card names; before, some Nextcloud values were silently left out.
- Fixed: how long activities are kept was stored where Nextcloud never reads
  it. It is set as a system value now.
- The card "Settings of database and Redis" is gone. Changing a single value
  of the database, of Redis, of the background jobs or the memory for occ now
  works on its own for parts the manager had left as found.

## 0.6.4

- Fixed: **a live installation could be overwritten.** After the final state
  had gone online, importing any package for the same folder again, such as
  an old trial, would have replaced its program and database. The manager
  and its root helper now both refuse that.
- Fixed: a trial was reachable for a moment before maintenance mode was
  switched on. It is in maintenance mode from the start now.
- New: **an import that stopped halfway can be discarded** (page "Move to a
  new NAS"). It also no longer blocks a new try when a search has found its
  half program folder.
- New: after an import the manager lists what in Nextcloud's database still
  names **folders of the old NAS**: external storages of the type "Local"
  whose folder is not here, and settings of apps. It shows them and changes
  nothing.
- If your own database containers are not running, the import now says so
  instead of only naming an internal code.
- The overview shows **Improvements** at the very bottom, so the state,
  notes and the areas stay in view above the long list.

## 0.6.3

- New: **a message on the DSM desktop for every administrator** when a move
  package was made, when a regular configuration backup was made, and when
  one failed. DSM lets only packages signed by Synology send such messages
  by mail, so they appear in DSM only.
- The message about a package comes from the root helper itself, so the
  manager's other part cannot leave it out.
- A failing backup is reported once, not at every new try.

## 0.6.2

- New: **discard a trial** (page "Move to a new NAS" of the trial). Removes
  what the trial import made: the Web Station service and its address, the
  PHP profile, the program folder, the manager's containers of this import
  and the content of the database. The data folder is never touched. An
  installation that is live or not in maintenance mode is refused.
- Fixed: with database and Redis in a Compose project of your own, importing
  a second time (the final state after a trial) asked for a root password
  the manager does not have, and stopped. The installation's own account
  now empties its database.
- Fixed: an import step was given up after ten minutes, too short for a big
  database. It now has as long as making the package.

## 0.6.1

- New: **regular configuration backup** (page "Move to a new NAS"). Every
  few days, at an hour you choose, the manager makes a move package of the
  installation: everything but the data folder. Surplus backups are
  removed, only those this plan made and only after a new one is there.
- The backups are encrypted for a public key. The manager makes the key
  pair, shows the secret key once and keeps only the public one, so it can
  make backups but not open them. The keys are post-quantum age keys.
- Checking and importing a package take the secret key in place of the
  passphrase.
- A failed backup is shown on the page and tried again after six hours; a
  NAS that was switched off makes it up.

## 0.6.0

- New: **container installations move too**, if the manager set them up.
  The package holds the Compose project, the program folder, the database
  and the address of the reverse proxy. On the new NAS the import starts
  the database first and Nextcloud last, so the image never installs a new
  Nextcloud or updates against an empty database.
- The import compares the Nextcloud in the image with the installation
  before it sets the program up: an older image is refused, a newer one
  updates Nextcloud at its first start.
- Compose projects the manager did not write are not packed: their file
  would run as root on the new NAS.
- Fixed: with another name for the project folder on the new NAS, the
  Compose project kept its old name. The manager's next change would have
  started a second project on the same database folder. Project and
  containers now follow the folder's name.

## 0.5.8

- New: **installations whose database runs in Synology's MariaDB 10 package
  move too.** The import makes the database and its user there. For that it
  asks once for the password of MariaDB's root, which is not stored; leave
  it empty if you made both yourself. Accounts and databases of other
  programs are never changed.
- The manager's settings for MariaDB 10 are taken over if there are none
  yet; restart MariaDB 10 in the Package Center afterwards.
- If MariaDB 10 on the new NAS refuses the installation's database password
  (the package asks for special characters), the import says so.

## 0.5.7

- New: **installations with nginx move too** (page "Move to a new NAS").
  The import makes an nginx service and writes the manager's rules for
  Nextcloud before the address goes online. Rules of your own are not in
  the package; the check says so, and you add them again afterwards.
- New: **Redis from the SynoCommunity package.** The check tells whether
  the package is installed on the new NAS; the import takes over socket,
  password and memory limit and restarts the package. Settings the manager
  already keeps there for another installation stay as they are.
- The manager's Apache block is only taken over by installations that use
  Apache.
- Fixed: after a trial import, checking a newer package reported the
  trial's own folder as taken, and the page then offered no import. So the
  final state could not be set up from the page after a trial.

## 0.5.6

- New: **other folders on the new NAS** (page "Move to a new NAS", "Other
  folders on this NAS" after checking a package). If the program, data or
  project folder has another place on the new NAS, enter it and check
  again: the import moves the folders in the target, config.php, the
  manager's files, the PHP profile and the blocks, and renames the data
  folder's storage in Nextcloud's database, so files, shares and versions
  stay where they were.
- A PHP profile whose name is taken on the new NAS is made under the name
  with `-moved` appended; the target follows it.
- Fixed: the import made the service's PHP profile again from the target
  and so replaced the profile it had just taken over; the service now gets
  exactly the imported profile.
- Fixed: an import stopped after the service but before the portal left
  the portal out when it ran again.

## 0.5.5

- New: moving an installation whose **database and Redis run in a Compose
  project of your own** (not one the manager made), as on many hand-made
  setups. The check names that project; bring it to the new NAS without its
  database folder and start it with an empty database. The import then
  fills the database through the socket config.php names and starts no
  compose file itself, so nothing from a package runs as root.

## 0.5.4

- New: **the final state and the switch**. On the old NAS, "Final state
  for the switch" switches maintenance mode on and the installation's
  background job tasks off before the package is made (both come back if
  it fails). The installation then counts as moved: the manager changes
  nothing on it and shows when it moved.
- On the new NAS the final state is set up like a trial, but the data
  folder must match the package exactly (counts per folder and sample
  checksums); then it goes online with its background job task. Point the
  address at the new NAS afterwards.
- The way back: "Bring it back here" on the old NAS switches maintenance
  mode off and the background jobs on again, with a warning that the new
  NAS's changes are not there.
- Making the final state on the old NAS works through the pairing from the
  new NAS too.

## 0.5.3

- New: **trial import on the new NAS** (page "Move to a new NAS", after
  checking a package). The manager sets the installation up from the
  package with the same folders, address and secrets: the manager's
  secrets, project files and database and Redis containers, the PHP
  profile as Web Station had it, PHP's command line settings and the
  manager's blocks, the program folder with every app and link,
  config.php, the database, Web Station's service and portal, hardened
  permissions. It is adopted with the package's target.
- A trial stays in maintenance mode and gets no background job task, so
  the old NAS keeps serving. The data folder must already be on the new
  NAS; differences to the package are reported.
- Nothing that exists on the new NAS is written over. An import may run
  again over an earlier one, for a newer package: only the webroot, PHP
  profile and database that an import made are replaced.

## 0.5.2

- New: **fetch a move package from the old NAS** (page "Move to a new NAS",
  "Fetch from the old NAS"). The new NAS pairs with the old one with a
  pairing code from the old NAS's window (Devices and remote access, "For
  another NAS (move)"), like an app: the old NAS's certificate is pinned
  and the new NAS gets a key of its own.
- Through the pairing the new NAS lists the old NAS's installations and
  packages, makes a new package there (the old NAS asks for its own
  password, which is passed through and not stored) and copies a package
  in pieces into a folder of its own; a stopped copy goes on where it
  stopped. Fetched packages are listed and can be checked right away.
- The pairing of a move lasts seven days at most and ends on both sides
  when the old NAS is forgotten on the new one; a device may always revoke
  its own pairing.

- Fixed: a stopped job that copies or makes a move package went on
  without the password confirmation; it needs it now, like every other
  change.

## 0.5.1

- New: **check a move package on the new NAS** (page "Move to a new NAS").
  With the package folder copied to the new NAS and its passphrase, the
  manager opens every part, compares size and checksum with the manifest,
  reads the program archive by the rules the import will apply and shows
  what the package holds (versions, address, folders, web server, apps,
  sizes, the names of the secrets, never their values).
- The check compares the package with the new NAS: PHP version, Web
  Station, Apache, Container Manager, volumes and room, a folder or address
  already in use, architecture, and what to bring along yourself (the data
  folder and the certificate). Nothing is set up or changed yet.
- A wrong passphrase, a missing or damaged part and a changed manifest each
  get a message of their own.
- The API gives the files of a package in pieces of up to 4 MiB, the
  ground for fetching a package from the old NAS directly in the next
  version.

## 0.5.0

- New: **move package** for the move to a new NAS (page "Move to a new
  NAS"). It holds everything a Web Station installation needs to run on
  another Synology NAS exactly as before, except the data folder:
  config.php with all its secrets, the stored target, Web Station service,
  portal and PHP profile as Web Station has them, the manager's containers,
  settings and background job task, the program folder with every app, a
  consistent database dump and counts and checksums of the data folder.
- Every part with secrets is encrypted with age (scrypt) while it is
  written; the dump never lies on a disk in clear. The passphrase is made
  by the manager (240 bits) or chosen by the user (at least 20
  characters) and is stored nowhere. The installation keeps running and
  nothing on it changes.
- Packages are listed with size, version and completeness and can be
  deleted. Making and deleting need the password confirmation.
- Setting a package up on the new NAS follows in the next versions; until
  then a package is an encrypted backup of the complete configuration, and
  every part opens with `age -d`.

## 0.4.5

- Fixed: a single improvement ("Fix" on a finding, "Show and apply") planned
  the whole area against the stored target. A target from before 0.4.0
  still held template values the installation never had (such as APCu 128M
  or `max_input_time` 3600), and they went along unnoticed. A single
  improvement now changes only its own values; the rest stays as it is on
  the NAS, and the helper keeps it too.
- Fixed: a PHP value the Web Station profile does not set (such as the
  time zone the PHP package brings) was written into the profile since
  0.4.3. It now stays unset when PHP's default already equals the target;
  the next check corrects older targets on its own, without a change on
  the NAS. An empty profile description stays empty.
- Fixed: since 0.4.3 a PHP change sent the user's own profile values to the
  helper too; one the helper's allowlist does not know (such as
  `auto_prepend_file`) refused every PHP change. Only the manager's own
  values go to the helper now; it takes everything else from Web Station.
- The settings page shows how many values are not applied and can set the
  target to the current state, for one value or for all; APCu memory and
  `max_input_time` have fields of their own (-1 = no limit).

## 0.4.4

- The `open_basedir` recommendation is shorter: a folder below another one
  in the list is left out (PHP allows everything below an entry), and only
  real network interfaces are listed (a card, or a virtual one that is up);
  Open vSwitch's internal `ovs-system` and `syno_ovs_bonds` are no longer
  added.
- An `open_basedir` that allows every folder the installation needs and has
  nothing glued together is "only if needed", no longer "change advised".
- Improvements show the current and the recommended value on lines of their
  own; for a list such as `open_basedir` only what is added and removed.
  `open_basedir` can be adjusted before the preview too.

## 0.4.3

- Fixed: a change of PHP settings replaced the whole Web Station profile.
  PHP values the manager does not set (such as `max_file_uploads`), extra
  extensions and the profile's description were lost, and its switches were
  set to fixed values, without the preview showing it. The manager now
  changes only its own values; the helper lays them onto the profile as Web
  Station has it at that moment. The preview shows the description and
  switches too.
- Fixed: a Redis session line in another spelling still counted as
  different on a real NAS, because the observed password is masked; a
  masked password now stands for the one the manager names.
- A PHP profile that other websites use too is named in the preview, with
  the offer to give the installation a profile of its own first: a copy for
  it alone, no value changes, an nginx configuration of the manager follows
  to the new pool.
- An improvement can be adjusted before the preview: the recommended value
  is filled in and can be changed when it does not fit the environment; the
  same checks as on the settings page apply.

## 0.4.2

- Updates are no longer cut off after one hour: Nextcloud's updater,
  `occ upgrade` and other long `occ` commands and the database dump before
  an update may run up to 24 hours, as a safety net only. Before, the
  manager gave up after an hour while the dump went on, and an upgrade of
  a large installation could be stopped halfway.
- Memory is checked against the NAS: a `memory_limit` above the NAS's
  memory (or unlimited) is a warning and an advised improvement, because a
  single faulty request could take the whole NAS down; uploads are not
  affected by it. OPcache, APCu, the PHP workers, the database buffer and
  Redis together are compared with the memory (a note from 75 %, a warning
  from 90 %). Larger values that fit stay "nothing to do".

## 0.4.1

- Fixed: the recommendation named the database socket in the manager's own
  folder layout (`…/sockets/mysqld/mysqld.sock`) instead of the one in
  `dbhost`, for the PHP database socket and for `open_basedir`. Targets
  saved before learn the socket at the next check.
- Fixed: a Redis `session.save_path` written in another order or with
  `weight=1` counted as different and would have been rewritten by the
  next change of PHP settings. It is now compared by meaning and stays as
  written; the helper accepts `weight`.

## 0.4.0

- Adopting an installation changes nothing: values the settings page does
  not show (OPcache, session locking, the database socket), `open_basedir`,
  Nextcloud values that are not set (like how long activities are kept) and
  the parts the manager did not set up (PHP's command line, the web server
  block, kernel values, your DSM task, database and Redis settings) stay as
  found. A test plans every area after adopting and expects no change; on
  the test system this holds for every installation.
- Improvements instead of "fix all": the overview lists where the
  installation differs from the recommendation, by importance. Each is
  applied alone with a preview of exactly that change, or kept; a kept one
  is offered again only when the recommendation changes. Fixing a check
  about a setting works the same way. "Adopt with recommended values" and
  "fix all" are gone.
- A guide when no installation is found: search again, name the folder of
  the installation, or set up a new Nextcloud.
- Installations adopted before 0.4.0 are protected at the next check: what
  the manager would write differently is kept as found.
- Fixed: the PHP database socket and `open_basedir` used the manager's own
  folder layout instead of the socket in `dbhost`; the command line file
  loaded extensions a second time; HSTS was set again on a portal that has
  it; a critical check was turned into a note when the user's target caused
  it; a Redis container in a project other than the database's was taken
  for one in the database's project.

## 0.3.0

- Found installations: "Go through the differences" shows every setting that
  differs from the recommendation, grouped as "change advised" (stability,
  data safety), "can be worth it" (speed, room) and "only if wanted". "Keep"
  is the default; only advised changes start out selected, and a value
  larger than recommended is called no reason to change. "Adopt as it is"
  stays. The same review is on the settings page.
- Settings page: a database part for MariaDB (buffer pool, connections,
  largest packet, temporary tables, transaction isolation, binary log and
  its days, slow query log) with now, target and recommendation. The
  manager applies it to its own container and to Synology's MariaDB 10
  package. A database of your own is never changed: its target is compared
  and the page gives the lines for your own configuration.
- Redis: "noeviction" is the default instead of "volatile-lru", because
  Nextcloud gives file locks and sessions an expiry time and an evicting
  policy may drop a lock. Redis gets more memory by default (128 MB to
  2 GB by RAM and template), the overview warns at 80 % and calls 95 %
  critical, and an evicting policy is reported while locks or sessions are
  in Redis. Targets saved before keep their policy and show "recommendation
  changed".

## 0.2.2

- Fixed: the diagnostic report stopped with "truncated-name" when a
  description of a reverse proxy rule or certificate held a shortened name
  (for example a domain without its ending, or a brand cut short). The
  anonymizer now replaces such forms too, and a stopped check names the
  field (never the value).

## 0.2.1

- The desktop and Android apps and the Rust client use aws-lc-rs instead of
  the deprecated ring provider for TLS. Servers that know it get a
  post-quantum key exchange (X25519MLKEM768); DSM keeps using X25519. The
  DSM package is not affected.
- Fixed: after the first sign-in the window stayed at "Loading" until the
  search and the check of every installation were done. The page now shows
  at once, with the progress of the search; installations appear as soon as
  they are found. If the NAS does not answer within 30 seconds, the page
  says so and offers another try.
- Fixed: "Search again" showed neither progress nor errors when no
  installation was known, and did not reload the list.
- Fixed: the helper's time limits did not end a program whose children kept
  running, so a search or check could hang.
- Fixed: a Redis container from a Compose project of your own was shown as
  a foreign one, or taken for a container of the manager. The manager now
  compares the address in `config.php` with the containers, shows which
  installation uses which Redis, treats yours as "Your own Redis", never
  changes it, and takes over its password from `config.php`. Targets saved
  with 0.2.0 are corrected at the next check.
- The settings page checks whether SynoCommunity is one of Package Center's
  package sources and offers to add it (with password confirmation). Nothing
  is installed by that.

## 0.2.0

- New settings page for every installation, adopted ones included: PHP
  limits, time zone, phone region, maintenance window, log, folders, trusted
  domains, the address for links and background jobs (DSM task, webcron or
  AJAX). The database type is shown; moving to another type is planned.
- The settings page is the installation's target state: for every setting
  it shows the current value, the target and the recommendation, with
  "use the recommendation" per setting and per group. Saving changes
  nothing; the overview shows settings not applied yet and applies them.
  Checks compare with the target: a choice of your own that is applied is
  a note ("set by you"), not a warning; a changed recommendation is shown
  without changing your target.
- Time zones: DSM's zone group with its IANA zones; zones with the same
  rules count as the same (Europe/Berlin and Europe/Amsterdam); PHP must
  use DSM's zone because Web Station enforces it; containers get the zone
  as `TZ`, MariaDB follows with `SYSTEM`; the time zone of Nextcloud's log
  is its own setting. DSM's own zone is never changed.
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

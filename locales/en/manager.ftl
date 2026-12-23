# Manager for Nextcloud. English is the base and fallback locale.

-app = Manager for Nextcloud
-nc = Nextcloud
-quickconnect = QuickConnect
-dsm = DSM

app-name = { -app }
app-tagline = Set up, run and look after { -nc } on your Synology NAS.
unofficial = Independent project. Not affiliated with Synology Inc. or Nextcloud GmbH.

## Navigation

nav-label = Sections
nav-overview = Overview
nav-performance = Performance
nav-database = Database
nav-security = Security
nav-logs = Logs
nav-after-update = After DSM updates
nav-expert = Expert
nav-install = New installation
nav-update = Update { -nc }
nav-backups = Changes and undo
nav-move = Move to a new NAS
nav-diagnostics = Diagnostic report
nav-devices = Devices and remote access
nav-activity = Activity
nav-settings = Manager settings
nav-instance = Installation
nav-tools = Tools
nav-manager = Manager

## Common words

action-check = Check now
action-check-deep = Thorough check
action-fix = Fix
action-details = Details
action-hide = Hide
action-apply = Apply changes
action-cancel = Cancel
action-close = Close
action-back = Back
action-next = Next
action-start = Start
action-retry = Try again
action-resume = Continue
action-undo = Undo these changes
action-apply-profile = Apply the wanted state
action-save = Save
action-adopt = Adopt (changes nothing)
welcome-title = Let's get started
welcome-text = The manager found no Nextcloud on this NAS yet. Do you already have one, or should the manager set one up?
welcome-existing = I already have Nextcloud
welcome-existing-text = The manager looks for it and adopts it as it is: nothing changes. Improvements are offered one by one afterwards.
welcome-where-web = in the web share, for example /volume1/web/nextcloud
welcome-where-docker = in Container Manager (the official image or All-in-One)
welcome-where-other = in another folder: name it below
welcome-folder = Folder of the installation
welcome-folder-hint = The folder with occ and config/config.php, or a folder above it.
welcome-folder-search = Look there
welcome-nothing-found = No Nextcloud found in the usual places. Name its folder, or set up a new one.
welcome-nothing-in-folder = No Nextcloud in this folder or the folders right below it. Look for the folder with occ and config/config.php.
welcome-new = Set up a new Nextcloud
welcome-new-text = The assistant asks a few questions, shows what it will do and installs Nextcloud with Web Station or in Container Manager.
improve-heading = Improvements
improve-text = Where the installation differs from the manager's recommendation. Each one is applied on its own, with a preview of exactly that change, or kept as it is.
improve-none = No improvements open: the installation has the recommended settings or you kept them on purpose.
improve-apply = Show and apply
improve-adjust-text = The recommended value is filled in. If it does not fit your environment, change it; the same checks as on the settings page apply, and the preview shows exactly the change.
improve-new-value = New value
improve-preview = Show preview
value-added = Added
value-removed = Removed
value-order-only = Only the order changes.
improve-title = Improvement
improve-open = Show improvements
improve-kept = { $count ->
    [one] One setting is kept as you decided.
   *[other] { $count } settings are kept as you decided.
}
value-as-found = as found
value-not-set = not set
value-source = from { $file }
difference-extension = Missing extensions
difference-cron-task = DSM task
difference-cron-command = PHP version of the task
difference-cron-mail = E-mail on errors
difference-web-favicon = Redirects for the website icon
difference-web-protected = Private folders of { -nc } closed
value-managed = as the manager recommends
label-output-buffering = Output buffering
label-open-basedir = Folders PHP may open (open_basedir)
label-kept-php-ini = More PHP values
label-kept-nextcloud = More Nextcloud values
label-leave-php-cli = PHP for occ and background jobs
label-leave-web-conf = Web server settings of the manager
label-leave-sysctl = Kernel values for Redis and many connections
label-leave-cron = DSM task for background jobs
label-hsts = HSTS on the portal
improve-why-kept-open-basedir = The folders PHP may open. A missing colon or folder makes features fail; the manager composes the list from the installation's folders.
improve-why-kept-php-ini = PHP values that the manager would set otherwise (for example OPcache or session locking). Your values work; the manager's are tuned for { -nc }.
improve-why-kept-nextcloud-unset = Values { -nc } does not have set yet, like the maintenance window or how long activities are kept. The preview shows every one before it is set.
improve-why-kept-leave-php-cli = The manager writes its own file for occ and background jobs with APCu, Redis and enough memory. Extensions another file loads already are not loaded twice.
improve-why-kept-leave-web-conf = A block for Apache or nginx with worker limits and timeouts. It applies to every website of the NAS, not only to { -nc }.
improve-why-kept-leave-sysctl = Kernel values that help Redis and many connections. They apply to the whole NAS. Lines of your own that already fit stay and are not written twice.
improve-why-kept-leave-cron = The manager runs background jobs with its own DSM task and the right PHP. Your task keeps working if you keep it.
error-path-invalid = The folder must be on a volume, for example /volume1/web/nextcloud.
audit-keep = Kept a setting as it is
review-advised = Change advised
review-useful = Can be worth it
review-optional = Only if wanted
review-why-advised = Affects stability or data safety: the recommendation avoids a known problem.
review-why-useful = Affects speed or room. Worth a change if the installation feels slow or runs into limits.
review-why-optional = A matter of taste or convenience. Keep it if it suits you.
review-higher = Your value is larger than the recommendation: nothing to do as long as the NAS has the memory.
review-keep = Keep
action-download = Download
action-delete = Delete
action-revoke = Revoke
action-copy = Copy
action-confirm = Confirm
action-refresh = Refresh
action-setup-helper = Allow management
action-setup-helper-unsigned = Allow this program anyway
action-discover = Search again
loading = Loading …
working = Working …
none = None
yes = Yes
no = No
unknown = Unknown
on = On
off = Off
just-now = just now
minutes-ago = { $count ->
    [one] one minute ago
   *[other] { $count } minutes ago
}
hours-ago = { $count ->
    [one] one hour ago
   *[other] { $count } hours ago
}
days-ago = { $count ->
    [one] one day ago
   *[other] { $count } days ago
}
current-value = Now
wanted-value = Recommended
group-performance = Performance
group-database = Database
group-security = Security
group-logs = Logs
group-after_update = After DSM updates
group-expert = Expert

## Figures

stat-opcache = PHP code cache (OPcache)
stat-hit-rate = Cache hits
stat-interned = PHP strings
stat-apcu = Memory cache (APCu)
stat-redis = Redis memory
db-table = Table
db-size = Size

## Health

health-good = All good
health-attention = Needs attention
health-problem = Problem
health-unknown = Not checked yet
severity-critical = Problem
severity-warning = Warning
severity-info = Note
severity-ok = Fine
counts = { $critical ->
    [one] 1 problem
   *[other] { $critical } problems
} · { $warning ->
    [one] 1 warning
   *[other] { $warning } warnings
} · { $info ->
    [one] 1 note
   *[other] { $info } notes
}
checked-at = Checked { $when }
never-checked = Never checked

## Overview

overview-title = Your { -nc }
overview-searching = Looking for installations on your NAS. They appear here as soon as they are found.
overview-install = Set up { -nc }
overview-not-adopted = Found, not taken over yet
overview-not-adopted-text = Adopting makes the current settings the target and changes nothing on the NAS. Afterwards the overview lists improvements, and you decide one by one.
overview-aio = { -nc } All-in-One manages itself. The manager only shows its state here.
overview-version = { -nc } { $version }
overview-maintenance = Maintenance mode is on
overview-kind-native = Web Station
overview-kind-docker = Container Manager
overview-kind-aio = All-in-One
overview-ok-list = What is fine
overview-ok-count = { $count ->
    [one] One check passed
   *[other] { $count } checks passed
}
overview-drift = Drift after the last DSM or PHP update
overview-drift-none = Nothing drifted since the last check.

## Helper

helper-title = Allow the manager to make changes
helper-text = Changes to Web Station, PHP, the web server, permissions and the kernel need administrator rights. A DSM task runs a small helper as root for them. It accepts only a fixed list of tasks and is checked before every start. { -dsm } asks for your password once to create it.
helper-ready = The helper is ready.
helper-missing = The helper is not set up yet. Until then, the manager can only show what it read before.
helper-needs-approval = The package was updated. Please confirm the new helper once.
helper-not-running = The helper is set up but does not answer. Restarting the NAS or confirming it again helps.
helper-created = The helper is set up.
helper-unsigned = This helper program carries no release signature: it is a development build or a changed file. If you allow it, exactly this program runs as root. Only continue if you built or installed it yourself. Fingerprint (SHA-256): { $hash }
helper-password = Your { -dsm } password
helper-otp = 2-step verification code (if you use it)
helper-only-dsm = Set up the helper in the { -dsm } window of the package or with an app signed in with your { -dsm } account.

## Step-up

stepup-title = Confirm with your password
stepup-text = This change is important. Please confirm it with your { -dsm } password.
stepup-password = Password
stepup-otp = 2-step verification code
stepup-otp-hint = Only needed if your account uses 2-step verification.
stepup-ok = Confirmed for five minutes.

## Findings

group-not-adopted = Buttons for changes appear once you take over this installation on the overview.
findings-empty = Nothing to do here.
findings-fixable = Can be fixed automatically
findings-manual = Needs a decision from you
finding-why = Why this matters
fix-preview-title = What will change
fix-preview-text = Nothing has changed yet. A backup of every file is made first; you can undo the changes afterwards.
fix-preview-empty = Everything already matches. Nothing to change.
fix-preview-maintenance = { -nc } goes into maintenance mode for a moment while the changes are made.
fix-done = Done. The changes are saved in “Changes and undo”.
fix-failed = The change did not work. Nothing was left half done: maintenance mode is off again. Details are below.

## Jobs

job-title-discover = Searching for { -nc }
job-title-check = Checking
job-title-apply = Making the changes
job-title-restore = Restoring
job-title-move-export = Making the move package
job-title-update = Updating { -nc }
job-title-install = Setting up { -nc }
job-title-diagnostics = Making the diagnostic report
job-title-drift = Checking for drift
job-state-queued = Waiting
job-state-running = Running
job-state-paused = Paused
job-state-done = Done
job-state-failed = Failed
job-state-cancelled = Cancelled
job-paused-text = The job stopped at the marked step. You can continue it from there.
job-log = Show details

## Install wizard

install-title = Set up { -nc }
install-step-way = How
install-step-address = Address
install-step-storage = Storage
install-step-template = Settings
install-step-account = Account
install-step-summary = Summary
install-way-native = With Web Station (recommended)
install-way-native-text = { -nc } runs in { -dsm }'s Web Station with PHP-FPM; database and cache run in Container Manager and talk through local sockets only. Fast and easy to back up.
install-way-docker = In Container Manager
install-way-docker-text = Everything runs in containers with the official image. Good if you know Docker; updates replace the image.
install-web-server = Web server
install-web-apache = Apache (recommended, reads Nextcloud's .htaccess)
install-web-nginx = nginx (the manager writes the security rules)
install-hostname = Address of your { -nc }
install-hostname-hint = For example cloud.example.com. It needs a DNS entry pointing to your NAS and a certificate in { -dsm }.
install-webroot = Program folder
install-data = Data folder
install-data-hint = Outside the program folder. A new folder directly on a volume becomes a shared folder, so Hyper Backup sees it.
install-project = Folder for database and cache
install-backups = Folder for backups
install-template = Starting point
install-template-hint = Every value can be changed later.
install-admin = Administrator account of { -nc }
install-admin-user = User name
install-admin-password = Password
install-admin-password-hint = At least 10 characters. It is used once and not stored.
install-admin-email = Mail address (for the mail test)
install-summary-text = The manager now creates the folders, the database and cache containers, the PHP profile and the web service, downloads { -nc } and checks its checksum, installs it and applies all recommended settings.
install-start = Set up now

## Templates

template-recommended = Recommended
template-recommended-why = Proven values for a NAS with 8 GB of memory or more.
template-lean = Lean
template-lean-why = For little memory, for example ARM models with 1 or 2 GB.
template-many-users = Many users
template-many-users-why = More PHP workers, database connections and cache for many users and devices at once.
template-custom = Custom
template-custom-why = Your own values.

## Update

update-title = Update { -nc }
update-current = Installed version
update-next = Next major version
update-none = No newer major version is known. Minor updates are installed the same way.
update-text = The manager switches on maintenance mode, backs up the database, gives the updater the rights it needs, runs the update one version at a time, repairs the database, tightens the rights again, removes @eaDir folders, checks the files and switches maintenance mode off.
update-backup = Back up the database first
update-start = Update now
update-blocker-php = The PHP version does not fit the next { -nc } version. Install a newer PHP package and choose it in the expert settings first.
update-blocker-database = The database is too old for the next { -nc } version.
update-blocker-docker = Container installations are updated by changing the image version in the expert settings.

## Backups

backups-title = Changes and undo
backups-text = Before every change the manager saves the files and settings it changes. You can go back to that state.
backups-empty = No changes made yet.
backups-items = { $count ->
    [one] one item
   *[other] { $count } items
}
backups-restore-confirm = Go back to the state before this change? Changes made later to the same files are lost.

## Move

move-title = Move to a new NAS
move-text = A move package holds everything this { -nc } needs to run on another Synology NAS exactly as before, except its data folder. The installation keeps running while the package is made; nothing on it changes. Setting the package up on the new NAS comes with a later version; until then the package is also an encrypted backup of the complete configuration.
move-contains-title = What the package holds
move-contains-config = config.php with all its secrets (instance id, password salt, secret, database and Redis passwords), the wanted state of the manager and its stored passwords
move-contains-web = The Web Station service, portal and PHP profile as Web Station has them, the manager's PHP, web server and kernel settings, its database and Redis containers and the background job task
move-contains-program = The program folder with every app and theme, so the new NAS gets exactly the same versions
move-contains-database = A consistent dump of the database
move-contains-inventory = Counts and checksums of the data folder, to check it on the new NAS
move-not-data = The data folder is not in the package: move it with Snapshot Replication, rsync or Hyper Backup. Redis's cache and browser sessions are not moved either.
move-native-only = Move packages are made for installations in Web Station and for container installations the manager set up. Nextcloud All-in-One has its own backup for a move.
move-create-title = Make a move package
move-target = Folder for the package
move-target-hint = A shared folder on a volume, outside the program and data folders. The package gets a folder of its own in it, readable for administrators.
move-own-passphrase = Use a passphrase of my own
move-passphrase = Passphrase
move-passphrase-repeat = Passphrase again
move-passphrase-rule = At least { $min } characters, no spaces at the start or end, both entries the same.
move-passphrase-make = Make a passphrase
move-passphrase-copy = Copy
move-passphrase-copied = Copied
move-passphrase-warning = Every part of the package with secrets is encrypted with this passphrase. The manager does not store it: without it the package cannot be opened. Keep it apart from the package, for example in a password manager.
move-passphrase-noted = I have kept the passphrase
move-create = Make the package
backup-title = Regular configuration backup
backup-text = Makes a move package of this installation every few days: everything but the data folder. It is encrypted for a public key, so the manager can make backups but not open them. Use Hyper Backup or Snapshot Replication for the data folder.
backup-enabled = Make backups regularly
backup-target = Folder for the backups
backup-days = Every … days
backup-hour = At … o'clock
backup-keep = Backups to keep
backup-recipient = Public key
backup-recipient-hint = A post-quantum age key that starts with age1pq1 (about 2000 characters). Make a new pair here, or enter one of your own.
backup-key-make = Make a key pair
backup-key-copy = Copy the secret key
backup-key-warning = This is the secret key. It is shown only now and is stored nowhere on this NAS. Without it no backup can be opened. Keep it apart from the NAS, for example in a password manager.
backup-key-noted = I have kept the secret key
backup-save = Save
backup-saved = Saved.
backup-run = Back up now
backup-remove = End the regular backup
backup-remove-confirm = End the regular backup? Backups made so far stay.
backup-last = Last backup: { $date }
backup-none-yet = No backup yet. The first one is made at the chosen hour.
backup-failed = The backup of { $date } failed: { $reason }
move-kind-scheduled = regular backup
move-passphrase-or-key = Passphrase or secret key
move-list-title = Move packages
move-empty = No move packages yet.
move-nextcloud = { -nc } { $version }
move-kind-trial = trial (installation kept running)
move-kind-final = final state
move-complete = complete
move-incomplete = incomplete
move-missing = not found
move-delete-confirm = Delete this move package? It cannot be restored.
move-inspect-title = Check a package on this NAS
move-inspect-text = Opens every part of a move package with its passphrase, checks that nothing is missing or changed, and compares what the installation needs with this NAS. Nothing is set up or changed yet; that is the next step. Copy the package folder to this NAS first, for example with File Station.
move-inspect-dir = Package folder
move-inspect-start = Check the package
move-inspect-fits = The package is complete and this NAS has what it needs.
move-inspect-problems = { $count ->
    [one] One thing must be fixed on this NAS first.
   *[other] { $count } things must be fixed on this NAS first.
}
move-inspect-holds = What the package holds
move-inspect-made = Made
move-inspect-nextcloud = Versions
move-inspect-hostname = Address
move-inspect-paths = Folders
move-inspect-web = Web server and PHP profile
move-inspect-program = Program
move-inspect-program-value = { $files } files, { $links } links, { $size }, { $apps } apps
move-inspect-database = Database dump
move-inspect-data = Data folder (not in the package)
move-inspect-data-value = { $files } files, { $size }
move-inspect-secrets = Secrets (names only)
move-inspect-extra = Containers, settings and tasks
move-state-ok = fits
move-state-info = note
move-state-warning = check
move-state-critical = missing
move-check-image = Nextcloud runs in the container image { $image }. The import checks that the image on this NAS is not older than the installation.
move-check-php = PHP { $version } is installed as a package and known to Web Station.
move-check-web-station = Web Station is installed.
move-check-apache = Apache HTTP Server 2.4 is installed (the installation uses Apache).
move-check-nginx-rules = The installation uses nginx rules of your own. They are not in the package: the import writes the manager's rules for { -nc }; add your own again afterwards.
move-check-mariadb10-package = Synology's MariaDB 10 package is installed (the installation's database runs in it).
move-check-mariadb10-login = The import makes the database { $name } and its user { $user } in MariaDB 10. For that it asks once for MariaDB's root password; leave it out if you made both yourself with the password from config.php.
move-check-mariadb10-restart = The package holds settings for MariaDB 10. They are taken over if there are none of the manager yet; restart MariaDB 10 in the Package Center afterwards.
move-check-redis-package = The Redis package from SynoCommunity is installed (the installation uses it).
move-check-redis-package-own = You set the Redis package up yourself on the old NAS. Give it the same socket and password here before the import.
move-check-container-manager = Container Manager is installed (for the manager's database and Redis containers).
move-check-volume = The folder { $path } needs volume { $volume }.
move-check-space = Room on { $volume } for program and database: { $need } needed, { $free } free.
move-check-data-space = Room on { $volume } for the data folder: { $need } needed, { $free } free.
move-check-webroot-taken = This NAS already has an installation in { $path }.
move-check-hostname-taken = The address { $hostname } is already used by an installation on this NAS.
move-check-architecture = The package comes from a { $from } NAS, this one is { $to }. Programs and the database dump work on both.
move-check-program-refused = { $count } entries of the program folder would be refused (links out of the folder or special files). The package may have been changed.
move-check-data-marker = The data folder had no Nextcloud marker file when the package was made.
move-check-own-containers = Database and Redis run in a Compose project of your own ({ $path }). Copy that project to this NAS without its database folder and start it with an empty database first; the import then fills the database.
move-check-data-folder = Move the data folder { $path } ({ $files } files, { $bytes }) yourself, with Snapshot Replication, rsync or Hyper Backup, to the same path.
move-check-certificate = Bring the certificate for { $hostname } along (export and import in DSM) or get a new one, and point the address at this NAS when you switch.
job-title-config-backup = Regular configuration backup
step-backup-surplus = Remove surplus backups
step-move-open = Open and check every part
step-move-compare = Compare with this NAS
job-title-move-inspect = Checking the move package
error-backup-key-invalid = This is not a public post-quantum age key. It starts with age1pq1; check that it was copied completely.
error-backup-plan-missing = This installation has no regular backup.
error-move-package-invalid = This is not a package folder. It is named ncm-move- and a number, for example /volume1/backup/ncm-move-1766000000.
error-move-passphrase = The passphrase or secret key does not open the package.
error-move-package-missing = The package folder was not found.
error-move-manifest-missing = The folder has no manifest.json; it is not a complete move package.
error-move-manifest-invalid = The manifest.json of the package cannot be read.
error-move-manifest-changed = The manifest.json does not match the encrypted package. It was changed or belongs to another package.
error-move-format-newer = The package was made by a newer version of the manager. Update the manager on this NAS first.
error-move-parts = The package lacks parts or its manifest is damaged.
error-move-part-missing = A part of the package is missing. Copy the whole folder again.
error-move-part-changed = A part of the package differs from what was written. Copy the whole folder again.
error-move-part-damaged = A part of the package is damaged. Copy the whole folder again.
error-move-part-invalid = A part of the package is not an encrypted move package file.
move-fetch-title = Fetch from the old NAS
move-fetch-text = Pair this NAS with the old one, then make a package there and copy it here, without carrying it yourself. Remote access must be on on the old NAS; the pairing lasts seven days at most and ends when you forget the old NAS here. The data folder is still moved with Snapshot Replication, rsync or Hyper Backup.
move-fetch-pairing = Pairing code of the old NAS
move-fetch-pairing-hint = On the old NAS: Devices and remote access › { devices-pair }: copy the pairing text and paste it here.
move-fetch-pair = Pair with the old NAS
move-fetch-forget = Forget
move-fetch-not-revoked = The old NAS did not confirm the end of the pairing. It ends there at its expiry; you can also revoke it in the old NAS's window under Devices and remote access.
move-fetch-forget-confirm = Forget the old NAS? The pairing ends there too.
move-fetch-instance = Installation on the old NAS
move-fetch-no-instance = The old NAS has no Web Station installation the manager knows.
move-fetch-packages = Packages on the old NAS
move-fetch-local-target = Folder on this NAS for the package
move-fetch-start = Copy here
move-fetch-remote-title = Make a new package on the old NAS
move-fetch-remote-text = The old NAS makes the package itself and asks for its own password; it is passed through and not stored here. Keep the passphrase: it is needed to check and set up the package.
move-fetch-remote-target = Folder on the old NAS
move-fetch-remote-password = Password of the account on the old NAS
move-fetch-remote-code = 2-step code on the old NAS (if used)
move-received-title = Packages fetched to this NAS
move-received-check = Check
devices-pair-nas-text = The same text as in the QR code, to copy by hand. A new NAS that takes over an installation pairs with it too: paste it into the page "Move to a new NAS" of the new NAS.
job-title-move-fetch = Copying the move package
step-move-fetch = Copy { $file }
step-move-fetch-check = Check that the package is complete
audit-move-source-add = Paired with an old NAS for a move
audit-move-source-remove = Forgot an old NAS
audit-move-source-step-up = Confirmed the password on the old NAS
audit-move-source-export = Made a package on the old NAS
audit-move-fetch = Started copying a move package
error-move-source-code = The text is not a pairing code of a NAS. Copy it again from the old NAS.
error-move-source-pin = The old NAS does not show the certificate its pairing code names. Make a new code there and check that you reach the right NAS.
error-move-source-unreachable = The old NAS cannot be reached. Is it on, and is remote access on there?
error-move-source-protocol = The old NAS gave an answer this NAS does not understand. Are both on the same version of the manager?
error-move-source-error = The old NAS refused the request ({ $remote }).
error-move-source-key = The key of this pairing is missing. Forget the old NAS and pair again.
error-move-source-step-up-required = Confirm the password of the old NAS first.
error-move-offset = A piece of the package arrived out of order. Start the copy again; it goes on where it stopped.
error-move-data = A piece of the package could not be read.
move-import-title = Trial import
move-import-text = Sets the installation up on this NAS from the package, with the same folders and address: the manager's secrets and containers, PHP, the program, config.php, the database, Web Station's service and portal. It stays in maintenance mode and gets no background job task, so the old NAS keeps serving. The data folder must already be on this NAS (an earlier copy is enough for a trial). A later import of a newer package replaces what this one made.
move-import-final-title = Set up the final state
move-import-final-text = Sets the installation up from the final state and takes it online with its background job task. The data folder must match the package exactly. Point the address at this NAS afterwards.
move-database-root = Password of root in MariaDB 10 on this NAS
move-database-root-text = Used once to make the database and its user, not stored. Leave it empty if both exist.
move-import-confirm = I want { $path } to be set up on this NAS
move-import-start = Start the trial import
move-import-final-start = Set up and go online
job-title-move-discard = Discarding the trial
step-move-discard = Remove what the import made
job-title-move-import = Setting up from the move package
step-move-data = Compare the data folder
step-move-secrets = Take over the secrets
step-move-containers = Database and Redis containers
step-move-project = Compose project and folders
step-move-image = Compare the Nextcloud image
step-move-app = Start Nextcloud
step-move-proxy = Reverse proxy
step-move-php = PHP profile and settings
step-move-program = Unpack the program folder
step-move-config = Write config.php
step-move-database = Import the database
step-move-leftovers = Look for folders of the old NAS
step-move-online = Maintenance mode and background jobs
error-move-no-profile = The package holds no target of the manager. Adopt the installation on the old NAS first and make the package again.
error-move-not-ready = This NAS is not ready for the package yet ({ $checks }).
error-move-data-missing = The data folder { $path } is not on this NAS yet, or it lacks Nextcloud's marker file. Copy it first.
error-move-data-differs = The data folder differs from the final state ({ $detail }). Copy the changes made since, then import again.
error-move-secret-conflict = This NAS already holds a secret of the manager with another value (another installation uses it).
error-move-profile-exists = A PHP profile of this name already exists on this NAS.
error-move-webroot-exists = The folder for the program already exists and holds files the import did not make.
error-move-webroot-parent = The shared folder for the program does not exist on this NAS.
error-move-program-refused = The program archive holds an entry that would leave the folder. The package may have been changed.
error-move-program-missing = The program folder is missing; the import must unpack it first.
error-move-database-not-empty = The database on this NAS is not empty and was not filled by an earlier import.
error-move-database-unreachable = The database container does not answer. If database and Redis are a Compose project of your own, start it on this NAS first.
error-move-database-login = MariaDB 10 refuses the installation's account. Enter the password of MariaDB's root so the import can make the database and its user, or make both yourself with the password from config.php.
error-move-database-root-password = MariaDB 10 refuses this root password.
error-move-database-user-exists = MariaDB 10 already has a user of this name with another password (another program uses it). Nothing was changed.
error-move-database-password-policy = MariaDB 10 on this NAS does not accept the installation's database password (Synology's package asks for upper and lower case letters, digits and special characters). Give the database user a new password on the old NAS, enter it in config.php and make the package again.
error-move-database-names = The name of the database or its user holds characters the import does not use. Make both yourself in MariaDB 10.
error-move-database-create = The database and its user could not be made in MariaDB 10.
error-move-image-older = The Nextcloud image on this NAS is older than the installation and would not start. Update the image in Container Manager, then import again.
error-move-image-too-new = The Nextcloud image on this NAS is more than one major version ahead and would not start. Update Nextcloud on the old NAS first.
error-move-image-unreadable = The version of the Nextcloud image could not be read.
error-move-app-timeout = Nextcloud did not answer in its container in time. See the container's log in Container Manager.
error-move-database-import = Importing the database failed.
error-move-database-kind = Only MariaDB databases are imported for now.
error-move-database-socket = The database is not reached through a socket of the manager's container.
error-move-database-empty = The database of an earlier import could not be emptied.
move-final = Final state for the switch
move-final-text = Switches maintenance mode on and the background job tasks off on this installation before the package is made, so nothing changes any more. Copy the data folder's last changes after that, then set the final state up on the new NAS.
move-final-confirm = Switch maintenance mode on now? Users cannot work until the new NAS is online or you bring the installation back here.
move-unfinished-title = An import stopped halfway
move-unfinished-text = A trial import did not finish. Importing the package again goes on over it. If you want to start afresh, remove what it has made so far; the data folder is never touched.
move-unfinished-confirm = Remove what the import made in { $path }? The data folder stays.
move-unfinished-discard = Remove what it made
move-leftovers-title = These settings still name folders of the old NAS
move-leftovers-text = The import does not change them, because only you know where they belong here. Set them right in { -nc }.
move-leftovers-external = External storage { $mount }: folder { $path } is not on this NAS
move-leftovers-setting = App { $app }, setting { $key }
move-leftovers-accounts = App { $app }, setting { $key } of { $count } accounts
move-trial-title = This is a trial
move-trial-text = A trial import set this installation up; it stays in maintenance mode, and the old NAS keeps serving. Importing a newer package or the final state replaces it. If you do not need it any more, discard it: the Web Station service and its address, the PHP profile, the program folder, the manager's containers of this import and the content of its database are removed. The data folder is never touched, and neither are passwords and settings other installations share.
move-trial-confirm = Remove the trial in { $path }. Files I put into its program folder are lost too.
move-trial-discard = Discard the trial
move-moved-title = Moved on { $date }
move-moved-text = The final state of this installation was made: it stays in maintenance mode here, its background jobs are off, and the manager changes nothing on it. If the move does not go ahead, bring it back; changes made on the new NAS since are not here.
move-back = Bring it back here
move-back-confirm = Switch maintenance mode off and the background jobs on again here? Do this only if the new NAS is not used, or its changes would be lost.
audit-backup-plan = Changed the regular backup
audit-backup-plan-delete = Ended the regular backup
audit-config-backup = Started a regular backup
audit-move-export-final = Made the final state of a move
audit-move-discard = Discarded a trial
audit-move-back = Brought an installation back after a move
error-move-installation-live = This installation came from a final state and is in use. No import replaces it; nothing was changed.
error-move-not-trial = This installation was not set up by a trial import of this version. Nothing was removed.
error-move-trial-live = A final state was set up here, so this is no trial any more. Nothing was removed.
error-move-trial-online = This trial is not in maintenance mode, so someone may be using it. Switch maintenance mode on first.
error-move-trial-data-inside = The data folder lies in a folder that would be removed, or the other way round. Nothing was removed.
error-move-folder-changed = A folder of the trial was replaced by another one since. It was not removed.
error-move-database-changed = The trial's config.php names another database now. Nothing was removed.
error-move-instance-moved = This installation moved to another NAS. Bring it back here first.
error-move-instance-not-moved = This installation has not moved.
error-maintenance-failed = Maintenance mode could not be switched on.
move-folders-title = Other folders on this NAS
move-folders-text = If a folder has another place on this NAS (another volume or shared folder), enter it here and check the package again with its passphrase. The import moves the folders in the target, config.php, the PHP profile, the manager's files and Nextcloud's storage of the data folder.
move-folders-webroot = Program folder
move-folders-data = Data folder
move-folders-project = Project folder of database and Redis
error-move-path-map-invalid = The folders must lie on a volume, outside @ and # folders, and differ from the old ones.
error-move-path-map = The folders could not be moved in the package's settings.
error-move-database-storage = The data folder's storage could not be renamed in the database.
error-move-database-prefix = The database's table prefix is not plain letters and digits.
move-delete-hint = A package holds every password of the installation and its whole database. Delete it once the move is done.

## Diagnostics

diag-title = Anonymized diagnostic report
diag-text = The report collects settings and logs and replaces domains, addresses, names, mail addresses and passwords before anything is written. A final check compares the report with every raw value; only a clean report is kept. You can share it when you ask for help.
diag-create = Make a report
diag-empty = No reports yet.
diag-verified = Checked: no raw values found

## Devices

devices-title = Devices and remote access
devices-remote = Remote access
devices-remote-text = Lets paired phones and computers and apps signed in with your { -dsm } account use the manager. They connect only through { -dsm }'s own HTTPS port; no extra port is opened. A VPN is safer than opening { -dsm } to the internet.
devices-remote-on = Remote access is on.
devices-remote-off = Remote access is off.
devices-pair = Pair a device
devices-pair-text = On a phone: choose "{ connect-scan-button }" in the app. On a computer: copy the pairing text and paste it in the app under "{ connect-mode-pair }". It is valid for 10 minutes and works once.
devices-code = Or type this short code; the app then asks for the address of the NAS:
devices-empty = No paired devices.
devices-expires = Valid until { $date }
devices-last-used = Last used { $when }

## Activity

activity-title = Activity
activity-text = Every change with who, what, when and from where. The same entries go to { -dsm }'s Log Center.
activity-empty = Nothing yet.
activity-time = When
activity-user = Who
activity-action = What
activity-target = Target
activity-from = From
activity-result = Result
audit-discover = Searched for installations
audit-check = Started a check
audit-adopt = Took over an installation
audit-profile = Saved the wanted state
audit-apply = Made changes
audit-update = Started an update
audit-restore = Restored a backup
audit-install = Started an installation
audit-resume = Continued a job
audit-cancel = Cancelled a job
audit-pairing-offer = Made a pairing code
audit-pair = Paired a device
audit-revoke-device = Revoked a device
audit-step-up = Confirmed the password
audit-settings = Changed settings
audit-helper-task = Requested the helper task
audit-helper-restart = Requested a helper restart
audit-diagnostics = Made a diagnostic report
audit-download-report = Downloaded a diagnostic report
audit-drift = Started the drift check
audit-move-export = Started a move package
audit-move-delete = Deleted a move package
audit-move-inspect = Checked a move package
audit-move-download = Read a move package for another NAS

## Settings

settings-title = Settings
settings-drift = Drift check every
settings-drift-hours = { $count ->
    [one] hour
   *[other] hours
}
settings-drift-off = Never
settings-drift-hint = The check only reads. After an update of { -dsm }, the PHP package or { -nc } it is a thorough one, soon after a restart. New problems appear once as a message on the { -dsm } desktop of every administrator; nothing is changed by itself.
settings-device-days = Paired devices expire after unused days
settings-theme = Appearance
settings-theme-auto = Like the system
settings-theme-light = Light
settings-theme-dark = Dark
settings-language = Language
settings-language-auto = Like { -dsm }
settings-saved = Saved.
settings-about = About
settings-version = Version { $version }
settings-api = API { $version }
settings-system = { -dsm } { $dsm } · { $memory } MB memory · { $cores } processor cores

## Expert

expert-title = Expert settings
expert-text = The wanted state of this installation. Every value is checked before it is saved. Changes take effect when you apply them.
expert-not-adopted = Take the installation over first.
expert-raw = Edit as JSON
expert-saved = Saved. Use “Apply the wanted state” to make the changes.
expert-issues = Please check these values

## Connect (apps)

connect-title = Connect to your NAS
connect-address = Address of your NAS
connect-address-hint = For example https://nas.example.com:5001
connect-mode-account = Sign in with { -dsm } account
connect-mode-pair = Pair with a code
connect-user = User name
connect-password = Password
connect-otp = 2-step verification code
connect-code = Pairing text or code
connect-scan = In { -dsm }, open the manager and choose "Devices and remote access › { devices-pair }". Copy the pairing text there and paste it here. The short code works too.
connect-button = Connect
connect-pin-changed = The certificate of the NAS has changed since pairing. Only continue if you renewed it yourself.
connect-certificate = The NAS uses a certificate your system does not know (usually DSM's own). Compare this fingerprint with the one in DSM (Control Panel › Security › Certificate) and trust it only if it is the same.
connect-certificate-trust = It is the same: trust it
connect-disconnect = Disconnect
connect-demo = Try with sample data

## Errors

error-generic = Something went wrong.
error-not-found = Not found.
error-step-up-required = Please confirm with your password first.
error-invalid-profile = Some values are not valid.
error-invalid = The request was not valid.
error-hostname-missing = Please enter the address of your { -nc }.
error-not-adopted = Take the installation over first.
error-not-checked = Please check the installation first.
error-no-profile = No wanted state yet.
error-plan-expired = The preview is too old. Please look at the changes again.
error-plan-missing = The preview is no longer there. Please look at the changes again.
error-aio-read-only = All-in-One manages itself.
error-busy = Another change is running. Please wait until it is done.
error-too-large = The request is too large.
error-rate-limited = Too many requests. Please wait a moment.
error-auth-missing = Please sign in to { -dsm } again.
error-auth-unknown-device = This device is not paired (any more).
error-auth-device-expired = The pairing of this device has expired. Please pair it again.
error-auth-bad-signature = The request could not be checked.
error-auth-clock = The clock of this device is wrong.
error-auth-replay = The request was sent twice.
error-auth-remote-off = Remote access is switched off in the manager.
error-pairing-from-dsm-only = This works only in { -dsm } itself.
error-pairing-code = The code is wrong or expired.
error-step-up-code-needed = Please enter your 2-step verification code.
error-step-up-code-wrong = The 2-step verification code was wrong.
error-step-up-blocked = { -dsm } has blocked further attempts for now.
error-step-up-unavailable = { -dsm } could not be asked. Please try again.
error-step-up-wrong = The password was wrong.
error-job-missing = The job is no longer there.
error-internal = Internal error.
error-helper = The helper could not do it.
error-move-native-only = Move packages are made for installations in Web Station and for container installations the manager set up.
error-move-docker-foreign = The manager did not write this Compose project. Such a project is not packed, because its file would run as root on the new NAS.
error-move-target-invalid = The folder for the package must be on a volume and outside the program folder, for example /volume1/backup.
error-move-passphrase-invalid = The passphrase is too short or starts or ends with a space.
error-move-passphrase-missing = The passphrase is not stored, so this package cannot be continued. Please make a new one.
error-helper-unreachable = The helper does not answer. Is it set up?
error-job-interrupted = The job was interrupted.
error-job-cancelled = The job was cancelled.
error-update-native-only = Only Web Station installations are updated here.
error-install-timeout = { -nc } did not finish its installation in time.
error-php-missing = The PHP package { $version } is not installed.
error-client-header = The request did not come from the app.
error-origin = The request came from another site.
error-not-admin = Only administrators may use the manager.
error-agent-unreachable = The manager's service is not running. Start the package in the Package Center.
error-method-not-allowed = This action is not possible here.
error-network = The NAS could not be reached.
error-timeout = The NAS is taking too long to answer. Please try again.

## Validation

valid-hostname = Not a valid host name.
valid-volume-path = Must be a folder on a volume, e.g. /volume1/… .
valid-data-outside-webroot = The data folder should be outside the program folder.
valid-data-outside-webroot-nginx = With nginx the data folder must be outside the program folder.
valid-post-below-upload = post_max_size must be at least as large as upload_max_filesize.
valid-size = Not a valid size (e.g. 512M or 16G).
valid-memory-below-512 = { -nc } recommends at least 512M.
valid-memory-high = More than half of the NAS's memory.
valid-output-buffering = Must be “off” for { -nc } 29.0.8 and later.
valid-fpm-mode = Must be static, dynamic or ondemand.
valid-fpm-order = The worker numbers do not fit together (min ≤ start ≤ max spare ≤ max).
valid-fpm-memory = { $workers } workers can use more memory than the NAS has.
valid-apache-multiple-32 = Apache rounds this down to a multiple of 32.
valid-apache-below-fpm = Apache accepts fewer requests than PHP has workers.
valid-open-basedir-path = Not a valid folder for open_basedir.
valid-extension-missing = The PHP extension { $extension } is missing.
valid-redis-extension = Redis needs the PHP extension redis.
valid-timezone = Not a valid time zone (e.g. Europe/Berlin).
valid-buffer-pool-small = Very small for { -nc }.
valid-buffer-pool-large = More than half of the NAS's memory.
valid-read-committed = { -nc } recommends READ-COMMITTED.
valid-utf8mb4 = { -nc } needs utf8mb4.
valid-identifier = Letters, digits and underscores only.
valid-db-user = Letters, digits and underscores; not root.
valid-db-connections = Fewer connections than PHP workers.
valid-mariadb10-old = Synology's MariaDB 10 stays at 10.11; newer { -nc } versions will need more.
valid-binlog-forever = Binary logs would be kept forever.
valid-redis-unlimited = Redis without a memory limit can fill the memory.
valid-redis-policy = Unknown policy.
valid-redis-session-db = Sessions should not share database 0 with the cache.
valid-sessions-need-redis = Sessions in Redis need Redis.
valid-hour = An hour from 0 to 23.
valid-loglevel = A level from 0 to 4.
valid-loglevel-verbose = Logs a lot; use only to look for a problem.
valid-phone-region = Two capital letters, e.g. DE.
valid-quota = Like 10 GB, with a dot as decimal mark.
valid-proxies-wide = { $proxy } trusts far too many addresses.
valid-mail-secure = ssl, tls or empty.
valid-timeout-short = Large uploads may break off.
valid-sysctl-key = { $key } is not a value the manager sets.
valid-sysctl-value = Numbers only.
valid-cron-interval = Between 1 and 60 minutes.
valid-cron-five = { -nc } recommends every 5 minutes.
valid-ini-key = Not a valid setting name.
valid-ini-reserved = { $key } is set by the manager itself.
valid-ini-not-allowed = { $key } cannot be set here: the manager only writes settings that cannot load code or files.
valid-ini-value = This value is not allowed for { $key }.
valid-config-key = Not allowed here.

## Plan warnings

plan-fix-not-for-runtime = Some fixes do not apply to this kind of installation.
plan-php-backend-missing = The PHP package of the profile is not installed.
plan-nginx-service-missing = There is no Web Station service yet.
plan-mariadb10-restart = Restart MariaDB 10 in the Package Center afterwards.
plan-db-not-managed = This database is not managed by the manager; change it yourself.
plan-php-cli-overridden = A file of your own that PHP reads after the manager's sets some of these values otherwise. Your file wins; change the value there.
plan-redis-not-managed = This Redis is not managed by the manager; change it yourself.

## Changes

change-php-profile = PHP profile in Web Station
change-php-cli = PHP for the command line (occ, cron)
change-extension-list = Offer the extension redis in Web Station again
change-apache-conf = Apache settings
change-nginx-conf = nginx rules of the web service
change-sysctl = Kernel values
change-sysctl-apply = Apply kernel values
change-nc-system = { -nc } setting
change-nc-app = { -nc } app setting
change-nc-cron = Background jobs with cron
change-nc-htaccess = Rewrite .htaccess
change-cron-task = DSM task for background jobs
change-permissions = Tighten permissions
change-eadir = Remove @eaDir folders
change-db-indices = Add missing database indices
change-db-config = Database settings
change-db-restart = Restart the database
change-secret-redis = Password for Redis
change-redis-config = Redis settings
change-compose-env = Passwords of the containers
change-redis-restart = Restart Redis
change-portal-hsts = Switch on HSTS
change-maintenance-off = Switch off maintenance mode

## Job steps

step-check = Check
step-check-deep = Thorough check
step-facts = Read the NAS
step-discover = Search for installations
step-restore = Restore the backup
step-move-package = Write the encrypted package
step-diagnostics = Collect, anonymize and check
step-maintenance-on = Maintenance mode on
step-maintenance-off = Maintenance mode off
step-backup-config = Back up config.php
step-backup-database = Back up the database
step-permissions-updater = Rights for the updater
step-updater = Download and install the update
step-upgrade = Update the database (occ upgrade)
step-db-indices = Add missing indices
step-db-columns = Add missing columns
step-db-keys = Add missing primary keys
step-repair = Repair and migrations
step-htaccess = Rewrite .htaccess
step-eadir = Remove @eaDir folders
step-permissions-hardened = Tighten permissions
step-folder-project = Folder for database and cache
step-folder-backups = Folder for backups
step-folder-data = Data folder
step-folder-database = Database folder
step-folder-sockets = Socket folders
step-folder-webroot = Program folder
step-secrets = Generate passwords
step-compose = Container configuration
step-containers = Start database and cache
step-php-profile = PHP profile
step-php-cli = PHP for the command line
step-download = Download { -nc } and check it
step-nextcloud-install = Install { -nc }
step-admin-password = Set the administrator password
step-web-service = Web service and address
step-nextcloud-config = { -nc } settings
step-cron = Background jobs
step-tuning = Kernel and web server tuning

## Log centre

log-source-nextcloud = { -nc }
log-source-apache = Apache
log-source-nginx = nginx
log-source-php-fpm = PHP-FPM
log-count = { $count } ×
log-harmless = Harmless
log-kind-fpm-socket-missing = PHP-FPM was briefly gone (502). This happens when Web Station rewrites the PHP profile or the service. Change PHP settings in maintenance mode.
log-kind-not-found = Requests for files that do not exist (often scanners or the browser). Harmless.
log-kind-upstream-reset = PHP closed the connection early.
log-kind-body-too-large = An upload was larger than allowed.
log-kind-upstream-timeout = PHP answered too slowly.
log-kind-favicon-missing = Browsers ask for /favicon.ico, which { -nc } does not have. Web Station logs this information as if it were an error. The manager can redirect these requests.
log-kind-apache-info = An information message that Web Station logs like an error.
log-kind-open-basedir = PHP was denied a folder by open_basedir.
log-kind-fpm-max-children = All PHP workers were busy.
log-kind-fpm-busy = PHP was busy.
log-kind-session-expired = An old sign-in of an app or browser expired. Harmless.
log-kind-headers-sent = Output before the headers; often an app.
log-kind-login-failed = Failed sign-ins (names and addresses hidden).
log-kind-cache = Cache problem.
log-kind-database = Database problem.

## Findings (title and explanation)

finding-nc-not-installed = { -nc } is not installed completely
finding-nc-not-installed-why = The installation was not finished. Finish it or remove the folder.
finding-perf-memcache-local = No local memory cache
finding-perf-memcache-local-why = APCu keeps often used data in memory. Without it every page is slower.
finding-perf-memcache-redis = Redis is not used for locking and shared cache
finding-perf-memcache-redis-why = Without Redis, { -nc } locks files in the database, which is slow and causes “file is locked” errors.
finding-perf-php-memory = PHP has little memory
finding-perf-php-memory-why = { -nc } recommends at least 512 MB. With less, large folders and previews fail.
finding-perf-output-buffering = Output buffering is on
finding-perf-output-buffering-why = Since { -nc } 29.0.8 it must be “off”, otherwise downloads and some apps break.
finding-perf-opcache-memory = Little memory for compiled PHP
finding-perf-opcache-memory-why = The OPcache keeps compiled code in memory. Too little makes PHP compile again and again.
finding-perf-opcache-interned = Little memory for PHP strings
finding-perf-opcache-interned-why = { -nc } recommends at least 16 MB for interned strings.
finding-perf-fpm-workers = Number of PHP workers
finding-perf-fpm-workers-why = Each worker answers one request at a time. Too few make { -nc } slow with several users and apps.
finding-perf-apache-workers = Apache accepts fewer requests than set
finding-perf-apache-workers-why = Synology sets 150, which Apache rounds down to 128. The manager sets a fitting value and a server name.
finding-perf-cli-extensions = occ and background jobs lack { $missing }
finding-perf-cli-extensions-why = The command line uses its own PHP settings. Without APCu and Redis there, occ and cron.php fail.
finding-perf-cli-memory = occ has little memory
finding-perf-cli-memory-why = The command line uses 128 MB by default; { -nc } warns below 512 MB.
finding-perf-timezone = PHP uses another time zone than { -dsm }
finding-perf-timezone-why = Synology sets Europe/Amsterdam for PHP. Times in logs and reminders are off if it differs.
finding-perf-overcommit = Kernel value for Redis
finding-perf-overcommit-why = With vm.overcommit_memory = 1 Redis can save its data even when memory is tight.
finding-perf-opcache-full = The OPcache is almost full
finding-perf-opcache-full-why = When it is full, PHP restarts it and gets slow for a moment.
finding-perf-interned-full = Memory for strings is almost full
finding-perf-interned-full-why = Give it more memory to keep PHP fast.
finding-perf-apcu-full = APCu is almost full
finding-perf-apcu-full-why = Give it more memory, or entries are thrown out early.
finding-db-missing-indices = The database lacks indices
finding-db-missing-indices-why = After updates { -nc } may need new indices. Without them some pages are slow.
finding-db-transaction-isolation = Database isolation level
finding-db-transaction-isolation-why = { -nc } recommends READ-COMMITTED to avoid deadlocks.
finding-db-buffer-pool = Small database cache
finding-db-buffer-pool-why = The InnoDB buffer pool keeps tables in memory. Too small makes the database read from disk.
finding-db-charset = Database character set
finding-db-charset-why = { -nc } needs utf8mb4 for emoji and all languages.
finding-db-binlog-forever = Binary logs are kept forever
finding-db-binlog-forever-why = They fill the disk. Set how long they are kept or switch them off.
finding-db-slow-log-noise = Fast queries are counted as slow
finding-db-slow-log-noise-why = With log_queries_not_using_indexes, MariaDB counts every query without an index as slow, however fast it was, even without a slow query log. Nextcloud then reports "Slow query ratio" as failed, and the log grows with entries that mean nothing. Switch it on for troubleshooting only. The count starts again when the database restarts.
finding-db-version = Database version
finding-db-version-why = The database is older than { -nc } (or its next version) needs. At least { $minimum } is needed.
finding-db-mariadb10-package = Synology's MariaDB 10 package
finding-db-mariadb10-package-why = It stays at 10.11. When { -nc } drops 10.11, updates stop. A move to a container is possible.
finding-sec-https = { -nc } does not know it runs on HTTPS
finding-sec-https-why = Without overwriteprotocol = https, links and redirects can use http.
finding-sec-trusted-domains = The address is not a trusted domain
finding-sec-trusted-domains-why = { -nc } answers only on trusted domains.
finding-sec-trusted-proxies = Too many trusted proxies
finding-sec-trusted-proxies-why = Trusting a whole network lets others fake their address and avoid the brute force protection.
finding-sec-hsts = HSTS is off
finding-sec-hsts-why = HSTS makes browsers always use HTTPS for your { -nc }.
finding-sec-config-readable = config.php can be read by everyone
finding-sec-config-readable-why = It holds database passwords and secrets.
finding-sec-permissions = Permissions are not tightened
finding-sec-permissions-why = Files that everyone can read or that the web server can change make attacks easier. The manager sets root:http with 750/640.
finding-sec-open-basedir-typo = open_basedir has a typo
finding-sec-open-basedir-typo-why = A missing colon glues two folders together ({ $parts }); then neither of them works.
finding-sec-open-basedir-data = The data folder is missing in open_basedir
finding-sec-open-basedir-data-why = PHP may not open it; { -nc } then fails with errors like “passwordsalt”.
finding-sec-data-in-webroot = The data folder is inside the program folder
finding-sec-data-in-webroot-why = Only .htaccess protects it there. With nginx it would be readable from the internet.
finding-sec-nginx-rules = nginx has no { -nc } rules
finding-sec-nginx-rules-why = Without the rules, config and data folders could be reachable, and uploaded files could run as PHP.
finding-sec-redis-password = Redis has no password
finding-sec-redis-password-why = Every process on the NAS could read and change the cache and sessions.
finding-sec-user-enumeration = The share dialog shows all users
finding-sec-user-enumeration-why = Everybody can see all user names when sharing.
finding-sec-quota-format = The default quota has an odd format
finding-sec-quota-format-why = A comma as decimal mark (like 200,3 MB) is read as 200 bytes.
finding-sec-setup-check = { -nc } reports a problem: { $name }
finding-sec-setup-check-why = See { -nc }'s administration overview for details.
finding-logs-loglevel = The log is very detailed
finding-logs-loglevel-why = Debug and info entries fill the log; after updates the level should go back to 2.
finding-logs-rotation = The log is never rotated
finding-logs-rotation-why = The log grows without limit.
finding-logs-harmless = Harmless log entries from { $source }
finding-logs-harmless-why = These entries look like errors but are not.
finding-logs-fpm-socket = Short 502 errors ({ $count } ×)
finding-logs-fpm-socket-why = PHP-FPM was briefly gone, typically when Web Station rewrote the PHP profile. Change PHP settings in maintenance mode.
finding-logs-errors = Repeated errors in the { $source } log ({ $count } ×)
finding-logs-errors-why = The same message came several times.
finding-upd-maintenance = Maintenance mode is on
finding-upd-maintenance-why = Users cannot use { -nc } while it is on.
finding-upd-db-upgrade = The database needs an update
finding-upd-db-upgrade-why = { -nc } was updated but the database was not. Run the update in “Update { -nc }”.
finding-upd-redis-extension-list = Web Station no longer offers the extension redis
finding-upd-redis-extension-list-why = An update of the PHP package brought back Synology's list of extensions, which has no redis. { -nc } keeps running, but saving the PHP profile in Web Station would drop redis and break sessions. The fix adds the entry again: Web Station shows redis at once and keeps it when saving. Nothing restarts. After the next PHP update it may be missing again; a check tells you.
finding-upd-fpm-redis = The PHP profile lacks the extension redis
finding-upd-fpm-redis-why = { -nc } is set to use Redis, but PHP of the website does not load the extension: every page ends in "Internal Server Error". This happens when the PHP profile is saved in Web Station while its list has no redis. The fix switches redis on in the profile again and, where needed, adds it to Web Station's list. All other values of the profile stay.
finding-upd-php-profile-lost = The PHP profile lost { $count } values
finding-upd-php-profile-lost-why = Values such as memory limit, upload size and Redis sessions are no longer in the Web Station profile; PHP uses its small defaults. Versions 0.4.5 to 0.6.7 of the manager caused this when only the improvement "Folders PHP may open" was applied. The fix writes the values your target remembers. Values the manager does not know come back with "Changes and undo": undo that one change there, then apply it again with this version.
finding-upd-sysctl = Kernel values are missing
finding-upd-sysctl-why = After a DSM update these values may be gone: { $keys }.
finding-upd-php-cli = PHP for occ and background jobs is missing values: { $keys }
finding-upd-php-cli-why = These values were set by another ini file of PHP's command line, which is gone or changed. The manager can set them in its own file.
finding-upd-apache-conf = The manager's Apache settings are missing
finding-upd-apache-conf-why = Timeouts, workers and the favicon redirects are not active.
finding-upd-cron-task = Background jobs do not run
finding-upd-cron-task-why = Without a DSM task, { -nc } does its maintenance only when pages are opened, which is slow and unreliable.
finding-upd-cron-php = The cron task uses another PHP version
finding-upd-cron-php-why = After a PHP change the DSM task still calls the old version.
finding-upd-cron-mail = No mail when the cron task fails
finding-upd-cron-mail-why = Errors of background jobs would go unnoticed.
finding-upd-background-mode = Background jobs are not set to cron
finding-upd-background-mode-why = { -nc } should use the DSM task.
finding-upd-cron-stale = Background jobs last ran { $minutes } minutes ago
finding-upd-cron-stale-why = The task may hang or fail. Check its mails and the task history in { -dsm }.
finding-upd-eadir = @eaDir folders in the program folder ({ $count })
finding-upd-eadir-why = DSM's indexing creates them; { -nc }'s integrity check then reports extra files.
finding-upd-integrity = The integrity check found differences
finding-upd-integrity-why = Files in the program folder differ from the release. Often @eaDir folders; otherwise check { -nc }'s administration overview.
finding-upd-nc-config = { -nc } settings differ from the wanted state
finding-upd-nc-config-why = These settings changed: { $keys }.

## Settings page of an installation

nav-instance-settings = Settings
settings-page-title = Settings of this installation
settings-reset = Discard
settings-redis-title = Cache and file locking (Redis)
settings-redis-text = Redis keeps often used data in memory and stops two people from changing the same file at once. It makes { -nc } faster, especially with several users and the desktop and phone apps.
settings-redis-source = Where Redis runs
settings-redis-none = No Redis
settings-redis-none-text = Only the fast local cache (APCu); files are locked in the database. Fine for one or two people.
settings-redis-container = Redis container (recommended)
settings-redis-container-text = The manager runs Redis in Container Manager. It is reachable only through a socket on the NAS and has its own password.
settings-redis-package = Redis package from SynoCommunity
settings-redis-package-text = Uses the Redis package you installed from SynoCommunity. The manager adds a socket, a password and a fitting memory limit to its settings.
settings-redis-package-missing = Not installed.
settings-source-missing = SynoCommunity is not one of Package Center's package sources yet. It is a community project with packages that do not come from Synology. Adding the source installs nothing.
settings-source-added = SynoCommunity is already a package source. Open Package Center, go to "Community" and install "redis"; then check again here.
settings-source-unknown = { -dsm } did not say whether SynoCommunity is a package source. Open Package Center and look under Settings > Package Sources, install "redis" from SynoCommunity and then check again here.
settings-source-add = Add SynoCommunity
settings-source-recheck = Check again
error-package-source-failed = { -dsm } did not add the package source. You can add it in Package Center under Settings > Package Sources: https://packages.synocommunity.com/
audit-package-source = Package source added
settings-redis-external = Your own Redis
settings-redis-external-text = A Redis you run yourself: a container of your own on this NAS or another server. The manager uses it as it is and does not change its settings.
settings-redis-project = Folder for the Redis container
settings-redis-project-hint = The database of this installation belongs to another project, so Redis gets a project of its own in this folder.
settings-redis-package-notes = The package's own settings do not fit { -nc } yet:
settings-redis-package-fix = The manager sets a socket, a password and the memory settings below when you use the package. Other apps that use this Redis then need the password too.
settings-redis-host = Host name or address
settings-redis-port = Port
settings-redis-socket = Socket (instead of host and port)
settings-redis-socket-hint = A file like /volume1/docker/cache/redis.sock. Leave empty to use host and port.
settings-redis-uses-password = Redis needs a password
settings-redis-password = Password
settings-redis-password-hint = Stored by the manager as a secret and never shown again. Letters, digits and - . _ ~ only. Leave empty to keep the stored one.
settings-redis-roles = What Redis does
settings-redis-locking = File locking
settings-redis-locking-text = Prevents “file is locked” errors and conflicts. Recommended.
settings-redis-distributed = Shared cache
settings-redis-distributed-text = Data all requests share, for example app settings and previews information.
settings-redis-sessions = Sign-in sessions (PHP)
settings-redis-sessions-text = Keeps sign-ins in Redis instead of files; faster with many devices.
settings-redis-local = Local cache in Redis too
settings-redis-local-text = Usually APCu is faster for this on one server. Switch on only if you know why.
settings-redis-dbindex = Redis database number
settings-redis-dbindex-hint = Redis has 16 numbered databases (0–15). Use a number no other app uses.
settings-redis-session-db = Database number for sessions
settings-redis-maxmemory = Memory for Redis
settings-redis-maxmemory-hint = For example 1gb. With "noeviction" a full Redis takes nothing more; the manager warns at 80 %.
settings-redis-policy = What happens when the memory is full
settings-redis-no-database = Redis cannot hold { -nc }'s data: files, users and shares always stay in the database (MariaDB, MySQL or PostgreSQL). "Database number" only chooses which of Redis's own 16 areas { -nc } uses.
settings-redis-found = Redis servers on this NAS
redis-kind-manager_container = Container of the manager
redis-kind-container = Other container
redis-kind-own-container = Your container
redis-kind-package = SynoCommunity package
redis-kind-dsm_internal = Part of { -dsm }
redis-kind-virtual_machine_manager = Part of Virtual Machine Manager
redis-kind-other = Other Redis
redis-note-dsm-internal = { -dsm } uses this Redis for its own web interface. { -dsm } empties and restarts it as it needs, and a full cache there disturbs { -dsm } itself. Never use it for { -nc }.
redis-note-vmm = Virtual Machine Manager uses this Redis for its own data. Never use it for { -nc }.
redis-note-other = Started outside of the manager and Container Manager. Use it as "Your own Redis" if you know what it is.
redis-note-foreign-container = A container of another project; no installation uses it. Use it as "Your own Redis" with its address if you want.
redis-note-own-container = A container of your own project. The manager uses it, but changes neither the container nor its settings.
redis-used-by = Used by: { $names }
settings-redis-own-container = In use: container { $name } from your Compose project { $project }.
redis-note-no-password = It has no password: every app on the NAS could read and change the cache.
redis-note-small = Its memory limit is very small (the package uses at most 64 MB).
redis-note-no-socket = It listens only on a network port, not on a socket.
settings-php-title = PHP
settings-php-memory = Memory per request
settings-php-upload = Largest upload
settings-php-upload-hint = The desktop and phone apps upload in chunks, so this mainly limits uploads in the browser.
settings-php-post = Largest request
settings-php-time = Longest run time (seconds)
settings-php-input-time = Longest time to receive a request (seconds, -1 = no limit)
settings-php-apcu = Memory of the local cache APCu
settings-php-opcache = Memory for compiled PHP (MB)
settings-php-interned = Memory for PHP strings (MB)
settings-php-timezone = Time zone
settings-php-timezone-hint = Empty = the time zone of { -dsm }: { $label }. { -dsm }'s own zone stays as it is; change it in Control Panel › Regional Options.
settings-php-cli-memory = Memory for occ and background jobs
settings-nc-title = { -nc }
settings-nc-region = Phone region
settings-nc-region-hint = Two letters, e.g. DE or AT, so phone numbers without a country code work.
settings-nc-window = Start of the maintenance window (hour, UTC)
settings-nc-window-hint = Heavy background jobs run in the four hours after this.
settings-nc-loglevel = What goes into the log
settings-loglevel-0 = Everything (debug)
settings-loglevel-1 = Information
settings-loglevel-2 = Warnings and errors
settings-loglevel-3 = Errors
settings-loglevel-4 = Only fatal errors
settings-nc-rotate = Start a new log file at (bytes)
settings-nc-rotate-hint = 104857600 = 100 MB. 0 = never.
settings-nc-temp = Folder for temporary files
settings-nc-temp-hint = Empty = the PHP default. A folder on a volume helps with very large uploads.
settings-nc-cache-path = Folder for user caches
settings-nc-cache-path-hint = Empty = in the data folder.
settings-nc-url = Address for links in e-mails and background jobs
settings-nc-url-hint = Empty = https:// and the host name of the installation.
settings-nc-domains = Addresses { -nc } answers on
settings-nc-domains-hint = One per line. Addresses missing here get an error page.
settings-jobs-title = Background jobs
settings-jobs-cron = With a { -dsm } task (recommended)
settings-jobs-cron-text = A task runs the background jobs every few minutes, even when nobody uses { -nc }.
settings-jobs-webcron = Webcron
settings-jobs-webcron-text = An outside service calls { -nc } regularly. The { -dsm } task is switched off.
settings-jobs-ajax = With page views (AJAX)
settings-jobs-ajax-text = Jobs run only while someone has { -nc } open in the browser. Not recommended. The { -dsm } task is switched off.
settings-jobs-interval = Every how many minutes
settings-db-title = Database
settings-db-type = Type
settings-db-own = This database belongs to a project of your own: the manager does not change it. Set your target here; the checks compare with it, and the box below has the lines for your own configuration.
settings-db-buffer-pool = Buffer pool (innodb_buffer_pool_size)
settings-db-buffer-pool-hint = The most important value: data and indexes kept in memory. Fits when the whole database fits in.
settings-db-connections = Connections at most
settings-db-packet = Largest packet (max_allowed_packet)
settings-db-tmp-table = Temporary tables in memory
settings-db-isolation = Transaction isolation
settings-db-isolation-hint = { -nc } needs READ-COMMITTED; other levels can cause deadlocks.
settings-db-binlog = Binary log
settings-db-binlog-text = Needed for replication and point-in-time recovery; otherwise it only costs disk space.
settings-db-binlog-days = Keep binary logs (days)
settings-db-slow-log = Slow query log
settings-db-slow-log-text = Records queries that take longer than 2 seconds. Helpful to find problems, otherwise off.
settings-db-snippet = Lines for your own configuration
settings-db-snippet-text = Put these lines into the [mysqld] part of your MariaDB configuration (for example a file in /etc/mysql/conf.d of the container) and restart the database.
settings-db-copy = Copy
settings-db-copied = Copied
settings-db-note = Moving { -nc } to another database type (occ db:convert-type) is planned for a later version.
valid-redis-db = Redis database numbers go from 0 to 15.
valid-redis-db-shared = Sessions and cache need different Redis database numbers.
valid-redis-package-native = The SynoCommunity package works only for installations with Web Station.
valid-redis-host = Give a valid host name or address and a port.
valid-redis-socket = This socket cannot be used (only sockets on a volume or of the SynoCommunity package).
valid-redis-unused = Redis is chosen but has nothing to do; switch on at least one role.
valid-path = Not a valid folder on a volume.
valid-url = Not a valid address (https://host or http://host, with an optional path).
valid-background-mode = Unknown way to run background jobs.
valid-background-not-cron = Without the { -dsm } task, background jobs run late or not at all.
plan-redis-project-needed = The database project does not belong to the manager: choose a folder for a Redis project of its own.
plan-redis-package-native-only = The SynoCommunity package works only for installations with Web Station.
plan-redis-package-missing = The SynoCommunity Redis package is not installed.
plan-php-profile-shared = This PHP profile is also used by other websites: { $sites }. A change here changes them too.
action-own-php-profile = Give Nextcloud a profile of its own first
own-php-profile-text = A copy of the shared profile for this installation only; no value changes. Then open the change again: it applies to this installation alone.
change-php-profile-own = PHP profile of its own: { $name }
plan-php-profile-missing = The Web Station PHP profile of this installation was not found; check the installation first.
change-compose = Container project
change-folder = Create folder
change-redis-start = Start Redis
change-redis-check = Check the connection to Redis
change-redis-verify = Check Redis again
change-redis-package = Settings of the Redis package
change-redis-package-restart = Restart the Redis package
change-nc-cache = Cache settings of { -nc }
change-cron-disable = Switch off the { -dsm } task for background jobs
error-redis-password-invalid = The password may contain only letters, digits and - . _ ~.
error-helper-protocol = The helper gave an answer the manager does not understand.
audit-redis-password = Password of the external Redis stored

## Target state

settings-page-text = Set here what this installation should have. Saving changes nothing on the NAS; "Apply" shows the preview first, and every change can be undone.
settings-save = Save target
settings-save-apply = Save and apply
settings-saved = Saved. The installation already has every target.
settings-saved-pending = Saved. { $count ->
    [one] One setting is
   *[other] { $count } settings are
} not applied yet.
settings-not-applied = { $count ->
    [one] One setting is not applied yet.
   *[other] { $count } settings are not applied yet.
}
settings-open = Show settings
settings-apply = Apply
settings-now = Now
settings-pending = Not applied
settings-own-choice = Your choice
settings-recommended = Recommended
settings-use-current = Take the current value
settings-use-current-all = Set the target to the current state
settings-use-recommendation = Use the recommendation
settings-use-recommendations = Use the recommendations
settings-recommendation-changed = The recommendation changed
settings-empty = (empty)
settings-nc-log-timezone = Time zone of the log
settings-nc-log-timezone-hint = Empty = UTC, as { -nc } does by default.
finding-own-choice = Differs from the recommendation; set by you.
finding-perf-redis-sessions = Sign-in sessions are not in Redis
finding-perf-redis-sessions-why = You want sign-in sessions in Redis, but PHP still keeps them in files.
valid-redis-eviction = With this policy a full Redis throws out keys with an expiry time, and { -nc } gives those to file locks and sessions too. "noeviction" with enough memory is safer.
finding-perf-php-memory-over-ram = A single PHP request may take more memory than the NAS has
finding-perf-php-memory-over-ram-why = memory_limit is the ceiling of one request, not the size of uploads (they are written to disk). Above the NAS's { $ram } a single faulty request can push the whole NAS into swapping or out of memory instead of stopping cleanly. 1–2G is enough for { -nc } almost always.
finding-perf-cli-memory-over-ram = occ and background jobs may take more memory than the NAS has
finding-perf-cli-memory-over-ram-why = memory_limit for the command line is set in { $file }. Above the NAS's { $ram } a single faulty job can push the whole NAS into swapping or out of memory instead of stopping cleanly. 1–2G is enough for { -nc } almost always. The manager never changes your file; its own file is read last and sets the lower value.
finding-perf-memory-budget = Reserved memory: { $percent } % of { $ram }
finding-perf-memory-budget-why = OPcache, APCu, the PHP workers (about 64 MB each as they usually run), the database buffer and Redis together: { $parts }. Too little room is left for DSM, the file cache and peaks.
review-over-ram = A single request may take more than the NAS's memory. Uploads are not affected (they are written to disk); a faulty request could otherwise slow down the whole NAS.
review-over-ram-cli = A single run of occ or the background jobs may take more than the NAS's memory. A faulty job could otherwise slow down the whole NAS.
finding-perf-redis-memory = Redis memory { $percent } % full
finding-perf-redis-memory-why = With "noeviction" a full Redis refuses new keys: { -nc } then cannot lock files or keep sessions. Give Redis more memory before it is full.
finding-perf-redis-unlimited = Redis has no memory limit
finding-perf-redis-unlimited-why = Without a limit Redis may take as much memory as the NAS has. A limit with room to spare keeps the NAS safe.
finding-perf-redis-eviction = Redis may throw out keys ({ $policy })
finding-perf-redis-eviction-why = { -nc } gives file locks and sessions an expiry time. When Redis is full, this policy may drop a lock, and two writes can then collide. "noeviction" with enough memory is safer.
valid-timezone-unknown = The time zone { $zone } does not exist on this NAS.
valid-timezone-not-dsm = Web Station always runs PHP in the time zone of { -dsm } ({ $dsm }); { $zone } has other rules. Choose a zone of the same group, or change the zone of { -dsm } in Control Panel › Regional Options.

# What to do where the manager changes nothing itself
guide-show = How to do it
guide-hide = Hide the steps
guide-open-instance-settings = Open the settings
guide-open-install = Open "New installation"
guide-open-update = Open the update page
guide-in-mysqld = In the section [mysqld] of your MariaDB configuration
guide-in-redis-conf = In your redis.conf
guide-in-compose = Or add to the end of the start command (redis-server …) in your Compose project
guide-command = On the NAS, signed in by SSH as an administrator
guide-test = From any computer
guide-database-own = You run this database yourself, so the manager changes it only if you ask for it. By hand, add these lines to the configuration of your MariaDB (in a container for example as a file in /etc/mysql/conf.d), then restart the database. { -nc } is not reachable for a moment while it restarts. Run a check afterwards.
guide-database-version = You need at least version { $minimum }. Make a backup of the database first. In a container: enter a newer image version in your Compose project, rebuild the project, then run mariadb-upgrade in the container. Only ever go up, never back.
guide-database-package = Nothing to do now. When you want to switch: a new installation by the manager brings MariaDB in a container, and "Move to a new NAS" can take your data along.
guide-redis-own = You run this Redis yourself, so the manager changes it only if you ask for it. By hand, set the limit in one of the two ways, then restart the Redis container. Users may have to sign in again. Run a check afterwards.
guide-redis-password = You run this Redis yourself. Choose a long password of letters and digits, enter it in redis.conf and in { -nc }, then restart Redis. Both must be the same; until then { -nc } cannot reach its cache, so do it in maintenance mode. If PHP keeps sessions in Redis, the same password belongs into the PHP profile in Web Station.
guide-memory-budget = Lower one of the values named above, the largest first. OPcache, APCu and, where the manager runs them, database and Redis are on the settings page; the PHP workers are in Web Station in the PHP profile under FPM.
guide-php-memory-full = Enter a larger value on the settings page under PHP, for example twice as much as now, and apply it.
guide-fpm-workers = In Web Station open Script Language Settings, edit the PHP profile of { -nc } and raise the highest number of processes under FPM to at least 8.
guide-data-in-webroot = First test whether the folder is closed: the answer must be 403 or 404. If it is 200, take { -nc } offline at once. Moving the folder out of the program folder is a larger step, because { -nc } remembers its place in the database as well; the safest way is a move with "Move to a new NAS", where you choose another data folder.
guide-trusted-proxies = Enter only the exact address of your reverse proxy, not a whole network. With DSM's own reverse proxy or a tunnel on this NAS that is 127.0.0.1. Without a proxy the first command is enough.
guide-setup-check = { -nc } reports: { $detail } The command shows all its checks again. You also find them in { -nc } under Administration settings › Overview.
guide-logs-harmless = You do not have to do anything. The manager only sorts these entries out, so you see the real errors.
guide-logs-fpm = Nothing to do if it was once. If it happens often, look in Web Station whether the PHP profile is changed or PHP restarts, and check the memory of the NAS.
guide-logs-errors = Last message: { $sample } Most of these come from an app. Update the app named in it or switch it off for a test. If it stays, the exact text helps to search in the { -nc } community.
guide-cron-stale = Look in DSM under Control Panel › Task Scheduler: is the task switched on, and what does its last result say? This command runs it once by hand and shows an error at once.
guide-database-upgrade = Open the update page and start the update there. If that is not possible, this command does the same.
guide-integrity = The command names every file that differs. Extra files you can delete. Changed files come back by updating to the same or the next version. If you changed a file on purpose, you can ignore this.
guide-extension-list = { -nc } keeps working. Do not save the PHP profile in Web Station; change PHP values in the manager instead. If you did save it, switch on the extension "redis" there again.
guide-not-installed = Open { -nc } in the browser and finish its setup, or delete the folder in File Station and set it up anew with the manager.
guide-default = The manager has nothing to change here at the moment: your own value is already its target. Look at the settings page and enter another value if you want to change it.
label-default-quota = Default storage quota
improve-why-nextcloud-sharing-default-quota = { -nc } reads a comma as the end of the number: new accounts then get a few bytes. Enter what you meant, for example "200 GB", or "none" for no limit.

# Devices, language and the expert page (0.6.11)
devices-list = Paired devices
devices-this = This device
devices-this-session = You are signed in here as { $user } with your { -dsm } account. This device is not paired: when you close the app, you have to sign in again.
devices-this-problem = Pairing at the sign-in did not work: { $reason }
devices-this-pair = Pair this device
devices-pair-other = Pair another device
devices-pair-elsewhere = You pair more devices in the manager's window in { -dsm }, or by signing in with your { -dsm } account on the new device.
settings-language-device = Like this device
connect-pair = Pair this device
connect-pair-text = It stays connected without your password and appears under “Devices”, where you can remove it at any time.
connect-device-name = Name of this device
connect-keychain = The password store of this device is not available, so the key for the pairing cannot be kept safely.
expert-search = Find a setting
expert-none-found = No setting matches.
expert-json-broken = The JSON text below is not valid. Correct it and the fields come back.
expert-unset = Not set by the manager
expert-unset-now = Not set by the manager (now: { $value })
expert-leave-text = While this is off, the manager leaves this part as it found it and the values here change nothing.
expert-leave-containers = The manager looks after database and Redis.
expert-leave-web = The manager looks after the web server's settings.
expert-leave-cron = The manager looks after the task for background jobs.
expert-group-fpm = PHP processes
expert-group-fpm-text = Each process answers one request at a time. More processes need more memory.
expert-group-opcache = PHP caches
expert-group-nextcloud = { -nc }: general
expert-group-sessions = Sign-in and sessions
expert-group-sharing = Storage, sharing and retention
expert-group-previews = Previews
expert-group-web = Web server
expert-php-socket-timeout = Longest wait for other servers (seconds)
expert-php-input-vars = Form fields per request
expert-php-file-uploads = Files per upload
expert-fpm-mode = How processes are started
expert-fpm-max = Processes at most
expert-fpm-start = Processes at the start
expert-fpm-min-spare = Idle processes at least
expert-fpm-max-spare = Idle processes at most
expert-opcache-files = Compiled files at most
expert-opcache-revalidate = Look for changed files every … seconds
expert-opcache-jit = Memory for the JIT compiler
expert-db-buffer-pool = Buffer pool
expert-db-log-file = Size of the redo log
expert-db-log-buffer = Memory for the redo log
expert-db-packet = Largest packet
expert-nc-lock-ttl = A file lock ends after (seconds)
expert-nc-language = Default language
expert-nc-locale = Default region format
expert-nc-timezone = Default time zone of the users
expert-nc-default-app = App shown after the sign-in
expert-nc-skeleton = Example files for new users
expert-nc-skeleton-none = None
expert-nc-proxies = Trusted proxies
expert-nc-proxies-hint = One address per line; only the proxy in front of { -nc }.
expert-nc-check-changes = Look for files changed outside { -nc }
expert-nc-check-changes-0 = Never (faster)
expert-nc-check-changes-1 = At every access
expert-nc-local-servers = Allow connections to servers in the local network
expert-nc-local-servers-hint = Some apps need it. It also lets users reach devices in your network through { -nc }.
expert-nc-internet = { -nc } may use the internet
expert-nc-appstore = App store
expert-nc-update-notice = Tell administrators about new versions
expert-nc-no-web-update = Block updates in the browser
expert-nc-session = A session ends after (seconds without activity)
expert-nc-remember = Stay signed in for (seconds)
expert-nc-keepalive = Keep the session while a page is open
expert-nc-auto-logout = Sign out when the session ends
expert-nc-lost-password = Own page for forgotten passwords
expert-nc-lost-password-hint = “disabled” removes the link.
expert-nc-signup-link = Link to the free sign-up on public pages
expert-nc-share-days = Public links expire after (days)
expert-nc-share-days-hint = 0 = no default.
expert-nc-enumeration = Suggest other users when sharing
expert-nc-profiles = User profiles visible by default
expert-nc-trashbin = Keep deleted files
expert-nc-versions = Keep old versions of files
expert-nc-retention-hint = “auto” = as long as there is room; “auto, 30” = 30 days at most.
expert-nc-activity = Keep activities (days)
expert-nc-previews = Create previews
expert-nc-preview-x = Largest width (pixels)
expert-nc-preview-y = Largest height (pixels)
expert-nc-preview-memory = Memory per preview (MB)
expert-nc-preview-file = Images up to this size (MB)
expert-nc-preview-new = New previews at the same time
expert-nc-preview-all = Preview requests at the same time
expert-nc-log-file = Log file
expert-web-timeout = Longest time for a request (seconds)
expert-web-workers = Requests at the same time
expert-web-body-timeout = An upload is cut after (seconds without data)
expert-web-favicon = Send browser icons to { -nc }'s theme
expert-jobs-mode = How background jobs run
expert-jobs-mail = Mail when the task fails
page-failed = This page could not be shown. The other pages keep working.

# Services of the user's own and the address from the internet (0.6.12)
action-incorporate = Put in
own-problem = The manager cannot put this in itself:
own-problem-command = the container starts with a command of its own that the manager does not take apart.
own-problem-no-project = the container does not belong to a Compose project, so there is no file for its start command.
own-problem-several-files = the project is made of several Compose files.
own-problem-yaml = the Compose file is written in a way the manager does not change safely.
own-problem-file = the settings file is not a plain file on a volume, or everyone may write to it.
own-problem-differs = the Compose file has changes the running container does not have yet. Build the project again in Container Manager first.
own-problem-image = a newer image has been downloaded. Starting again would update the service too; build the project again in Container Manager first.
own-problem-stopped = the container is not running.
own-problem-missing = the container was not found any more.
own-problem-not-found = The address of the service in config.php leads to no container of this NAS.
own-problem-values = the values do not fit this service.
error-own-problem-command = The container starts with a command of its own that the manager does not take apart. Nothing was changed.
error-own-problem-no-project = The container does not belong to a Compose project. Nothing was changed.
error-own-problem-several-files = The project is made of several Compose files. Nothing was changed.
error-own-problem-yaml = The Compose file is written in a way the manager does not change safely. Nothing was changed.
error-own-problem-file = The settings file is not a plain file on a volume, or everyone may write to it. Nothing was changed.
error-own-problem-differs = The Compose file has changes the running container does not have yet. Build the project again in Container Manager first. Nothing was changed.
error-own-problem-image = A newer image has been downloaded and would be started too. Build the project again in Container Manager first. Nothing was changed.
error-own-problem-stopped = The container is not running. Nothing was changed.
error-own-problem-missing = The container was not found any more. Run a check and try again.
error-own-problem-values = The values do not fit this service. Nothing was changed.
error-own-changed = The file was changed after the preview. Nothing was written; open the preview again.
error-own-reverted = The service did not start with the new values. The file is as it was, and the service runs again.
error-own-failed = The service does not run after the change. Look at its log in Container Manager; “Changes and undo” has the file as it was.
error-own-changed-since = The file was changed again after this change, so it was not put back. Take the values out by hand.
change-own-redis = Values for your Redis “{ $container }”, then start it again
change-own-database = Values for your database “{ $container }”, then start it again
settings-db-own-ask = This database runs in your own container “{ $name }”. The manager leaves it alone until you apply values here: then it puts only these into its settings, with a preview and undo, and starts it again.
expert-db-own = This database runs in your own container. “Apply the wanted state” leaves it alone; the settings page can put values in.
devices-internet = Address from the internet
devices-internet-hint = Goes into the pairing code. Apps try the local network first and use this address when the NAS is not there. Leave it empty if { -dsm } is not reachable from the internet; a VPN is safer. { -quickconnect } addresses do not work here.
devices-ways = The app tries these addresses in this order:
error-internet-address = This is not an address of { -dsm }. Use a form like https://nas.example.com:5001.

# Messages on paired devices (0.6.13)
messages-title = Messages on this device
messages-text = Tells you when the regular check finds a new problem or a regular backup fails, also while the app is closed. The { -dsm } desktop shows the same messages.
messages-privacy = Your NAS wakes this device through Google's push service, without saying why. The app then asks your NAS directly. Google sees that and when there is something new, never what it is.
messages-test = Send a test message
messages-test-sent = Sent. It should arrive within a few seconds.
messages-badge = Messages
error-push-no-google = This device has no Google services, so your NAS cannot wake it. The messages are still on the { -dsm } desktop.
error-push-not-allowed = Android does not let the app show messages. Allow it in the settings of your device under Apps › Manager for Nextcloud › Notifications.
error-push-no-token = Google's services did not answer. Check the internet connection of this device and try again.
error-push-device-only = Only a paired device can show messages.
error-push-unreachable = Your NAS could not reach Google's push service. Check its internet connection and firewall.
error-push-gone = This device is not signed up any more. Switch the messages off and on again.
audit-notifications = Messages on a device

# Pairing with the short code (0.6.15)
devices-copy = Copy pairing text
devices-copy-failed = The browser does not allow copying. Mark the text below and copy it yourself.
devices-text = Show the pairing text
connect-code-address = The short code does not say where your NAS is: the address you open { -dsm } with, for example https://nas.example.com:5001.
error-address = The app cannot use this address. Type it as in the browser, with https and the port, for example https://nas.example.com:5001.
error-pairing-text = The pairing text is not complete. Copy it again in the manager's window in { -dsm }.

# Scanning the QR code (0.6.16)
connect-scan-button = Scan QR code
connect-scan-phone = In { -dsm }, open the manager, choose "Devices and remote access › { devices-pair }" and scan the QR code shown there.
connect-scan-aim = Point the camera at the QR code in the manager's window.
connect-scan-other = This is not a pairing code of the manager.
connect-scan-denied = The app may not use the camera. Allow it in the settings of your phone under "Apps › { -app } › Permissions", or enter the code below.
connect-scan-failed = The camera could not be started. Enter the code below instead.
connect-scan-instead = Or enter the pairing text or the short code:

# Nextcloud's own database checks, put in order (0.6.17)
finding-db-slow-counter = The count of slow queries is an old one
finding-db-slow-counter-why = MariaDB counted fast queries as slow earlier and does not any more. Its counter still holds them, so { -nc } goes on reporting "Slow query ratio" until the database restarts once.
finding-db-slow-queries = Some database queries are slow
finding-db-slow-queries-why = More queries than usual take longer than the limit of the database (long_query_time). The slow query log shows which ones.
guide-slow-counter = Restart the database once; the count then begins again. { -nc } cannot be reached for a moment. Then start a check.
guide-slow-queries = Switch on the log of slow queries on the settings page for a few days. The entries name the queries and how long they took. Often a missing index is the reason, which the check on this page finds, or too little memory for the database.
advice-title = Database checks of { -nc }
advice-text = In { -nc } these results stand under "Administration settings › System". They mean:
advice-check = Check
advice-value = Value
advice-meaning = Meaning
advice-per-hour = { $count } per hour
advice-harmless = Harmless
advice-harmless-why = { -nc } reports these from a few rows per hour, so every installation in use shows them. Nothing to do. Do not add indexes of your own: { -nc } manages its tables itself.
advice-high = High
advice-high-why = The database reads a lot. That only matters if { -nc } feels slow; then look for missing indexes and a larger buffer on this page.
advice-unindexed = False alarm
advice-unindexed-why = Fast queries are counted as slow because of one setting. The finding "{ finding-db-slow-log-noise }" on this page ends it.
advice-earlier = Old count
advice-earlier-why = The queries were counted before and hardly any have come since. Restarting the database once clears the count.
advice-slow = Really slow
advice-slow-why = Queries take longer than they should. The finding on this page says how to find them.
advice-waiting = Still counting
advice-waiting-why = Too few queries have been counted under the current settings. A later check tells whether queries really are slow.

# Newer images for the database and Redis (0.6.18)
finding-upd-database-image = A newer MariaDB is available
finding-upd-database-image-why = The image of the database container "{ $container }" has a newer version within the series { -nc } recommends: fixes, also for security. The update loads the image and starts the container again; { -nc } cannot be reached for a moment. A step to another series backs up the database first and cannot be undone.
finding-upd-cache-image = A newer Redis is available
finding-upd-cache-image-why = The image of the Redis container "{ $container }" has a newer version for the tag in use. The update loads the image and starts the container again; users may have to sign in again.
finding-db-unreachable = The database did not answer
finding-db-unreachable-why = During this check { -nc } could not reach its database ({ $current }), so its values could not be read. Usually it was just starting, for example after a change of its container.
guide-service-image = The manager loads the image and starts the container with it. By hand: set this image in your Compose file, load it and create the container again in Container Manager (project › action › build).
guide-in-compose-image = In your Compose file, at the service
guide-db-unreachable = Wait a minute and start a check again. If it stays so, look at the state and the log of the database container in Container Manager.
service-problem-auto-upgrade = This step goes to another MariaDB series, whose files have to be upgraded at the start. Add MARIADB_AUTO_UPGRADE: "1" to the environment of the database service, then start a check.
own-problem-image-line = The image of the service is not written as a plain value in the Compose file (for example as a variable).
error-own-problem-image-line = The image of the service is not written as a plain value in the Compose file. Nothing was changed.
error-service-pull-failed = The image could not be loaded from Docker Hub. Nothing was changed; check the internet connection of the NAS.
change-service-image = { $container }: { $from } → { $to }, image { $image }, then start again
change-service-backup = Back up the database before the upgrade of { $container }
update-services = Update the database and Redis as well, before { -nc }:
update-service-database = MariaDB { $from } → { $to }
update-service-cache = Redis { $from } → { $to }
update-service-major = Another series: the database is backed up first; afterwards only that backup leads back.

# Dates and marks in the log centre (0.6.19)
log-last = Last { $ago } ({ $date })
log-first = first { $date }
log-day = { $count } in the last 24 hours
log-no-time = This log gives no time.
log-site-own = this { -nc }
log-site-other = another website of this NAS, not { -nc }
log-done = Done
finding-checked = What was checked
log-done-all = Mark all as done
log-done-text = "Done" hides the entries up to now. The log files stay as they are; if the same message comes again, it appears again. Messages without a new entry for a week are only listed here.
log-show-again = Show again what is done ({ $count })
log-more = More log messages
log-more-empty = No other messages.
log-kind-upstream-refused = The service behind this address did not accept a connection: it was stopped or just starting.
log-kind-header-too-big = An answer had larger headers than nginx accepts here.
log-kind-ssl-handshake = Someone began an encrypted connection and broke it off or asked for old encryption, mostly scanners from the internet. Harmless.
log-kind-forbidden = A request for a protected file was turned away, as it should be. Harmless.
guide-logs-errors-nginx = nginx is DSM's own web server in front of all websites and packages of the NAS. The time and the text above say what it was. If the entries are all from one moment, such as a restart or an update, mark them as done. If they keep coming, the full lines help, which also name the address and the visitor:
guide-logs-errors-web = The time and the text above say what it was. If the entries are all from one moment, such as a restart or an update, mark them as done. If they keep coming, look at the full lines:
version-app-older = This app is version { $app }, the package on the NAS is { $nas }. Install version { $nas } of the app too: some pages may be missing something or not work.
version-nas-older = The package on the NAS is version { $nas }, this app is { $app }. Update the package in { -dsm } too: some pages may be missing something or not work.
audit-logs-seen = Log messages marked

# Checks that passed: the good state and what was checked (0.6.19)
finding-db-buffer-pool-ok = The database cache is large enough
finding-db-buffer-pool-ok-why = The InnoDB buffer pool keeps tables in memory, so the database seldom reads from the disk.
finding-db-missing-indices-ok = The database has all indexes
finding-db-missing-indices-ok-why = { -nc } sometimes needs new indexes after updates. None is missing.
finding-db-transaction-isolation-ok = The isolation level of the database fits
finding-db-transaction-isolation-ok-why = It is READ-COMMITTED, as { -nc } recommends against deadlocks.
finding-logs-loglevel-ok = The log holds warnings and errors only
finding-logs-loglevel-ok-why = The log level is 2 or higher, so debug and info entries do not fill the log.
finding-perf-apache-workers-ok = Apache accepts as many requests as set
finding-perf-apache-workers-ok-why = The number of requests fits Apache's limits, so nothing is rounded down.
finding-perf-cli-extensions-ok = occ and background jobs have their extensions
finding-perf-cli-extensions-ok-why = The command line has PHP settings of its own. The caches { -nc } uses (APCu, Redis) are loaded there too, so occ and cron.php work.
finding-perf-cli-memory-ok = occ has enough memory
finding-perf-cli-memory-ok-why = The command line may use at least 512 MB, as { -nc } asks for.
finding-perf-cli-memory-over-ram-ok = occ and background jobs have a sensible memory limit
finding-perf-cli-memory-over-ram-ok-why = One faulty job cannot take more memory than the NAS has.
finding-perf-fpm-workers-ok = There are enough PHP workers
finding-perf-fpm-workers-ok-why = Each worker answers one request at a time. Their number fits this NAS.
finding-perf-memcache-local-ok = The local memory cache is active
finding-perf-memcache-local-ok-why = { -nc } keeps data it needs often in memory, so pages open faster.
finding-perf-memcache-redis-ok = Redis does file locking and the shared cache
finding-perf-memcache-redis-ok-why = Locks are in Redis instead of the database: faster, and without errors like "file is locked".
finding-perf-memory-budget-ok = The reserved memory fits the NAS
finding-perf-memory-budget-ok-why = OPcache, APCu, PHP workers, database and Redis together leave enough for { -dsm }, the file cache and peaks.
finding-perf-opcache-interned-ok = There is enough memory for PHP strings
finding-perf-opcache-interned-ok-why = At least 16 MB are set, as { -nc } recommends.
finding-perf-opcache-memory-ok = There is enough memory for compiled PHP
finding-perf-opcache-memory-ok-why = The OPcache keeps compiled code in memory, so PHP need not compile it again and again.
finding-perf-output-buffering-ok = Output buffering is off
finding-perf-output-buffering-ok-why = As { -nc } needs it since 29.0.8 for downloads and some apps.
finding-perf-overcommit-ok = The kernel value for Redis is set
finding-perf-overcommit-ok-why = With vm.overcommit_memory = 1 Redis can save its data even when memory is short.
finding-perf-php-memory-ok = PHP has enough memory
finding-perf-php-memory-ok-why = A request may use at least 512 MB, as { -nc } recommends, for example for large folders and previews.
finding-perf-php-memory-over-ram-ok = PHP requests have a sensible memory limit
finding-perf-php-memory-over-ram-ok-why = One faulty request cannot take more memory than the NAS has.
finding-perf-redis-memory-ok = Redis has enough free memory
finding-perf-redis-memory-ok-why = It is far from its limit, so it can take new locks and sessions.
finding-perf-redis-sessions-ok = Login sessions are in Redis
finding-perf-redis-sessions-ok-why = PHP keeps the sessions there as wanted, not in files.
finding-perf-timezone-ok = PHP uses the time zone of { -dsm }
finding-perf-timezone-ok-why = Times in logs and reminders are right.
finding-sec-data-in-webroot-ok = The data folder is outside the program folder
finding-sec-data-in-webroot-ok-why = It cannot be reached from the internet, even if a rule of the web server is missing.
finding-sec-hsts-ok = HSTS is on
finding-sec-hsts-ok-why = Browsers always use HTTPS for your { -nc }.
finding-sec-https-ok = { -nc } knows that it runs over HTTPS
finding-sec-https-ok-why = Links and redirects use https.
finding-sec-nginx-rules-ok = nginx has the rules for { -nc }
finding-sec-nginx-rules-ok-why = Folders with settings and data are closed, and uploaded files do not run as PHP.
finding-sec-open-basedir-typo-ok = The list of allowed PHP folders is written correctly
finding-sec-open-basedir-typo-ok-why = open_basedir separates its folders as it should, so each entry works.
finding-sec-permissions-ok = The permissions are tight
finding-sec-permissions-ok-why = The web server can only change what { -nc } needs, and others cannot read the files.
finding-sec-redis-password-ok = Redis has a password
finding-sec-redis-password-ok-why = Other programs on the NAS cannot read the cache and the sessions.
finding-sec-trusted-domains-ok = The address is a trusted domain
finding-sec-trusted-domains-ok-why = { -nc } answers at the address it is set up for.
finding-upd-background-mode-ok = Background jobs are set to cron
finding-upd-background-mode-ok-why = { -nc } leaves its maintenance to the task in { -dsm }.
finding-upd-cron-task-ok = The task for background jobs is there and runs
finding-upd-cron-task-ok-why = { -dsm } starts the maintenance of { -nc } regularly.
finding-upd-eadir-ok = No @eaDir folders in the program folder
finding-upd-eadir-ok-why = The indexing of { -dsm } left nothing there that the integrity check would report.
finding-upd-fpm-redis-ok = The PHP profile loads the redis extension
finding-upd-fpm-redis-ok-why = The PHP of the website can reach Redis.
finding-upd-integrity-ok = The integrity check found nothing
finding-upd-integrity-ok-why = The files in the program folder are those of the release.
finding-upd-nc-config-ok = The settings of { -nc } are as wanted
finding-upd-nc-config-ok-why = None of them has changed.
finding-upd-php-cli-ok = PHP for occ and background jobs has its values
finding-upd-php-cli-ok-why = The values of the command line are as wanted.
finding-upd-php-profile-lost-ok = The PHP profile has all its values
finding-upd-php-profile-lost-ok-why = Memory limit, upload size and the others are still in the profile of Web Station.
finding-upd-redis-extension-list-ok = Web Station offers the redis extension
finding-upd-redis-extension-list-ok-why = Saving the PHP profile there does not lose redis.
finding-upd-sysctl-ok = The kernel values are set
finding-upd-sysctl-ok-why = They were not lost in an update of { -dsm }.

# Manager for Nextcloud: deutsche Texte. Fehlende Texte kommen aus dem englischen Katalog.

-app = Manager for Nextcloud
-nc = Nextcloud
-quickconnect = QuickConnect
-dsm = DSM

app-name = { -app }
app-tagline = { -nc } auf Ihrem Synology-NAS einrichten, betreiben und pflegen.
unofficial = Unabhängiges Projekt. Nicht verbunden mit der Synology Inc. oder der Nextcloud GmbH.

## Navigation

nav-label = Bereiche
nav-overview = Übersicht
nav-performance = Leistung
nav-database = Datenbank
nav-security = Sicherheit
nav-logs = Protokolle
nav-after-update = Nach DSM-Updates
nav-expert = Experte
nav-install = Neue Installation
nav-update = { -nc } aktualisieren
nav-backups = Änderungen und Rückgängig
nav-move = Umzug auf ein neues NAS
nav-diagnostics = Diagnosebericht
nav-devices = Geräte und Fernzugriff
nav-activity = Aktivität
nav-settings = Manager-Einstellungen
nav-instance = Installation
nav-tools = Werkzeuge
nav-manager = Manager

## Allgemeine Wörter

action-check = Jetzt prüfen
action-check-deep = Gründlich prüfen
action-fix = Beheben
action-details = Details
action-hide = Ausblenden
action-apply = Änderungen ausführen
action-cancel = Abbrechen
action-close = Schließen
action-back = Zurück
action-next = Weiter
action-start = Starten
action-retry = Erneut versuchen
action-resume = Fortsetzen
action-undo = Diese Änderungen rückgängig machen
action-apply-profile = Soll-Zustand umsetzen
action-save = Speichern
action-adopt = Übernehmen (ändert nichts)
welcome-title = Los geht's
welcome-text = Der Manager hat auf diesem NAS noch kein { -nc } gefunden. Haben Sie schon eines, oder soll der Manager eines einrichten?
welcome-existing = Ich habe schon { -nc }
welcome-existing-text = Der Manager sucht es und übernimmt es so, wie es ist: Nichts ändert sich. Verbesserungen werden danach einzeln angeboten.
welcome-where-web = im web-Ordner, zum Beispiel /volume1/web/nextcloud
welcome-where-docker = im Container Manager (offizielles Image oder All-in-One)
welcome-where-other = in einem anderen Ordner: unten angeben
welcome-folder = Ordner der Installation
welcome-folder-hint = Der Ordner mit occ und config/config.php oder ein Ordner darüber.
welcome-folder-search = Dort suchen
welcome-nothing-found = An den üblichen Orten wurde kein { -nc } gefunden. Geben Sie seinen Ordner an oder richten Sie ein neues ein.
welcome-nothing-in-folder = In diesem Ordner und den Ordnern direkt darunter ist kein { -nc }. Gesucht ist der Ordner mit occ und config/config.php.
welcome-new = { -nc } neu einrichten
welcome-new-text = Der Assistent stellt ein paar Fragen, zeigt, was er tun wird, und installiert { -nc } mit Web Station oder im Container Manager.
improve-heading = Verbesserungen
improve-text = Wo die Installation von der Empfehlung des Managers abweicht. Jede wird einzeln angewendet, mit einer Vorschau genau dieser Änderung, oder so gelassen.
improve-none = Keine offenen Verbesserungen: Die Installation hat die empfohlenen Einstellungen, oder Sie haben sie bewusst so gelassen.
improve-apply = Anzeigen und anwenden
improve-adjust-text = Der empfohlene Wert ist eingetragen. Passt er nicht zu Ihrer Umgebung, ändern Sie ihn; es gelten dieselben Prüfungen wie auf der Einstellungsseite, und die Vorschau zeigt genau die Änderung.
improve-new-value = Neuer Wert
improve-preview = Vorschau anzeigen
value-added = Kommt dazu
value-removed = Fällt weg
value-order-only = Nur die Reihenfolge ändert sich.
improve-title = Verbesserung
improve-open = Verbesserungen ansehen
improve-kept = { $count ->
    [one] Eine Einstellung bleibt, wie Sie entschieden haben.
   *[other] { $count } Einstellungen bleiben, wie Sie entschieden haben.
}
value-as-found = wie vorgefunden
value-not-set = nicht gesetzt
value-source = aus { $file }
difference-extension = Fehlende Erweiterungen
difference-cron-task = DSM-Aufgabe
difference-cron-command = PHP-Version der Aufgabe
difference-cron-mail = E-Mail bei Fehlern
difference-web-favicon = Weiterleitungen für das Website-Symbol
difference-web-protected = Private Ordner von { -nc } gesperrt
value-managed = wie vom Manager empfohlen
label-output-buffering = Ausgabepuffer
label-open-basedir = Ordner, die PHP öffnen darf (open_basedir)
label-kept-php-ini = Weitere PHP-Werte
label-kept-nextcloud = Weitere { -nc }-Werte
label-leave-php-cli = PHP für occ und Hintergrundjobs
label-leave-web-conf = Webserver-Einstellungen des Managers
label-leave-sysctl = Kernelwerte für Redis und viele Verbindungen
label-leave-cron = DSM-Aufgabe für Hintergrundjobs
label-hsts = HSTS am Portal
improve-why-kept-open-basedir = Die Ordner, die PHP öffnen darf. Ein fehlender Doppelpunkt oder Ordner lässt Funktionen scheitern; der Manager setzt die Liste aus den Ordnern der Installation zusammen.
improve-why-kept-php-ini = PHP-Werte, die der Manager sonst setzen würde (zum Beispiel OPcache oder Sitzungssperren). Ihre Werte funktionieren; die des Managers sind auf { -nc } abgestimmt.
improve-why-kept-nextcloud-unset = Werte, die in { -nc } noch nicht gesetzt sind, etwa das Wartungsfenster oder wie lange Aktivitäten aufbewahrt werden. Die Vorschau zeigt jeden einzelnen, bevor er gesetzt wird.
improve-why-kept-leave-php-cli = Der Manager schreibt eine eigene Datei für occ und Hintergrundjobs mit APCu, Redis und genug Speicher. Erweiterungen, die eine andere Datei schon lädt, werden nicht doppelt geladen.
improve-why-kept-leave-web-conf = Ein Block für Apache oder nginx mit Worker-Grenzen und Zeitlimits. Er gilt für alle Webseiten des NAS, nicht nur für { -nc }.
improve-why-kept-leave-sysctl = Kernelwerte, die Redis und vielen Verbindungen helfen. Sie gelten für das ganze NAS. Eigene Zeilen, die schon passen, bleiben und werden nicht doppelt geschrieben.
improve-why-kept-leave-cron = Der Manager führt Hintergrundjobs mit einer eigenen DSM-Aufgabe und dem richtigen PHP aus. Ihre Aufgabe läuft weiter, wenn Sie sie behalten.
error-path-invalid = Der Ordner muss auf einem Volume liegen, zum Beispiel /volume1/web/nextcloud.
audit-keep = Eine Einstellung so gelassen
review-advised = Ändern empfohlen
review-useful = Kann sinnvoll sein
review-optional = Nur bei Bedarf
review-why-advised = Betrifft Stabilität oder Datensicherheit: Die Empfehlung vermeidet ein bekanntes Problem.
review-why-useful = Betrifft Geschwindigkeit oder Platz. Eine Änderung lohnt sich, wenn die Installation träge wirkt oder an Grenzen stößt.
review-why-optional = Geschmacks- oder Komfortsache. Behalten Sie es, wenn es zu Ihnen passt.
review-higher = Ihr Wert ist größer als die Empfehlung: Kein Handlungsbedarf, solange das NAS den Speicher hat.
review-keep = So lassen
action-download = Herunterladen
action-delete = Löschen
action-revoke = Widerrufen
action-copy = Kopieren
action-confirm = Bestätigen
action-refresh = Aktualisieren
action-setup-helper = Verwaltung erlauben
action-setup-helper-unsigned = Dieses Programm trotzdem erlauben
action-discover = Erneut suchen
loading = Wird geladen …
working = Wird ausgeführt …
none = Keine
yes = Ja
no = Nein
unknown = Unbekannt
on = An
off = Aus
just-now = gerade eben
minutes-ago = { $count ->
    [one] vor einer Minute
   *[other] vor { $count } Minuten
}
hours-ago = { $count ->
    [one] vor einer Stunde
   *[other] vor { $count } Stunden
}
days-ago = { $count ->
    [one] vor einem Tag
   *[other] vor { $count } Tagen
}
current-value = Jetzt
wanted-value = Empfohlen
group-performance = Leistung
group-database = Datenbank
group-security = Sicherheit
group-logs = Protokolle
group-after_update = Nach DSM-Updates
group-expert = Experte

## Kennzahlen

stat-opcache = PHP-Code-Cache (OPcache)
stat-hit-rate = Cache-Treffer
stat-interned = PHP-Zeichenketten
stat-apcu = Speicher-Cache (APCu)
stat-redis = Redis-Speicher
db-table = Tabelle
db-size = Größe

## Zustand

health-good = Alles in Ordnung
health-attention = Braucht Aufmerksamkeit
health-problem = Problem
health-unknown = Noch nicht geprüft
severity-critical = Problem
severity-warning = Warnung
severity-info = Hinweis
severity-ok = In Ordnung
counts = { $critical ->
    [one] 1 Problem
   *[other] { $critical } Probleme
} · { $warning ->
    [one] 1 Warnung
   *[other] { $warning } Warnungen
} · { $info ->
    [one] 1 Hinweis
   *[other] { $info } Hinweise
}
checked-at = Geprüft { $when }
never-checked = Noch nie geprüft

## Übersicht

overview-title = Ihre { -nc }
overview-searching = Installationen auf Ihrem NAS werden gesucht. Sie erscheinen hier, sobald sie gefunden sind.
overview-install = { -nc } einrichten
overview-not-adopted = Gefunden, noch nicht übernommen
overview-not-adopted-text = Beim Übernehmen werden die aktuellen Einstellungen zum Soll, auf dem NAS ändert sich nichts. Danach listet die Übersicht Verbesserungen auf, und Sie entscheiden einzeln.
overview-aio = { -nc } All-in-One verwaltet sich selbst. Der Manager zeigt hier nur den Zustand.
overview-version = { -nc } { $version }
overview-maintenance = Der Wartungsmodus ist an
overview-kind-native = Web Station
overview-kind-docker = Container Manager
overview-kind-aio = All-in-One
overview-ok-list = Was in Ordnung ist
overview-ok-count = { $count ->
    [one] Eine Prüfung bestanden
   *[other] { $count } Prüfungen bestanden
}
overview-drift = Abweichungen nach dem letzten DSM- oder PHP-Update
overview-drift-none = Seit der letzten Prüfung ist nichts abgewichen.

## Helfer

helper-title = Dem Manager Änderungen erlauben
helper-text = Änderungen an Web Station, PHP, Webserver, Rechten und Kernel brauchen Administratorrechte. Dafür startet eine DSM-Aufgabe einen kleinen Helfer als root. Er nimmt nur Aufträge aus einer festen Liste an und wird vor jedem Start geprüft. { -dsm } fragt beim Anlegen einmal nach Ihrem Passwort.
helper-ready = Der Helfer ist bereit.
helper-missing = Der Helfer ist noch nicht eingerichtet. Bis dahin zeigt der Manager nur, was er zuvor gelesen hat.
helper-needs-approval = Das Paket wurde aktualisiert. Bitte bestätigen Sie den neuen Helfer einmal.
helper-not-running = Der Helfer ist eingerichtet, antwortet aber nicht. Ein Neustart des NAS oder eine erneute Bestätigung hilft.
helper-created = Der Helfer ist eingerichtet.
helper-unsigned = Dieses Helferprogramm trägt keine Release-Signatur: Es ist ein Entwicklungsbuild oder eine veränderte Datei. Wenn Sie es erlauben, läuft genau dieses Programm als root. Fahren Sie nur fort, wenn Sie es selbst gebaut oder installiert haben. Fingerabdruck (SHA-256): { $hash }
helper-password = Ihr { -dsm }-Passwort
helper-otp = Code der 2-Faktor-Authentifizierung (falls genutzt)
helper-only-dsm = Richten Sie den Helfer im { -dsm }-Fenster des Pakets ein oder mit einer App, die mit Ihrem { -dsm }-Konto angemeldet ist.

## Bestätigung

stepup-title = Mit Ihrem Passwort bestätigen
stepup-text = Diese Änderung ist wichtig. Bitte bestätigen Sie sie mit Ihrem { -dsm }-Passwort.
stepup-password = Passwort
stepup-otp = Code der 2-Faktor-Authentifizierung
stepup-otp-hint = Nur nötig, wenn Ihr Konto die 2-Faktor-Authentifizierung nutzt.
stepup-ok = Für fünf Minuten bestätigt.

## Befunde

group-not-adopted = Knöpfe zum Ändern erscheinen, sobald Sie diese Installation auf der Übersicht übernehmen.
findings-empty = Hier ist nichts zu tun.
findings-fixable = Lässt sich automatisch beheben
findings-manual = Braucht Ihre Entscheidung
finding-why = Warum das wichtig ist
fix-preview-title = Was sich ändert
fix-preview-text = Noch hat sich nichts geändert. Vorher wird jede Datei gesichert; Sie können die Änderungen danach rückgängig machen.
fix-preview-empty = Alles passt bereits. Es gibt nichts zu ändern.
fix-preview-maintenance = { -nc } geht während der Änderungen kurz in den Wartungsmodus.
fix-done = Erledigt. Die Änderungen stehen unter „Änderungen und Rückgängig“.
fix-failed = Die Änderung hat nicht geklappt. Es blieb nichts halb fertig: Der Wartungsmodus ist wieder aus. Details stehen unten.

## Aufträge

job-title-discover = { -nc } wird gesucht
job-title-check = Prüfung
job-title-apply = Änderungen werden ausgeführt
job-title-restore = Wiederherstellung
job-title-move-export = Umzugspaket wird erstellt
job-title-update = { -nc } wird aktualisiert
job-title-install = { -nc } wird eingerichtet
job-title-diagnostics = Diagnosebericht wird erstellt
job-title-drift = Abweichungen werden geprüft
job-state-queued = Wartet
job-state-running = Läuft
job-state-paused = Angehalten
job-state-done = Fertig
job-state-failed = Fehlgeschlagen
job-state-cancelled = Abgebrochen
job-paused-text = Der Auftrag hat beim markierten Schritt angehalten. Sie können ihn dort fortsetzen.
job-log = Details anzeigen

## Einrichtungsassistent

install-title = { -nc } einrichten
install-step-way = Art
install-step-address = Adresse
install-step-storage = Speicher
install-step-template = Einstellungen
install-step-account = Konto
install-step-summary = Zusammenfassung
install-way-native = Mit Web Station (empfohlen)
install-way-native-text = { -nc } läuft in der Web Station von { -dsm } mit PHP-FPM; Datenbank und Cache laufen im Container Manager und sprechen nur über lokale Sockets. Schnell und einfach zu sichern.
install-way-docker = Im Container Manager
install-way-docker-text = Alles läuft in Containern mit dem offiziellen Image. Gut, wenn Sie Docker kennen; Updates tauschen das Image aus.
install-web-server = Webserver
install-web-apache = Apache (empfohlen, liest die .htaccess von Nextcloud)
install-web-nginx = nginx (der Manager schreibt die Sicherheitsregeln)
install-hostname = Adresse Ihrer { -nc }
install-hostname-hint = Zum Beispiel cloud.example.com. Sie braucht einen DNS-Eintrag, der auf Ihr NAS zeigt, und ein Zertifikat in { -dsm }.
install-webroot = Programmordner
install-data = Datenordner
install-data-hint = Außerhalb des Programmordners. Ein neuer Ordner direkt auf einem Volume wird ein freigegebener Ordner, damit Hyper Backup ihn sieht.
install-project = Ordner für Datenbank und Cache
install-backups = Ordner für Sicherungen
install-template = Ausgangspunkt
install-template-hint = Jeder Wert lässt sich später ändern.
install-admin = Administratorkonto von { -nc }
install-admin-user = Benutzername
install-admin-password = Passwort
install-admin-password-hint = Mindestens 10 Zeichen. Es wird einmal verwendet und nicht gespeichert.
install-admin-email = Mailadresse (für den Mailtest)
install-summary-text = Der Manager legt jetzt die Ordner, die Container für Datenbank und Cache, das PHP-Profil und den Webdienst an, lädt { -nc } herunter und prüft die Prüfsumme, installiert es und setzt alle empfohlenen Einstellungen.
install-start = Jetzt einrichten

## Vorlagen

template-recommended = Empfohlen
template-recommended-why = Erprobte Werte für ein NAS mit 8 GB Arbeitsspeicher oder mehr.
template-lean = Sparsam
template-lean-why = Für wenig Arbeitsspeicher, zum Beispiel ARM-Modelle mit 1 oder 2 GB.
template-many-users = Viele Nutzer
template-many-users-why = Mehr PHP-Worker, Datenbankverbindungen und Cache für viele Nutzer und Geräte gleichzeitig.
template-custom = Eigene
template-custom-why = Ihre eigenen Werte.

## Update

update-title = { -nc } aktualisieren
update-current = Installierte Version
update-next = Nächste Hauptversion
update-none = Keine neuere Hauptversion bekannt. Kleine Updates werden genauso installiert.
update-text = Der Manager schaltet den Wartungsmodus ein, sichert die Datenbank, gibt dem Updater die nötigen Rechte, aktualisiert Version für Version, repariert die Datenbank, zieht die Rechte wieder an, entfernt @eaDir-Ordner, prüft die Dateien und schaltet den Wartungsmodus aus.
update-backup = Vorher die Datenbank sichern
update-start = Jetzt aktualisieren
update-blocker-php = Die PHP-Version passt nicht zur nächsten { -nc }-Version. Installieren Sie zuerst ein neueres PHP-Paket und wählen Sie es in den Experteneinstellungen.
update-blocker-database = Die Datenbank ist für die nächste { -nc }-Version zu alt.
update-blocker-docker = Container-Installationen werden aktualisiert, indem Sie in den Experteneinstellungen die Image-Version ändern.

## Sicherungen

backups-title = Änderungen und Rückgängig
backups-text = Vor jeder Änderung sichert der Manager die Dateien und Einstellungen, die er ändert. Sie können zu diesem Stand zurückkehren.
backups-empty = Noch keine Änderungen.
backups-items = { $count ->
    [one] ein Eintrag
   *[other] { $count } Einträge
}
backups-restore-confirm = Zum Stand vor dieser Änderung zurückkehren? Spätere Änderungen an denselben Dateien gehen verloren.

## Umzug

move-title = Umzug auf ein neues NAS
move-text = Ein Umzugspaket enthält alles, was diese { -nc } braucht, um auf einem anderen Synology-NAS genau wie vorher zu laufen, außer dem Datenordner. Die Installation läuft weiter, während das Paket entsteht; an ihr ändert sich nichts. Das Einrichten aus dem Paket auf dem neuen NAS kommt mit einer späteren Version; bis dahin ist das Paket auch eine verschlüsselte Sicherung der kompletten Konfiguration.
move-contains-title = Was im Paket ist
move-contains-config = config.php mit allen Geheimnissen (Instanz-ID, Passwort-Salt, Secret, Datenbank- und Redis-Passwörter), das Soll des Managers und seine gespeicherten Passwörter
move-contains-web = Dienst, Portal und PHP-Profil von Web Station, so wie Web Station sie hat, die PHP-, Webserver- und Kernel-Einstellungen des Managers, seine Datenbank- und Redis-Container und die Aufgabe für Hintergrundjobs
move-contains-program = Der Programmordner mit allen Apps und Themes, damit das neue NAS genau dieselben Versionen bekommt
move-contains-database = Ein konsistenter Abzug der Datenbank
move-contains-inventory = Zählwerte und Prüfsummen des Datenordners, um ihn auf dem neuen NAS zu prüfen
move-not-data = Der Datenordner ist nicht im Paket: Ziehen Sie ihn mit Snapshot Replication, rsync oder Hyper Backup um. Auch der Cache von Redis und die Browser-Sitzungen ziehen nicht mit.
move-native-only = Umzugspakete gibt es für Installationen in Web Station und für Container-Installationen, die der Manager eingerichtet hat. Nextcloud All-in-One hat für einen Umzug seine eigene Sicherung.
move-create-title = Umzugspaket erstellen
move-target = Ordner für das Paket
move-target-hint = Ein freigegebener Ordner auf einem Volume, außerhalb von Programm- und Datenordner. Das Paket bekommt darin einen eigenen Ordner, lesbar für Administratoren.
move-own-passphrase = Eigene Passphrase verwenden
move-passphrase = Passphrase
move-passphrase-repeat = Passphrase wiederholen
move-passphrase-rule = Mindestens { $min } Zeichen, keine Leerzeichen am Anfang oder Ende, beide Eingaben gleich.
move-passphrase-make = Passphrase erzeugen
move-passphrase-copy = Kopieren
move-passphrase-copied = Kopiert
move-passphrase-warning = Alle Teile des Pakets mit Geheimnissen werden mit dieser Passphrase verschlüsselt. Der Manager speichert sie nicht: Ohne sie lässt sich das Paket nicht öffnen. Bewahren Sie sie getrennt vom Paket auf, zum Beispiel in einem Passwort-Manager.
move-passphrase-noted = Ich habe die Passphrase aufbewahrt
move-create = Paket erstellen
backup-title = Regelmäßige Konfigurationssicherung
backup-text = Erstellt alle paar Tage ein Umzugspaket dieser Installation: alles außer dem Datenordner. Es wird für einen öffentlichen Schlüssel verschlüsselt, sodass der Manager Sicherungen erstellen, aber nicht öffnen kann. Sichern Sie den Datenordner mit Hyper Backup oder Snapshot Replication.
backup-enabled = Regelmäßig sichern
backup-target = Ordner für die Sicherungen
backup-days = Alle … Tage
backup-hour = Um … Uhr
backup-keep = Aufzuhebende Sicherungen
backup-recipient = Öffentlicher Schlüssel
backup-recipient-hint = Ein quantensicherer age-Schlüssel, der mit age1pq1 beginnt (etwa 2000 Zeichen). Erzeugen Sie hier ein neues Paar oder tragen Sie einen eigenen ein.
backup-key-make = Schlüsselpaar erzeugen
backup-key-copy = Geheimen Schlüssel kopieren
backup-key-warning = Das ist der geheime Schlüssel. Er wird nur jetzt angezeigt und nirgends auf diesem NAS gespeichert. Ohne ihn lässt sich keine Sicherung öffnen. Bewahren Sie ihn getrennt vom NAS auf, zum Beispiel in einem Passwort-Manager.
backup-key-noted = Ich habe den geheimen Schlüssel aufbewahrt
backup-save = Speichern
backup-saved = Gespeichert.
backup-run = Jetzt sichern
backup-remove = Regelmäßige Sicherung beenden
backup-remove-confirm = Die regelmäßige Sicherung beenden? Bisherige Sicherungen bleiben.
backup-last = Letzte Sicherung: { $date }
backup-none-yet = Noch keine Sicherung. Die erste entsteht zur gewählten Stunde.
backup-failed = Die Sicherung vom { $date } ist fehlgeschlagen: { $reason }
move-kind-scheduled = regelmäßige Sicherung
move-passphrase-or-key = Passphrase oder geheimer Schlüssel
move-list-title = Umzugspakete
move-empty = Noch keine Umzugspakete.
move-nextcloud = { -nc } { $version }
move-kind-trial = Probe (Installation lief weiter)
move-kind-final = Endstand
move-complete = vollständig
move-incomplete = unvollständig
move-missing = nicht gefunden
move-delete-confirm = Dieses Umzugspaket löschen? Es lässt sich nicht wiederherstellen.
move-inspect-title = Paket auf diesem NAS prüfen
move-inspect-text = Öffnet jeden Teil eines Umzugspakets mit seiner Passphrase, prüft, dass nichts fehlt oder verändert ist, und vergleicht, was die Installation braucht, mit diesem NAS. Noch wird nichts eingerichtet oder geändert; das ist der nächste Schritt. Kopieren Sie den Paketordner zuerst auf dieses NAS, zum Beispiel mit der File Station.
move-inspect-dir = Paketordner
move-inspect-start = Paket prüfen
move-inspect-fits = Das Paket ist vollständig, und dieses NAS hat, was es braucht.
move-inspect-problems = { $count ->
    [one] Eine Sache muss auf diesem NAS zuerst behoben werden.
   *[other] { $count } Dinge müssen auf diesem NAS zuerst behoben werden.
}
move-inspect-holds = Was im Paket ist
move-inspect-made = Erstellt
move-inspect-nextcloud = Versionen
move-inspect-hostname = Adresse
move-inspect-paths = Ordner
move-inspect-web = Webserver und PHP-Profil
move-inspect-program = Programm
move-inspect-program-value = { $files } Dateien, { $links } Links, { $size }, { $apps } Apps
move-inspect-database = Datenbankabzug
move-inspect-data = Datenordner (nicht im Paket)
move-inspect-data-value = { $files } Dateien, { $size }
move-inspect-secrets = Geheimnisse (nur Namen)
move-inspect-extra = Container, Einstellungen und Aufgaben
move-state-ok = passt
move-state-info = Hinweis
move-state-warning = prüfen
move-state-critical = fehlt
move-check-image = Nextcloud läuft im Container-Image { $image }. Der Import prüft, dass das Image auf diesem NAS nicht älter ist als die Installation.
move-check-php = PHP { $version } ist als Paket installiert und Web Station bekannt.
move-check-web-station = Web Station ist installiert.
move-check-apache = Apache HTTP Server 2.4 ist installiert (die Installation nutzt Apache).
move-check-nginx-rules = Die Installation nutzt eigene nginx-Regeln. Sie sind nicht im Paket: Der Import schreibt die Regeln des Managers für { -nc }; ergänzen Sie Ihre eigenen danach wieder.
move-check-mariadb10-package = Das Paket MariaDB 10 von Synology ist installiert (die Datenbank der Installation läuft darin).
move-check-mariadb10-login = Der Import legt in MariaDB 10 die Datenbank { $name } und ihren Benutzer { $user } an. Dafür fragt er einmal nach dem root-Passwort von MariaDB; lassen Sie es weg, wenn Sie beide selbst mit dem Passwort aus config.php angelegt haben.
move-check-mariadb10-restart = Das Paket enthält Einstellungen für MariaDB 10. Sie werden übernommen, wenn es hier noch keine des Managers gibt; starten Sie MariaDB 10 danach im Paket-Zentrum neu.
move-check-redis-package = Das Redis-Paket von SynoCommunity ist installiert (die Installation nutzt es).
move-check-redis-package-own = Sie haben das Redis-Paket auf dem alten NAS selbst eingerichtet. Geben Sie ihm hier vor dem Import denselben Socket und dasselbe Passwort.
move-check-container-manager = Container Manager ist installiert (für die Datenbank- und Redis-Container des Managers).
move-check-volume = Der Ordner { $path } braucht Volume { $volume }.
move-check-space = Platz auf { $volume } für Programm und Datenbank: { $need } nötig, { $free } frei.
move-check-data-space = Platz auf { $volume } für den Datenordner: { $need } nötig, { $free } frei.
move-check-webroot-taken = Auf diesem NAS gibt es schon eine Installation in { $path }.
move-check-hostname-taken = Die Adresse { $hostname } nutzt schon eine Installation auf diesem NAS.
move-check-architecture = Das Paket stammt von einem { $from }-NAS, dieses ist { $to }. Programme und Datenbankabzug funktionieren auf beiden.
move-check-program-refused = { $count } Einträge des Programmordners würden abgelehnt (Links aus dem Ordner heraus oder Spezialdateien). Das Paket wurde möglicherweise verändert.
move-check-data-marker = Der Datenordner hatte beim Erstellen des Pakets keine Markierungsdatei von Nextcloud.
move-check-own-containers = Datenbank und Redis laufen in einem eigenen Compose-Projekt ({ $path }). Kopieren Sie dieses Projekt ohne seinen Datenbank-Ordner auf dieses NAS und starten Sie es zuerst mit leerer Datenbank; der Import füllt dann die Datenbank.
move-check-data-folder = Ziehen Sie den Datenordner { $path } ({ $files } Dateien, { $bytes }) selbst um, mit Snapshot Replication, rsync oder Hyper Backup, an denselben Pfad.
move-check-certificate = Nehmen Sie das Zertifikat für { $hostname } mit (in DSM exportieren und importieren) oder holen Sie ein neues, und leiten Sie die Adresse beim Umschalten auf dieses NAS.
job-title-config-backup = Regelmäßige Konfigurationssicherung
step-backup-surplus = Überzählige Sicherungen entfernen
step-move-open = Jeden Teil öffnen und prüfen
step-move-compare = Mit diesem NAS vergleichen
job-title-move-inspect = Umzugspaket wird geprüft
error-backup-key-invalid = Das ist kein öffentlicher quantensicherer age-Schlüssel. Er beginnt mit age1pq1; prüfen Sie, ob er vollständig kopiert ist.
error-backup-plan-missing = Für diese Installation gibt es keine regelmäßige Sicherung.
error-move-package-invalid = Das ist kein Paketordner. Er heißt ncm-move- und eine Zahl, zum Beispiel /volume1/backup/ncm-move-1766000000.
error-move-passphrase = Die Passphrase oder der geheime Schlüssel öffnet das Paket nicht.
error-move-package-missing = Der Paketordner wurde nicht gefunden.
error-move-manifest-missing = Der Ordner hat keine manifest.json; er ist kein vollständiges Umzugspaket.
error-move-manifest-invalid = Die manifest.json des Pakets lässt sich nicht lesen.
error-move-manifest-changed = Die manifest.json passt nicht zum verschlüsselten Paket. Sie wurde verändert oder gehört zu einem anderen Paket.
error-move-format-newer = Das Paket stammt von einer neueren Version des Managers. Aktualisieren Sie zuerst den Manager auf diesem NAS.
error-move-parts = Dem Paket fehlen Teile, oder sein Manifest ist beschädigt.
error-move-part-missing = Ein Teil des Pakets fehlt. Kopieren Sie den ganzen Ordner noch einmal.
error-move-part-changed = Ein Teil des Pakets weicht von dem ab, was geschrieben wurde. Kopieren Sie den ganzen Ordner noch einmal.
error-move-part-damaged = Ein Teil des Pakets ist beschädigt. Kopieren Sie den ganzen Ordner noch einmal.
error-move-part-invalid = Ein Teil des Pakets ist keine verschlüsselte Datei eines Umzugspakets.
move-fetch-title = Vom alten NAS holen
move-fetch-text = Koppeln Sie dieses NAS mit dem alten, lassen Sie dort ein Paket erstellen und kopieren Sie es hierher, ohne es selbst zu tragen. Auf dem alten NAS muss der Fernzugriff an sein; die Kopplung gilt höchstens sieben Tage und endet, wenn Sie das alte NAS hier vergessen. Der Datenordner zieht weiter mit Snapshot Replication, rsync oder Hyper Backup um.
move-fetch-pairing = Kopplungscode des alten NAS
move-fetch-pairing-hint = Auf dem alten NAS: Geräte und Fernzugriff › { devices-pair }: den Kopplungstext kopieren und hier einfügen.
move-fetch-pair = Mit dem alten NAS koppeln
move-fetch-forget = Vergessen
move-fetch-not-revoked = Das alte NAS hat das Ende der Kopplung nicht bestätigt. Sie endet dort mit ihrem Ablauf; Sie können sie auch im Fenster des alten NAS unter Geräte und Fernzugriff widerrufen.
move-fetch-forget-confirm = Das alte NAS vergessen? Die Kopplung endet auch dort.
move-fetch-instance = Installation auf dem alten NAS
move-fetch-no-instance = Das alte NAS hat keine Installation in Web Station, die der Manager kennt.
move-fetch-packages = Pakete auf dem alten NAS
move-fetch-local-target = Ordner auf diesem NAS für das Paket
move-fetch-start = Hierher kopieren
move-fetch-remote-title = Neues Paket auf dem alten NAS erstellen
move-fetch-remote-text = Das alte NAS erstellt das Paket selbst und fragt nach seinem eigenen Passwort; es wird durchgereicht und hier nicht gespeichert. Bewahren Sie die Passphrase auf: Sie wird zum Prüfen und Einrichten des Pakets gebraucht.
move-fetch-remote-target = Ordner auf dem alten NAS
move-fetch-remote-password = Passwort des Kontos auf dem alten NAS
move-fetch-remote-code = Bestätigungscode auf dem alten NAS (falls genutzt)
move-received-title = Auf dieses NAS geholte Pakete
move-received-check = Prüfen
devices-pair-nas-text = Derselbe Text wie im QR-Code, zum Kopieren von Hand. Auch ein neues NAS, das eine Installation übernimmt, koppelt sich damit: Fügen Sie ihn auf der Seite „Umzug auf ein neues NAS“ des neuen NAS ein.
job-title-move-fetch = Umzugspaket wird kopiert
step-move-fetch = { $file } kopieren
step-move-fetch-check = Prüfen, ob das Paket vollständig ist
audit-move-source-add = Für einen Umzug mit einem alten NAS gekoppelt
audit-move-source-remove = Altes NAS vergessen
audit-move-source-step-up = Passwort auf dem alten NAS bestätigt
audit-move-source-export = Paket auf dem alten NAS erstellt
audit-move-fetch = Kopieren eines Umzugspakets gestartet
error-move-source-code = Der Text ist kein Kopplungscode eines NAS. Kopieren Sie ihn noch einmal vom alten NAS.
error-move-source-pin = Das alte NAS zeigt nicht das Zertifikat, das sein Kopplungscode nennt. Erzeugen Sie dort einen neuen Code und prüfen Sie, ob Sie das richtige NAS erreichen.
error-move-source-unreachable = Das alte NAS ist nicht erreichbar. Ist es an, und ist dort der Fernzugriff an?
error-move-source-protocol = Das alte NAS gab eine Antwort, die dieses NAS nicht versteht. Laufen beide mit derselben Version des Managers?
error-move-source-error = Das alte NAS hat die Anfrage abgelehnt ({ $remote }).
error-move-source-key = Der Schlüssel dieser Kopplung fehlt. Vergessen Sie das alte NAS und koppeln Sie neu.
error-move-source-step-up-required = Bestätigen Sie zuerst das Passwort des alten NAS.
error-move-offset = Ein Stück des Pakets kam in falscher Reihenfolge. Starten Sie das Kopieren noch einmal; es geht dort weiter, wo es stehen blieb.
error-move-data = Ein Stück des Pakets ließ sich nicht lesen.
move-import-title = Probe-Import
move-import-text = Richtet die Installation auf diesem NAS aus dem Paket ein, mit denselben Ordnern und derselben Adresse: Geheimnisse und Container des Managers, PHP, Programm, config.php, Datenbank, Dienst und Portal von Web Station. Sie bleibt im Wartungsmodus und bekommt keine Aufgabe für Hintergrundjobs, damit das alte NAS weiter bedient. Der Datenordner muss schon auf diesem NAS liegen (für eine Probe reicht eine frühere Kopie). Ein späterer Import eines neueren Pakets ersetzt, was dieser angelegt hat.
move-import-final-title = Endstand einrichten
move-import-final-text = Richtet die Installation aus dem Endstand ein und schaltet sie mit ihrer Aufgabe für Hintergrundjobs online. Der Datenordner muss genau zum Paket passen. Leiten Sie danach die Adresse auf dieses NAS.
move-database-root = Passwort von root in MariaDB 10 auf diesem NAS
move-database-root-text = Wird einmal benutzt, um Datenbank und Benutzer anzulegen, und nicht gespeichert. Leer lassen, wenn es beide schon gibt.
move-import-confirm = { $path } soll auf diesem NAS eingerichtet werden
move-import-start = Probe-Import starten
move-import-final-start = Einrichten und online schalten
job-title-move-discard = Probe wird verworfen
step-move-discard = Entfernen, was der Import angelegt hat
job-title-move-import = Einrichten aus dem Umzugspaket
step-move-data = Datenordner vergleichen
step-move-secrets = Geheimnisse übernehmen
step-move-containers = Datenbank- und Redis-Container
step-move-project = Compose-Projekt und Ordner
step-move-image = Nextcloud-Image vergleichen
step-move-app = Nextcloud starten
step-move-proxy = Reverse Proxy
step-move-php = PHP-Profil und Einstellungen
step-move-program = Programmordner entpacken
step-move-config = config.php schreiben
step-move-database = Datenbank importieren
step-move-leftovers = Nach Ordnern des alten NAS suchen
step-move-online = Wartungsmodus und Hintergrundjobs
error-move-no-profile = Das Paket enthält kein Soll des Managers. Übernehmen Sie die Installation zuerst auf dem alten NAS und erstellen Sie das Paket neu.
error-move-not-ready = Dieses NAS ist noch nicht bereit für das Paket ({ $checks }).
error-move-data-missing = Der Datenordner { $path } liegt noch nicht auf diesem NAS, oder ihm fehlt die Markierungsdatei von Nextcloud. Kopieren Sie ihn zuerst.
error-move-data-differs = Der Datenordner weicht vom Endstand ab ({ $detail }). Kopieren Sie die Änderungen seitdem und importieren Sie erneut.
error-move-secret-conflict = Auf diesem NAS liegt schon ein Geheimnis des Managers mit anderem Wert (eine andere Installation nutzt es).
error-move-profile-exists = Ein PHP-Profil dieses Namens gibt es auf diesem NAS schon.
error-move-webroot-exists = Den Ordner für das Programm gibt es schon, und er enthält Dateien, die nicht der Import angelegt hat.
error-move-webroot-parent = Der freigegebene Ordner für das Programm fehlt auf diesem NAS.
error-move-program-refused = Das Programm-Archiv enthält einen Eintrag, der den Ordner verlassen würde. Das Paket wurde möglicherweise verändert.
error-move-program-missing = Der Programmordner fehlt; der Import muss ihn zuerst entpacken.
error-move-database-not-empty = Die Datenbank auf diesem NAS ist nicht leer und wurde nicht von einem früheren Import gefüllt.
error-move-database-unreachable = Der Datenbank-Container antwortet nicht. Sind Datenbank und Redis ein eigenes Compose-Projekt, starten Sie es zuerst auf diesem NAS.
error-move-database-login = MariaDB 10 lehnt das Konto der Installation ab. Geben Sie das root-Passwort von MariaDB ein, damit der Import Datenbank und Benutzer anlegen kann, oder legen Sie beide selbst mit dem Passwort aus config.php an.
error-move-database-root-password = MariaDB 10 lehnt dieses root-Passwort ab.
error-move-database-user-exists = In MariaDB 10 gibt es schon einen Benutzer dieses Namens mit anderem Passwort (ein anderes Programm nutzt ihn). Es wurde nichts geändert.
error-move-database-password-policy = MariaDB 10 auf diesem NAS nimmt das Datenbank-Passwort der Installation nicht an (Synologys Paket verlangt Groß- und Kleinbuchstaben, Ziffern und Sonderzeichen). Geben Sie dem Datenbank-Benutzer auf dem alten NAS ein neues Passwort, tragen Sie es in config.php ein und erstellen Sie das Paket neu.
error-move-database-names = Der Name der Datenbank oder ihres Benutzers enthält Zeichen, die der Import nicht verwendet. Legen Sie beide selbst in MariaDB 10 an.
error-move-database-create = Datenbank und Benutzer ließen sich in MariaDB 10 nicht anlegen.
error-move-image-older = Das Nextcloud-Image auf diesem NAS ist älter als die Installation und würde nicht starten. Aktualisieren Sie das Image im Container Manager und importieren Sie erneut.
error-move-image-too-new = Das Nextcloud-Image auf diesem NAS ist mehr als eine Hauptversion voraus und würde nicht starten. Aktualisieren Sie zuerst Nextcloud auf dem alten NAS.
error-move-image-unreadable = Die Version des Nextcloud-Images ließ sich nicht lesen.
error-move-app-timeout = Nextcloud hat in seinem Container nicht rechtzeitig geantwortet. Sehen Sie im Container Manager in das Protokoll des Containers.
error-move-database-import = Der Import der Datenbank ist fehlgeschlagen.
error-move-database-kind = Vorerst werden nur MariaDB-Datenbanken importiert.
error-move-database-socket = Die Datenbank wird nicht über einen Socket des Manager-Containers erreicht.
error-move-database-empty = Die Datenbank eines früheren Imports ließ sich nicht leeren.
move-final = Endstand für den Umstieg
move-final-text = Schaltet bei dieser Installation den Wartungsmodus an und die Aufgaben für Hintergrundjobs aus, bevor das Paket entsteht, sodass sich nichts mehr ändert. Kopieren Sie danach die letzten Änderungen des Datenordners und richten Sie dann den Endstand auf dem neuen NAS ein.
move-final-confirm = Jetzt den Wartungsmodus einschalten? Nutzer können nicht arbeiten, bis das neue NAS online ist oder Sie die Installation hierher zurückholen.
move-unfinished-title = Ein Import ist mittendrin stehen geblieben
move-unfinished-text = Ein Probe-Import wurde nicht fertig. Importieren Sie das Paket erneut, geht es darüber weiter. Möchten Sie von vorn beginnen, entfernen Sie, was er bisher angelegt hat; der Datenordner wird nie angefasst.
move-unfinished-confirm = Entfernen, was der Import in { $path } angelegt hat? Der Datenordner bleibt.
move-unfinished-discard = Angelegtes entfernen
move-leftovers-title = Diese Einstellungen nennen noch Ordner des alten NAS
move-leftovers-text = Der Import ändert sie nicht, weil nur Sie wissen, wohin sie hier gehören. Stellen Sie sie in { -nc } richtig.
move-leftovers-external = Externer Speicher { $mount }: Ordner { $path } gibt es auf diesem NAS nicht
move-leftovers-setting = App { $app }, Einstellung { $key }
move-leftovers-accounts = App { $app }, Einstellung { $key } bei { $count } Konten
move-trial-title = Das ist eine Probe
move-trial-text = Ein Probe-Import hat diese Installation eingerichtet; sie bleibt im Wartungsmodus, und das alte NAS bedient weiter. Der Import eines neueren Pakets oder des Endstands ersetzt sie. Brauchen Sie sie nicht mehr, verwerfen Sie sie: Entfernt werden der Dienst in Web Station mit seiner Adresse, das PHP-Profil, der Programmordner, die Container des Managers aus diesem Import und der Inhalt ihrer Datenbank. Der Datenordner wird nie angefasst, ebenso wenig Passwörter und Einstellungen, die andere Installationen mitnutzen.
move-trial-confirm = Die Probe in { $path } entfernen. Auch Dateien, die ich in ihren Programmordner gelegt habe, gehen verloren.
move-trial-discard = Probe verwerfen
move-moved-title = Umgezogen am { $date }
move-moved-text = Der Endstand dieser Installation wurde erstellt: Sie bleibt hier im Wartungsmodus, ihre Hintergrundjobs sind aus, und der Manager ändert nichts an ihr. Wenn der Umzug nicht stattfindet, holen Sie sie zurück; Änderungen auf dem neuen NAS seitdem sind hier nicht vorhanden.
move-back = Hierher zurückholen
move-back-confirm = Hier den Wartungsmodus aus- und die Hintergrundjobs wieder einschalten? Tun Sie das nur, wenn das neue NAS nicht genutzt wird, sonst gehen dessen Änderungen verloren.
audit-backup-plan = Regelmäßige Sicherung geändert
audit-backup-plan-delete = Regelmäßige Sicherung beendet
audit-config-backup = Regelmäßige Sicherung gestartet
audit-move-export-final = Endstand eines Umzugs erstellt
audit-move-discard = Probe verworfen
audit-move-back = Installation nach einem Umzug zurückgeholt
error-move-installation-live = Diese Installation stammt aus einem Endstand und ist in Betrieb. Kein Import ersetzt sie; es wurde nichts geändert.
error-move-not-trial = Diese Installation hat kein Probe-Import dieser Version eingerichtet. Es wurde nichts entfernt.
error-move-trial-live = Hier wurde ein Endstand eingerichtet, das ist also keine Probe mehr. Es wurde nichts entfernt.
error-move-trial-online = Diese Probe ist nicht im Wartungsmodus, vielleicht arbeitet jemand damit. Schalten Sie zuerst den Wartungsmodus ein.
error-move-trial-data-inside = Der Datenordner liegt in einem Ordner, der entfernt würde, oder umgekehrt. Es wurde nichts entfernt.
error-move-folder-changed = Ein Ordner der Probe wurde inzwischen durch einen anderen ersetzt. Er wurde nicht entfernt.
error-move-database-changed = Die config.php der Probe nennt jetzt eine andere Datenbank. Es wurde nichts entfernt.
error-move-instance-moved = Diese Installation ist auf ein anderes NAS umgezogen. Holen Sie sie zuerst hierher zurück.
error-move-instance-not-moved = Diese Installation ist nicht umgezogen.
error-maintenance-failed = Der Wartungsmodus ließ sich nicht einschalten.
move-folders-title = Andere Ordner auf diesem NAS
move-folders-text = Liegt ein Ordner auf diesem NAS an anderer Stelle (anderes Volume oder anderer freigegebener Ordner), tragen Sie ihn hier ein und prüfen Sie das Paket mit seiner Passphrase erneut. Der Import verschiebt die Ordner im Soll, in config.php, im PHP-Profil, in den Dateien des Managers und im Speicher des Datenordners in Nextcloud.
move-folders-webroot = Programmordner
move-folders-data = Datenordner
move-folders-project = Projektordner von Datenbank und Redis
error-move-path-map-invalid = Die Ordner müssen auf einem Volume liegen, außerhalb von @- und #-Ordnern, und sich von den alten unterscheiden.
error-move-path-map = Die Ordner ließen sich in den Einstellungen des Pakets nicht verschieben.
error-move-database-storage = Der Speicher des Datenordners ließ sich in der Datenbank nicht umbenennen.
error-move-database-prefix = Das Tabellenpräfix der Datenbank besteht nicht nur aus Buchstaben und Ziffern.
move-delete-hint = Ein Paket enthält alle Passwörter der Installation und ihre ganze Datenbank. Löschen Sie es, wenn der Umzug erledigt ist.

## Diagnose

diag-title = Anonymisierter Diagnosebericht
diag-text = Der Bericht sammelt Einstellungen und Protokolle und ersetzt Domains, Adressen, Namen, Mailadressen und Passwörter, bevor etwas geschrieben wird. Eine Endprüfung vergleicht den Bericht mit allen Rohwerten; nur ein sauberer Bericht wird behalten. Sie können ihn weitergeben, wenn Sie um Hilfe bitten.
diag-create = Bericht erstellen
diag-empty = Noch keine Berichte.
diag-verified = Geprüft: keine Rohwerte gefunden

## Geräte

devices-title = Geräte und Fernzugriff
devices-remote = Fernzugriff
devices-remote-text = Erlaubt gekoppelten Telefonen und Computern sowie Apps, die mit Ihrem { -dsm }-Konto angemeldet sind, den Zugriff auf den Manager. Sie verbinden sich nur über den eigenen HTTPS-Port von { -dsm }; es wird kein weiterer Port geöffnet. Ein VPN ist sicherer, als { -dsm } ins Internet freizugeben.
devices-remote-on = Der Fernzugriff ist an.
devices-remote-off = Der Fernzugriff ist aus.
devices-pair = Gerät koppeln
devices-pair-text = Am Telefon: Wählen Sie in der App „{ connect-scan-button }“. Am Computer: Kopieren Sie den Kopplungstext und fügen Sie ihn in der App unter „{ connect-mode-pair }“ ein. Er gilt 10 Minuten und funktioniert einmal.
devices-code = Oder tippen Sie diesen kurzen Code ab; die App fragt dann nach der Adresse des NAS:
devices-empty = Keine gekoppelten Geräte.
devices-expires = Gültig bis { $date }
devices-last-used = Zuletzt verwendet { $when }

## Aktivität

activity-title = Aktivität
activity-text = Jede Änderung mit wer, was, wann und von wo. Dieselben Einträge gehen ins Protokoll-Center von { -dsm }.
activity-empty = Noch nichts.
activity-time = Wann
activity-user = Wer
activity-action = Was
activity-target = Ziel
activity-from = Von
activity-result = Ergebnis
audit-discover = Installationen gesucht
audit-check = Prüfung gestartet
audit-adopt = Installation übernommen
audit-profile = Soll-Zustand gespeichert
audit-apply = Änderungen ausgeführt
audit-update = Update gestartet
audit-restore = Sicherung wiederhergestellt
audit-install = Installation gestartet
audit-resume = Auftrag fortgesetzt
audit-cancel = Auftrag abgebrochen
audit-pairing-offer = Kopplungscode erstellt
audit-pair = Gerät gekoppelt
audit-revoke-device = Gerät widerrufen
audit-step-up = Passwort bestätigt
audit-settings = Einstellungen geändert
audit-helper-task = Helfer-Aufgabe angefordert
audit-helper-restart = Helfer-Neustart angefordert
audit-diagnostics = Diagnosebericht erstellt
audit-download-report = Diagnosebericht heruntergeladen
audit-drift = Abweichungsprüfung gestartet
audit-move-export = Umzugspaket gestartet
audit-move-delete = Umzugspaket gelöscht
audit-move-inspect = Umzugspaket geprüft
audit-move-download = Umzugspaket für ein anderes NAS gelesen

## Einstellungen

settings-title = Einstellungen
settings-drift = Abweichungen prüfen alle
settings-drift-hours = { $count ->
    [one] Stunde
   *[other] Stunden
}
settings-drift-off = Nie
settings-drift-hint = Die Prüfung liest nur. Nach einem Update von { -dsm }, des PHP-Pakets oder von { -nc } ist sie gründlich, nach einem Neustart schon bald. Neue Probleme erscheinen einmal als Meldung auf dem { -dsm }-Desktop jedes Administrators; von selbst geändert wird nichts.
settings-device-days = Gekoppelte Geräte verfallen nach Tagen ohne Nutzung
settings-theme = Darstellung
settings-theme-auto = Wie das System
settings-theme-light = Hell
settings-theme-dark = Dunkel
settings-language = Sprache
settings-language-auto = Wie { -dsm }
settings-saved = Gespeichert.
settings-about = Über
settings-version = Version { $version }
settings-api = API { $version }
settings-system = { -dsm } { $dsm } · { $memory } MB Arbeitsspeicher · { $cores } Prozessorkerne

## Experte

expert-title = Experteneinstellungen
expert-text = Der Soll-Zustand dieser Installation. Jeder Wert wird vor dem Speichern geprüft. Änderungen wirken, wenn Sie sie ausführen.
expert-not-adopted = Übernehmen Sie die Installation zuerst.
expert-raw = Als JSON bearbeiten
expert-saved = Gespeichert. Mit „Soll-Zustand umsetzen“ führen Sie die Änderungen aus.
expert-issues = Bitte prüfen Sie diese Werte

## Verbinden (Apps)

connect-title = Mit Ihrem NAS verbinden
connect-address = Adresse Ihres NAS
connect-address-hint = Zum Beispiel https://nas.example.com:5001
connect-mode-account = Mit { -dsm }-Konto anmelden
connect-mode-pair = Mit Code koppeln
connect-user = Benutzername
connect-password = Passwort
connect-otp = Code der 2-Faktor-Authentifizierung
connect-code = Kopplungstext oder Code
connect-scan = Öffnen Sie in { -dsm } den Manager und wählen Sie „Geräte und Fernzugriff › { devices-pair }“. Kopieren Sie dort den Kopplungstext und fügen Sie ihn hier ein. Der kurze Code geht auch.
connect-button = Verbinden
connect-pin-changed = Das Zertifikat des NAS hat sich seit der Kopplung geändert. Fahren Sie nur fort, wenn Sie es selbst erneuert haben.
connect-certificate = Das NAS nutzt ein Zertifikat, das Ihr System nicht kennt (meist das eigene von DSM). Vergleichen Sie diesen Fingerabdruck mit dem in DSM (Systemsteuerung › Sicherheit › Zertifikat) und vertrauen Sie ihm nur, wenn er gleich ist.
connect-certificate-trust = Er ist gleich: vertrauen
connect-disconnect = Trennen
connect-demo = Mit Beispieldaten ausprobieren

## Fehler

error-generic = Etwas ist schiefgegangen.
error-not-found = Nicht gefunden.
error-step-up-required = Bitte bestätigen Sie zuerst mit Ihrem Passwort.
error-invalid-profile = Einige Werte sind nicht gültig.
error-invalid = Die Anfrage war nicht gültig.
error-hostname-missing = Bitte geben Sie die Adresse Ihrer { -nc } ein.
error-not-adopted = Übernehmen Sie die Installation zuerst.
error-not-checked = Bitte prüfen Sie die Installation zuerst.
error-no-profile = Noch kein Soll-Zustand.
error-plan-expired = Die Vorschau ist zu alt. Bitte sehen Sie sich die Änderungen erneut an.
error-plan-missing = Die Vorschau ist nicht mehr vorhanden. Bitte sehen Sie sich die Änderungen erneut an.
error-aio-read-only = All-in-One verwaltet sich selbst.
error-busy = Eine andere Änderung läuft gerade. Bitte warten Sie, bis sie fertig ist.
error-too-large = Die Anfrage ist zu groß.
error-rate-limited = Zu viele Anfragen. Bitte warten Sie einen Moment.
error-auth-missing = Bitte melden Sie sich erneut bei { -dsm } an.
error-auth-unknown-device = Dieses Gerät ist nicht (mehr) gekoppelt.
error-auth-device-expired = Die Kopplung dieses Geräts ist abgelaufen. Bitte koppeln Sie es erneut.
error-auth-bad-signature = Die Anfrage konnte nicht geprüft werden.
error-auth-clock = Die Uhr dieses Geräts geht falsch.
error-auth-replay = Die Anfrage wurde doppelt gesendet.
error-auth-remote-off = Der Fernzugriff ist im Manager ausgeschaltet.
error-pairing-from-dsm-only = Das geht nur in { -dsm } selbst.
error-pairing-code = Der Code ist falsch oder abgelaufen.
error-step-up-code-needed = Bitte geben Sie Ihren Code der 2-Faktor-Authentifizierung ein.
error-step-up-code-wrong = Der Code der 2-Faktor-Authentifizierung war falsch.
error-step-up-blocked = { -dsm } hat weitere Versuche vorerst gesperrt.
error-step-up-unavailable = { -dsm } konnte nicht gefragt werden. Bitte versuchen Sie es erneut.
error-step-up-wrong = Das Passwort war falsch.
error-job-missing = Der Auftrag ist nicht mehr vorhanden.
error-internal = Interner Fehler.
error-helper = Der Helfer konnte das nicht ausführen.
error-move-native-only = Umzugspakete gibt es für Installationen in Web Station und für Container-Installationen, die der Manager eingerichtet hat.
error-move-docker-foreign = Dieses Compose-Projekt hat nicht der Manager geschrieben. Ein solches Projekt wird nicht verpackt, weil seine Datei auf dem neuen NAS als root liefe.
error-move-target-invalid = Der Ordner für das Paket muss auf einem Volume und außerhalb des Programmordners liegen, zum Beispiel /volume1/backup.
error-move-passphrase-invalid = Die Passphrase ist zu kurz oder beginnt oder endet mit einem Leerzeichen.
error-move-passphrase-missing = Die Passphrase wird nicht gespeichert, deshalb lässt sich dieses Paket nicht fortsetzen. Bitte erstellen Sie ein neues.
error-helper-unreachable = Der Helfer antwortet nicht. Ist er eingerichtet?
error-job-interrupted = Der Auftrag wurde unterbrochen.
error-job-cancelled = Der Auftrag wurde abgebrochen.
error-update-native-only = Hier werden nur Web-Station-Installationen aktualisiert.
error-install-timeout = { -nc } hat die Installation nicht rechtzeitig abgeschlossen.
error-php-missing = Das PHP-Paket { $version } ist nicht installiert.
error-client-header = Die Anfrage kam nicht aus der App.
error-origin = Die Anfrage kam von einer anderen Seite.
error-not-admin = Nur Administratoren dürfen den Manager nutzen.
error-agent-unreachable = Der Dienst des Managers läuft nicht. Starten Sie das Paket im Paket-Zentrum.
error-method-not-allowed = Diese Aktion ist hier nicht möglich.
error-network = Das NAS war nicht erreichbar.
error-timeout = Das NAS braucht zu lange für eine Antwort. Bitte versuchen Sie es erneut.

## Prüfung von Werten

valid-hostname = Kein gültiger Hostname.
valid-volume-path = Muss ein Ordner auf einem Volume sein, z. B. /volume1/… .
valid-data-outside-webroot = Der Datenordner sollte außerhalb des Programmordners liegen.
valid-data-outside-webroot-nginx = Mit nginx muss der Datenordner außerhalb des Programmordners liegen.
valid-post-below-upload = post_max_size muss mindestens so groß sein wie upload_max_filesize.
valid-size = Keine gültige Größe (z. B. 512M oder 16G).
valid-memory-below-512 = { -nc } empfiehlt mindestens 512M.
valid-memory-high = Mehr als die Hälfte des Arbeitsspeichers des NAS.
valid-output-buffering = Muss ab { -nc } 29.0.8 „off“ sein.
valid-fpm-mode = Muss static, dynamic oder ondemand sein.
valid-fpm-order = Die Worker-Zahlen passen nicht zusammen (min ≤ start ≤ max spare ≤ max).
valid-fpm-memory = { $workers } Worker können mehr Speicher brauchen, als das NAS hat.
valid-apache-multiple-32 = Apache rundet das auf ein Vielfaches von 32 ab.
valid-apache-below-fpm = Apache nimmt weniger Anfragen an, als PHP Worker hat.
valid-open-basedir-path = Kein gültiger Ordner für open_basedir.
valid-extension-missing = Die PHP-Erweiterung { $extension } fehlt.
valid-redis-extension = Redis braucht die PHP-Erweiterung redis.
valid-timezone = Keine gültige Zeitzone (z. B. Europe/Berlin).
valid-buffer-pool-small = Sehr klein für { -nc }.
valid-buffer-pool-large = Mehr als die Hälfte des Arbeitsspeichers des NAS.
valid-read-committed = { -nc } empfiehlt READ-COMMITTED.
valid-utf8mb4 = { -nc } braucht utf8mb4.
valid-identifier = Nur Buchstaben, Ziffern und Unterstriche.
valid-db-user = Buchstaben, Ziffern und Unterstriche; nicht root.
valid-db-connections = Weniger Verbindungen als PHP-Worker.
valid-mariadb10-old = Synologys MariaDB 10 bleibt bei 10.11; neuere { -nc }-Versionen werden mehr verlangen.
valid-binlog-forever = Binärlogs würden für immer aufbewahrt.
valid-redis-unlimited = Redis ohne Speichergrenze kann den Arbeitsspeicher füllen.
valid-redis-policy = Unbekannte Richtlinie.
valid-redis-session-db = Sitzungen sollten sich die Datenbank 0 nicht mit dem Cache teilen.
valid-sessions-need-redis = Sitzungen in Redis brauchen Redis.
valid-hour = Eine Stunde von 0 bis 23.
valid-loglevel = Eine Stufe von 0 bis 4.
valid-loglevel-verbose = Protokolliert sehr viel; nur zur Fehlersuche verwenden.
valid-phone-region = Zwei Großbuchstaben, z. B. DE.
valid-quota = Wie 10 GB, mit Punkt als Dezimaltrenner.
valid-proxies-wide = { $proxy } vertraut viel zu vielen Adressen.
valid-mail-secure = ssl, tls oder leer.
valid-timeout-short = Große Uploads können abbrechen.
valid-sysctl-key = { $key } ist kein Wert, den der Manager setzt.
valid-sysctl-value = Nur Zahlen.
valid-cron-interval = Zwischen 1 und 60 Minuten.
valid-cron-five = { -nc } empfiehlt alle 5 Minuten.
valid-ini-key = Kein gültiger Name für eine Einstellung.
valid-ini-reserved = { $key } setzt der Manager selbst.
valid-ini-not-allowed = { $key } lässt sich hier nicht setzen: Der Manager schreibt nur Einstellungen, die keinen Code und keine Dateien laden.
valid-ini-value = Dieser Wert ist für { $key } nicht erlaubt.
valid-config-key = Hier nicht erlaubt.

## Hinweise zu Plänen

plan-fix-not-for-runtime = Einige Behebungen passen nicht zu dieser Art von Installation.
plan-php-backend-missing = Das PHP-Paket des Profils ist nicht installiert.
plan-nginx-service-missing = Es gibt noch keinen Web-Station-Dienst.
plan-mariadb10-restart = Starten Sie MariaDB 10 danach im Paket-Zentrum neu.
plan-db-not-managed = Diese Datenbank wird nicht vom Manager verwaltet; ändern Sie sie selbst.
plan-php-cli-overridden = Eine eigene Datei, die PHP nach der des Managers liest, setzt einige dieser Werte anders. Ihre Datei gilt; ändern Sie den Wert dort.
plan-redis-not-managed = Dieses Redis wird nicht vom Manager verwaltet; ändern Sie es selbst.

## Änderungen

change-php-profile = PHP-Profil in Web Station
change-php-cli = PHP für die Kommandozeile (occ, Cron)
change-extension-list = Erweiterung redis in Web Station wieder anbieten
change-apache-conf = Apache-Einstellungen
change-nginx-conf = nginx-Regeln des Webdienstes
change-sysctl = Kernel-Werte
change-sysctl-apply = Kernel-Werte anwenden
change-nc-system = { -nc }-Einstellung
change-nc-app = Einstellung einer { -nc }-App
change-nc-cron = Hintergrundjobs mit Cron
change-nc-htaccess = .htaccess neu schreiben
change-cron-task = DSM-Aufgabe für Hintergrundjobs
change-permissions = Rechte anziehen
change-eadir = @eaDir-Ordner entfernen
change-db-indices = Fehlende Datenbank-Indizes anlegen
change-db-config = Datenbank-Einstellungen
change-db-restart = Datenbank neu starten
change-secret-redis = Passwort für Redis
change-redis-config = Redis-Einstellungen
change-compose-env = Passwörter der Container
change-redis-restart = Redis neu starten
change-portal-hsts = HSTS einschalten
change-maintenance-off = Wartungsmodus ausschalten

## Schritte

step-check = Prüfen
step-check-deep = Gründlich prüfen
step-facts = NAS auslesen
step-discover = Installationen suchen
step-restore = Sicherung wiederherstellen
step-move-package = Verschlüsseltes Paket schreiben
step-diagnostics = Sammeln, anonymisieren und prüfen
step-maintenance-on = Wartungsmodus an
step-maintenance-off = Wartungsmodus aus
step-backup-config = config.php sichern
step-backup-database = Datenbank sichern
step-permissions-updater = Rechte für den Updater
step-updater = Update herunterladen und einspielen
step-upgrade = Datenbank aktualisieren (occ upgrade)
step-db-indices = Fehlende Indizes anlegen
step-db-columns = Fehlende Spalten anlegen
step-db-keys = Fehlende Primärschlüssel anlegen
step-repair = Reparatur und Migrationen
step-htaccess = .htaccess neu schreiben
step-eadir = @eaDir-Ordner entfernen
step-permissions-hardened = Rechte anziehen
step-folder-project = Ordner für Datenbank und Cache
step-folder-backups = Ordner für Sicherungen
step-folder-data = Datenordner
step-folder-database = Datenbankordner
step-folder-sockets = Socket-Ordner
step-folder-webroot = Programmordner
step-secrets = Passwörter erzeugen
step-compose = Container-Konfiguration
step-containers = Datenbank und Cache starten
step-php-profile = PHP-Profil
step-php-cli = PHP für die Kommandozeile
step-download = { -nc } herunterladen und prüfen
step-nextcloud-install = { -nc } installieren
step-admin-password = Administratorpasswort setzen
step-web-service = Webdienst und Adresse
step-nextcloud-config = { -nc }-Einstellungen
step-cron = Hintergrundjobs
step-tuning = Kernel und Webserver abstimmen

## Protokoll-Zentrale

log-source-nextcloud = { -nc }
log-source-apache = Apache
log-source-nginx = nginx
log-source-php-fpm = PHP-FPM
log-count = { $count } ×
log-harmless = Harmlos
log-kind-fpm-socket-missing = PHP-FPM war kurz weg (502). Das passiert, wenn Web Station das PHP-Profil oder den Dienst neu schreibt. Ändern Sie PHP-Einstellungen im Wartungsmodus.
log-kind-not-found = Anfragen nach Dateien, die es nicht gibt (oft Scanner oder der Browser). Harmlos.
log-kind-upstream-reset = PHP hat die Verbindung vorzeitig geschlossen.
log-kind-body-too-large = Ein Upload war größer als erlaubt.
log-kind-upstream-timeout = PHP hat zu langsam geantwortet.
log-kind-favicon-missing = Browser fragen nach /favicon.ico, das { -nc } nicht hat. Web Station protokolliert diese Information wie einen Fehler. Der Manager kann diese Anfragen umleiten.
log-kind-apache-info = Eine Informationsmeldung, die Web Station wie einen Fehler protokolliert.
log-kind-open-basedir = open_basedir hat PHP einen Ordner verweigert.
log-kind-fpm-max-children = Alle PHP-Worker waren beschäftigt.
log-kind-fpm-busy = PHP war ausgelastet.
log-kind-session-expired = Eine alte Anmeldung einer App oder eines Browsers ist abgelaufen. Harmlos.
log-kind-headers-sent = Ausgabe vor den Headern; oft eine App.
log-kind-login-failed = Fehlgeschlagene Anmeldungen (Namen und Adressen verborgen).
log-kind-cache = Problem mit dem Cache.
log-kind-database = Problem mit der Datenbank.

## Befunde (Titel und Erklärung)

finding-nc-not-installed = { -nc } ist nicht vollständig installiert
finding-nc-not-installed-why = Die Installation wurde nicht abgeschlossen. Schließen Sie sie ab oder entfernen Sie den Ordner.
finding-perf-memcache-local = Kein lokaler Speicher-Cache
finding-perf-memcache-local-why = APCu hält oft genutzte Daten im Arbeitsspeicher. Ohne ihn ist jede Seite langsamer.
finding-perf-memcache-redis = Redis wird nicht für Sperren und gemeinsamen Cache genutzt
finding-perf-memcache-redis-why = Ohne Redis sperrt { -nc } Dateien in der Datenbank. Das ist langsam und führt zu Fehlern wie „Datei ist gesperrt“.
finding-perf-php-memory = PHP hat wenig Arbeitsspeicher
finding-perf-php-memory-why = { -nc } empfiehlt mindestens 512 MB. Mit weniger scheitern große Ordner und Vorschauen.
finding-perf-output-buffering = Ausgabepufferung ist an
finding-perf-output-buffering-why = Seit { -nc } 29.0.8 muss sie „off“ sein, sonst funktionieren Downloads und manche Apps nicht.
finding-perf-opcache-memory = Wenig Speicher für übersetztes PHP
finding-perf-opcache-memory-why = Der OPcache hält übersetzten Code im Speicher. Zu wenig lässt PHP immer wieder neu übersetzen.
finding-perf-opcache-interned = Wenig Speicher für PHP-Zeichenketten
finding-perf-opcache-interned-why = { -nc } empfiehlt mindestens 16 MB für interne Zeichenketten.
finding-perf-fpm-workers = Anzahl der PHP-Worker
finding-perf-fpm-workers-why = Jeder Worker beantwortet eine Anfrage gleichzeitig. Zu wenige machen { -nc } mit mehreren Nutzern und Apps langsam.
finding-perf-apache-workers = Apache nimmt weniger Anfragen an als eingestellt
finding-perf-apache-workers-why = Synology setzt 150, was Apache auf 128 abrundet. Der Manager setzt einen passenden Wert und einen Servernamen.
finding-perf-cli-extensions = occ und Hintergrundjobs fehlt { $missing }
finding-perf-cli-extensions-why = Die Kommandozeile nutzt eigene PHP-Einstellungen. Ohne APCu und Redis scheitern dort occ und cron.php.
finding-perf-cli-memory = occ hat wenig Arbeitsspeicher
finding-perf-cli-memory-why = Die Kommandozeile hat ab Werk 128 MB; { -nc } warnt unter 512 MB.
finding-perf-timezone = PHP nutzt eine andere Zeitzone als { -dsm }
finding-perf-timezone-why = Synology setzt für PHP Europe/Amsterdam. Weicht das ab, stimmen Zeiten in Protokollen und Erinnerungen nicht.
finding-perf-overcommit = Kernel-Wert für Redis
finding-perf-overcommit-why = Mit vm.overcommit_memory = 1 kann Redis seine Daten auch bei knappem Speicher sichern.
finding-perf-opcache-full = Der OPcache ist fast voll
finding-perf-opcache-full-why = Ist er voll, startet PHP ihn neu und wird kurz langsam.
finding-perf-interned-full = Der Speicher für Zeichenketten ist fast voll
finding-perf-interned-full-why = Geben Sie ihm mehr Speicher, damit PHP schnell bleibt.
finding-perf-apcu-full = APCu ist fast voll
finding-perf-apcu-full-why = Geben Sie ihm mehr Speicher, sonst werden Einträge früh verworfen.
finding-db-missing-indices = Der Datenbank fehlen Indizes
finding-db-missing-indices-why = Nach Updates braucht { -nc } eventuell neue Indizes. Ohne sie sind manche Seiten langsam.
finding-db-transaction-isolation = Isolationsstufe der Datenbank
finding-db-transaction-isolation-why = { -nc } empfiehlt READ-COMMITTED, um Verklemmungen zu vermeiden.
finding-db-buffer-pool = Kleiner Datenbank-Cache
finding-db-buffer-pool-why = Der InnoDB-Pufferpool hält Tabellen im Speicher. Ist er zu klein, liest die Datenbank von der Platte.
finding-db-charset = Zeichensatz der Datenbank
finding-db-charset-why = { -nc } braucht utf8mb4 für Emojis und alle Sprachen.
finding-db-binlog-forever = Binärlogs werden für immer aufbewahrt
finding-db-binlog-forever-why = Sie füllen die Platte. Legen Sie fest, wie lange sie aufbewahrt werden, oder schalten Sie sie aus.
finding-db-slow-log-noise = Schnelle Abfragen zählen als langsam
finding-db-slow-log-noise-why = Mit log_queries_not_using_indexes zählt MariaDB jede Abfrage ohne Index als langsam, egal wie schnell sie war, auch ohne Slow-Log. { -nc } meldet dann „Slow query ratio“ als fehlgeschlagen, und das Protokoll wächst mit Einträgen ohne Aussage. Schalten Sie es nur zur Fehlersuche ein. Die Zählung beginnt neu, wenn die Datenbank neu startet.
finding-db-version = Version der Datenbank
finding-db-version-why = Die Datenbank ist älter, als { -nc } (oder seine nächste Version) braucht. Nötig ist mindestens { $minimum }.
finding-db-mariadb10-package = Synologys Paket MariaDB 10
finding-db-mariadb10-package-why = Es bleibt bei 10.11. Wenn { -nc } 10.11 streicht, sind keine Updates mehr möglich. Ein Umzug in einen Container ist möglich.
finding-sec-https = { -nc } weiß nicht, dass es über HTTPS läuft
finding-sec-https-why = Ohne overwriteprotocol = https können Links und Weiterleitungen http nutzen.
finding-sec-trusted-domains = Die Adresse ist keine vertrauenswürdige Domain
finding-sec-trusted-domains-why = { -nc } antwortet nur auf vertrauenswürdigen Domains.
finding-sec-trusted-proxies = Zu viele vertrauenswürdige Proxys
finding-sec-trusted-proxies-why = Wer einem ganzen Netz vertraut, lässt andere ihre Adresse fälschen und den Schutz vor Brute-Force-Angriffen umgehen.
finding-sec-hsts = HSTS ist aus
finding-sec-hsts-why = Mit HSTS nutzen Browser für Ihre { -nc } immer HTTPS.
finding-sec-config-readable = config.php ist für alle lesbar
finding-sec-config-readable-why = Sie enthält Datenbankpasswörter und Geheimnisse.
finding-sec-permissions = Die Rechte sind nicht angezogen
finding-sec-permissions-why = Dateien, die alle lesen oder der Webserver ändern kann, erleichtern Angriffe. Der Manager setzt root:http mit 750/640.
finding-sec-open-basedir-typo = open_basedir enthält einen Tippfehler
finding-sec-open-basedir-typo-why = Ein fehlender Doppelpunkt klebt zwei Ordner zusammen ({ $parts }); dann wirkt keiner von beiden.
finding-sec-open-basedir-data = Der Datenordner fehlt in open_basedir
finding-sec-open-basedir-data-why = PHP darf ihn nicht öffnen; { -nc } scheitert dann mit Fehlern wie „passwordsalt“.
finding-sec-data-in-webroot = Der Datenordner liegt im Programmordner
finding-sec-data-in-webroot-why = Dort schützt ihn nur die .htaccess. Mit nginx wäre er aus dem Internet lesbar.
finding-sec-nginx-rules = nginx hat keine { -nc }-Regeln
finding-sec-nginx-rules-why = Ohne die Regeln könnten Konfigurations- und Datenordner erreichbar sein, und hochgeladene Dateien könnten als PHP laufen.
finding-sec-redis-password = Redis hat kein Passwort
finding-sec-redis-password-why = Jeder Prozess auf dem NAS könnte Cache und Sitzungen lesen und ändern.
finding-sec-user-enumeration = Der Teilen-Dialog zeigt alle Benutzer
finding-sec-user-enumeration-why = Beim Teilen sieht jeder alle Benutzernamen.
finding-sec-quota-format = Das Standard-Kontingent hat ein seltsames Format
finding-sec-quota-format-why = Ein Komma als Dezimaltrenner (wie 200,3 MB) wird als 200 Byte gelesen.
finding-sec-setup-check = { -nc } meldet ein Problem: { $name }
finding-sec-setup-check-why = Details stehen in der Verwaltungsübersicht von { -nc }.
finding-logs-loglevel = Das Protokoll ist sehr ausführlich
finding-logs-loglevel-why = Debug- und Info-Einträge füllen das Protokoll; nach Updates sollte die Stufe zurück auf 2.
finding-logs-rotation = Das Protokoll wird nie rotiert
finding-logs-rotation-why = Das Protokoll wächst ohne Grenze.
finding-logs-harmless = Harmlose Protokolleinträge von { $source }
finding-logs-harmless-why = Diese Einträge sehen aus wie Fehler, sind aber keine.
finding-logs-fpm-socket = Kurze 502-Fehler ({ $count } ×)
finding-logs-fpm-socket-why = PHP-FPM war kurz weg, typischerweise als Web Station das PHP-Profil neu schrieb. Ändern Sie PHP-Einstellungen im Wartungsmodus.
finding-logs-errors = Wiederholte Fehler im Protokoll von { $source } ({ $count } ×)
finding-logs-errors-why = Dieselbe Meldung kam mehrmals.
finding-upd-maintenance = Der Wartungsmodus ist an
finding-upd-maintenance-why = Solange er an ist, können Nutzer { -nc } nicht verwenden.
finding-upd-db-upgrade = Die Datenbank braucht ein Update
finding-upd-db-upgrade-why = { -nc } wurde aktualisiert, die Datenbank aber nicht. Führen Sie das Update unter „{ -nc } aktualisieren“ aus.
finding-upd-redis-extension-list = Web Station bietet die Erweiterung redis nicht mehr an
finding-upd-redis-extension-list-why = Ein Update des PHP-Pakets hat Synologys Liste der Erweiterungen zurückgebracht, in der redis fehlt. { -nc } läuft weiter, aber wer das PHP-Profil in Web Station speichert, verliert redis, und die Sitzungen brechen. „Beheben“ trägt den Eintrag wieder ein: Web Station zeigt redis sofort an und behält es beim Speichern. Nichts startet neu. Nach dem nächsten PHP-Update kann er wieder fehlen; eine Prüfung sagt es Ihnen.
finding-upd-fpm-redis = Dem PHP-Profil fehlt die Erweiterung redis
finding-upd-fpm-redis-why = { -nc } soll Redis benutzen, aber das PHP der Website lädt die Erweiterung nicht: Jede Seite endet mit „Internal Server Error“. Das passiert, wenn das PHP-Profil in Web Station gespeichert wird, während redis in dessen Liste fehlt. „Beheben“ schaltet redis im Profil wieder ein und trägt es bei Bedarf in die Liste von Web Station ein. Alle anderen Werte des Profils bleiben.
finding-upd-php-profile-lost = Das PHP-Profil hat { $count } Werte verloren
finding-upd-php-profile-lost-why = Werte wie Speicherlimit, Upload-Größe und Redis-Sitzungen stehen nicht mehr im Profil von Web Station; PHP nimmt seine kleinen Standardwerte. Die Versionen 0.4.5 bis 0.6.7 des Managers haben das verursacht, wenn nur die Verbesserung „Ordner, die PHP öffnen darf“ angewendet wurde. „Beheben“ schreibt die Werte, die Ihr Soll noch kennt. Werte, die der Manager nicht kennt, kommen über „Änderungen und Rückgängig“ zurück: Machen Sie dort diese eine Änderung rückgängig und wenden Sie sie mit dieser Version neu an.
finding-upd-sysctl = Kernel-Werte fehlen
finding-upd-sysctl-why = Nach einem DSM-Update können diese Werte fehlen: { $keys }.
finding-upd-php-cli = PHP für occ und Hintergrundjobs fehlen Werte: { $keys }
finding-upd-php-cli-why = Diese Werte kamen aus einer anderen ini-Datei der PHP-Kommandozeile, die es nicht mehr gibt oder die geändert wurde. Der Manager kann sie in seiner eigenen Datei setzen.
finding-upd-apache-conf = Die Apache-Einstellungen des Managers fehlen
finding-upd-apache-conf-why = Timeouts, Worker und die Favicon-Umleitungen sind nicht aktiv.
finding-upd-cron-task = Hintergrundjobs laufen nicht
finding-upd-cron-task-why = Ohne DSM-Aufgabe erledigt { -nc } seine Wartung nur beim Öffnen von Seiten; das ist langsam und unzuverlässig.
finding-upd-cron-php = Die Cron-Aufgabe nutzt eine andere PHP-Version
finding-upd-cron-php-why = Nach einem PHP-Wechsel ruft die DSM-Aufgabe noch die alte Version auf.
finding-upd-cron-mail = Keine Mail, wenn die Cron-Aufgabe scheitert
finding-upd-cron-mail-why = Fehler der Hintergrundjobs blieben unbemerkt.
finding-upd-background-mode = Hintergrundjobs stehen nicht auf Cron
finding-upd-background-mode-why = { -nc } sollte die DSM-Aufgabe nutzen.
finding-upd-cron-stale = Hintergrundjobs liefen zuletzt vor { $minutes } Minuten
finding-upd-cron-stale-why = Die Aufgabe hängt oder scheitert vielleicht. Prüfen Sie ihre Mails und den Aufgabenverlauf in { -dsm }.
finding-upd-eadir = @eaDir-Ordner im Programmordner ({ $count })
finding-upd-eadir-why = Die Indizierung von { -dsm } legt sie an; die Integritätsprüfung von { -nc } meldet dann zusätzliche Dateien.
finding-upd-integrity = Die Integritätsprüfung hat Abweichungen gefunden
finding-upd-integrity-why = Dateien im Programmordner weichen vom Release ab. Oft sind es @eaDir-Ordner; sonst prüfen Sie die Verwaltungsübersicht von { -nc }.
finding-upd-nc-config = { -nc }-Einstellungen weichen vom Soll-Zustand ab
finding-upd-nc-config-why = Diese Einstellungen haben sich geändert: { $keys }.

## Einstellungsseite einer Installation

nav-instance-settings = Einstellungen
settings-page-title = Einstellungen dieser Installation
settings-reset = Verwerfen
settings-redis-title = Cache und Dateisperren (Redis)
settings-redis-text = Redis hält oft gebrauchte Daten im Arbeitsspeicher und verhindert, dass zwei Personen dieselbe Datei gleichzeitig ändern. Das macht { -nc } schneller, vor allem mit mehreren Personen und den Apps für Desktop und Telefon.
settings-redis-source = Wo Redis läuft
settings-redis-none = Kein Redis
settings-redis-none-text = Nur der schnelle lokale Cache (APCu); Dateien werden in der Datenbank gesperrt. Reicht für ein oder zwei Personen.
settings-redis-container = Redis-Container (empfohlen)
settings-redis-container-text = Der Manager betreibt Redis im Container Manager. Es ist nur über einen Socket auf dem NAS erreichbar und hat ein eigenes Passwort.
settings-redis-package = Redis-Paket von SynoCommunity
settings-redis-package-text = Nutzt das Redis-Paket, das Sie von SynoCommunity installiert haben. Der Manager ergänzt dessen Einstellungen um einen Socket, ein Passwort und eine passende Speichergrenze.
settings-redis-package-missing = Nicht installiert.
settings-source-missing = SynoCommunity ist im Paket-Zentrum noch nicht als Paketquelle eingetragen. Das ist ein Gemeinschaftsprojekt, dessen Pakete nicht von Synology stammen. Das Hinzufügen der Quelle installiert noch nichts.
settings-source-added = SynoCommunity ist bereits als Paketquelle eingetragen. Öffnen Sie das Paket-Zentrum, installieren Sie unter „Community“ das Paket „redis“ und prüfen Sie hier erneut.
settings-source-unknown = { -dsm } hat nicht mitgeteilt, ob SynoCommunity als Paketquelle eingetragen ist. Sehen Sie im Paket-Zentrum unter Einstellungen > Paketquellen nach, installieren Sie „redis“ von SynoCommunity und prüfen Sie hier erneut.
settings-source-add = SynoCommunity hinzufügen
settings-source-recheck = Erneut prüfen
error-package-source-failed = { -dsm } hat die Paketquelle nicht hinzugefügt. Sie können sie im Paket-Zentrum unter Einstellungen > Paketquellen selbst eintragen: https://packages.synocommunity.com/
audit-package-source = Paketquelle hinzugefügt
settings-redis-external = Eigenes Redis
settings-redis-external-text = Ein Redis, das Sie selbst betreiben: ein eigener Container auf diesem NAS oder ein anderer Server. Der Manager nutzt es, wie es ist, und ändert seine Einstellungen nicht.
settings-redis-project = Ordner für den Redis-Container
settings-redis-project-hint = Die Datenbank dieser Installation gehört zu einem anderen Projekt, deshalb bekommt Redis ein eigenes Projekt in diesem Ordner.
settings-redis-package-notes = Die eigenen Einstellungen des Pakets passen noch nicht zu { -nc }:
settings-redis-package-fix = Der Manager setzt einen Socket, ein Passwort und die Speicherwerte unten, wenn Sie das Paket nutzen. Andere Apps, die dieses Redis nutzen, brauchen dann ebenfalls das Passwort.
settings-redis-host = Hostname oder Adresse
settings-redis-port = Port
settings-redis-socket = Socket (statt Host und Port)
settings-redis-socket-hint = Eine Datei wie /volume1/docker/cache/redis.sock. Leer lassen, um Host und Port zu nutzen.
settings-redis-uses-password = Redis braucht ein Passwort
settings-redis-password = Passwort
settings-redis-password-hint = Der Manager speichert es als Geheimnis und zeigt es nie wieder an. Nur Buchstaben, Ziffern und - . _ ~. Leer lassen, um das gespeicherte zu behalten.
settings-redis-roles = Wofür Redis da ist
settings-redis-locking = Dateisperren
settings-redis-locking-text = Verhindert Fehler wie „Datei ist gesperrt“ und Konflikte. Empfohlen.
settings-redis-distributed = Gemeinsamer Cache
settings-redis-distributed-text = Daten, die alle Anfragen teilen, zum Beispiel App-Einstellungen und Angaben zu Vorschaubildern.
settings-redis-sessions = Anmeldesitzungen (PHP)
settings-redis-sessions-text = Hält Anmeldungen in Redis statt in Dateien; schneller mit vielen Geräten.
settings-redis-local = Auch den lokalen Cache in Redis
settings-redis-local-text = Dafür ist APCu auf einem Server meist schneller. Nur einschalten, wenn Sie den Grund kennen.
settings-redis-dbindex = Redis-Datenbanknummer
settings-redis-dbindex-hint = Redis hat 16 nummerierte Datenbanken (0–15). Nehmen Sie eine Nummer, die keine andere App nutzt.
settings-redis-session-db = Datenbanknummer für Sitzungen
settings-redis-maxmemory = Arbeitsspeicher für Redis
settings-redis-maxmemory-hint = Zum Beispiel 1gb. Mit „noeviction“ nimmt ein volles Redis nichts mehr an; der Manager warnt ab 80 %.
settings-redis-policy = Was passiert, wenn der Speicher voll ist
settings-redis-no-database = Redis kann die Daten von { -nc } nicht aufnehmen: Dateien, Konten und Freigaben bleiben immer in der Datenbank (MariaDB, MySQL oder PostgreSQL). Die „Datenbanknummer“ wählt nur, welchen der 16 eigenen Bereiche von Redis { -nc } nutzt.
settings-redis-found = Redis-Server auf diesem NAS
redis-kind-manager_container = Container des Managers
redis-kind-container = Anderer Container
redis-kind-own-container = Ihr Container
redis-kind-package = SynoCommunity-Paket
redis-kind-dsm_internal = Teil von { -dsm }
redis-kind-virtual_machine_manager = Teil des Virtual Machine Manager
redis-kind-other = Anderes Redis
redis-note-dsm-internal = { -dsm } nutzt dieses Redis für die eigene Weboberfläche. { -dsm } leert und startet es nach Bedarf neu, und ein voller Cache dort stört { -dsm } selbst. Nie für { -nc } verwenden.
redis-note-vmm = Der Virtual Machine Manager nutzt dieses Redis für eigene Daten. Nie für { -nc } verwenden.
redis-note-other = Außerhalb des Managers und des Container Managers gestartet. Nutzen Sie es als „Eigenes Redis“, wenn Sie wissen, was es ist.
redis-note-foreign-container = Ein Container eines anderen Projekts; keine Installation nutzt ihn. Sie können ihn mit seiner Adresse als „Eigenes Redis“ verwenden.
redis-note-own-container = Ein Container aus Ihrem eigenen Projekt. Der Manager nutzt ihn, ändert aber weder den Container noch seine Einstellungen.
redis-used-by = Genutzt von: { $names }
settings-redis-own-container = In Benutzung: Container { $name } aus Ihrem Compose-Projekt { $project }.
redis-note-no-password = Es hat kein Passwort: Jede App auf dem NAS könnte den Cache lesen und ändern.
redis-note-small = Die Speichergrenze ist sehr klein (das Paket nimmt höchstens 64 MB).
redis-note-no-socket = Es lauscht nur auf einem Netzwerkport, nicht auf einem Socket.
settings-php-title = PHP
settings-php-memory = Arbeitsspeicher pro Anfrage
settings-php-upload = Größter Upload
settings-php-upload-hint = Die Apps für Desktop und Telefon laden in Teilen hoch; das begrenzt vor allem Uploads im Browser.
settings-php-post = Größte Anfrage
settings-php-time = Längste Laufzeit (Sekunden)
settings-php-input-time = Längste Zeit zum Empfangen einer Anfrage (Sekunden, -1 = unbegrenzt)
settings-php-apcu = Speicher des lokalen Caches APCu
settings-php-opcache = Speicher für übersetztes PHP (MB)
settings-php-interned = Speicher für PHP-Zeichenketten (MB)
settings-php-timezone = Zeitzone
settings-php-timezone-hint = Leer = die Zeitzone von { -dsm }: { $label }. Die Zeitzone von { -dsm } selbst bleibt, wie sie ist; Sie ändern sie in der Systemsteuerung › Regionale Optionen.
settings-php-cli-memory = Arbeitsspeicher für occ und Hintergrundjobs
settings-nc-title = { -nc }
settings-nc-region = Telefonregion
settings-nc-region-hint = Zwei Buchstaben, z. B. DE oder AT, damit Telefonnummern ohne Ländervorwahl funktionieren.
settings-nc-window = Beginn des Wartungsfensters (Stunde, UTC)
settings-nc-window-hint = Aufwendige Hintergrundjobs laufen in den vier Stunden danach.
settings-nc-loglevel = Was ins Protokoll kommt
settings-loglevel-0 = Alles (Debug)
settings-loglevel-1 = Informationen
settings-loglevel-2 = Warnungen und Fehler
settings-loglevel-3 = Fehler
settings-loglevel-4 = Nur schwere Fehler
settings-nc-rotate = Neue Protokolldatei ab (Bytes)
settings-nc-rotate-hint = 104857600 = 100 MB. 0 = nie.
settings-nc-temp = Ordner für temporäre Dateien
settings-nc-temp-hint = Leer = die Vorgabe von PHP. Ein Ordner auf einem Volume hilft bei sehr großen Uploads.
settings-nc-cache-path = Ordner für Benutzer-Caches
settings-nc-cache-path-hint = Leer = im Datenordner.
settings-nc-url = Adresse für Links in E-Mails und Hintergrundjobs
settings-nc-url-hint = Leer = https:// und der Hostname der Installation.
settings-nc-domains = Adressen, unter denen { -nc } antwortet
settings-nc-domains-hint = Eine pro Zeile. Fehlt eine Adresse hier, erscheint eine Fehlerseite.
settings-jobs-title = Hintergrundjobs
settings-jobs-cron = Mit einer { -dsm }-Aufgabe (empfohlen)
settings-jobs-cron-text = Eine Aufgabe führt die Hintergrundjobs alle paar Minuten aus, auch wenn niemand { -nc } nutzt.
settings-jobs-webcron = Webcron
settings-jobs-webcron-text = Ein externer Dienst ruft { -nc } regelmäßig auf. Die { -dsm }-Aufgabe wird ausgeschaltet.
settings-jobs-ajax = Mit Seitenaufrufen (AJAX)
settings-jobs-ajax-text = Jobs laufen nur, solange jemand { -nc } im Browser geöffnet hat. Nicht empfohlen. Die { -dsm }-Aufgabe wird ausgeschaltet.
settings-jobs-interval = Alle wie viele Minuten
settings-db-title = Datenbank
settings-db-type = Art
settings-db-own = Diese Datenbank gehört zu einem eigenen Projekt: Der Manager ändert sie nicht. Legen Sie hier Ihr Soll fest; die Prüfungen vergleichen damit, und unten stehen die Zeilen für Ihre eigene Konfiguration.
settings-db-buffer-pool = Puffer (innodb_buffer_pool_size)
settings-db-buffer-pool-hint = Der wichtigste Wert: Daten und Indizes im Arbeitsspeicher. Passt, wenn die ganze Datenbank hineinpasst.
settings-db-connections = Höchstens Verbindungen
settings-db-packet = Größtes Paket (max_allowed_packet)
settings-db-tmp-table = Temporäre Tabellen im Arbeitsspeicher
settings-db-isolation = Transaktionsisolation
settings-db-isolation-hint = { -nc } braucht READ-COMMITTED; andere Stufen können zu Verklemmungen führen.
settings-db-binlog = Binärlog
settings-db-binlog-text = Nötig für Replikation und Wiederherstellung auf einen Zeitpunkt; sonst kostet es nur Speicherplatz.
settings-db-binlog-days = Binärlogs aufbewahren (Tage)
settings-db-slow-log = Protokoll langsamer Abfragen
settings-db-slow-log-text = Hält Abfragen fest, die länger als 2 Sekunden dauern. Hilfreich bei der Fehlersuche, sonst aus.
settings-db-snippet = Zeilen für Ihre eigene Konfiguration
settings-db-snippet-text = Tragen Sie diese Zeilen in den Abschnitt [mysqld] Ihrer MariaDB-Konfiguration ein (zum Beispiel als Datei in /etc/mysql/conf.d des Containers) und starten Sie die Datenbank neu.
settings-db-copy = Kopieren
settings-db-copied = Kopiert
settings-db-note = Der Umzug von { -nc } auf eine andere Datenbankart (occ db:convert-type) ist für eine spätere Version geplant.
valid-redis-db = Redis-Datenbanknummern gehen von 0 bis 15.
valid-redis-db-shared = Sitzungen und Cache brauchen verschiedene Redis-Datenbanknummern.
valid-redis-package-native = Das SynoCommunity-Paket funktioniert nur für Installationen mit Web Station.
valid-redis-host = Geben Sie einen gültigen Hostnamen oder eine Adresse und einen Port an.
valid-redis-socket = Dieser Socket kann nicht genutzt werden (nur Sockets auf einem Volume oder der des SynoCommunity-Pakets).
valid-redis-unused = Redis ist gewählt, hat aber nichts zu tun; schalten Sie mindestens eine Aufgabe ein.
valid-path = Kein gültiger Ordner auf einem Volume.
valid-url = Keine gültige Adresse (https://host oder http://host, wahlweise mit Pfad).
valid-background-mode = Unbekannte Art, Hintergrundjobs auszuführen.
valid-background-not-cron = Ohne die { -dsm }-Aufgabe laufen Hintergrundjobs spät oder gar nicht.
plan-redis-project-needed = Das Datenbankprojekt gehört nicht dem Manager: Wählen Sie einen Ordner für ein eigenes Redis-Projekt.
plan-redis-package-native-only = Das SynoCommunity-Paket funktioniert nur für Installationen mit Web Station.
plan-redis-package-missing = Das Redis-Paket von SynoCommunity ist nicht installiert.
plan-php-profile-shared = Dieses PHP-Profil nutzen auch andere Websites: { $sites }. Eine Änderung hier ändert sie mit.
action-own-php-profile = Zuerst ein eigenes Profil für Nextcloud anlegen
own-php-profile-text = Eine Kopie des gemeinsamen Profils nur für diese Installation; kein Wert ändert sich. Öffnen Sie danach die Änderung erneut: Sie gilt dann nur für diese Installation.
change-php-profile-own = Eigenes PHP-Profil: { $name }
plan-php-profile-missing = Das PHP-Profil dieser Installation in Web Station wurde nicht gefunden; prüfen Sie die Installation zuerst.
change-compose = Container-Projekt
change-folder = Ordner anlegen
change-redis-start = Redis starten
change-redis-check = Verbindung zu Redis prüfen
change-redis-verify = Redis erneut prüfen
change-redis-package = Einstellungen des Redis-Pakets
change-redis-package-restart = Redis-Paket neu starten
change-nc-cache = Cache-Einstellungen von { -nc }
change-cron-disable = { -dsm }-Aufgabe für Hintergrundjobs ausschalten
error-redis-password-invalid = Das Passwort darf nur Buchstaben, Ziffern und - . _ ~ enthalten.
error-helper-protocol = Der Helfer hat eine Antwort gegeben, die der Manager nicht versteht.
audit-redis-password = Passwort des externen Redis gespeichert

## Sollzustand

settings-page-text = Legen Sie hier fest, was diese Installation haben soll. Speichern ändert nichts auf dem NAS; „Anwenden“ zeigt zuerst die Vorschau, und jede Änderung lässt sich rückgängig machen.
settings-save = Soll speichern
settings-save-apply = Speichern und anwenden
settings-saved = Gespeichert. Die Installation hat bereits jeden Sollwert.
settings-saved-pending = Gespeichert. { $count ->
    [one] Eine Einstellung ist
   *[other] { $count } Einstellungen sind
} noch nicht angewendet.
settings-not-applied = { $count ->
    [one] Eine Einstellung ist noch nicht angewendet.
   *[other] { $count } Einstellungen sind noch nicht angewendet.
}
settings-open = Einstellungen zeigen
settings-apply = Anwenden
settings-now = Jetzt
settings-pending = Nicht angewendet
settings-own-choice = Ihre Wahl
settings-recommended = Empfohlen
settings-use-current = Aktuellen Wert übernehmen
settings-use-current-all = Soll auf den aktuellen Stand setzen
settings-use-recommendation = Empfehlung übernehmen
settings-use-recommendations = Empfehlungen übernehmen
settings-recommendation-changed = Die Empfehlung hat sich geändert
settings-empty = (leer)
settings-nc-log-timezone = Zeitzone des Protokolls
settings-nc-log-timezone-hint = Leer = UTC, wie { -nc } es vorgibt.
finding-own-choice = Weicht von der Empfehlung ab; von Ihnen so festgelegt.
finding-perf-redis-sessions = Anmeldesitzungen liegen nicht in Redis
finding-perf-redis-sessions-why = Sie möchten die Anmeldesitzungen in Redis, aber PHP hält sie noch in Dateien.
valid-redis-eviction = Mit dieser Richtlinie wirft ein volles Redis Schlüssel mit Ablaufzeit hinaus, und { -nc } gibt auch Dateisperren und Sitzungen eine Ablaufzeit. „noeviction“ mit genug Speicher ist sicherer.
finding-perf-php-memory-over-ram = Eine einzelne PHP-Anfrage darf mehr Speicher nehmen, als das NAS hat
finding-perf-php-memory-over-ram-why = memory_limit ist die Obergrenze einer Anfrage, nicht die Größe von Uploads (die werden auf die Platte geschrieben). Liegt sie über den { $ram } des NAS, kann eine einzelne fehlerhafte Anfrage das ganze NAS ins Auslagern oder in den Speichermangel treiben, statt sauber abzubrechen. 1–2G reichen für { -nc } fast immer.
finding-perf-cli-memory-over-ram = occ und Hintergrundjobs dürfen mehr Speicher nehmen, als das NAS hat
finding-perf-cli-memory-over-ram-why = memory_limit der Kommandozeile steht in { $file }. Liegt es über den { $ram } des NAS, kann ein einzelner fehlerhafter Auftrag das ganze NAS ins Auslagern oder in den Speichermangel treiben, statt sauber abzubrechen. 1–2G reichen für { -nc } fast immer. Der Manager ändert Ihre Datei nie; seine eigene wird zuletzt gelesen und setzt den kleineren Wert.
finding-perf-memory-budget = Reservierter Speicher: { $percent } % von { $ram }
finding-perf-memory-budget-why = OPcache, APCu, die PHP-Worker (je etwa 64 MB im üblichen Betrieb), der Datenbankpuffer und Redis zusammen: { $parts }. Für DSM, den Dateicache und Spitzen bleibt zu wenig übrig.
review-over-ram = Eine einzelne Anfrage darf mehr als den Arbeitsspeicher des NAS nehmen. Uploads betrifft das nicht (sie werden auf die Platte geschrieben); eine fehlerhafte Anfrage könnte sonst das ganze NAS ausbremsen.
review-over-ram-cli = Ein einzelner Lauf von occ oder der Hintergrundjobs darf mehr als den Arbeitsspeicher des NAS nehmen. Ein fehlerhafter Auftrag könnte sonst das ganze NAS ausbremsen.
finding-perf-redis-memory = Redis-Speicher zu { $percent } % belegt
finding-perf-redis-memory-why = Mit „noeviction“ nimmt ein volles Redis nichts mehr an: { -nc } kann dann keine Dateien sperren und keine Sitzungen halten. Geben Sie Redis mehr Speicher, bevor er voll ist.
finding-perf-redis-unlimited = Redis hat keine Speichergrenze
finding-perf-redis-unlimited-why = Ohne Grenze darf Redis so viel Speicher nehmen, wie das NAS hat. Eine Grenze mit Reserve schützt das NAS.
finding-perf-redis-eviction = Redis darf Schlüssel verwerfen ({ $policy })
finding-perf-redis-eviction-why = { -nc } gibt Dateisperren und Sitzungen eine Ablaufzeit. Ist Redis voll, kann diese Richtlinie eine Sperre verwerfen, und zwei Schreibvorgänge können sich dann in die Quere kommen. „noeviction“ mit genug Speicher ist sicherer.
valid-timezone-unknown = Die Zeitzone { $zone } gibt es auf diesem NAS nicht.
valid-timezone-not-dsm = Web Station führt PHP immer in der Zeitzone von { -dsm } aus ({ $dsm }); { $zone } hat andere Regeln. Wählen Sie eine Zone derselben Gruppe oder ändern Sie die Zeitzone von { -dsm } in der Systemsteuerung › Regionale Optionen.

# Was zu tun ist, wo der Manager nichts selbst ändert
guide-show = So geht es
guide-hide = Anleitung ausblenden
guide-open-instance-settings = Einstellungen öffnen
guide-open-install = „Neue Installation“ öffnen
guide-open-update = Seite für Updates öffnen
guide-in-mysqld = In den Abschnitt [mysqld] Ihrer MariaDB-Konfiguration
guide-in-redis-conf = In Ihre redis.conf
guide-in-compose = Oder ans Ende des Startbefehls (redis-server …) in Ihrem Compose-Projekt anhängen
guide-command = Auf dem NAS, per SSH als Administrator angemeldet
guide-test = Von einem beliebigen Rechner
guide-database-own = Diese Datenbank betreiben Sie selbst, deshalb ändert der Manager sie nur auf Ihren Wunsch. Von Hand tragen Sie diese Zeilen in die Konfiguration Ihrer MariaDB ein (in einem Container zum Beispiel als Datei in /etc/mysql/conf.d) und starten Sie die Datenbank neu. Währenddessen ist { -nc } kurz nicht erreichbar. Starten Sie danach eine Prüfung.
guide-database-version = Nötig ist mindestens Version { $minimum }. Sichern Sie zuerst die Datenbank. Im Container: Tragen Sie in Ihrem Compose-Projekt eine neuere Image-Version ein, erstellen Sie das Projekt neu und führen Sie im Container mariadb-upgrade aus. Gehen Sie immer nur vorwärts, nie zurück.
guide-database-package = Im Moment ist nichts zu tun. Wenn Sie wechseln möchten: Eine neue Installation des Managers bringt MariaDB in einem Container mit, und „Umzug auf ein neues NAS“ kann Ihre Daten mitnehmen.
guide-redis-own = Dieses Redis betreiben Sie selbst, deshalb ändert der Manager es nur auf Ihren Wunsch. Von Hand setzen Sie die Grenze auf einem der beiden Wege und starten Sie den Redis-Container neu. Nutzer müssen sich danach eventuell neu anmelden. Starten Sie danach eine Prüfung.
guide-redis-password = Dieses Redis betreiben Sie selbst. Wählen Sie ein langes Passwort aus Buchstaben und Ziffern, tragen Sie es in die redis.conf und in { -nc } ein und starten Sie Redis neu. Beide müssen gleich sein; bis dahin erreicht { -nc } seinen Cache nicht, machen Sie es deshalb im Wartungsmodus. Hält PHP die Sitzungen in Redis, gehört dasselbe Passwort auch in das PHP-Profil in Web Station.
guide-memory-budget = Senken Sie einen der oben genannten Werte, den größten zuerst. OPcache, APCu und, wo der Manager sie betreibt, Datenbank und Redis stehen auf der Einstellungsseite; die PHP-Worker stehen in Web Station im PHP-Profil unter FPM.
guide-php-memory-full = Tragen Sie auf der Einstellungsseite unter PHP einen größeren Wert ein, zum Beispiel das Doppelte von jetzt, und wenden Sie ihn an.
guide-fpm-workers = Öffnen Sie in Web Station die Einstellungen für Skriptsprachen, bearbeiten Sie das PHP-Profil von { -nc } und erhöhen Sie unter FPM die höchste Zahl der Prozesse auf mindestens 8.
guide-data-in-webroot = Prüfen Sie zuerst, ob der Ordner gesperrt ist: Die Antwort muss 403 oder 404 sein. Kommt 200, nehmen Sie { -nc } sofort vom Netz. Den Ordner aus dem Programmordner herauszunehmen ist ein größerer Schritt, weil { -nc } sich den Ort auch in der Datenbank merkt; am sichersten geht es mit „Umzug auf ein neues NAS“, dort wählen Sie einen anderen Datenordner.
guide-trusted-proxies = Tragen Sie nur die genaue Adresse Ihres Reverse-Proxys ein, kein ganzes Netz. Beim Reverse-Proxy von DSM oder einem Tunnel auf diesem NAS ist das 127.0.0.1. Ohne Proxy genügt der erste Befehl.
guide-setup-check = { -nc } meldet: { $detail } Der Befehl zeigt alle Prüfungen noch einmal. Sie stehen auch in { -nc } unter Verwaltungseinstellungen › Übersicht.
guide-logs-harmless = Sie müssen nichts tun. Der Manager sortiert diese Einträge nur aus, damit Sie die echten Fehler sehen.
guide-logs-fpm = War es einmalig, ist nichts zu tun. Passiert es oft, sehen Sie in Web Station nach, ob das PHP-Profil geändert wird oder PHP neu startet, und prüfen Sie den Arbeitsspeicher des NAS.
guide-logs-errors = Letzte Meldung: { $sample } Meist kommt so etwas von einer App. Aktualisieren Sie die darin genannte App oder schalten Sie sie zum Test ab. Bleibt der Fehler, hilft der genaue Text bei der Suche in der { -nc }-Community.
guide-cron-stale = Sehen Sie in DSM unter Systemsteuerung › Aufgabenplaner nach: Ist die Aufgabe eingeschaltet, und was sagt ihr letztes Ergebnis? Dieser Befehl führt sie einmal von Hand aus und zeigt einen Fehler sofort.
guide-database-upgrade = Öffnen Sie die Seite für Updates und starten Sie das Update dort. Geht das nicht, macht dieser Befehl dasselbe.
guide-integrity = Der Befehl nennt jede abweichende Datei. Zusätzliche Dateien können Sie löschen. Geänderte Dateien kommen mit einem Update auf dieselbe oder die nächste Version zurück. Haben Sie eine Datei absichtlich geändert, können Sie das ignorieren.
guide-extension-list = { -nc } läuft weiter. Speichern Sie das PHP-Profil nicht in Web Station, sondern ändern Sie PHP-Werte im Manager. Haben Sie es doch gespeichert, schalten Sie dort die Erweiterung „redis“ wieder ein.
guide-not-installed = Öffnen Sie { -nc } im Browser und schließen Sie die Einrichtung ab, oder löschen Sie den Ordner in der File Station und richten Sie es mit dem Manager neu ein.
guide-default = Der Manager hat hier gerade nichts zu ändern: Ihr eigener Wert ist schon sein Soll. Möchten Sie ihn ändern, tragen Sie auf der Einstellungsseite einen anderen Wert ein.
label-default-quota = Standard-Speicherkontingent
improve-why-nextcloud-sharing-default-quota = { -nc } liest ein Komma als Ende der Zahl: Neue Konten bekommen dann nur ein paar Byte. Tragen Sie ein, was Sie gemeint haben, zum Beispiel „200 GB“, oder „none“ für unbegrenzt.

# Devices, language and the expert page (0.6.11)
devices-list = Gekoppelte Geräte
devices-this = Dieses Gerät
devices-this-session = Sie sind hier als { $user } mit Ihrem { -dsm }-Konto angemeldet. Dieses Gerät ist nicht gekoppelt: Nach dem Schließen der App müssen Sie sich neu anmelden.
devices-this-problem = Das Koppeln bei der Anmeldung hat nicht geklappt: { $reason }
devices-this-pair = Dieses Gerät koppeln
devices-pair-other = Weiteres Gerät koppeln
devices-pair-elsewhere = Weitere Geräte koppeln Sie im Fenster des Managers in { -dsm } oder indem Sie sich auf dem neuen Gerät mit Ihrem { -dsm }-Konto anmelden.
settings-language-device = Wie dieses Gerät
connect-pair = Dieses Gerät koppeln
connect-pair-text = Es bleibt ohne Ihr Passwort verbunden und erscheint unter „Geräte“; dort können Sie es jederzeit entfernen.
connect-device-name = Name dieses Geräts
connect-keychain = Der Passwortspeicher dieses Geräts ist nicht erreichbar, deshalb kann der Schlüssel für die Kopplung nicht sicher aufbewahrt werden.
expert-search = Einstellung suchen
expert-none-found = Keine passende Einstellung.
expert-json-broken = Der JSON-Text unten ist ungültig. Nach der Korrektur erscheinen die Felder wieder.
expert-unset = Vom Manager nicht gesetzt
expert-unset-now = Vom Manager nicht gesetzt (jetzt: { $value })
expert-leave-text = Solange das aus ist, lässt der Manager diesen Teil, wie er ihn gefunden hat, und die Werte hier ändern nichts.
expert-leave-containers = Der Manager verwaltet Datenbank und Redis.
expert-leave-web = Der Manager verwaltet die Einstellungen des Webservers.
expert-leave-cron = Der Manager verwaltet die Aufgabe für Hintergrundaufgaben.
expert-group-fpm = PHP-Prozesse
expert-group-fpm-text = Jeder Prozess beantwortet immer nur eine Anfrage. Mehr Prozesse brauchen mehr Arbeitsspeicher.
expert-group-opcache = PHP-Zwischenspeicher
expert-group-nextcloud = { -nc }: Allgemein
expert-group-sessions = Anmeldung und Sitzungen
expert-group-sharing = Speicherplatz, Teilen und Aufbewahrung
expert-group-previews = Vorschaubilder
expert-group-web = Webserver
expert-php-socket-timeout = Längste Wartezeit auf andere Server (Sekunden)
expert-php-input-vars = Formularfelder pro Anfrage
expert-php-file-uploads = Dateien pro Upload
expert-fpm-mode = Wie Prozesse gestartet werden
expert-fpm-max = Prozesse höchstens
expert-fpm-start = Prozesse beim Start
expert-fpm-min-spare = Freie Prozesse mindestens
expert-fpm-max-spare = Freie Prozesse höchstens
expert-opcache-files = Übersetzte Dateien höchstens
expert-opcache-revalidate = Alle … Sekunden nach geänderten Dateien sehen
expert-opcache-jit = Speicher für den JIT-Compiler
expert-db-buffer-pool = Pufferspeicher (Buffer Pool)
expert-db-log-file = Größe des Redo-Logs
expert-db-log-buffer = Speicher für das Redo-Log
expert-db-packet = Größtes Paket
expert-nc-lock-ttl = Dateisperre endet nach (Sekunden)
expert-nc-language = Standardsprache
expert-nc-locale = Standard-Regionsformat
expert-nc-timezone = Standard-Zeitzone der Benutzer
expert-nc-default-app = App nach der Anmeldung
expert-nc-skeleton = Beispieldateien für neue Benutzer
expert-nc-skeleton-none = Keine
expert-nc-proxies = Vertrauenswürdige Proxys
expert-nc-proxies-hint = Eine Adresse pro Zeile; nur der Proxy vor { -nc }.
expert-nc-check-changes = Nach außerhalb von { -nc } geänderten Dateien sehen
expert-nc-check-changes-0 = Nie (schneller)
expert-nc-check-changes-1 = Bei jedem Zugriff
expert-nc-local-servers = Verbindungen zu Servern im lokalen Netz erlauben
expert-nc-local-servers-hint = Manche Apps brauchen das. Es lässt Benutzer aber auch über { -nc } Geräte in Ihrem Netz erreichen.
expert-nc-internet = { -nc } darf das Internet nutzen
expert-nc-appstore = App-Store
expert-nc-update-notice = Administratoren über neue Versionen informieren
expert-nc-no-web-update = Updates im Browser sperren
expert-nc-session = Sitzung endet nach (Sekunden ohne Aktivität)
expert-nc-remember = Angemeldet bleiben für (Sekunden)
expert-nc-keepalive = Sitzung offen halten, solange eine Seite geöffnet ist
expert-nc-auto-logout = Nach Ablauf der Sitzung abmelden
expert-nc-lost-password = Eigene Seite für vergessene Passwörter
expert-nc-lost-password-hint = „disabled“ entfernt den Link.
expert-nc-signup-link = Link zur kostenlosen Registrierung auf öffentlichen Seiten
expert-nc-share-days = Öffentliche Links laufen ab nach (Tagen)
expert-nc-share-days-hint = 0 = keine Vorgabe.
expert-nc-enumeration = Beim Teilen andere Benutzer vorschlagen
expert-nc-profiles = Benutzerprofile standardmäßig sichtbar
expert-nc-trashbin = Gelöschte Dateien aufbewahren
expert-nc-versions = Alte Dateiversionen aufbewahren
expert-nc-retention-hint = „auto“ = solange Platz ist; „auto, 30“ = höchstens 30 Tage.
expert-nc-activity = Aktivitäten aufbewahren (Tage)
expert-nc-previews = Vorschaubilder erzeugen
expert-nc-preview-x = Größte Breite (Pixel)
expert-nc-preview-y = Größte Höhe (Pixel)
expert-nc-preview-memory = Speicher pro Vorschaubild (MB)
expert-nc-preview-file = Bilder bis zu dieser Größe (MB)
expert-nc-preview-new = Neue Vorschaubilder gleichzeitig
expert-nc-preview-all = Vorschau-Anfragen gleichzeitig
expert-nc-log-file = Protokolldatei
expert-web-timeout = Längste Dauer einer Anfrage (Sekunden)
expert-web-workers = Gleichzeitige Anfragen
expert-web-body-timeout = Upload wird abgebrochen nach (Sekunden ohne Daten)
expert-web-favicon = Browser-Symbole aus dem { -nc }-Design liefern
expert-jobs-mode = Wie Hintergrundaufgaben laufen
expert-jobs-mail = E-Mail, wenn die Aufgabe fehlschlägt
page-failed = Diese Seite ließ sich nicht anzeigen. Die anderen Seiten funktionieren weiter.

# Services of the user's own and the address from the internet (0.6.12)
action-incorporate = Einarbeiten
own-problem = Der Manager kann das nicht selbst einarbeiten:
own-problem-command = Der Container startet mit einem eigenen Befehl, den der Manager nicht zerlegt.
own-problem-no-project = Der Container gehört zu keinem Compose-Projekt, es gibt also keine Datei für seinen Startbefehl.
own-problem-several-files = Das Projekt besteht aus mehreren Compose-Dateien.
own-problem-yaml = Die Compose-Datei ist so geschrieben, dass der Manager sie nicht sicher ändern kann.
own-problem-file = Die Einstellungsdatei ist keine einfache Datei auf einem Volume, oder jeder darf sie ändern.
own-problem-differs = Die Compose-Datei enthält Änderungen, die der laufende Container noch nicht hat. Erstellen Sie das Projekt zuerst im Container Manager neu.
own-problem-image = Ein neueres Image ist schon geladen. Ein Neustart würde den Dienst mit aktualisieren; erstellen Sie das Projekt zuerst im Container Manager neu.
own-problem-stopped = Der Container läuft nicht.
own-problem-missing = Der Container wurde nicht mehr gefunden.
own-problem-not-found = Die Adresse des Dienstes in der config.php führt zu keinem Container auf diesem NAS.
own-problem-values = Die Werte passen nicht zu diesem Dienst.
error-own-problem-command = Der Container startet mit einem eigenen Befehl, den der Manager nicht zerlegt. Es wurde nichts geändert.
error-own-problem-no-project = Der Container gehört zu keinem Compose-Projekt. Es wurde nichts geändert.
error-own-problem-several-files = Das Projekt besteht aus mehreren Compose-Dateien. Es wurde nichts geändert.
error-own-problem-yaml = Die Compose-Datei ist so geschrieben, dass der Manager sie nicht sicher ändern kann. Es wurde nichts geändert.
error-own-problem-file = Die Einstellungsdatei ist keine einfache Datei auf einem Volume, oder jeder darf sie ändern. Es wurde nichts geändert.
error-own-problem-differs = Die Compose-Datei enthält Änderungen, die der laufende Container noch nicht hat. Erstellen Sie das Projekt zuerst im Container Manager neu. Es wurde nichts geändert.
error-own-problem-image = Ein neueres Image ist geladen und würde mit gestartet. Erstellen Sie das Projekt zuerst im Container Manager neu. Es wurde nichts geändert.
error-own-problem-stopped = Der Container läuft nicht. Es wurde nichts geändert.
error-own-problem-missing = Der Container wurde nicht mehr gefunden. Starten Sie eine Prüfung und versuchen Sie es noch einmal.
error-own-problem-values = Die Werte passen nicht zu diesem Dienst. Es wurde nichts geändert.
error-own-changed = Die Datei wurde nach der Vorschau geändert. Es wurde nichts geschrieben; öffnen Sie die Vorschau noch einmal.
error-own-reverted = Der Dienst startete mit den neuen Werten nicht. Die Datei ist wie vorher, und der Dienst läuft wieder.
error-own-failed = Der Dienst läuft nach der Änderung nicht. Sehen Sie sein Protokoll im Container Manager an; unter „Änderungen und Rückgängig“ liegt die Datei im alten Stand.
error-own-changed-since = Die Datei wurde nach dieser Änderung noch einmal bearbeitet und deshalb nicht zurückgesetzt. Nehmen Sie die Werte von Hand heraus.
change-own-redis = Werte für Ihr Redis „{ $container }“, danach Neustart
change-own-database = Werte für Ihre Datenbank „{ $container }“, danach Neustart
settings-db-own-ask = Diese Datenbank läuft in Ihrem eigenen Container „{ $name }“. Der Manager lässt sie in Ruhe, bis Sie hier Werte umsetzen: Dann trägt er nur diese in ihre Einstellungen ein, mit Vorschau und Rückgängig, und startet sie neu.
expert-db-own = Diese Datenbank läuft in Ihrem eigenen Container. „Soll-Zustand umsetzen“ lässt sie in Ruhe; über die Einstellungsseite lassen sich Werte einarbeiten.
devices-internet = Adresse aus dem Internet
devices-internet-hint = Kommt in den Kopplungscode. Apps versuchen zuerst das lokale Netz und nehmen diese Adresse, wenn das NAS dort nicht zu finden ist. Leer lassen, wenn { -dsm } aus dem Internet nicht erreichbar ist; sicherer ist ein VPN. { -quickconnect }-Adressen funktionieren hier nicht.
devices-ways = Die App versucht diese Adressen in dieser Reihenfolge:
error-internet-address = Das ist keine Adresse von { -dsm }. Verwenden Sie eine Form wie https://nas.example.com:5001.

# Messages on paired devices (0.6.13)
messages-title = Meldungen auf diesem Gerät
messages-text = Sagt Ihnen, wenn die regelmäßige Prüfung ein neues Problem findet oder eine regelmäßige Sicherung fehlschlägt, auch bei geschlossener App. Dieselben Meldungen erscheinen auf dem { -dsm }-Desktop.
messages-privacy = Ihr NAS weckt dieses Gerät über den Push-Dienst von Google, ohne zu sagen, warum. Die App fragt dann direkt bei Ihrem NAS nach. Google sieht, dass und wann es etwas Neues gibt, nie, was es ist.
messages-test = Testmeldung senden
messages-test-sent = Gesendet. Sie sollte in wenigen Sekunden ankommen.
messages-badge = Meldungen
error-push-no-google = Dieses Gerät hat keine Google-Dienste, deshalb kann Ihr NAS es nicht wecken. Die Meldungen stehen weiterhin auf dem { -dsm }-Desktop.
error-push-not-allowed = Android erlaubt der App keine Meldungen. Erlauben Sie sie in den Einstellungen Ihres Geräts unter Apps › Manager for Nextcloud › Benachrichtigungen.
error-push-no-token = Die Google-Dienste haben nicht geantwortet. Prüfen Sie die Internetverbindung dieses Geräts und versuchen Sie es noch einmal.
error-push-device-only = Nur ein gekoppeltes Gerät kann Meldungen anzeigen.
error-push-unreachable = Ihr NAS konnte den Push-Dienst von Google nicht erreichen. Prüfen Sie seine Internetverbindung und Firewall.
error-push-gone = Dieses Gerät ist nicht mehr angemeldet. Schalten Sie die Meldungen aus und wieder ein.
audit-notifications = Meldungen auf einem Gerät

# Pairing with the short code (0.6.15)
devices-copy = Kopplungstext kopieren
devices-copy-failed = Der Browser erlaubt das Kopieren nicht. Markieren Sie den Text unten und kopieren Sie ihn selbst.
devices-text = Kopplungstext anzeigen
connect-code-address = Der kurze Code sagt nicht, wo Ihr NAS ist: die Adresse, unter der Sie { -dsm } öffnen, zum Beispiel https://nas.example.com:5001.
error-address = Diese Adresse kann die App nicht verwenden. Schreiben Sie sie wie im Browser, mit https und Port, zum Beispiel https://nas.example.com:5001.
error-pairing-text = Der Kopplungstext ist unvollständig. Kopieren Sie ihn im Fenster des Managers in { -dsm } noch einmal.

# Scanning the QR code (0.6.16)
connect-scan-button = QR-Code scannen
connect-scan-phone = Öffnen Sie in { -dsm } den Manager, wählen Sie „Geräte und Fernzugriff › { devices-pair }“ und scannen Sie den QR-Code, der dort erscheint.
connect-scan-aim = Halten Sie die Kamera auf den QR-Code im Fenster des Managers.
connect-scan-other = Das ist kein Kopplungscode des Managers.
connect-scan-denied = Die App darf die Kamera nicht benutzen. Erlauben Sie es in den Einstellungen des Telefons unter „Apps › { -app } › Berechtigungen“, oder geben Sie den Code unten ein.
connect-scan-failed = Die Kamera ließ sich nicht starten. Geben Sie den Code stattdessen unten ein.
connect-scan-instead = Oder geben Sie den Kopplungstext oder den kurzen Code ein:

# Nextcloud's own database checks, put in order (0.6.17)
finding-db-slow-counter = Die Zahl der langsamen Abfragen ist veraltet
finding-db-slow-counter-why = MariaDB hat früher schnelle Abfragen als langsam gezählt und tut es nicht mehr. Im Zähler stehen sie noch, deshalb meldet { -nc } weiter „Slow query ratio“, bis die Datenbank einmal neu startet.
finding-db-slow-queries = Einige Datenbankabfragen sind langsam
finding-db-slow-queries-why = Mehr Abfragen als üblich dauern länger als die Grenze der Datenbank (long_query_time). Das Protokoll langsamer Abfragen zeigt, welche es sind.
guide-slow-counter = Starten Sie die Datenbank einmal neu; die Zählung beginnt dann von vorn. { -nc } ist kurz nicht erreichbar. Starten Sie danach eine Prüfung.
guide-slow-queries = Schalten Sie auf der Einstellungsseite für einige Tage das Protokoll langsamer Abfragen ein. Die Einträge nennen die Abfragen und ihre Dauer. Oft fehlt ein Index, den die Prüfung auf dieser Seite findet, oder die Datenbank hat zu wenig Speicher.
advice-title = Datenbankprüfungen von { -nc }
advice-text = In { -nc } stehen diese Ergebnisse unter „Verwaltungseinstellungen › System“. Sie bedeuten:
advice-check = Prüfung
advice-value = Wert
advice-meaning = Bedeutung
advice-per-hour = { $count } pro Stunde
advice-harmless = Harmlos
advice-harmless-why = { -nc } meldet diese Werte schon ab wenigen Zeilen pro Stunde, deshalb zeigt sie jede benutzte Installation. Nichts zu tun. Legen Sie keine eigenen Indizes an: { -nc } verwaltet seine Tabellen selbst.
advice-high = Viel
advice-high-why = Die Datenbank liest viel. Das zählt nur, wenn sich { -nc } langsam anfühlt; sehen Sie dann auf dieser Seite nach fehlenden Indizes und einem größeren Puffer.
advice-unindexed = Fehlalarm
advice-unindexed-why = Schnelle Abfragen zählen wegen einer Einstellung als langsam. Der Befund „{ finding-db-slow-log-noise }“ auf dieser Seite beendet das.
advice-earlier = Alter Stand
advice-earlier-why = Die Abfragen wurden früher gezählt, seitdem kamen kaum welche dazu. Ein einmaliger Neustart der Datenbank leert den Zähler.
advice-slow = Wirklich langsam
advice-slow-why = Abfragen dauern länger, als sie sollten. Der Befund auf dieser Seite sagt, wie Sie sie finden.
advice-waiting = Zählt noch
advice-waiting-why = Unter den jetzigen Einstellungen wurden noch zu wenige Abfragen gezählt. Eine spätere Prüfung zeigt, ob Abfragen wirklich langsam sind.

# Newer images for the database and Redis (0.6.18)
finding-upd-database-image = Eine neuere MariaDB ist verfügbar
finding-upd-database-image-why = Für das Image des Datenbank-Containers „{ $container }“ gibt es eine neuere Version in der Reihe, die { -nc } empfiehlt: Fehlerbehebungen, auch für die Sicherheit. Das Update lädt das Image und startet den Container neu; { -nc } ist kurz nicht erreichbar. Ein Schritt in eine andere Reihe sichert vorher die Datenbank und lässt sich nicht rückgängig machen.
finding-upd-cache-image = Ein neueres Redis ist verfügbar
finding-upd-cache-image-why = Für das Image des Redis-Containers „{ $container }“ gibt es eine neuere Version zum verwendeten Tag. Das Update lädt das Image und startet den Container neu; Nutzer müssen sich eventuell neu anmelden.
finding-db-unreachable = Die Datenbank hat nicht geantwortet
finding-db-unreachable-why = Während dieser Prüfung hat { -nc } seine Datenbank nicht erreicht ({ $current }), ihre Werte ließen sich also nicht lesen. Meist startete sie gerade, etwa nach einer Änderung an ihrem Container.
guide-service-image = Der Manager lädt das Image und startet den Container damit. Von Hand: Tragen Sie dieses Image in Ihre Compose-Datei ein, laden Sie es und erstellen Sie den Container im Container Manager neu (Projekt › Aktion › Erstellen).
guide-in-compose-image = In Ihrer Compose-Datei beim Dienst
guide-db-unreachable = Warten Sie eine Minute und starten Sie erneut eine Prüfung. Bleibt es so, sehen Sie im Container Manager nach Zustand und Protokoll des Datenbank-Containers.
service-problem-auto-upgrade = Dieser Schritt geht in eine andere MariaDB-Reihe, deren Dateien beim Start aktualisiert werden müssen. Tragen Sie MARIADB_AUTO_UPGRADE: "1" in die Umgebung des Datenbankdienstes ein und starten Sie dann eine Prüfung.
own-problem-image-line = Das Image des Dienstes steht nicht als einfacher Wert in der Compose-Datei (zum Beispiel als Variable).
error-own-problem-image-line = Das Image des Dienstes steht nicht als einfacher Wert in der Compose-Datei. Es wurde nichts geändert.
error-service-pull-failed = Das Image ließ sich nicht von Docker Hub laden. Es wurde nichts geändert; prüfen Sie die Internetverbindung des NAS.
change-service-image = { $container }: { $from } → { $to }, Image { $image }, danach Neustart
change-service-backup = Datenbank sichern vor dem Upgrade von { $container }
update-services = Datenbank und Redis vor { -nc } mit aktualisieren:
update-service-database = MariaDB { $from } → { $to }
update-service-cache = Redis { $from } → { $to }
update-service-major = Andere Reihe: Die Datenbank wird vorher gesichert; danach führt nur diese Sicherung zurück.

# Dates and marks in the log centre (0.6.19)
log-last = Zuletzt { $ago } ({ $date })
log-first = zuerst { $date }
log-day = { $count } in den letzten 24 Stunden
log-no-time = Dieses Protokoll nennt keine Zeit.
log-site-own = diese { -nc }
log-site-other = andere Website auf diesem NAS, nicht { -nc }
log-done = Erledigt
finding-checked = Was geprüft wurde
log-done-all = Alle als erledigt markieren
log-done-text = „Erledigt“ blendet die Einträge bis jetzt aus. Die Protokolldateien bleiben, wie sie sind; kommt dieselbe Meldung wieder, erscheint sie wieder. Meldungen ohne neuen Eintrag seit einer Woche stehen nur noch hier.
log-show-again = Erledigte wieder anzeigen ({ $count })
log-more = Weitere Protokollmeldungen
log-more-empty = Keine weiteren Meldungen.
log-kind-upstream-refused = Der Dienst hinter dieser Adresse nahm keine Verbindung an: Er war gestoppt oder startete gerade.
log-kind-header-too-big = Eine Antwort hatte größere Kopfzeilen, als nginx hier annimmt.
log-kind-ssl-handshake = Jemand hat eine verschlüsselte Verbindung begonnen und abgebrochen oder veraltete Verschlüsselung verlangt, meist Scanner aus dem Internet. Harmlos.
log-kind-forbidden = Eine Anfrage nach einer geschützten Datei wurde abgewiesen, so soll es sein. Harmlos.
guide-logs-errors-nginx = nginx ist der Webserver von { -dsm } vor allen Websites und Paketen des NAS. Zeit und Text oben sagen, was es war. Stammen die Einträge alle aus einem Moment, etwa von einem Neustart oder Update, markieren Sie sie als erledigt. Kommen immer neue, helfen die vollständigen Zeilen, die auch Adresse und Besucher nennen:
guide-logs-errors-web = Zeit und Text oben sagen, was es war. Stammen die Einträge alle aus einem Moment, etwa von einem Neustart oder Update, markieren Sie sie als erledigt. Kommen immer neue, sehen Sie sich die vollständigen Zeilen an:
version-app-older = Diese App hat Version { $app }, das Paket auf dem NAS { $nas }. Installieren Sie auch die App in Version { $nas }: Sonst kann auf einzelnen Seiten etwas fehlen oder nicht gehen.
version-nas-older = Das Paket auf dem NAS hat Version { $nas }, diese App { $app }. Aktualisieren Sie auch das Paket in { -dsm }: Sonst kann auf einzelnen Seiten etwas fehlen oder nicht gehen.
audit-logs-seen = Protokollmeldungen markiert

# Checks that passed: the good state and what was checked (0.6.19)
finding-db-buffer-pool-ok = Der Datenbank-Cache ist groß genug
finding-db-buffer-pool-ok-why = Der InnoDB-Pufferpool hält Tabellen im Speicher, die Datenbank liest selten von der Platte.
finding-db-missing-indices-ok = Die Datenbank hat alle Indizes
finding-db-missing-indices-ok-why = Nach Updates braucht { -nc } manchmal neue Indizes. Es fehlt keiner.
finding-db-transaction-isolation-ok = Die Isolationsstufe der Datenbank passt
finding-db-transaction-isolation-ok-why = Sie steht auf READ-COMMITTED, wie { -nc } es gegen Verklemmungen empfiehlt.
finding-logs-loglevel-ok = Das Protokoll hält nur Warnungen und Fehler fest
finding-logs-loglevel-ok-why = Die Stufe ist 2 oder höher, Debug- und Info-Einträge füllen das Protokoll also nicht.
finding-perf-apache-workers-ok = Apache nimmt so viele Anfragen an wie eingestellt
finding-perf-apache-workers-ok-why = Die Zahl der Anfragen passt zu den Grenzen von Apache, nichts wird abgerundet.
finding-perf-cli-extensions-ok = occ und Hintergrundjobs haben ihre Erweiterungen
finding-perf-cli-extensions-ok-why = Die Kommandozeile hat eigene PHP-Einstellungen. Die Caches, die { -nc } nutzt (APCu, Redis), sind auch dort geladen, occ und cron.php funktionieren also.
finding-perf-cli-memory-ok = occ hat genug Arbeitsspeicher
finding-perf-cli-memory-ok-why = Die Kommandozeile darf mindestens 512 MB nutzen, wie { -nc } es verlangt.
finding-perf-cli-memory-over-ram-ok = occ und Hintergrundjobs haben eine sinnvolle Speichergrenze
finding-perf-cli-memory-over-ram-ok-why = Ein fehlerhafter Auftrag kann nicht mehr Speicher nehmen, als das NAS hat.
finding-perf-fpm-workers-ok = Es gibt genug PHP-Worker
finding-perf-fpm-workers-ok-why = Jeder Worker beantwortet eine Anfrage gleichzeitig. Ihre Zahl passt zu diesem NAS.
finding-perf-memcache-local-ok = Der lokale Speicher-Cache ist aktiv
finding-perf-memcache-local-ok-why = { -nc } hält oft genutzte Daten im Arbeitsspeicher, Seiten öffnen dadurch schneller.
finding-perf-memcache-redis-ok = Redis übernimmt Sperren und gemeinsamen Cache
finding-perf-memcache-redis-ok-why = Sperren liegen in Redis statt in der Datenbank: schneller und ohne Fehler wie „Datei ist gesperrt“.
finding-perf-memory-budget-ok = Der reservierte Speicher passt zum NAS
finding-perf-memory-budget-ok-why = OPcache, APCu, PHP-Worker, Datenbank und Redis zusammen lassen genug für { -dsm }, den Dateicache und Spitzen übrig.
finding-perf-opcache-interned-ok = Für PHP-Zeichenketten ist genug Speicher da
finding-perf-opcache-interned-ok-why = Mindestens 16 MB sind eingestellt, wie { -nc } es empfiehlt.
finding-perf-opcache-memory-ok = Für übersetztes PHP ist genug Speicher da
finding-perf-opcache-memory-ok-why = Der OPcache hält übersetzten Code im Speicher, PHP muss ihn nicht immer wieder neu übersetzen.
finding-perf-output-buffering-ok = Die Ausgabepufferung ist aus
finding-perf-output-buffering-ok-why = So braucht es { -nc } seit 29.0.8 für Downloads und manche Apps.
finding-perf-overcommit-ok = Der Kernel-Wert für Redis ist gesetzt
finding-perf-overcommit-ok-why = Mit vm.overcommit_memory = 1 kann Redis seine Daten auch bei knappem Speicher sichern.
finding-perf-php-memory-ok = PHP hat genug Arbeitsspeicher
finding-perf-php-memory-ok-why = Eine Anfrage darf mindestens 512 MB nutzen, wie { -nc } es empfiehlt, etwa für große Ordner und Vorschauen.
finding-perf-php-memory-over-ram-ok = PHP-Anfragen haben eine sinnvolle Speichergrenze
finding-perf-php-memory-over-ram-ok-why = Eine fehlerhafte Anfrage kann nicht mehr Speicher nehmen, als das NAS hat.
finding-perf-redis-memory-ok = Redis hat genug freien Speicher
finding-perf-redis-memory-ok-why = Es ist weit von seiner Grenze entfernt und kann neue Sperren und Sitzungen aufnehmen.
finding-perf-redis-sessions-ok = Die Anmeldesitzungen liegen in Redis
finding-perf-redis-sessions-ok-why = PHP hält die Sitzungen wie gewünscht dort, nicht in Dateien.
finding-perf-timezone-ok = PHP nutzt die Zeitzone von { -dsm }
finding-perf-timezone-ok-why = Zeiten in Protokollen und Erinnerungen stimmen.
finding-sec-data-in-webroot-ok = Der Datenordner liegt außerhalb des Programmordners
finding-sec-data-in-webroot-ok-why = Er ist aus dem Internet nicht erreichbar, auch wenn eine Regel des Webservers fehlt.
finding-sec-hsts-ok = HSTS ist an
finding-sec-hsts-ok-why = Browser nutzen für Ihre { -nc } immer HTTPS.
finding-sec-https-ok = { -nc } weiß, dass es über HTTPS läuft
finding-sec-https-ok-why = Links und Weiterleitungen nutzen https.
finding-sec-nginx-rules-ok = nginx hat die Regeln für { -nc }
finding-sec-nginx-rules-ok-why = Ordner mit Einstellungen und Daten sind gesperrt, und hochgeladene Dateien laufen nicht als PHP.
finding-sec-open-basedir-typo-ok = Die Liste der erlaubten PHP-Ordner ist richtig geschrieben
finding-sec-open-basedir-typo-ok-why = open_basedir trennt seine Ordner, wie es soll, jeder Eintrag wirkt also.
finding-sec-permissions-ok = Die Rechte sind angezogen
finding-sec-permissions-ok-why = Der Webserver kann nur ändern, was { -nc } braucht, und andere können die Dateien nicht lesen.
finding-sec-redis-password-ok = Redis hat ein Passwort
finding-sec-redis-password-ok-why = Andere Programme auf dem NAS können Cache und Sitzungen nicht lesen.
finding-sec-trusted-domains-ok = Die Adresse ist eine vertrauenswürdige Domain
finding-sec-trusted-domains-ok-why = { -nc } antwortet unter der Adresse, für die es eingerichtet ist.
finding-upd-background-mode-ok = Hintergrundjobs stehen auf Cron
finding-upd-background-mode-ok-why = { -nc } überlässt seine Wartung der Aufgabe in { -dsm }.
finding-upd-cron-task-ok = Die Aufgabe für Hintergrundjobs ist da und läuft
finding-upd-cron-task-ok-why = { -dsm } startet die Wartung von { -nc } regelmäßig.
finding-upd-eadir-ok = Keine @eaDir-Ordner im Programmordner
finding-upd-eadir-ok-why = Die Indizierung von { -dsm } hat dort nichts hinterlassen, was die Integritätsprüfung melden würde.
finding-upd-fpm-redis-ok = Das PHP-Profil lädt die Erweiterung redis
finding-upd-fpm-redis-ok-why = Das PHP der Website kann Redis erreichen.
finding-upd-integrity-ok = Die Integritätsprüfung hat nichts gefunden
finding-upd-integrity-ok-why = Die Dateien im Programmordner entsprechen dem Release.
finding-upd-nc-config-ok = Die Einstellungen von { -nc } entsprechen dem Soll-Zustand
finding-upd-nc-config-ok-why = Keine davon hat sich geändert.
finding-upd-php-cli-ok = PHP für occ und Hintergrundjobs hat seine Werte
finding-upd-php-cli-ok-why = Die Werte der Kommandozeile entsprechen dem Soll-Zustand.
finding-upd-php-profile-lost-ok = Das PHP-Profil hat alle seine Werte
finding-upd-php-profile-lost-ok-why = Speicherlimit, Upload-Größe und die übrigen stehen weiterhin im Profil von Web Station.
finding-upd-redis-extension-list-ok = Web Station bietet die Erweiterung redis an
finding-upd-redis-extension-list-ok-why = Wer das PHP-Profil dort speichert, verliert redis nicht.
finding-upd-sysctl-ok = Die Kernel-Werte sind gesetzt
finding-upd-sysctl-ok-why = Sie gingen bei keinem Update von { -dsm } verloren.

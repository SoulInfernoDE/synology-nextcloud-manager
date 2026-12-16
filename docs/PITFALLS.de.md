# Stolperfallen von Nextcloud unter Synology DSM

[English](PITFALLS.md)

Was der Manager über DSM 7.2 weiß und warum er tut, was er tut. Alle Pfade
sind Standardwerte von DSM; `cloud.example.com` steht für Ihre Adresse.

## Web Station

- **Das Stammverzeichnis eines Dienstes ist relativ zur Freigabe.** Die API
  von Web Station erwartet `web/nextcloud`, nicht `/volume1/web/nextcloud`;
  ein absoluter Pfad ergibt Fehler 1020. Eine leere Beschreibung ergibt 1001,
  fehlende Ordnerrechte ergeben 1022.
- **Werte im PHP-Profil werden ohne Anführungszeichen** in die erzeugte
  ini geschrieben. Ein Wert mit `&`, `;` oder `=` (zum Beispiel ein
  `session.save_path` für Redis mit Passwort) legt den Pool lahm. Der Manager
  setzt solche Werte in Anführungszeichen.
- **In den PHP-Profilen von Synology ist `output_buffering` standardmäßig**
  an. Nextcloud 29.0.8 und neuer braucht es aus.
- **FPM-Pool und CLI-PHP sind getrennt.** Erweiterungen und Grenzen im
  Web-Station-Profil gelten nicht für `occ` und `cron.php`. Der Manager
  schreibt `zz-nextcloud-manager.ini` für das CLI-PHP (APCu mit
  `apc.enable_cli`, Redis, Speichergrenze).
- **`open_basedir`** muss den Programmordner, den Datenordner und `/tmp`
  enthalten; ein fehlender Doppelpunkt klebt zwei Ordner zusammen, und beide
  funktionieren nicht mehr. Web Station legt pro Dienst in
  `conf.d/service-<id>.ini` einen Abschnitt `[PATH=<Wurzel>]` an, der die
  Wurzel des Dienstes vor den Wert des Profils setzt; dieser Abschnitt gilt
  für die Anfragen an Nextcloud.
- **Eine Aktualisierung eines PHP-Profils ersetzt es:** PHP-Werte,
  Erweiterungen und Beschreibung, die darin fehlen, sind danach weg, eine
  weggelassene Beschreibung wird leer. Der Manager liest das Profil und
  ändert nur seine eigenen Werte.
- **Ein PHP-Profil kann mehrere Dienste bedienen.** Eine Änderung am Profil
  ändert sie alle. Einem Dienst ein anderes Profil zu geben braucht
  `apply_permission: true` (sonst 1022); die UUID eines neuen Profils wählt
  Web Station selbst, und zum Entfernen eines Profils dient `uuids` als
  Liste.
- **Zeitzone:** Die PHP-Pakete setzen `Europe/Amsterdam`, wenn das Profil
  nichts anderes sagt.

## Apache (Paket httpd 2.4)

- Web Station setzt `MaxRequestWorkers 150`. Apache rundet das mit dem
  Standardwert von `ServerLimit` auf 128 ab. Der Manager setzt beide Werte
  zusammen.
- Testen Sie mit `httpd24 -t -f /usr/local/etc/apache24/conf/httpd24.conf`
  vor `synosystemctl reload pkg-apache24`.
- Apache liest die `.htaccess` von Nextcloud; die Sicherheitsregeln kommen
  also mit Nextcloud selbst.

## nginx

- nginx beachtet `.htaccess` nicht. Ohne eigene Regeln sind `config/`,
  `data/`, `lib/`, `3rdparty/` und `occ` erreichbar. Der Manager schreibt die
  Regeln aus dem Administrationshandbuch von Nextcloud in die `user.conf` des
  Dienstes, innerhalb von `location ^~ /`.
- Mit den Fehlerseiten von Web Station macht `fastcgi_intercept_errors on`
  aus der 401 von Nextcloud eine 404, und WebDAV-Clients können sich nicht
  anmelden. Der Manager schaltet die Einstellung für den Dienst aus.
- Testen Sie mit `nginx -t` vor `synosystemctl reload nginx`.

## Datenbank und Cache in Container Manager

- MariaDB und Redis lauschen nur auf Unix-Sockets im Projektordner; es wird
  kein TCP-Port veröffentlicht.
- Mit `skip_networking` schlägt `healthcheck.sh --connect` des offiziellen
  Images immer fehl. Verwenden Sie
  `--su-mysql --no-connect --innodb_initialized`.
- Redis in einem Compose-Netzwerk darf nicht an `127.0.0.1` gebunden sein,
  wenn Nextcloud in einem anderen Container läuft; binden Sie es an
  `* -::*` und schützen Sie es mit einem Passwort.
- `vm.overcommit_memory = 1` erlaubt Redis, auch bei knappem Speicher im
  Hintergrund zu speichern.
- Das eigene Paket MariaDB 10 von Synology bleibt bei 10.11; wenn Nextcloud
  diese Version nicht mehr unterstützt, gibt es keine Updates mehr. Ein Umzug
  in einen Container wird angeboten.

## Redis unter DSM

- DSM betreibt ein eigenes Redis für die Weboberfläche (`synocached`, Socket
  `/run/synocached.sock`); der Virtual Machine Manager bringt ein weiteres
  mit. Beide gehören DSM und dürfen nie Daten von Nextcloud aufnehmen.
- Ein Socket-Pfad verrät nicht, wem das Redis gehört: Vergleichen Sie ihn
  mit den Ordnern, die die Container einbinden. Das Container-Image von
  Nextcloud schreibt den Host als `tcp://redis`.
- `SYNO.Core.Package.Feed` (`list`, `add`, `delete`) erwartet `list` als
  JSON in einer Zeichenkette. Dieselbe Adresse mit und ohne Schrägstrich am
  Ende gilt dort als zwei Quellen; vergleichen Sie deshalb die Hostnamen.
- Nextcloud gibt Dateisperren und Sitzungen wie Cache-Einträgen eine
  Ablaufzeit. Mit `volatile-*` oder `allkeys-*` kann ein volles Redis eine
  Sperre verwerfen; `noeviction` lehnt stattdessen Schreibvorgänge ab. Geben
  Sie Redis Reserve und behalten Sie es im Blick.
- Das SynoCommunity-Paket `redis` lauscht auf `127.0.0.1:6379` ohne Passwort
  und ohne Socket, mit höchstens 64 MB und der Richtlinie `noeviction`: Ist
  es voll, schlagen Schreibvorgänge von Nextcloud fehl. Seine Konfiguration
  ist `/var/packages/redis/var/redis.conf`; spätere Zeilen gewinnen, also
  kann ein Block am Ende einen Socket, ein Passwort und passende
  Speicherwerte ergänzen.
- PHP-FPM braucht die Erweiterung `redis` im Web-Station-Profil; die
  Kommandozeile lädt sie aus ihrer eigenen ini. Fehlt sie, funktioniert
  `occ`, aber jede Seite scheitert mit 500.
- Nextcloud kann seine Daten nicht in Redis halten: Dateien, Konten und
  Freigaben bleiben in MariaDB, MySQL oder PostgreSQL. `dbindex` wählt nur
  eine der 16 Datenbanken von Redis.

## Zeitzonen

- DSM kennt Gruppen statt Städte: „Amsterdam, Berlin, Rome, Stockholm,
  Vienna“ wird als `timezone="Amsterdam"` gespeichert und `/etc/localtime`
  zeigt auf `Europe/Amsterdam`. Europe/Berlin hat seit 1977 dieselben Regeln.
- Web Station schreibt beim Start `/run/php-fpm/conf.d/timezone.ini` mit der
  DSM-Zone und lädt sie nach jedem PHP-Profil: PHP-FPM läuft immer in der
  Zone von DSM, egal was das Profil sagt. Die Kommandozeile liest ihre
  eigene `timezone.ini`, die eine spätere Datei überschreiben kann.
- Benannte Zonen in MariaDB brauchen deren Zeitzonentabellen; `TZ` für den
  Container und `default_time_zone = SYSTEM` brauchen keine.

## Paket-Updates

- DSM führt `preuninst` und `postuninst` des alten Pakets auch bei einem
  Update aus (`SYNOPKG_PKG_STATUS=UPGRADE`). Was dort Aufgaben oder Daten
  entfernt, muss das prüfen.

## Aufgabenplaner

- Eine Aufgabe kann nicht als `http` laufen. Hintergrundjobs laufen als
  root-Aufgabe mit `sudo -u http php -f cron.php`.
- Aufgaben liegen in `/usr/syno/etc/synoschedule.d/root/<id>.task`; der
  Befehl steht dort in base64.

## DSM-Updates

- Updates von DSM und Paketen schreiben PHP-Profile, `user.conf`-Dateien und
  sysctl neu. Die Abweichungsprüfung vergleicht die verwalteten Werte nach
  Zeitplan und nach dem Start.
- Die Indizierung von DSM legt `@eaDir`-Ordner im Programmordner an; dann
  schlägt die Integritätsprüfung von Nextcloud fehl. Der Manager entfernt sie
  im Update-Ablauf.

## Rechte

- Empfohlen: Eigentümer `root:http`, Ordner 750, Dateien 640; `apps/`,
  `config/`, `themes/` und `updater/` gehören `http`, weil Nextcloud dort
  schreibt. Der Datenordner gehört `http` und bleibt unverändert.
- Der Updater von Nextcloud braucht Schreibrechte auf den ganzen
  Programmordner. Der Update-Ablauf öffnet ihn, startet den Updater und zieht
  die Rechte danach wieder an.

## Reverse Proxy und HTTPS

- Hinter dem Reverse Proxy von DSM oder einem Portal braucht Nextcloud
  `overwriteprotocol = https` und den Proxy in `trusted_proxies`; wer einem
  ganzen Netz vertraut, lässt Clients ihre Adresse fälschen.
- HSTS wird im Portal von Web Station oder im Reverse Proxy gesetzt, nicht in
  Nextcloud.

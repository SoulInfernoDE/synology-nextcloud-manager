# Architektur

[English](ARCHITECTURE.md)

## Bestandteile

```
 DSM window (Svelte)          Desktop / Android app (Tauri 2)
        │  SynoToken                    │  signed requests (ECDSA P-256)
        ▼                               ▼
 /webman/3rdparty/NCManager/api.cgi  ◄──┘  (DSM's own HTTPS port)
        │  ncmanager cgi: checks origin, client header, DSM session, admin group
        ▼
 agent.sock (0600, peer uid checked)
        │
 ncmanager serve  ── runs as package user NCManager
   engine: check · plan · apply · undo · install · update · drift
        │  typed line-JSON requests
        ▼
 /run/ncm-helper/helper.sock (0660 root:NCManager)
        │
 ncmanager helper ── runs as root, started by a DSM boot task
   Web Station API · files · PHP profiles · Apache/nginx · Docker compose ·
   occ · sysctl · scheduled tasks · backups
```

Eine statische Programmdatei (`ncmanager`, musl) übernimmt alle Rollen:
`serve`, `cgi`, `helper`, `retire`, `task-script`, `openapi`, `call` und
`version`. Das SPK enthält eine Programmdatei je Prozessorfamilie (x86_64,
aarch64, armv7) und wählt beim Start die passende aus.

### Crates und Pakete

| Pfad | Zweck |
|---|---|
| `crates/ncm-api` | API-Typen (serde, utoipa), Header-Namen, das Signaturverfahren |
| `crates/ncm-core` | Reine Logik ohne Ein- und Ausgabe: Regeln, Pläne, Konfigurationsgeneratoren, Prüfung von Eingaben, Unkenntlichmachen, Helfer-Protokoll |
| `crates/ncm-agent` | Die Programmdatei: HTTP-Server, CGI-Gateway, Engine, Aufträge, root-Helfer |
| `crates/ncm-client` | Rust-Client für andere Programme (Anmeldung, Kopplung, signierte Anfragen, Pinning) |
| `crates/ncm-mockdsm` | Ein nachgebildetes NAS für Vertragstests |
| `crates/ncm-app` | Tauri-2-App für Desktop und Android |
| `crates/tauri-plugin-ncm-keystore` | Schlüssel im Android Keystore für die App |
| `ui/views` | `@ncmanager/views`: alle Seiten als Svelte-5-Komponenten |
| `ui/app` | Der App-Rahmen für das DSM-Fenster und die Tauri-App |
| `locales/<lang>/manager.ftl` | Fluent-Kataloge, Englisch ist Basis und Rückfallsprache |
| `packaging/synology` | SPK-Steuerdateien, Skripte, Einbindung in DSM |

## Anfragen

**DSM-Fenster.** Der Browser sendet das SynoToken und `x-ncm-client:
dsm-window`. `api.cgi` startet `ncmanager cgi`. Dieses

1. lehnt Anfragen ab, deren `Origin` nicht zum DSM-Host passt,
2. fragt `authenticate.cgi` von DSM, wer angemeldet ist,
3. prüft, ob der Benutzer in `administrators` ist,
4. leitet die Anfrage mit Gateway-Headern an `agent.sock` weiter
   (`x-ncm-gw-user`, `-admin`, `-remote`, `-lang`, `-url`).

Das CGI antwortet immer mit HTTP 200; der echte Status steht in
`x-ncm-status`, weil DSM die Fehlerseiten von Drittanbieter-CGIs ersetzt.

**Apps.** Ein gekoppeltes Gerät signiert
`NCM1\nMETHOD\npath\ntime\nnonce\nsha256(body)` mit seinem Schlüssel und sendet
`x-ncm-device`, `-time`, `-nonce` und `-signature`. Der Agent prüft die
Signatur, die Uhrzeit (±300 s) und einen Nonce-Zwischenspeicher gegen
wiederholte Anfragen. Apps, die sich mit einem DSM-Konto anmelden, nutzen
dasselbe Gateway wie das DSM-Fenster. Beide werden abgelehnt, solange der
Fernzugriff aus ist.

**Passwortbestätigung (Step-up).** Änderungen (Anwenden, Wiederherstellen,
Installieren, Aktualisieren, Kopplung, Einstellungen) brauchen eine frische
Passwortprüfung (5 Minuten) über die eigene Anmelde-API von DSM, begrenzt auf
5 Versuche in 15 Minuten.

## Pläne, Sicherungen und Rückgängig

1. **Beobachten:** Der Helfer liest config.php über `occ`, das PHP-Profil, den
   FPM-Pool (über eine FastCGI-Probe), das CLI-PHP, die Webserver-Blöcke, die
   Docker-Container, sysctl und die Protokolle. Geheimnisse werden unkenntlich
   gemacht, bevor sie den Helfer verlassen.
2. **Prüfen:** `ncm_core::rules::check` macht aus der Beobachtung und dem
   Profil (den Sollwerten) Befunde mit Schweregrad, Gruppe und Lösung.
3. **Planen:** `ncm_core::plan` macht aus den gewählten Befunden Schritte.
   Jeder Schritt ist eine typisierte Anfrage an den Helfer; der Plan zeigt
   einen Vergleich (Diff) jeder Datei und jedes Werts.
4. **Anwenden:** Der Agent führt den Plan als Auftrag aus. Vor der ersten
   Änderung schreibt der Helfer eine Sicherungsliste (Manifest) mit
   Dateien, PHP-Profilen und config.php. Webserver-Blöcke werden vor dem
   Neuladen getestet (`httpd -t`, `nginx -t`); schlägt der Test fehl, kommt
   die alte Datei zurück.
5. **Rückgängig:** Eine Wiederherstellung legt jede Datei und jedes Profil
   aus dem Manifest zurück.

Aufträge werden auf der Festplatte gespeichert und können ab dem
fehlgeschlagenen Schritt fortgesetzt werden.

## Sollzustand und Empfehlungen

Jede Installation hat ein **Soll** (ihr Profil): was der Nutzer möchte. Der
Manager berechnet eine **Empfehlung** für dieselbe Installation (die
vorgeschlagene Vorlage auf der Struktur der Installation) und liest die
**aktuellen** Werte. Für jede Einstellung der Einstellungsseite meldet er
alle drei sowie, ob das Soll angewendet ist, ob es die eigene Wahl des
Nutzers ist und ob sich die Empfehlung seit dem Speichern geändert hat.

- Die Übernahme einer Installation ändert nichts. Das Soll ist die
  Installation, wie sie ist, und `Profile::kept` hält fest, was ein Plan
  sonst anders schreiben würde: PHP-Werte ohne eigenes Feld (`php_ini`,
  leer = nicht gesetzt), `open_basedir` wie vorgefunden, nicht gesetzte
  Nextcloud-Werte (`nextcloud_unset`) und die Bausteine, die der Manager in
  Ruhe lässt (PHP der Kommandozeile, Webserver-Block, Kernelwerte,
  DSM-Aufgabe, Einstellungen von Datenbank und Redis). Generatoren und Pläne
  halten sich daran. Ein Test plant für übernommene Installationen (ein von
  Hand eingerichtetes System wie im Produktivbetrieb, ein frisches, das
  eigene Projekt des Managers) jeden Bereich und erwartet keinen Schritt.
- Verbesserungen sind die Einstellungen, deren Soll von der Empfehlung
  abweicht, mit ihrer Bedeutung (`advised` für Stabilität und
  Datensicherheit, `useful` für Geschwindigkeit und Platz, `optional` für
  Geschmack; ein größerer Wert als empfohlen ist `optional`). Jede wird
  einzeln angewendet: Die Empfehlung kommt in eine Kopie des Solls, und der
  Plan ihres Bereichs zeigt genau diese Änderung; gespeichert wird das Soll
  erst beim Anwenden. „So lassen“ merkt sich die Empfehlung dieses Moments
  (`kept_choices`), die Einstellung wird erst wieder angeboten, wenn sich
  die Empfehlung ändert. Ein Befund zu einer Einstellung
  (`Finding::settings`) wird genauso behoben.
- Die Bausteine und die gesammelten PHP- und Nextcloud-Werte werden mit dem
  verglichen, was wirklich gilt, egal wer es eingetragen hat (`parts.rs`):
  die geltenden Kernelwerte und die ganze `/etc/sysctl.conf`, der Befehl der
  DSM-Aufgabe, die geladenen PHP-Erweiterungen, die Grenzen in der eigenen
  Datei des Webservers, die Standardwerte von Nextcloud. Jeder abweichende
  Wert wird genannt (`SettingState::differences`); ohne Abweichung gibt es
  keine Verbesserung (`in_place`), und ein Plan schreibt nur diese Werte.
  Ändert jemand einen Wert in einem belassenen Baustein, geht dieser damit an
  den Manager über.
- Jeder offene Befund hat eine Behebung oder eine Anleitung (`guides.rs`,
  `Finding::guide`). Der Agent plant jede Behebung bei der Prüfung einmal;
  eine, die nichts ändern würde, wird nicht angeboten. Wer eine einzelne
  Behebung verlangt, übergibt damit für diesen Plan den Baustein, in dem sie
  liegt. Ein Test fragt für eine übernommene Installation jeden Plan ab.
- Ein neues Soll wird mit dem gespeicherten verglichen: Ein Problem, das
  schon da war, ist eine Warnung, nur ein neues wird abgelehnt
  (`target_validation`).
- PHP der Kommandozeile liest `php.ini` und jede `*.ini` in `cli/conf.d` nach
  Namen, der letzte Wert gilt. Der Helfer liest alle (`php_cli_files`: nur
  Einstellungen, die der Manager kennt, Geheimnisse maskiert) und ändert nie
  eine fremde Datei. `config/cli_ini.rs` schreibt in die Datei des Managers
  nur, was die anderen nicht setzen, beurteilt ohne die eigene Datei, damit
  nichts hin und her pendelt, und nennt jeden geänderten Wert mit seiner
  Herkunft (`Change::values`). Eine einzelne Einstellung ändert nur ihre
  eigene Zeile (`Surroundings::cli`). Erweiterungen, die eine andere Datei
  lädt, lässt der Helfer beim Schreiben noch einmal weg.
- Sollwerte aus der Zeit vor 0.4.0 bekommen `kept` einmalig bei der
  nächsten Prüfung: Werte, die ein Plan anders schreiben würde, bleiben wie
  vorgefunden, ebenso die Bausteine, die der Manager nicht selbst
  eingerichtet hat.
- Eine Datenbank, die der Nutzer selbst betreibt (ein MariaDB-Container
  eines anderen Projekts), hat Soll und Prüfungen wie jede andere
  Einstellung, aber Pläne ändern sie nie; der Einstellungsbericht enthält
  `database_managed` und das Soll als `[mysqld]`-Zeilen für die eigene
  Konfiguration, und solche Sollwerte zählen nicht als „nicht angewendet“.
- Speichern des Solls ändert nichts am NAS; Einstellungen, deren Soll nicht
  angewendet ist, zählt die Übersicht, und sie werden über den üblichen Plan
  angewendet.
- Prüfungen vergleichen mit dem Soll. Hat die Installation das Soll des
  Nutzers und weicht es von der Empfehlung ab, ist die Prüfung ein Hinweis
  („von Ihnen so festgelegt“) statt einer Warnung, außer die Prüfung des
  Profils nennt das Soll unsicher oder auf diesem NAS unmöglich.
- Sollwerte liegen mit der Installation im Zustand des Managers, überstehen
  Paket- und DSM-Updates und sind das, womit die Abweichungsprüfung
  vergleicht.
- Die regelmäßige Prüfung (`drift.rs`) ist schnell, und gründlich, wenn DSM,
  das PHP-Paket oder Nextcloud von den Versionen bei der letzten gelungenen
  gründlichen Prüfung abweichen (`deep_seen`, je Installation). Gemerkt werden
  sie erst nach Erfolg und im Normalbetrieb: kein Wartungsmodus, kein halbes
  Update, Datenbank und Redis antworten. Nach dem Start sucht der Agent etwa
  zwei Stunden lang nach einem Wechsel von DSM oder PHP, dann übernimmt der
  Zeitplan. Neue Probleme werden einmal gemeldet (`reported`); ein behobenes
  gilt als neu, wenn es wiederkommt, und was DSM nicht angenommen hat, kommt
  mit der nächsten Prüfung.
- Zeitzonen mit gleichen aktuellen Regeln (der POSIX-TZ-Text der
  Zonendatei) gelten als gleich; ein Soll Europe/Berlin ist also angewendet,
  wenn DSM Europe/Amsterdam schreibt. Web Station lädt die DSM-Zone nach
  jedem PHP-Profil, deshalb muss die PHP-Zone zu der von DSM passen;
  Container bekommen die Zone als `TZ`, und MariaDB folgt ihr mit
  `default_time_zone = SYSTEM`.

## Einstellungsseite

Die Einstellungsseite bearbeitet eine Kopie des Profils der Installation und
schickt sie mit den geänderten Bereichen (`php`, `nextcloud`,
`background_jobs`, `redis`, `database`). Der Plan für diese Bereiche ändert nur, was die
Seite zeigt: die PHP-Werte im aktuellen Web-Station-Profil (Erweiterungen,
`open_basedir` und Worker bleiben), die gezeigten Nextcloud-Schlüssel, die
Art der Hintergrundjobs mit ihrer DSM-Aufgabe sowie Quelle und Aufgaben von
Redis. Ein Redis-Wechsel läuft in fester Reihenfolge: das neue Redis
vorbereiten (Container-Projekt, Block im Paket oder nichts bei einem
externen) und die Verbindung so prüfen, wie Nextclouds PHP sie aufbaut;
den `redis`-Eintrag und die Aufgaben in config.php setzen; nicht mehr
gewünschte Aufgaben und Einträge entfernen; PHP ändern (Erweiterung und
Sitzungen); erneut prüfen. Das Profil wird beim Anwenden gespeichert; das
vorherige bleibt je Plan erhalten, und Rückgängig setzt es zurück.

## Verwaltete Bereiche

Der Manager schreibt nur in markierte Blöcke oder in seine eigenen Dateien:

- Apache-`user.conf` des Web-Station-Dienstes, zwischen
  `# BEGIN Manager for Nextcloud` und `# END …`,
- nginx-`user.conf` des Dienstes (Sicherheitsregeln, FastCGI-Einstellungen),
- das PHP-Profil in Web Station,
- `zz-nextcloud-manager.ini` für das CLI-PHP,
- einen sysctl-Block, geplante Aufgaben mit dem Namen der Instanz,
- ein Docker-Compose-Projekt mit der Markierungsdatei `.ncmanager-project`.
  Lösungen für Datenbank und Redis werden nur für Projekte mit dieser
  Markierung angeboten.

## root-Helfer

Der Helfer wird von einer DSM-Startaufgabe gestartet (EventScheduler,
Benutzer root). Das Aufgabenskript

1. kopiert die Programmdatei des Pakets nach `/run/ncm-helper/ncm`,
2. nimmt sie nur an, wenn ihr SHA-256 der freigegebenen Prüfsumme entspricht
   oder wenn `openssl dgst -sha256 -verify` mit dem im Skript eingebauten
   Release-Schlüssel gelingt,
3. startet `ncm helper` und startet ihn neu, wenn er mit 75 endet (neue
   Paketversion oder Bitte um Neustart).

Die Aufgabe wird in der Browsersitzung des Administrators mit der
Passwortbestätigung von DSM angelegt. Der Helfer nimmt nur die Anfragen aus
`ncm_core::protocol::Request` an; `precheck` prüft Pfade, Namen und Werte,
und der Helfer löst Pfade vor dem Schreiben noch einmal auf.

## Geheimnisse

Passwörter für Datenbank, Redis und SMTP liegen in
`/usr/local/etc/ncmanager/secrets.json` (root, 0600). Pläne und Sicherungen
enthalten Platzhalter `@@NCM_SECRET:<name>@@`; der Helfer setzt die Werte
beim Schreiben ein und macht sie beim Lesen unkenntlich.

## Umzugspakete

Ein Umzugspaket (`ncm_core::movepkg`) schreibt allein der Helfer
(`MoveExport`): Er liest `config.php` und die gespeicherten Geheimnisse, geht
Webroot und Datenordner über Verzeichnis-Handles durch, ohne Links zu
folgen, und leitet den Datenbankabzug direkt in die Verschlüsselung, sodass
kein Teil unverschlüsselt auf einer Platte liegt. Die age-Bibliothek
verschlüsselt jeden Teil mit der Passphrase (scrypt, Arbeitsfaktor 2^18,
etwa 256 MiB Speicher zum Öffnen; die eigene Wahl von age richtet sich nach
der Geschwindigkeit des schreibenden NAS und könnte mehr verlangen, als ein
kleines Ziel-NAS hat). Der Paketordner entsteht mit 0700 und wird erst,
wenn er vollständig ist, `root:administrators` 0750 (Dateien 0640); bei
einem Fehler wird er entfernt. Der Agent merkt sich die Ordner, die er
bekommen hat (`state.json`, `move_packages`), und fragt den Helfer nach
jedem Manifest (`MovePackageInfo`); `MovePackageDelete` entfernt nur die
bekannten Dateien eines Ordners mit Manifest.

`MoveInspect` liest ein Paket so zurück, wie es der Import tun wird: Er
öffnet jeden Teil mit der Passphrase, zählt und hasht die verschlüsselten
Bytes beim Lesen, vergleicht sie mit dem Manifest und das Manifest mit
seiner Kopie in `config.age` und geht das Programm-Archiv nach den Regeln
des Imports durch (reguläre Dateien, Ordner, relative Links, die im Ordner
bleiben). Er antwortet mit einer Zusammenfassung ohne geheime Werte; der
Agent ergänzt die Prüfungen gegen dieses NAS
(`ncm_core::movepkg::target_checks`). `MovePackageRead` liefert Stücke der
Paketdateien für eine Kopie auf ein anderes NAS.

**Import** (`helper/moveimport.rs`). Jeder Teil wird im Helfer aus dem
verschlüsselten Paket gelesen (`MoveImport { part }`), sodass Geheimnisse,
`config.php`, das PHP-Profil und der Abzug nie durch den Agenten gehen.
Projektdateien und PHP-Profil bekommen ihre geheimen Werte wieder als
Platzhalter und laufen durch die eigenen Schreibwege des Managers mit ihren
Positivlisten; das Programm-Archiv wird über Verzeichnis-Handles nach den
Regeln des Imports entpackt (reguläre Dateien, Ordner, relative Links, die
im Ordner bleiben; alles andere stoppt den Import), als root mit der Gruppe
des Webservers und den Modi aus dem Archiv. Der Abzug geht über `docker exec
-i … mariadb` in die Datenbank des Manager-Containers, nur wenn sie leer
ist. Was ein Import angelegt hat (Gerät und Inode des Webroots, das
PHP-Profil, die Datenbank), steht in
`/usr/local/etc/ncmanager/move-imports.json`, nur für root; ein späterer
Import darf genau das ersetzen und sonst nichts.

**Ein anderes NAS als Quelle** (`remote.rs`). Der statische Agent bringt
keine TLS-Bibliothek mit (kein C-Code in den Builds), deshalb schickt er
Anfragen an das alte NAS mit DSMs `curl`: `--proto =https -k
--pinnedpubkey sha256//…`. `-k` lässt die Prüfung von Zertifizierungsstelle
und Hostname weg, der gepinnte öffentliche Schlüssel wird trotzdem
erzwungen; er stammt aus dem Zertifikat, dessen SHA-256 der Kopplungscode
trägt (`ncm_core::pairing::curl_pin`, ein kleiner DER-Leser). Anfragen
werden signiert wie bei den Apps. Der Geräteschlüssel liegt in
`var/move-sources/<id>.key` (0600, Paketbenutzer) und wird mit der Quelle
entfernt. Geholte Stücke schreibt der Helfer (`MovePackageWrite`), nur
anhängend an der Größe, die eine Datei hat, in Stücken von 2 MiB.

## Daten auf dem NAS

| Pfad | Inhalt |
|---|---|
| `/var/packages/NCManager/var/state.json` | Instanzen, Profile, Geräte, Einstellungen |
| `/var/packages/NCManager/var/jobs/` | Aufträge |
| `/var/packages/NCManager/var/audit.jsonl` | Prüfprotokoll (geht auch an syslog) |
| `/usr/local/etc/ncmanager/` | Geheimnisse, Sicherungen (nur root) |
| `/run/ncm-helper/` | Programmdatei und Socket des Helfers |
| `<gewählter Ordner>/ncm-move-<Zeit>/` | Umzugspakete (root:administrators, verschlüsselte Teile) |

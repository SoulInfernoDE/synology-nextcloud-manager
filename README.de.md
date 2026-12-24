<h1 align="center">Manager for Nextcloud für Synology DSM</h1>
<p align="center">
  <img src="assets/logo.svg" width="128" alt="Logo von Manager for Nextcloud: eine Wolke mit einem Zahnrad und einem Häkchen">
</p>
<p align="center">
  <a href="README.md">English</a>
</p>

*Unabhängiges Projekt. Nicht verbunden mit der Synology Inc. oder der
Nextcloud GmbH und nicht von ihnen unterstützt. „Nextcloud“ ist eine Marke der
Nextcloud GmbH, „Synology“ und „DSM“ sind Marken der Synology Inc.*

Ein Paket für Synology DSM 7.2 und neuer, das **Nextcloud einrichtet, betreibt
und pflegt**, auch für Menschen, die keine Administratoren sind. Es prüft eine
Installation, erklärt jeden Befund in einfachen Worten und behebt ihn mit
einem Klick: mit einer Vorschau jeder Änderung, einer Sicherung davor und
einer Schaltfläche zum Rückgängigmachen danach.

> **Stand: Vorabversion 0.x.** Getestet vor allem auf einem virtuellen DSM 7.4.
> Das Update von Nextcloud hat einmal auf einem echten NAS geklappt; vieles
> andere ist dort noch ungetestet. Bitte legen Sie eine Sicherung
> an, bevor Sie den Manager eine bestehende Installation ändern lassen.
> Rückmeldungen von Testern sind sehr willkommen, als
> [Issue](https://github.com/SoulInfernoDE/synology-nextcloud-manager/issues).

## Was er kann

- **Installiert** Nextcloud mit einem Assistenten, entweder
  - **mit Web Station** (empfohlen): Apache oder nginx mit PHP-FPM, dazu
    MariaDB und Redis in Container Manager, nur über lokale Sockets verbunden,
    oder
  - **ganz in Container Manager** mit dem offiziellen Image.
- **Übernimmt** eine bestehende Installation, ohne etwas zu ändern: Auch
  Werte und Bausteine, die die Einstellungsseite nicht zeigt, bleiben, wie
  sie sind. **Verbesserungen** stehen danach nach Bedeutung geordnet bereit,
  jede wird einzeln mit einer Vorschau genau dieser Änderung angewendet oder
  so gelassen. Wird noch nichts gefunden, führt ein Assistent weiter:
  erneut suchen, den Ordner angeben oder Nextcloud neu einrichten.
- **Übersicht mit Ampel** und Befundkarten in den Gruppen Leistung, Datenbank,
  Sicherheit, Protokolle, Nach DSM-Updates und Experte.
- **Behebt** Befunde mit einem Plan: Sie sehen für jede Datei und jede Einstellung
  einen Vergleich (Diff). Der Manager legt eine Sicherung an und kann den
  ganzen Plan später rückgängig machen.
- **Einstellungsseite als Sollzustand** für jede Installation, auch
  übernommene: Zu jeder Einstellung sehen Sie, wie sie jetzt ist, was Sie
  möchten und was der Manager empfiehlt. Speichern des Solls ändert nichts;
  die Übersicht zeigt, was noch nicht angewendet ist, und Prüfungen
  vergleichen mit Ihrem Soll, sodass eine eigene Wahl ein Hinweis statt
  einer Warnung ist. PHP-Grenzen, Zeitzone (Zonengruppe von DSM, Berlin und
  Amsterdam gelten als gleich), Telefonregion, Wartungsfenster, Protokoll,
  Ordner, vertrauenswürdige Domains, Hintergrundjobs und MariaDB (Puffer,
  Verbindungen, Isolation, Protokolle; eine eigene Datenbank ändert der
  Manager nie, die Seite liefert die Zeilen für ihre Konfiguration).
- **Redis nach Wunsch:** Dateisperren, gemeinsamer Cache, Anmeldesitzungen
  und der lokale Cache lassen sich einzeln schalten, mit der
  Redis-Datenbanknummer Ihrer Wahl und „noeviction“ mit Reserve, damit nie
  eine Dateisperre verworfen wird. Redis läuft in einem Container des
  Managers, als SynoCommunity-Paket (der Manager ergänzt Socket, Passwort und
  eine passende Speichergrenze) oder als eigenes Redis: ein Container aus
  Ihrem Compose-Projekt oder ein anderer Server, den der Manager nie ändert.
  Die eigenen Redis-Server von DSM werden erkannt und nie genutzt.
- **Aktualisiert** Nextcloud Hauptversion für Hauptversion, mit
  Wartungsmodus, Datenbanksicherung, Anpassung der Rechte, Reparaturschritten
  und Dateiprüfung. Ein langes Upgrade wird nicht abgebrochen: 24 Stunden
  gelten nur als Sicherheitsnetz.
- **Abweichungsprüfung:** Eine regelmäßige Prüfung bemerkt zurückgesetzte
  Einstellungen und bietet an, sie wiederherzustellen. Nach einem Update von
  DSM, des PHP-Pakets oder von Nextcloud ist sie gründlich, und ein neues
  Problem erscheint als Meldung auf dem DSM-Desktop.
- **Regelmäßige Konfigurationssicherung:** alle paar Tage alles außer dem
  Datenordner, verschlüsselt für einen öffentlichen Schlüssel, dessen
  geheime Hälfte nur Sie haben.
- **Umzugspaket** für den Umzug auf ein neues NAS: alles, was eine
  Installation in Web Station oder in Containern, die der Manager
  eingerichtet hat, braucht, um dort genau wie vorher zu laufen
  (config.php mit ihren Geheimnissen, Dienst, Portal und PHP-Profil von Web
  Station, Container und Einstellungen des Managers, der Programmordner mit
  allen Apps, ein Datenbankabzug und Prüfsummen des Datenordners),
  verschlüsselt mit einer Passphrase, die nirgends gespeichert wird. Die
  Installation läuft dabei weiter. Der Datenordner selbst zieht mit Snapshot
  Replication, rsync oder Hyper Backup um. Das neue NAS kann sich mit dem
  alten koppeln (wie eine App, Zertifikat gepinnt) und das Paket selbst
  holen. Auf dem neuen NAS prüft der
  Manager das Paket (jeder Teil geöffnet und verglichen) und was diesem NAS
  noch fehlt, und richtet die Installation daraus mit denselben
  Ordnern, derselben Adresse und denselben Geheimnissen ein: zuerst als
  Probe im Wartungsmodus, dann aus dem Endstand, der das alte NAS anhält
  (Wartungsmodus, Hintergrundjobs aus) und auf dem neuen online geht; das
  alte NAS lässt sich zurückholen.
- **Diagnosebericht** mit unkenntlich gemachten Namen, Adressen und
  Geheimnissen, bereit zum Anhängen an einen Forumsbeitrag, dazu ein Viewer,
  der zeigt, was darin steht.
- **Apps für Desktop und Android** (Linux, Windows, macOS, Android), die sich
  per QR-Code mit dem NAS koppeln und es aus der Ferne über den eigenen
  HTTPS-Port von DSM nutzen.
- **Einbettbar:** ein OpenAPI-3.1-Dokument, ein Rust-Client-Crate und ein
  Paket mit Svelte-Komponenten, damit andere Apps dieselben Seiten zeigen
  können.
- Englisch und Deutsch; jeder Text kommt aus einem Sprachkatalog.

## Bildschirmfotos

| Übersicht | Befund mit Vorschau |
|---|---|
| ![Übersicht mit Ampel](docs/screenshots/de/overview.png) | ![Plan mit Vergleich](docs/screenshots/de/plan.png) |
| **Installationsassistent** | **Rückgängig** |
| ![Installationsassistent](docs/screenshots/de/install.png) | ![Änderungen und Rückgängig](docs/screenshots/de/backups.png) |
| **Einstellungen einer Installation** | |
| ![Einstellungen mit Redis-Quelle und -Aufgaben](docs/screenshots/de/settings.png) | |

## Voraussetzungen

- Synology DSM 7.2 oder neuer auf x86_64, aarch64 (ARMv8) oder armv7.
- Für den Weg mit Web Station: **Web Station**, ein Paket **PHP 8.3 oder 8.4**
  und **Container Manager** (für MariaDB und Redis).
- Für den Weg mit Containern: **Container Manager**.
- Ein Hostname mit einem DNS-Eintrag, der auf das NAS zeigt, und ein
  Zertifikat in DSM (zum Beispiel über die Let's-Encrypt-Funktion von DSM).

## Installation

1. Laden Sie `NCManager-<version>-<build>-noarch.spk` von den
   [Releases](https://github.com/SoulInfernoDE/synology-nextcloud-manager/releases)
   herunter. Wenn Sie möchten, prüfen Sie die Datei mit `SHA256SUMS.txt`
   (siehe [Releases und Signaturen](docs/RELEASING.de.md#download-prüfen)).
2. Öffnen Sie in DSM **Paket-Zentrum › Manuelle Installation** und wählen Sie
   die Datei. DSM warnt, dass das Paket nicht von Synology signiert ist; bei
   Paketen von Drittanbietern ist das normal.
3. Öffnen Sie **Manager for Nextcloud** im Hauptmenü.
4. Beim ersten Mal bittet der Manager Sie, **dem Manager Änderungen zu
   erlauben**: DSM fragt einmal nach Ihrem Passwort und legt eine
   Startaufgabe an, die einen kleinen Helfer als root startet. Der Helfer
   nimmt nur Aufträge aus einer festen Liste an und prüft vor jedem Start die
   Programmdatei des Pakets (Prüfsumme oder Release-Signatur).

Der Manager läuft als eigener Paketbenutzer und nie als root. Nur Mitglieder
der Gruppe `administrators` können ihn nutzen.

## Apps

Die Apps für Desktop und Android verbinden sich auf einem von zwei Wegen:

- **Kopplung:** Öffnen Sie im DSM-Fenster *Geräte und Fernzugriff*, schalten
  Sie den Fernzugriff ein und wählen Sie *Gerät koppeln*. Die Android-App
  scannt den QR-Code; am Computer kopieren Sie den Kopplungstext in die App.
  Der kurze Code geht auch, dann fragt die App nach der Adresse des NAS. Die App
  erzeugt auf dem Gerät einen Schlüssel (Android Keystore oder der
  Schlüsselbund des Systems) und signiert damit jede Anfrage.
- **DSM-Konto:** Melden Sie sich mit Ihrem DSM-Administratorkonto und dem
  Code der 2-Faktor-Authentifizierung an.

Beide Wege nutzen den HTTPS-Port von DSM und binden dessen Zertifikat fest
(Pinning). Der Fernzugriff ist aus, bis Sie ihn einschalten, und gekoppelte
Geräte verfallen, wenn sie nicht genutzt werden.

## Dokumentation

- [Architektur](docs/ARCHITECTURE.de.md)
- [Sicherheit und Bedrohungsmodell](docs/SECURITY.de.md)
- [Fehlerarten (FMEA)](docs/FMEA.de.md)
- [Stolperfallen unter DSM](docs/PITFALLS.de.md)
- [API und Einbettung](docs/API.de.md)
- [Tests](docs/TESTING.de.md)
- [Barrierefreiheit](docs/ACCESSIBILITY.de.md)
- [Releases und Signaturen](docs/RELEASING.de.md)
- [Änderungen](CHANGELOG.de.md)

Geplant: der Umzug einer Installation auf eine andere Datenbankart
(`occ db:convert-type`) über die Einstellungsseite.

## Bauen

Voraussetzungen: Rust (siehe `rust-toolchain.toml`), Node.js (siehe `.nvmrc`)
und `rust-lld` für die statischen musl-Builds. Der Client und die Apps brauchen
zusätzlich einen C-Compiler (für aws-lc, die TLS-Bibliothek).

```bash
npm ci
npm run build                               # web interface (ui/app)
tools/build-binaries.sh target/spk-bin      # agent for x86_64, aarch64, armv7 (musl)
packaging/build-spk.sh target/spk-bin dist  # dist/NCManager-<version>-<build>-noarch.spk
```

Die Apps werden mit Tauri 2 gebaut: `npm run app:build` für den Desktop und
`npm run android:build` für Android. Die CI-Workflows in `.github/workflows`
zeigen den vollständigen Aufbau.

Tests:

```bash
cargo test --workspace
npm run check
node tools/check-i18n.mjs
```

## Lizenz

GPL-3.0-or-later, siehe [LICENSE](LICENSE).

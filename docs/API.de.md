# API und Einbettung

[English](API.md)

Andere Programme können den Manager auf drei Arten nutzen: über die HTTP-API,
mit dem Rust-Client-Crate oder indem sie die Svelte-Ansichten einbetten.

## HTTP-API

Die API ist in [`openapi.json`](openapi.json) beschrieben (OpenAPI 3.1). Ein
Test hält die Datei mit dem Code im Einklang; der laufende Agent liefert
dasselbe Dokument unter `/api/v1/openapi.json` aus.

Basis-URL auf dem NAS:

```
https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi/api/v1/…
```

Jede Anfrage trägt `x-ncm-client: dsm-window` (Browser in DSM) oder
`x-ncm-client: app`. Das Gateway antwortet immer mit HTTP 200 und sendet den
echten Status in `x-ncm-status`; Fehler sind JSON:

```json
{ "code": "plan-expired", "message": "error-plan-expired" }
```

`message` ist ein Schlüssel aus den Sprachkatalogen; ein Client kann den
Fehler also in seiner eigenen Sprache zeigen.

### Anmelden

| Weg | Wie |
|---|---|
| DSM-Fenster | Sitzungs-Cookie von DSM und `X-SYNO-TOKEN`; der Benutzer muss in `administrators` sein |
| DSM-Konto aus einer App | Anmeldung bei `auth.cgi` von DSM, dann die Sitzung wie das DSM-Fenster senden (Fernzugriff muss an sein) |
| Gekoppeltes Gerät | Jede Anfrage signieren, siehe unten (Fernzugriff muss an sein) |

Ein gekoppeltes Gerät sendet

```
x-ncm-device:    <device id>
x-ncm-time:      <unix seconds>
x-ncm-nonce:     <random, 16–64 characters of A–Z a–z 0–9 - _>
x-ncm-signature: <ECDSA P-256 signature, r‖s (64 bytes), base64url>
```

über den Text `NCM1\n<METHOD>\n<path with query>\n<time>\n<nonce>\n<hex sha256 of the body>`
(`ncm_api::canonical_request`).

### Kopplung

1. Ein Administrator ruft `POST /api/v1/devices/pairing` auf (nach der
   Passwortbestätigung). Die Antwort enthält einen Einmalcode und einen
   QR-Inhalt `{"v":1,"url":…,"pin":…,"code":…}`; `pin` ist der SHA-256 des
   DSM-Zertifikats (DER, hex).
2. Das Gerät erzeugt einen P-256-Schlüssel und ruft `POST /api/v1/pair` mit
   dem Code, einem Namen und seinem öffentlichen Schlüssel auf (SEC1
   unkomprimiert, base64url).
3. Von da an signiert es seine Anfragen.

Der Kopplungscode nennt alle Adressen des NAS in der Reihenfolge, in der sie
versucht werden (`addresses`: lokales Netz, dann Internet), und weitere
Zertifikate (`pins`). `GET /api/v1/connection` gibt einer angemeldeten App
dasselbe, damit sie es aktuell halten kann.

`PUT /api/v1/push` meldet das aufrufende Gerät mit seinem Token des
Push-Dienstes von Google für Meldungen an; `GET` nennt den Schlüssel des NAS
dafür, `DELETE` beendet es und `POST /api/v1/push/test` probiert es aus.
`POST /api/v1/push/check` stößt ohne Meldung an und antwortet mit 409, wenn
Google die Anmeldung nicht mehr kennt. Das NAS stößt das Gerät nur an;
`GET /api/v1/messages?after=<id>` liefert, was neu ist.

### Änderungen

Änderungen brauchen eine Passwortbestätigung (Step-up):
`POST /api/v1/auth/step-up` mit dem DSM-Passwort (und dem Code der
2-Faktor-Authentifizierung). Danach:

1. `POST /api/v1/instances/{id}/check` → Befunde
2. `POST /api/v1/instances/{id}/plan` mit `{"findings":["perf.php-memory",…]}`
   (`["*"]` bedeutet jeden behebbaren Befund) → Plan mit Vergleich (Diff)
3. `POST /api/v1/instances/{id}/apply` mit `{"plan":"<id>"}` → Auftrag
4. `GET /api/v1/jobs/{id}`, bis er fertig ist; `POST /api/v1/instances/{id}/restore`
   macht einen Plan rückgängig.

### Einstellungen und Redis

- `GET /api/v1/redis` listet die Redis-Server des NAS mit `usable` und
  Hinweisen (Schlüssel der Sprachkataloge); DSMs eigene Server erscheinen,
  sind aber nie nutzbar. `used_by` nennt die Installationen, die einen
  Server gerade nutzen, `project` das Compose-Projekt eines Containers.
  `package_source` sagt, ob SynoCommunity als Paketquelle eingetragen ist
  (`null`: DSM hat nicht geantwortet).
- `POST /api/v1/package-sources/synocommunity` trägt SynoCommunity im
  Paket-Zentrum als Paketquelle ein (mit Passwortbestätigung;
  `{"added": false}`, wenn sie schon da war).
- `PUT /api/v1/redis/password` mit `{"password": …}` speichert das Passwort
  eines externen Redis (mit Passwortbestätigung; wird nie zurückgegeben).
- `POST /api/v1/instances/{id}/plan` mit `{"profile": …, "areas": ["php",
  "nextcloud", "background_jobs", "redis", "database"]}` plant nur diese
  Bereiche; das Profil wird beim Anwenden gespeichert und bei Rückgängig
  zurückgesetzt.
- `POST /api/v1/instances/{id}/plan` mit `"only": [Einstellungsschlüssel]`
  plant eine einzelne Verbesserung: Nur die Werte dieser Einstellungen
  ändern sich, alles andere bleibt, wie es auf dem NAS ist, auch wo das Soll
  abweicht.
- `POST /api/v1/instances/{id}/plan` mit `{"own_php_profile": true}` plant
  nur ein eigenes PHP-Profil für die Installation (eine Kopie des Profils,
  das sie mit anderen Websites teilt; `profile_shared_with` des Webdienstes
  nennt sie).
- `POST /api/v1/instances/{id}/keep` mit `{"key": …}` lässt den aktuellen
  Wert einer Einstellung stehen; sie wird erst wieder als Verbesserung
  angeboten, wenn sich die Empfehlung ändert (`kept` im
  Einstellungsbericht).
- `POST /api/v1/validate?instance=…` prüft ein Profil als neues Soll einer
  Installation: Probleme, die ihr gespeichertes Soll schon hat, sind Warnungen.
- Befunde ohne `fixable` und Einstellungen einer selbst betriebenen Datenbank
  tragen einen `guide`: `text` (Locale-Schlüssel, mit `args`), `snippets` zum
  Kopieren, `page`.
- `POST /api/v1/instances/discover` nimmt optional `{"path": …}` an, einen
  Ordner auf einem Volume, in dem zusätzlich gesucht wird.
- Befunde tragen `settings`: die Einstellungen, um die es geht; behoben
  werden sie, indem deren Empfehlung übernommen wird (Bereich `system`
  umfasst PHP der Kommandozeile, den Webserver-Block, Kernelwerte, HSTS und
  die Einstellungen von Datenbank und Redis).
- `GET /api/v1/instances/{id}/settings` liefert jede Einstellung mit
  `current`, `target`, `recommended`, `importance` (`advised`, `useful`,
  `optional`) und `current_higher`, dazu `database_managed` und
  `database_snippet` (das Soll als `[mysqld]`-Zeilen für eine eigene
  Datenbank des Nutzers).

### Umzugspakete

- `POST /api/v1/move/passphrase` liefert eine zufällige Passphrase (acht
  Gruppen zu sechs Zeichen, 240 Bit); sie wird nirgends gespeichert.
- `POST /api/v1/instances/{id}/move-packages` mit
  `{"target_dir": "/volume1/backup", "passphrase": …}` erstellt ein
  Umzugspaket (Step-up, Auftrag `move-export`, nur Installationen in Web
  Station). Das Ziel ist ein Ordner auf einem Volume außerhalb von Webroot
  und Datenordner; das Paket bekommt darin einen eigenen Ordner
  `ncm-move-<Zeit>`. Eine eigene Passphrase hat mindestens 20 Zeichen.
  Auftrag und Prüfprotokoll enthalten die Passphrase nie, deshalb wird ein
  angehaltener Auftrag nicht fortgesetzt: Erstellen Sie ein neues Paket.
- `GET /api/v1/instances/{id}/move-packages` listet die Pakete mit `size`,
  `kind` (`trial`), `nextcloud_version`, `exists` und `complete` (jeder Teil
  mit seiner Größe vorhanden).
- `DELETE /api/v1/instances/{id}/move-packages/{name}` entfernt ein Paket
  (Step-up): seine bekannten Dateien und den Ordner, sonst nichts.

- `GET /api/v1/instances/{id}/move-packages/{name}/files/{file}?offset=N`
  liefert ein Stück (bis 4 MiB, base64) von `manifest.json` oder einem Teil,
  mit `size` der Datei und `eof`; andere Namen werden abgelehnt. Ein NAS,
  das ein Paket kopiert, liest es Stück für Stück und prüft es mit dem
  Manifest.
- `POST /api/v1/move/inspect` mit `{"dir": "/volume1/backup/ncm-move-…",
  "passphrase": …}` prüft ein Paket auf diesem NAS (Auftrag `move-inspect`,
  nichts wird geändert): Jeder Teil wird geöffnet, Größe und SHA-256 mit dem
  Manifest verglichen, das Programm-Archiv nach den Regeln des Imports
  gelesen. Das `result` des Auftrags ist eine `MoveInspection`: Versionen,
  Adresse, Ordner, Webserver, Zählwerte und die Namen (nie die Werte) der
  Geheimnisse, dazu `checks` gegen dieses NAS (PHP-Version, Web Station,
  Apache, Redis-Paket, eigene nginx-Regeln, Container Manager, Volumes, Platz, schon belegter Webroot oder
  belegte Adresse, Architektur, mitzunehmender Datenordner und
  mitzunehmendes Zertifikat). Eine falsche Passphrase lässt den Auftrag mit
  `move-passphrase` scheitern.

**Vom alten NAS holen.** Das neue NAS koppelt sich wie ein Gerät mit dem
alten und nutzt dort die Endpunkte oben:

- `POST /api/v1/move/sources` mit `{"pairing": "<JSON des Kopplungscodes>"}`
  (Step-up): Der Agent liest das Zertifikat des alten NAS, vergleicht seinen
  SHA-256 mit dem `pin` des Codes, erzeugt einen eigenen P-256-Schlüssel und
  koppelt mit `purpose: "move"` (auf dem alten NAS höchstens sieben Tage).
  `GET` listet die Quellen, `DELETE /api/v1/move/sources/{id}` (Step-up)
  bittet das alte NAS, das Gerät zu widerrufen (ein Gerät darf sich selbst
  immer widerrufen), und entfernt den Schlüssel.
- `GET /api/v1/move/sources/{id}/instances` und
  `GET /api/v1/move/sources/{id}/instances/{inst}/move-packages` lesen das
  alte NAS. `POST /api/v1/move/sources/{id}/step-up` reicht das Passwort
  (und den Bestätigungscode) des alten NAS durch; danach erstellt
  `POST /api/v1/move/sources/{id}/instances/{inst}/move-packages` dort ein
  Paket, und `GET /api/v1/move/sources/{id}/jobs/{job}` verfolgt es.
- `POST /api/v1/move/sources/{id}/fetch` mit
  `{"instance": …, "name": "ncm-move-…", "target_dir": "/volume1/backup"}`
  (Step-up) kopiert das Paket stückweise nach `target_dir/name` (Auftrag
  `move-fetch`; eine angehaltene Kopie geht dort weiter, wo sie stand).
  `GET /api/v1/move/received` listet geholte Pakete.

**Andere Ordner.** `POST /api/v1/move/inspect` und `POST /api/v1/move/import`
nehmen `"path_map": {"/volume1": "/volume2", "/volume1/web/nc": "/volume1/web/cloud"}`:
Ordner des alten NAS und wo sie hier liegen (auf Volumes, außerhalb von
`@`/`#`-Ordnern, höchstens 16). Die Prüfungen nutzen die Ordner hier; der
Import verschiebt sie im Soll, in `config.php`, den Projektdateien, dem
PHP-Profil, den Einstellungen der Kommandozeile und den Blöcken und benennt
den Speicher des Datenordners um (`local::<Ordner>/` in `oc_storages`). Ein
PHP-Profil, dessen Name hier vergeben ist, bekommt `-moved` angehängt; das
Soll folgt dem Namen.

**Datenbank im Paket MariaDB 10.** `POST /api/v1/move/import` nimmt optional
`"database_root_password"`: das Passwort von `root` in MariaDB auf diesem NAS.
Nur der Datenbank-Schritt bekommt es, um Datenbank und Benutzer anzulegen,
wenn sich das Konto der Installation noch nicht anmelden kann; wie die
Passphrase wird es nie gespeichert. Fehler: `move-database-login` (kein
Passwort angegeben), `move-database-root-password`,
`move-database-password-policy`, `move-database-user-exists`,
`move-database-not-empty`.

**Container-Installationen.** Pakete gibt es auch für
Container-Installationen, deren Compose-Projekt der Manager geschrieben hat
(sonst `move-docker-foreign`). `MoveInspection.backend` ist dann `container`
und `app_port` der Port auf der Loopback-Adresse, auf den der Reverse Proxy
führt. Der Import-Auftrag hat eigene Schritte: Projekt, Image, Programm,
Konfiguration, Container für Datenbank und Redis, Datenbank, App, Reverse
Proxy. Fehler: `move-image-older`, `move-image-too-new`,
`move-image-unreadable`, `move-app-timeout`.

**Eine Probe verwerfen.** `trial` in der Zusammenfassung einer Installation
sagt, dass ein Probe-Import sie eingerichtet hat. `POST
/api/v1/instances/{id}/move-discard` (Step-up) entfernt sie (Auftrag
`move-discard`) und vergisst die Installation. Der Helfer lehnt ab mit
`move-trial-live` (Endstand), `move-trial-online` (nicht im Wartungsmodus),
`move-trial-data-inside`, `move-folder-changed` und `move-not-trial`; ein
angehaltenes Entfernen geht weiter, wenn es erneut gestartet wird.

`GET /api/v1/move/unfinished` listet Probe-Importe, die vor dem Ende stehen
geblieben sind; `POST /api/v1/move/unfinished/discard` mit `{"path": …}`
(Step-up) entfernt, was einer angelegt hat. Ein Import für eine Installation
in Betrieb wird mit `move-installation-live` abgelehnt. Das Ergebnis eines
Imports enthält `leftovers`: externe Speicher und Einstellungen, die noch
Ordner des alten NAS nennen (Namen und Anzahl, keine Werte).

**Regelmäßige Sicherungen.** `POST /api/v1/move/key` antwortet mit einem
neuen Schlüsselpaar (`secret_key`, `recipient`); nichts davon wird
gespeichert. `PUT /api/v1/instances/{id}/backup-plan` (Step-up) setzt den
Plan: `enabled`, `target_dir`, `recipient` (ein öffentlicher quantensicherer
age-Schlüssel, `age1pq1…`), `every_days` (1 bis 30), `hour` (0 bis 23,
Zeitzone des NAS), `keep` (1 bis 50). `GET` antwortet mit dem Plan und
`last_at`, `last_try` und `last_error`, `DELETE` (Step-up) beendet ihn und
lässt die Sicherungen stehen, `POST …/backup-plan/run` (Step-up) erstellt
sofort eine (Auftrag `config-backup`). Solche Pakete haben `scheduled` und
`public_key` gesetzt; Prüfen und Importieren nehmen den geheimen Schlüssel
(`AGE-SECRET-KEY-PQ-1…`) in `passphrase`.

**Endstand und Umschalten.** `POST /api/v1/instances/{id}/move-packages`
mit `"final_state": true` schaltet den Wartungsmodus an und die Aufgaben für
Hintergrundjobs der Installation aus, bevor das Paket entsteht (beides wird
bei einem Fehler zurückgeschaltet). Die Installation gilt dann als
umgezogen (`moved_at` in ihrer Zusammenfassung): Pläne, Updates, Rückgängig
und ein zweiter Endstand werden mit `move-instance-moved` abgelehnt.
`POST /api/v1/instances/{id}/move-back` (Step-up) ist der Rückweg:
Wartungsmodus aus, Aufgaben wieder an, nicht mehr umgezogen.

**Einrichten aus einem Paket.** `POST /api/v1/move/import` mit
`{"dir": …, "passphrase": …}` (Step-up, Auftrag `move-import`) richtet die
Installation aus einem geprüften Paket mit denselben Ordnern und derselben
Adresse ein: Der Datenordner muss schon hier liegen (eine Probe meldet
Abweichungen nur, ein Endstand muss passen), dann Geheimnisse,
Projektdateien und Container des Managers, das PHP-Profil, die
PHP-Einstellungen der Kommandozeile und die Blöcke des Managers, der
Programmordner, `config/*.php`, die Datenbank, Dienst und Portal von Web
Station, gehärtete Rechte. Datenbank und Redis in einem eigenen
Compose-Projekt des Nutzers startet der Manager nicht (Prüfung
`move-check-own-containers`): Der Nutzer bringt dieses Projekt ohne seinen
Datenbank-Ordner mit und startet es; der Datenbank-Schritt wartet darauf und
braucht die Datenbank leer. Eine Probe bleibt im Wartungsmodus ohne Aufgabe
für Hintergrundjobs; ein Endstand geht mit seiner Aufgabe online. Die
Installation wird mit dem Soll des Pakets übernommen. Ein Import darf über
einen früheren laufen: Ersetzt werden nur Webroot, PHP-Profil und
Datenbank, die ein Import angelegt hat.

Ein Paketordner enthält `manifest.json` (Format, Versionen, Architektur,
Größe und SHA-256 jedes Teils; keine Namen, Pfade oder Geheimnisse) und vier
Teile im age-Format, verschlüsselt mit der Passphrase (scrypt,
Arbeitsfaktor 2^18): `config.age` (gespeichertes Soll, `config/*.php`, die
Geheimnisse des Managers, Dienst, Portal und PHP-Profil von Web Station, die
Projektdateien des Managers, PHP-Einstellungen der Kommandozeile und Blöcke,
Aufgaben für Hintergrundjobs, App-Liste, eine Kopie des Manifests),
`program.tar.age` (der Webroot ohne `config.php` und Daten),
`database.sql.age` (der Abzug) und `inventory.age` (Dateien und Bytes je
Ordner oben im Datenordner, Prüfsummen von bis zu 200 Dateien). Jeder Teil
lässt sich mit `age -d` und der Passphrase öffnen.

## Rust-Client

`crates/ncm-client` übernimmt Anmeldung, Kopplung, Signieren,
Zertifikats-Pinning und die oben genannten Aufrufe.

```rust
use std::sync::Arc;
use ncm_client::{Client, SoftwareKey};

let key = Arc::new(SoftwareKey::generate());
let (client, _answer) = Client::pair(&qr_payload, "My tool", key.clone()).await?;
let saved = client.saved();             // store this and the key
let client = Client::device(&saved, key)?;
for instance in client.instances().await? {
    println!("{} {}", instance.id, instance.name);
}
```

Ein eigener Schlüsselspeicher (Hardwareschlüssel, Schlüsselbund)
implementiert den Trait `Signer`. `examples/remote.rs` zeigt den ganzen Ablauf
mit einem NAS.

## Svelte-Ansichten

`@ncmanager/views` enthält jede Seite als Svelte-5-Komponente ohne
App-Rahmen. So nutzen Sie den ganzen Manager:

```svelte
<script lang="ts">
  import { ManagerShell, DsmTransport } from '@ncmanager/views';
  const transport = new DsmTransport('/webman/3rdparty/NCManager/api.cgi');
</script>

<ManagerShell {transport} language="de" />
```

Oder Sie nutzen einzelne Ansichten (`Overview`, `GroupPage`, `InstallWizard`,
`UpdatePage`, `BackupsPage`, `DevicesPage`, …) in Ihrem eigenen Rahmen mit
`provideState`. Ein `Transport` sendet die Anfragen; das Paket bringt
`DsmTransport` für DSM und `DemoTransport` mit Beispieldaten mit. Die
Tauri-App hat einen eigenen Transport, der in Rust signiert.

Die Texte kommen aus `locales/<lang>/manager.ftl`; die Ansichten laden sie
über `i18n`. Die Farben folgen den CSS-Variablen in `styles.css` und dem
hellen und dunklen Design.

# Sicherheit und Bedrohungsmodell

[English](SECURITY.md)

Melden Sie Schwachstellen bitte vertraulich über die Schaltfläche *Report a
vulnerability* im Reiter „Security“ des Repositorys, nicht in öffentlichen
Issues.

## Schützenswerte Werte

- Root-Zugriff auf das NAS (der Helfer läuft als root).
- Die Nextcloud-Installation, ihre Daten und ihre Konfiguration.
- Geheimnisse: Passwörter für Datenbank, Redis und SMTP, `secret` und
  `passwordsalt` von Nextcloud, Geräteschlüssel, der Release-Signierschlüssel.
- Die Verfügbarkeit des Webservers, der oft auch andere Seiten ausliefert.

## Vertrauensgrenzen

| Grenze | Wer auf der anderen Seite steht | Schutz |
|---|---|---|
| Browser → `api.cgi` | Jede Seite, die der Administrator besucht | Origin-Prüfung, Header `x-ncm-client`, SynoToken, DSM-Sitzung, Gruppe `administrators` |
| App → `api.cgi` | Netzwerk, verlorene Geräte | TLS mit Zertifikats-Pin, ECDSA-P-256-Signatur über Methode, Pfad mit Query, Zeit, Nonce und Inhalt, ±300 s, Nonce-Speicher, Ablauf ungenutzter Geräte, Fernzugriff anfangs aus |
| Aufrufer → Änderung | Ein angemeldeter Administrator oder ein Gerät | Passwortbestätigung: DSM-Passwort (und 2-Faktor-Code), höchstens 5 Minuten alt, 5 Versuche je 15 Minuten, für jede Änderung |
| Agent → Helfer | Der Paketbenutzer `NCManager` | Socket 0660 root:NCManager mit Prüfung des Gegenübers; nur typisierte Anfragen; Pfade, Benutzer, Modi und jede geschriebene Datei prüft der Helfer selbst |
| Helfer → Dateien und Programme | Benutzer, die ins Webverzeichnis schreiben können (`http`) | Keinen Links folgen, Dateien relativ zu Ordner-Handles öffnen, temporäre Dateien exklusiv anlegen, Besitzer an offenen Dateien setzen |
| Paket-Update → Helfer | Wer das Programm im Paket ersetzen kann | Die Startaufgabe nimmt das Programm nur mit freigegebener Prüfsumme oder Release-Signatur an, nie eine ältere signierte Version |
| Nextcloud → Web | Internet | Webserver-Regeln sperren `config/`, `data/`, `lib/`, `3rdparty/`, Punktdateien und jede PHP-Datei außer den Einstiegspunkten |

## Bedrohungen und Maßnahmen (STRIDE)

| Bedrohung | Beispiel | Maßnahme |
|---|---|---|
| Vortäuschen | Eine fremde Seite ruft die API mit den Cookies des Administrators auf | Prüfung von Origin und eigenem Header; die DSM-Sitzung bestätigt DSM selbst |
| Vortäuschen | Eine mitgeschnittene Anfrage wird erneut gesendet | Nonce-Speicher und Zeitfenster |
| Verändern | Der Agent lässt den Helfer eine Webserver-Direktive schreiben, die ein Programm als root startet | Der Helfer prüft jede Datei vor dem Schreiben gegen eine Allowlist von Direktiven und Schlüsseln je Dateityp |
| Verändern | Ein PHP-ini-Wert lädt Code in einen root-Prozess | PHP-Prüfungen laufen als `http`; ini-Schlüssel, die Code oder Dateien laden, werden abgelehnt |
| Verändern | Ein Link im Webverzeichnis lenkt ein chown als root um | Durchlauf über Ordner-Handles ohne Linkverfolgung |
| Verändern | Rückkehr zu einem älteren signierten Build | Versionsuntergrenze in der Startaufgabe |
| Abstreiten | Wer hat was geändert? | Protokoll mit Benutzer oder Gerät, zusätzlich im Syslog |
| Preisgabe | Geheimnisse in Plänen, Fehlern, Berichten oder `occ`-Ausgaben | Platzhalter in Plänen und Sicherungen; der Helfer ersetzt jedes gespeicherte Geheimnis in jeder Ausgabe; `occ`-Aufrufe, die Geheimnisse ausgeben, werden abgelehnt; Berichte werden vor dem Kürzen maskiert |
| Preisgabe | Geheimnisse auf der Kommandozeile | Werte gehen über stdin oder die Umgebung; eine Ausnahme bei der ersten Installation (siehe unten) |
| Dienstblockade | Eine kaputte Konfiguration stoppt den Webserver | `httpd -t` / `nginx -t` vor dem Neuladen, automatisches Zurücksetzen, Rückgängig |
| Dienstblockade | Anfragefluten | Begrenzung auf 20/s (Spitze 60), Größenlimit für Anfragen |
| Rechteausweitung | Kompromittierter Agent wird root | Typisiertes Protokoll ohne Shell oder freie Befehle; geprüfte Pfade, Benutzer und Modi; Allowlists für Inhalte |

## Sicherheitsprüfung von 0.1.0

API, Root-Helfer und Webserver-Regeln wurden vor dem ersten Release geprüft.
Ergebnis: Der Helfer prüfte, wohin er schrieb, aber nicht genug, was er
schrieb. Ein kompromittierter Paketbenutzer hätte so auf mehreren Wegen root
werden können, und ein Weg (ein PHP-ini-Wert) war über die API ohne erneute
Passwortbestätigung erreichbar. Alle Funde wurden vor dem Release behoben:

| Fund | Behebung |
|---|---|
| PHP-CLI-Prüfung lief als root mit vom Benutzer bestimmten ini-Werten | Läuft als `http`; gefährliche ini-Schlüssel abgelehnt; jede Änderung braucht die Passwortbestätigung |
| Dateiinhalte (Compose, sysctl, Apache, nginx, MariaDB, Redis) nicht geprüft | Allowlists je Dateityp im Helfer |
| Ordneranlage konnte vorhandene Systemordner übernehmen | Nur Neuanlage, keine `@`-Ordner, feste Besitzer und Modi |
| Atomares Schreiben folgte Links | Exklusive temporäre Dateien, Besitzer an der offenen Datei gesetzt |
| Rechte-Durchlauf folgte ausgetauschten Ordnern | Durchlauf über Ordner-Handles |
| Instanzpfade konnten einen anderen Benutzer für `occ` wählen | Besitzer ohne Linkverfolgung geprüft, muss `http` sein |
| Geheimnisse konnten in Fehlermeldungen oder `occ`-Ausgaben auftauchen | Zentrale Ersetzung gespeicherter Geheimnisse, Prüfung der `occ`-Argumente |
| Redis- und SMTP-Passwörter auf der Kommandozeile | Übergabe über stdin |
| Ältere signierte Builds wurden angenommen | Versionsuntergrenze |
| Query-String nicht signiert, einige Einstellungen ohne Passwortbestätigung | Behoben |

Der End-to-End-Lauf auf einem Test-DSM nach diesen Korrekturen fand drei
weitere Punkte, ebenfalls vor dem Release behoben:

| Fund | Behebung |
|---|---|
| Der MariaDB-Datenordner war für Gruppe 999 lesbar; auf DSM ist das `synopkgs`, in der jeder Paketbenutzer ist | Der Ordner wird mit 0700 angelegt |
| Die Prüfung der Kommandozeilen-PHP setzte eigene Werte, eine zurückgesetzte CLI-ini fiel deshalb nicht auf | Die Prüfung liest die unveränderten Werte |
| Ein vorhandener Helfer behielt sein altes Task-Skript ohne Versionsuntergrenze | Der Manager bittet einmal um erneute Bestätigung des Helfers |

## Änderungen in 0.2.0

Die Einstellungsseite erweitert, was der Helfer schreibt. Seine Allowlists
sind deshalb um genau diese Punkte gewachsen, nicht mehr:

| Bereich | Was jetzt erlaubt ist | Was abgelehnt bleibt |
|---|---|---|
| PHP `session.save_path` | `unix://` mit einem Socket unterhalb eines Volumes oder dem Socket des SynoCommunity-Pakets; `tcp://` mit geprüftem Hostnamen oder geprüfter Adresse; nur die Parameter `persistent`, `database`, `timeout`, `read_timeout`, `weight` und `auth`, jeweils einmal; `auth` nur als Platzhalter der beiden Redis-Geheimnisse des Managers oder aus einfachen Zeichen | andere Parameter (`prefix`, …), andere Geheimnisse, DSMs `/run/synocached.sock`, Pfade mit `..` oder `@`-Ordnern |
| `redis.conf` des SynoCommunity-Pakets | ein markierter Block am Ende mit `unixsocket` (nur der eigene Socket des Pakets), `unixsocketperm`, `requirepass`, `maxmemory`, `maxmemory-policy` | alles andere (`loadmodule`, `dir`, `dbfilename`, `rename-command`, `bind`, …) |
| Ordner dieser Datei | nur der eigene Ordner des Pakets; die Datei wird geschrieben, ohne einem Link an ihrer Stelle zu folgen (der Ordner gehört dem Paketbenutzer `sc-redis`) | jeder andere Ordner unter `@appdata` |
| `occ` | `background:ajax`, `background:webcron`, `config:system:delete` | wie bisher |
| Helfer-Anfragen | `RedisCheck` (verbindet sich als `http` oder im App-Container; das Passwort geht über die Standardeingabe), `RedisSources`, `PackageRestart` (nur `redis`), `CronDisable` (nur Aufgaben mit dem Namensmuster des Managers) | andere Pakete, andere Aufgaben |
| Geheimnisse | `redis_external_password` (Buchstaben, Ziffern und `- . _ ~`, damit es die Sitzungs-URL nicht verändern kann) | Steuerzeichen, Platzhalter |

Die eigenen Redis-Server von DSM (`synocached` für die Weboberfläche und der
des Virtual Machine Manager) werden an Prozess und Socket erkannt und nie
angeboten; der Helfer lehnt ihre Sockets in jeder Anfrage ab.

## Änderungen in 0.2.1

| Anfrage an den Helfer | Was sie tut | Was verboten bleibt |
|---|---|---|
| `AddSynoCommunity` | trägt genau eine Paketquelle ein, deren Name und Adresse im Helfer feststehen; braucht die Passwortbestätigung und steht im Protokoll; installiert nichts | jede andere Quelle |
| `TakeRedisPassword` | liest `redis.password` aus der `config.php` einer Installation und behält es als `redis_external_password`, nur wenn noch keines gespeichert ist; der Wert verlässt den Helfer nie | den Wert ausgeben oder protokollieren, ein gespeichertes Passwort ersetzen |
| `RedisSources` | bekommt zusätzlich die Redis-Adressen aus der `config.php` und vergleicht sie mit Ordnern, Ports und Namen der Container | einen Container ändern, der nicht dem Manager gehört |

## Änderungen in 0.4.3

| Helfer-Anfrage | Was sie tut | Was weiter abgelehnt wird |
|---|---|---|
| `WebStation::PhpProfile` mit `managed` | legt die Werte des Managers auf das Profil, wie Web Station es hat: PHP-Werte außerhalb von `managed`, Erweiterungen, Beschreibung und Schalter bleiben unmaskiert, wie sie sind; die Werte, die der Manager schreibt, durchlaufen dieselbe Positivliste wie bisher | Schlüssel in `managed`, die keine ini-Namen sind, mehr als 200 davon; ein Profilwert des Managers außerhalb der Positivliste |
| `WebStation::OwnPhpProfile` | kopiert ein PHP-Profil unter neuem Namen und gibt es einem Dienst, nur wenn dieser das Profil noch nutzt, eine Nextcloud enthält (`occ`) und der Name frei ist; eine nginx-Konfiguration des Managers bekommt den Socket des neuen Pools über das übliche geprüfte Schreiben (`nginx -t`, Neuladen, Rücknahme) | andere Dienste, vorhandene Namen oder solche, die keine Profilnamen sind; bei einem Fehler wird die Kopie entfernt und der Dienst behält sein Profil |

Die Beobachtung enthält jetzt das gespeicherte Profil für Pläne, mit
maskiertem Sitzungspasswort und maskierten Namen in der Beschreibung.

## Änderungen in 0.5.0

Ein Umzugspaket enthält jedes Geheimnis einer Installation und ihre ganze
Datenbank. Was es schützt:

| Helfer-Anfrage | Was sie tut | Was weiter abgelehnt wird |
|---|---|---|
| `MoveExport` | schreibt ein Paket in einen neuen Ordner unter einem Ordner auf einem Volume: das Manifest im Klartext und vier Teile, die beim Schreiben mit age (scrypt) verschlüsselt werden; liest nur unterhalb von Webroot und Datenordner der Installation, ohne Links zu folgen; die Passphrase wird benutzt und vergessen | ein Ziel im Webroot oder im Datenordner, `@`- und `#`-Ordner, ein vorhandener Paketordner, Passphrasen unter 20 Zeichen oder mit Zeilenumbrüchen, der Endstand (Wartungsmodus), solange der Umstieg nicht gebaut ist |
| `MovePackageInfo` | liest das Manifest eines Paketordners und vergleicht die Größen seiner Teile | Ordner, deren Name nicht `ncm-move-<Ziffern>` ist |
| `MovePackageDelete` | entfernt die bekannten Dateien eines Ordners mit gültigem Manifest, danach den Ordner, wenn er leer ist | alles andere im Ordner, Ordner ohne Manifest |

- Die Passphrase wird nicht gespeichert: nicht im Auftrag, nicht im
  Prüfprotokoll, nicht im Zustand. Ein angehaltener Auftrag wird nicht
  fortgesetzt. Der Manager kann eine erzeugen (240 Bit) oder eine eigene
  des Nutzers nehmen.
- Der Agent sieht nur das Manifest und Zählwerte; Datei- und Benutzernamen
  des Datenordners bleiben im verschlüsselten Bestand.
- Das Paket ist für DSM-Administratoren lesbar, damit sie es kopieren
  können; so viel kann ein DSM-Administrator ohnehin. Erstellen und Löschen
  eines Pakets brauchen die Passwortbestätigung und stehen im Prüfprotokoll.

## Änderungen in 0.5.1

| Helfer-Anfrage | Was sie tut | Was weiter abgelehnt wird |
|---|---|---|
| `MoveInspect` | öffnet jeden Teil eines Paketordners mit der Passphrase, vergleicht Größe und SHA-256 mit dem Manifest und das Manifest mit seiner verschlüsselten Kopie, liest das Programm-Archiv nach den Regeln des Imports; antwortet mit Namen und Zählwerten, nie mit einem geheimen Wert | Ordner, die keine Paketordner sind, kurze Passphrasen; die Zusammenfassung lässt jeden Wert der `config.php` weg außer Ordnern, Adresse und vertrauenswürdigen Domains |
| `MovePackageRead` | ein Stück von bis zu 4 MiB aus `manifest.json` oder einem Teil | andere Dateien, längere Stücke |

- Der Paketinhalt gilt als nicht vertrauenswürdig: Ein Archiv-Eintrag, der
  den Programmordner verlässt (absoluter Pfad, `..`, ein Link nach außen,
  eine Spezialdatei), wird als abgelehnt gezählt und als Problem gezeigt.
- Das Lesen von Paketstücken steht im Prüfprotokoll; die Stücke sind die
  verschlüsselten Dateien, so wie sie auf der Platte liegen.

## Änderungen in 0.5.2

Das neue NAS eines Umzugs wird ein gekoppeltes Gerät des alten.

| Punkt | Maßnahme |
|---|---|
| Mit wem das neue NAS spricht | Nur mit dem NAS, dessen Zertifikat der Kopplungscode nennt: Sein öffentlicher Schlüssel wird für jede Anfrage gepinnt (`curl --pinnedpubkey`); ein anderer Schlüssel stoppt die Kopplung und jede Anfrage |
| Wie lange das alte NAS ihm vertraut | Höchstens sieben Tage (`purpose: "move"`), auch bei Benutzung; das neue NAS widerruft sich selbst, wenn das alte NAS vergessen wird |
| Was es auf dem alten NAS darf | Was ein gekoppeltes Gerät darf: Lesen braucht nichts weiter, jede Änderung (ein Paket erstellen) braucht die eigene Passwortbestätigung des alten NAS, die das neue NAS durchreicht und nicht speichert |
| Der Geräteschlüssel | Auf dem neuen NAS erzeugt, eine Datei, die nur der Paketbenutzer liest, mit der Quelle entfernt |
| Was über das Netz geht | Die verschlüsselten Teile und das Manifest; die Passphrase bleibt auf dem NAS, auf dem sie eingegeben wurde |
| Fortsetzen | Ein angehaltener Auftrag, der ein Umzugspaket kopiert oder erstellt, braucht wieder die Passwortbestätigung (in dieser Version gefunden und behoben) |
| Helfer-Anfrage `MovePackageWrite` | Hängt ein Stück von höchstens 2 MiB an eine Paketdatei, nur an der Größe, die die Datei hat, ohne Links zu folgen; der Ordner entsteht unter einem vorhandenen Ordner; nur die Dateinamen des Pakets |

## Änderungen in 0.5.3

| Helfer-Anfrage | Was sie tut | Was weiter abgelehnt wird |
|---|---|---|
| `MoveImport` | richtet einen Teil einer Installation aus einem Paket ein (Datenprüfung, Geheimnisse, Projektdateien, PHP-Profil, PHP-Kommandozeile, Blöcke, Programm, Konfiguration, Datenbank); alles wird im Helfer aus dem verschlüsselten Paket gelesen | ein Geheimnis gleichen Namens mit anderem Wert; ein vorhandenes PHP-Profil, ein Webroot oder eine nicht leere Datenbank, die kein früherer Import desselben Webroots angelegt hat; Archiv-Einträge außer regulären Dateien, Ordnern und relativen Links nach innen; Projektdateien, PHP- und Block-Werte außerhalb der Positivlisten; Ordner außerhalb von Volumes oder in `@`/`#`-Ordnern |

- Der Paketinhalt ist nicht vertrauenswürdige Eingabe: Wer die Passphrase
  kennt, könnte es erstellt haben. Es gelten dieselben Prüfungen wie für
  die eigenen Schreibwege des Managers.
- Die Aufzeichnung dessen, was ein Import angelegt hat, ist die eigene
  Datei des Helfers; der Agent kann keinen anderen Ordner und keine andere
  Datenbank zum Ersetzen nennen.
- Das PHP-Profil verliert die Felder, die Web Station selbst setzt
  (`uuid`, `enable`, Besitzer), und bekommt die Backend-Nummer dieses NAS.

## Änderungen in 0.5.4

| Helfer-Anfrage | Was sie tut | Was weiter abgelehnt wird |
|---|---|---|
| `MoveExport` mit `kind: final` | schaltet den Wartungsmodus an und die DSM-Aufgaben aus, die `cron.php` der Installation starten, und schreibt dann das Paket; bei einem Fehler wird beides zurückgeschaltet | wie bisher |
| `MoveBack` | Wartungsmodus aus und diese Aufgaben wieder an | Aufgaben anderer Installationen |

Solange eine Installation als umgezogen gilt, lehnt der Agent jede Änderung
an ihr ab, bis sie zurückgeholt wird, damit das alte NAS nicht versehentlich
weiter bedient, während das neue live ist.

## Änderungen in 0.5.5

Ein eigenes Compose-Projekt des Nutzers (Datenbank und Redis nicht im
Projekt des Managers) wird nie aus einem Paket gestartet: Seine
Compose-Datei könnte beliebiges als root ausführen. Der Nutzer bringt es
mit und startet es; der Import füllt nur seine leere Datenbank über den
Socket, den `config.php` nennt.

## Änderungen in 0.5.6

- Von der Zuordnung des Nutzers verschobene Ordner bleiben auf Volumes und
  außerhalb von `@`/`#`-Ordnern; ein Ordner zählt nur dort, wo sein Name
  endet, und nichts wird zweimal verschoben. Alles, was die Zuordnung
  ergibt, durchläuft dieselben Positivlisten wie bisher.
- Das Umbenennen des Speichers ist ein einziges `UPDATE` genau der Zeile des
  Datenordners, mit für SQL maskierten Ordnern und einem Tabellenpräfix aus
  Buchstaben, Ziffern und `_`.

## Änderungen in 0.5.7

- Ein aus einem Paket eingerichteter nginx-Dienst bekommt die Regeln des
  Managers, aus dem Soll geschrieben und mit `nginx -t` getestet, bevor es
  sein Portal gibt: nginx beachtet `.htaccess` nicht, ohne die Regeln wären
  `config/` und `data/` abrufbar. nginx-Regeln des alten NAS werden nie aus
  einem Paket übernommen.
- Der Block des Managers im Redis-Paket durchläuft dieselbe Positivliste wie
  bisher (Socket, Passwort, Speicher). Ein hier schon vorhandener Block wird
  nicht überschrieben.

## Änderungen in 0.5.8

- Das Passwort von `root` in MariaDB 10 kommt vom Nutzer für einen einzigen
  Import. Nur der Datenbank-Schritt bekommt es; es geht über die Umgebung an
  MariaDBs Client und wird weder gespeichert noch protokolliert; ein
  fortgesetzter Import hat es nicht. Wege des Pakets um dieses Passwort
  herum nutzt der Manager nicht.
- Damit legt der Helfer genau ein Konto (`@localhost`) an, das genau eine
  Datenbank nutzen darf. Ein Konto dieses Namens oder eine Datenbank mit
  Tabellen stoppt den Import; Vorhandenes wird nicht geändert. Namen sind
  auf einfache Zeichen beschränkt, Werte maskiert, und das SQL geht über die
  Standardeingabe, nie über eine Kommandozeile.

## Änderungen in 0.6.0

- Nur Compose-Projekte mit der Markierung des Managers werden verpackt, und
  Compose-Datei und `.env` durchlaufen auf dem neuen NAS dieselben
  Positivlisten wie eigene Schreibvorgänge des Managers, bevor
  `docker compose` sie liest.
- Die Nextcloud-Version des Images wird in einem Wegwerf-Container ohne Netz
  und ohne Ordner des NAS gelesen, mit PHP anstelle des Startskripts des
  Images.
- Die Datenbankverbindung einer Container-Installation wird als Text aus der
  `config.php` des Pakets gelesen; dafür läuft kein PHP aus dem Paket.
- Eine Reverse-Proxy-Regel derselben Adresse, die woanders hinführt, stoppt
  den Import; eine, die schon zum Port der Installation führt, bleibt.

## Änderungen in 0.6.1

- Regelmäßige Sicherungen enthalten alle Geheimnisse einer Installation und
  werden deshalb für einen öffentlichen Schlüssel verschlüsselt (age,
  ML-KEM-768 mit X25519). Der geheime Schlüssel entsteht auf Anforderung,
  wird einmal angezeigt und nie gespeichert oder protokolliert: Weder der
  Manager noch jemand, der das NAS später übernimmt, kann frühere Sicherungen
  mit dem öffnen, was darauf liegt.
- Den Plan zu setzen braucht Step-up, denn wer den Schlüssel setzt, kann jede
  spätere Sicherung lesen; das Prüfprotokoll behält den Ordner und das Ende
  des Schlüssels.
- Der Helfer nimmt einen öffentlichen Schlüssel nur ohne Passphrase und nie
  für den Endstand eines Umzugs. Entfernt werden nur Pakete dieses Plans und
  erst, wenn ein neues vollständig ist.

## Änderungen in 0.6.2

- Was beim Verwerfen einer Probe entfernt wird, entscheidet das eigene
  Protokoll des Helfers (nur root), nicht die Anfrage: welche Ordner, nach
  Gerät und Inode, welches Profil, Projekt und welche Datenbank, und ob es
  eine Probe war. Der Endstand, eine Installation außerhalb des
  Wartungsmodus oder ersetzte Ordner werden abgelehnt.
- Bevor etwas entfernt wird, muss der Datenordner getrennt von jedem Ordner
  liegen, der geht, mit aufgelösten Links. Ordner werden über
  Verzeichnis-Handles entfernt; Links darin werden entfernt, nie verfolgt.
- In einem Projektordner gehen nur die Dateien des Managers; alles andere
  bleibt, und dann auch der Ordner. Geheimnisse bleiben, weil andere
  Installationen sie nutzen können.

## Änderungen in 0.6.3

- Der root-Helfer selbst zeigt jedem Administrator eine Meldung auf der
  DSM-Oberfläche, wenn ein Umzugspaket erstellt wurde. Ein übernommener Agent
  kann das weder weglassen noch den Text ändern: Er ist Teil des Pakets, und
  nur Name der Installation und Ordner werden eingesetzt, auf einfache
  Zeichen beschränkt.
- Das Paket meldet keine Texte für DSMs E-Mails an (`sysnotify`): Das ist
  Paketen vorbehalten, die Synology signiert hat, und der Manager umgeht es
  nicht.
- Der Agent kann nur eine einzige Meldung anfordern, nämlich dass eine
  regelmäßige Sicherung fehlgeschlagen ist, und das höchstens einmal in zehn
  Minuten.

## Änderungen in 0.6.4

- Der Helfer selbst lehnt jeden schreibenden Teil eines Imports ab, wenn der
  Programmordner aus einem früheren Import stammt und inzwischen in Betrieb
  ist: keine Probe und nicht im Wartungsmodus. Auch der Agent bietet es nie
  an.
- Einstellungen, die noch alte Ordner nennen, werden nach App und Schlüssel
  mit Anzahl aufgelistet; ihre Werte bleiben in der Datenbank.

## Änderungen in 0.6.7

- Der Helfer darf einen Eintrag, `redis`, in die Erweiterungsliste eines
  installierten PHP-Pakets einfügen (`misc/extension_list.json`). Der Ordner
  wird aufgelöst und muss der des Pakets unter `@appstore` sein; Links folgt
  er nicht; eine Liste in unbekanntem Format oder ein Paket ohne das Modul
  lehnt er ab. Der Eintrag steht fest, nichts darin stammt aus der Anfrage.
  Rückgängig nimmt nur diesen Eintrag heraus und bringt nie eine ältere Datei
  zurück.

## Änderungen in 0.6.9

- Ein Update von DSM, PHP oder Nextcloud erkennt der Manager an Dateien, die
  DSM ohnehin hat (`/etc.defaults/VERSION`, die `INFO` des PHP-Pakets), und an
  der Version von Nextcloud. Es gibt keinen Eingriff in den Update-Ablauf von
  DSM, keine neue Boot-Aufgabe und kein zusätzliches Recht. Was folgt, ist
  eine Prüfung, die nur liest.
- Der Agent kann um eine weitere Meldung bitten: dass neue Probleme gefunden
  wurden. Der Text steht fest; er nimmt Namen von Installationen und eine
  Zahl auf, beschränkt auf einfache Zeichen, und geht höchstens einmal in zehn
  Minuten hinaus.

## Änderungen in 0.6.11

- Eine App, die sich mit einem DSM-Konto anmeldet, koppelt sich selbst, wenn
  der Nutzer das nicht abschaltet. Die Schritte sind dieselben wie beim
  Kopplungscode: Fernzugriff an, Passwort erneut bestätigt (Step-up),
  einmaliger Code und ein Schlüssel, der im Passwortspeicher des Geräts
  bleibt. Ohne diesen Speicher wird nichts gekoppelt und kein Schlüssel
  anderswo abgelegt.
- Die DSM-Sitzung der Anmeldung bleibt bis zum Schließen im Arbeitsspeicher
  der App (die DSM-Aufgabe des Helfers braucht sie); gespeichert wird sie nie.
- „Verbindung trennen“ widerruft die eigene Kopplung des Geräts. Ohne Netz
  wird der Schlüssel lokal gelöscht, und die Kopplung auf dem NAS endet mit
  ihrer Laufzeit.

## Änderungen in 0.6.12

- Einen eigenen Redis- oder Datenbank-Container des Nutzers ändert der Manager
  nur auf Wunsch, für benannte Werte, nach Vorschau und Passwort. Der Helfer
  nimmt eine feste Liste von Einstellungen an (Speichergrenze und Richtlinie
  von Redis; Speicher, Verbindungen, Isolation, Protokolle und Zeichensatz von
  MariaDB), nie Pfade, Module oder Passwörter.
- Den Container findet er selbst anhand der Adresse in `config.php`; der Agent
  kann keinen nennen. In einer Compose-Datei darf sich nach der Änderung nur
  der Befehl dieses Dienstes unterscheiden; das wird durch erneutes Einlesen
  belegt.
- Compose läuft als root und würde ausführen, was in einer Compose-Datei
  steht. Deshalb startet der Helfer den Dienst nur, wenn der Hash von Compose
  selbst zeigt, dass die Datei den laufenden Container beschreibt, und wenn das
  Image das benutzte ist. Er startet nur diesen einen Dienst ohne seine
  Abhängigkeiten, lädt nichts herunter und baut nichts.
- Die Datei wird an Ort und Stelle geschrieben, Besitzer, Rechte und die
  Zugriffsliste von DSM bleiben. Dateien, die jeder ändern darf, werden
  abgelehnt. Passwörter in geänderten Zeilen sind in der Vorschau verborgen.
- Der Kopplungscode und `GET /api/v1/connection` (nur für Angemeldete) nennen
  die Adressen von DSM und die SHA-256 seiner Zertifikate. Eine App sendet
  nichts an eine Adresse, deren Zertifikat weder das System kennt noch zu
  diesen gehört. Eine Anfrage geht nur dann an die nächste Adresse, wenn keine
  Verbindung zustande kam.

## Änderungen in 0.6.13

- Meldungen für Android-Geräte liegen auf dem NAS. Durch den Push-Dienst von
  Google geht nur eine Anfrage ohne jeden Inhalt, signiert mit einem eigenen
  Schlüssel dieses NAS (VAPID, RFC 8292; `push.pem`, nur für das Paketkonto
  lesbar). Google erfährt die Adresse des NAS, die App-Installation und den
  Zeitpunkt.
- Das Token des Geräts wird geprüft und Teil einer festen Adresse
  (`fcm.googleapis.com`); niemand kann das NAS dazu bringen, anderswohin zu
  senden. An `curl` geht es über die Standardeingabe, nicht über die
  Befehlszeile.
- Nur ein gekoppeltes Gerät kann sich anmelden, und nur sich selbst. Das
  Widerrufen des Geräts oder das Ausschalten des Fernzugriffs beendet seine
  Meldungen.
- Auf dem Gerät dürfen nur die Google-Dienste den Empfänger wecken. Er wertet
  nichts aus dem Anstoß aus; ein Auftrag holt die Meldungen mit einer
  signierten Anfrage über TLS und den angehefteten Zertifikaten der Kopplung.
  Der Sperrbildschirm zeigt keine Einzelheiten, wenn das Gerät sie verbirgt.
- Die App enthält keine Google-Bibliothek und kein Google-Projekt.

## Änderungen in 0.6.15

- Eine `redis.conf`, die jeder schreiben darf, wird für „Einarbeiten“ jetzt
  angenommen. Sie wird nur von Redis in seinem Container gelesen, und die
  Vorschau zeigt die Änderung. Compose-Dateien, die jeder schreiben darf,
  bleiben abgelehnt, weil Compose sie als root ausführt.
- Die Kopplung mit dem kurzen Code fragt nach der Adresse. Der Code enthält
  keinen Fingerabdruck; ein Zertifikat, das das Gerät nicht kennt, wird
  deshalb angezeigt und muss bestätigt werden, bevor der Code gesendet wird.

## Änderungen in 0.6.16

- Die Android-App darf nach der Kamera fragen, aber erst, wenn der Nutzer
  scannen will. Die Bilder wertet `jsQR` in der eigenen Seite der App aus, das
  mit der App kommt; keines wird gespeichert oder gesendet. Verwendet wird nur
  ein Text in der Form eines Kopplungscodes, genau wie ein eingefügter. Danach,
  beim Abbrechen und im Hintergrund geht die Kamera aus.

## Änderungen in 0.6.18

- Der Helfer liest die Tags der offiziellen Images `mariadb` und `redis` mit
  DSMs `curl` von `hub.docker.com`, ohne Konto und ohne Token. Die Namen
  werden geprüft, und nur diese beiden Repositories lassen sich abfragen.
- Er lädt nur Images dieser beiden Repositories (`docker pull`), für den
  Container, den eine Installation unter der Adresse aus der `config.php`
  erreicht. Die Compose-Datei darf sich nur in der Image-Zeile dieses Dienstes
  unterscheiden; die Datei wird zum Nachweis neu gelesen, und Composes Hash
  muss bestätigen, dass sie den laufenden Container beschreibt. Startet der
  Container nicht, gehen Datei und Image-Name zurück.
- Ein MariaDB-Upgrade in eine andere Reihe folgt auf eine Sicherung der
  Datenbank und wird nicht rückgängig gemacht: Ihre Dateien können nicht
  zurück.

## Änderungen in 0.6.21

| Anfrage an den Helfer | Was sie tut | Was abgelehnt bleibt |
|---|---|---|
| `LogFiles`, `LogRead` | listen auf und lesen seitenweise das Protokoll von Nextcloud, Dateien daneben, deren Name mit dem des Protokolls beginnt, und die festen Protokolle von nginx, Apache und PHP-FPM; maskiert, außer der Agent verlangt nach der Passwortbestätigung Namen (steht im Audit-Log) | jeder andere Pfad; Verknüpfungen, Dateien mit einem zweiten Namen (Hardlinks) und Dateien anderer Konten als des Webservers oder von root; Argumente von Funktionen in Aufrufketten werden nie zurückgegeben |
| `LogClear` | leert das Protokoll von Nextcloud über die geöffnete Datei, normalerweise nach einer gepackten Kopie (0600, gleicher Besitzer) im selben Ordner; braucht das Passwort | Dateien, die nicht dem Konto des Webservers gehören; die Protokolle von DSM; Leeren nach einer misslungenen Kopie |
| `LogDelete` | löscht eine Kopie neben dem Protokoll; braucht das Passwort | das Protokoll selbst, jede andere Datei |

Der Ordner des Protokolls gehört dem Konto des Webservers. All das arbeitet am
geöffneten Ordner, ohne Verknüpfungen zu folgen, sodass dieses Konto den Helfer
nicht auf eine Datei anderer lenken kann.

## Änderungen in 0.6.24

Das Programm lässt sich für ein zweites Paket bauen (`NCM_PACKAGE`), für
SynoCommunity. Dieser Bau unterscheidet sich in drei Punkten: Er läuft als
`sc-<Paket>`, hat einen eigenen Laufzeitordner (`/run/ncm-helper-community`) und
legt die Root-Aufgabe nicht selbst an. Das macht der Assistent des
Paket-Zentrums; das Skript der Aufgabe gehört root, liegt im Ordner `scripts`
des Pakets und startet nur das Programm, mit dessen SHA-256 es gebaut wurde.

Der Viewer für Berichte entpackt sie im Browser (höchstens 100 MB) und zeigt sie
nur als Text; nichts aus einem Bericht wird ausgeführt oder nachgeladen.

## Bekannte Grenzen

- Für ein eigenes Redis des Nutzers gibt es genau ein gespeichertes
  Passwort. Zwei Installationen mit zwei solchen Servern und verschiedenen
  Passwörtern werden noch nicht unterstützt.

- Bei der ersten Installation wird das Datenbankpasswort für einige Sekunden
  auf der Kommandozeile an `occ maintenance:install` übergeben.
- Der Helfer vertraut den DSM-eigenen Werkzeugen (`synowebapi`, `synoshare`,
  `synosystemctl`, Docker). Ein kompromittiertes DSM liegt außerhalb des
  Modells.
- Ein DSM-Administrator kann auf dem NAS immer root werden; der Manager
  versucht nicht, Administratoren zu beschränken. Er begrenzt, was ein
  gestohlenes Gerät oder ein Fehler im unprivilegierten Agenten anrichten
  kann.

## Prüfungen in jedem Build

`cargo deny check` (Sicherheitsmeldungen, Lizenzen, Quellen), `npm audit`,
Eigenschaftstests der Eingabeprüfungen des Helfers, API-Fuzzing gegen das
OpenAPI-Dokument und `clippy -D warnings`.

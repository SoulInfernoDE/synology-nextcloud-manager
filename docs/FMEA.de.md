# Fehlermöglichkeits- und Einflussanalyse (FMEA)

[English](FMEA.md)

Skala 1–10 für **B**edeutung, **A**uftreten und **E**ntdeckung (10 = wird
nicht entdeckt). RPZ (Risikoprioritätszahl) = B × A × E, bewertet nach den
genannten Maßnahmen. Die Werte beschreiben ein typisches NAS mit DSM 7.2 und
einer Nextcloud-Installation.

## Installation

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| I1 | Download von Nextcloud beschädigt oder ausgetauscht | Fremder Code läuft als Webserver | Netzwerkfehler, Spiegelserver kompromittiert | SHA-256 aus der offiziellen Prüfsummendatei wird vor dem Entpacken geprüft; bei Abweichung stoppt der Auftrag | 9 | 2 | 2 | 36 |
| I2 | Installation bricht mittendrin ab | Halb installierte Instanz, Ordner bleiben zurück | Netzwerk weg, Festplatte voll, Container-Pull schlägt fehl | Aufträge werden je Schritt gespeichert und können ab dem fehlgeschlagenen Schritt fortgesetzt werden; die Übersicht zeigt „nicht vollständig installiert“ | 5 | 4 | 2 | 40 |
| I3 | Datenordner im Web-Root | Dateien über HTTP erreichbar | Benutzer wählt einen falschen Pfad | Die Prüfung lehnt Daten im Programmordner ab; die Webserver-Regeln sperren `data/` zusätzlich | 9 | 2 | 2 | 36 |
| I4 | Datenordner nicht in einem freigegebenen Ordner | Hyper Backup sieht ihn nicht | Neuer Ordner direkt auf einem Volume | Ein neuer Ordner direkt auf einem Volume wird als freigegebener Ordner angelegt | 6 | 3 | 3 | 54 |
| I5 | Fremdes Docker-Projekt geändert | Eine andere App geht kaputt | Gleiche Ordner- oder Containernamen | Markierungsdatei `.ncmanager-project`; Lösungen für Datenbank und Redis nur für markierte Projekte | 8 | 2 | 2 | 32 |
| I6 | Administratorpasswort bleibt auf der Festplatte | Konto wird übernommen | In einem Auftrag zum Fortsetzen gespeichert | Installationsaufträge speichern das Passwort nie; der Docker-Weg behält das erste Passwort nur als Geheimnis, das nur root lesen kann | 8 | 1 | 3 | 24 |
| I7 | Datenbankpasswort in der Prozessliste sichtbar | Lokale Benutzer könnten es lesen | `occ maintenance:install` erwartet es als Argument | Nur für die Sekunden der ersten Installation sichtbar; DSM hat standardmäßig keine nicht vertrauenswürdigen Shell-Benutzer. Bekannte Grenze | 6 | 2 | 6 | 72 |

## Prüfungen und Lösungen

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| F1 | Webserver-Konfiguration lädt nach einer Änderung nicht | Nextcloud und andere Webdienste ausgefallen | Syntaxfehler, widersprüchliche Direktive | `httpd -t` / `nginx -t` vor dem Neuladen; ein fehlgeschlagener Test stellt die alte Datei wieder her | 9 | 2 | 1 | 18 |
| F2 | Wert im PHP-Profil legt FPM lahm | Nextcloud antwortet mit 502 | Web Station schreibt Werte ohne Anführungszeichen (`&` in einem Wert) | Werte werden in Anführungszeichen gesetzt; eine FastCGI-Probe nach der Änderung; Rückgängig stellt das Profil wieder her | 8 | 2 | 2 | 32 |
| F3 | Einstellung in config.php nach occ falsch | Fehlerseite von Nextcloud | Falscher Wert, Erweiterung fehlt im CLI-PHP | `BackupConfig` vor occ-Schritten; das CLI-PHP bekommt APCu und Redis vor den Cache-Einstellungen | 8 | 2 | 2 | 32 |
| F4 | Rückgängig unvollständig | Alter Zustand lässt sich nicht wiederherstellen | Ein geänderter Bereich fehlt in der Sicherung | Jede Schrittart schreibt ihr Ziel zuerst in das Manifest; Tests decken Profil, ini, Webserver-Block, sysctl und config.php ab | 7 | 2 | 3 | 42 |
| F5 | Plan auf ein inzwischen geändertes System angewendet | Lösung überschreibt neuere Änderungen von Hand | Zeit zwischen Vorschau und Anwenden | Pläne verfallen nach einer Stunde; Schritte ersetzen ganze verwaltete Blöcke oder einzelne Werte, Änderungen von Hand außerhalb davon bleiben also erhalten; Rückgängig stellt den Zustand vor dem Anwenden wieder her | 6 | 3 | 4 | 72 |
| F6 | Falsche Instanz geändert | Eine andere Installation verändert | Mehrere Installationen auf einem NAS | Jede Anfrage trägt die Instanz-ID; Pfade kommen aus der gespeicherten Instanz, nicht vom Client | 8 | 1 | 2 | 16 |
| F7 | Korrektur der Rechte sperrt Nextcloud aus | 403 oder Fehler beim Update | Falscher Eigentümer, falscher Modus | root:http mit 750/640, Daten gehören http; der Update-Ablauf lockert die Rechte für den Updater und zieht sie danach wieder an | 7 | 2 | 2 | 28 |
| F9 | Korrektur für eine Installation stört eine andere | `occ` der anderen Installation scheitert | Gemeinsame CLI-ini pro PHP-Version | Die CLI-ini enthält nichts Installationsspezifisches; CLI-Einstellungen werden vor dem Wartungsmodus geschrieben | 7 | 2 | 2 | 28 |
| F10 | Rückgängig lässt Dienste auf der neuen Konfiguration | Container laufen mit geänderten Einstellungen weiter | Wiederhergestellte Dateien werden erst beim Start gelesen | Rückgängig startet die betroffenen Container neu und wendet Kernelwerte erneut an | 6 | 2 | 2 | 24 |
| F14 | Ein Soll kann auf diesem NAS nicht wirken | Die Änderung läuft, bewirkt aber nichts; die Einstellung bleibt „nicht angewendet“ | Web Station erzwingt die DSM-Zone für PHP | Die Prüfung lehnt solche Sollwerte mit Begründung und dem Ort zum Ändern der DSM-Zone ab | 4 | 2 | 1 | 8 |
| F11 | Ein Redis-Wechsel bricht mittendrin ab | Nextcloud erreicht seinen Cache nicht, Seiten schlagen fehl | Neues Redis nicht bereit, PHP ohne Redis-Erweiterung | Das neue Redis wird gestartet und geprüft, bevor sich config.php ändert; das PHP-Profil bekommt die Erweiterung; Wartungsmodus während des Wechsels; der Job läuft ab dem fehlgeschlagenen Schritt weiter; Rückgängig | 8 | 2 | 2 | 32 |
| F12 | Das SynoCommunity-Paket bekommt ein Passwort | Andere Apps, die dieses Redis nutzen, verlieren den Zugang | Block des Managers in der Konfiguration des Pakets | Die Einstellungsseite sagt es vor der Änderung; Rückgängig entfernt den Block und startet das Paket neu | 5 | 2 | 3 | 30 |
| F13 | DSMs eigenes Redis wird für Nextcloud genutzt | DSMs Weboberfläche wird langsam oder verliert ihren Cache | Falscher Server gewählt | `synocached` und das Redis des Virtual Machine Manager werden erkannt und nie angeboten; der Helfer lehnt ihre Sockets ab | 7 | 1 | 1 | 7 |
| F15 | Redis voll oder verdrängend | Mit verdrängender Richtlinie kann eine Dateisperre verworfen werden und zwei Schreibvorgänge kollidieren; mit „noeviction“ schlagen Schreibvorgänge bei vollem Speicher fehl | Sperren und Sitzungen tragen wie der Cache eine Ablaufzeit | Standard „noeviction“, Speicher nach Arbeitsspeicher bemessen, Warnung ab 80 %, Problem ab 95 %, verdrängende Richtlinien werden gemeldet, solange Sperren oder Sitzungen in Redis liegen | 7 | 2 | 2 | 28 |
| F16 | Übernehmen oder eine einzelne Korrektur ändert Werte, die der Nutzer nicht gewählt hat | Getunte Werte gesenkt, Aktivitäten gelöscht, ein globaler Webserver- oder Kernel-Block geschrieben, ein anderer Datenordner für einen Container | Erzeugte Werte für Schlüssel, die die Übernahme nicht gelesen hat; ganze Bereiche für einen Befund geschrieben | Übernehmen hält alles wie vorgefunden fest (`kept`), getestet auf keinen Schritt; Verbesserungen und Korrekturen ändern eine Einstellung, mit Vorschau; kein „alles beheben“ | 8 | 1 | 2 | 16 |
| F17 | Ein Update bricht mittendrin ab | Nextcloud bleibt im Wartungsmodus, die Datenbank halb migriert | Eine feste Stunde für Updater, `occ upgrade` und Sicherung | Lange Arbeiten dürfen 24 Stunden laufen, nur als Sicherheitsnetz; der Agent wartet länger als der Helfer | 8 | 2 | 2 | 32 |
| F18 | Eine PHP-Änderung entfernt eigene Profilwerte des Nutzers | Uploads, Sitzungen oder Erweiterungen verhalten sich nach einer anderen Änderung anders | Web Station ersetzt ein Profil beim Aktualisieren; der Manager schickte nur seine eigenen Werte | Der Helfer liest das Profil und ändert nur die Werte des Managers; ein mit anderen Websites geteiltes Profil wird genannt, ein eigenes angeboten | 7 | 2 | 2 | 28 |
| F8 | Empfehlungen zu groß für das NAS | Speicherknappheit, Auslagern | Vorlage berücksichtigt den Arbeitsspeicher nicht | Vorlagen richten sich nach dem eingebauten Arbeitsspeicher; die Prüfung begrenzt Worker und Caches | 6 | 3 | 3 | 54 |
| F19 | Eine Änderung an einem Teil des PHP-Profils verwirft die übrigen | PHP fällt auf 128M zurück, Uploads und Redis-Sitzungen scheitern | Web Station verwirft, was ein Update weglässt; die Anfrage nannte keinen PHP-Wert, deshalb hielt der Helfer sie für ein ganzes Profil (0.4.5 bis 0.6.7) | Jede Änderung sagt das selbst (`keep`) und wird auf das Profil gelegt, das Web Station hat; ein Test wendet `open_basedir` allein an; eine Prüfung findet verlorene Werte | 8 | 1 | 2 | 16 |

## Updates und Abweichungen

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| U1 | Update von Nextcloud schlägt fehl | Instanz bleibt im Wartungsmodus | Fehler im Updater, inkompatible App | Zuerst Datenbanksicherung, nur eine Hauptversion auf einmal, Befund zum Wartungsmodus mit Lösung | 8 | 3 | 2 | 48 |
| U2 | PHP-Version zu alt für die nächste Hauptversion | Update legt die Seite lahm | Paket nicht aktualisiert | Hindernis wird vor dem Start des Updates gezeigt | 7 | 3 | 1 | 21 |
| U3 | DSM-Update setzt PHP-Profil oder Webserver-Dateien zurück | Langsamere oder kaputte Seite | DSM schreibt seine Konfiguration neu | Abweichungsprüfung nach Zeitplan, gründlich nach einem Update von DSM, PHP oder Nextcloud und nachgeholt, wenn sie scheitert; eine Meldung nennt neue Probleme; der Befund bietet an, die Werte erneut anzuwenden | 6 | 5 | 2 | 60 |
| U4 | `@eaDir`-Ordner im Programmordner | Integritätsprüfung schlägt fehl | Indizierung durch DSM | Befund und Entfernen im Update-Ablauf | 4 | 6 | 2 | 48 |
| U5 | Update des Managers ersetzt die Programmdatei des Helfers | Helfer läuft mit altem Code oder startet nicht | Paket-Update | Helfer beendet sich bei einer neuen Programmdatei; das Aufgabenskript nimmt signierte Releases automatisch an, andere Builds brauchen eine neue Freigabe | 5 | 4 | 2 | 40 |

## Zugriff und Sicherheit

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| S1 | Nicht-Administrator nutzt den Manager | Änderungen durch Unbefugte | Sitzung eines normalen DSM-Benutzers | Das Gateway prüft bei jeder Anfrage die Gruppe `administrators` | 9 | 1 | 2 | 18 |
| S2 | Seitenübergreifende Anfrage von einer anderen Seite | Änderung ohne Wissen des Benutzers | Browser sendet DSM-Cookies mit | Prüfung des Origin, eigener Client-Header, SynoToken, Passwortbestätigung für Änderungen | 9 | 1 | 2 | 18 |
| S3 | Gestohlenes Telefon wird benutzt | Änderungen aus der Ferne | Gekoppeltes Gerät verloren | Geräteschlüssel im Android Keystore, Widerruf im DSM-Fenster, Ablauf bei Nichtnutzung, Passwortbestätigung für Änderungen | 8 | 2 | 3 | 48 |
| S4 | Wiederholung einer signierten Anfrage | Änderung wird wiederholt | Mitgeschnittener Datenverkehr | Nonce-Zwischenspeicher, Zeitfenster ±300 s, TLS mit Zertifikats-Pinning | 7 | 1 | 2 | 14 |
| S5 | Paketbenutzer kompromittiert | root-Zugriff | Fehler im Agenten | Der Helfer nimmt nur typisierte Anfragen mit geprüften Pfaden und Werten an; keine Shell, keine freien Befehle | 10 | 2 | 4 | 80 |
| S6 | Geheimnisse in einem Diagnosebericht | Passwörter oder Adressen veröffentlicht | Benutzer veröffentlicht den Bericht | Geheimnisse, Benutzernamen, Hostnamen und private Adressen werden vor dem Kürzen unkenntlich gemacht; Canary-Tests | 8 | 2 | 3 | 48 |
| S8 | Datenbankdateien für andere Pakete lesbar | Daten werden offengelegt | Gruppe 999 ist auf DSM `synopkgs` | Datenordner mit 0700 | 8 | 1 | 2 | 16 |
| S7 | Kopplungscode erraten | Fremdes Gerät gekoppelt | Kurzer Code | Einmalcode, 10 Minuten gültig, begrenzte Versuche, nur bei eingeschaltetem Fernzugriff | 8 | 1 | 2 | 16 |

## Betrieb

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| O1 | Helfer läuft nach einem Neustart nicht | Manager kann nur Daten anzeigen | Aufgabe deaktiviert oder Programmdatei abgelehnt | Die Übersicht zeigt den Zustand des Helfers und wie man ihn repariert | 4 | 3 | 1 | 12 |
| O5 | Helfer fehlt nach einem Paket-Update und einem Neustart | Manager kann nur Daten anzeigen | DSM führt `preuninst` auch bei Updates aus, was die Boot-Aufgabe entfernte (0.1.0) | `preuninst` behält die Aufgabe bei Updates; ein Test prüft das Skript | 6 | 1 | 2 | 12 |
| O2 | Agent stürzt ab | Fenster zeigt einen Fehler | Programmfehler | DSM startet den Paketdienst neu; der Zustand wird atomar geschrieben | 4 | 2 | 2 | 16 |
| O3 | Zustandsdatei beschädigt | Einstellungen verloren | Stromausfall beim Schreiben | In eine temporäre Datei schreiben, fsync, umbenennen | 5 | 1 | 3 | 15 |
| O4 | Paket entfernt | Nextcloud läuft ohne den Manager weiter | Deinstallation | `retire` entfernt die Startaufgabe und den Helfer; Nextcloud, seine Daten und seine Aufgabe für Hintergrundjobs bleiben, es läuft also weiter | 3 | 3 | 2 | 18 |

## Umzug

| ID | Fehlerart | Folge | Ursache | Maßnahmen | B | A | E | RPZ |
|---|---|---|---|---|---|---|---|---|
| M6 | Passphrase verloren | Das Paket lässt sich nicht öffnen | Nicht aufbewahrt | Die Installation ist unverändert, ein neues Paket ist jederzeit möglich; die Seite lässt bestätigen, dass die Passphrase aufbewahrt ist | 4 | 3 | 1 | 12 |
| M7 | Paket gerät in fremde Hände | Alle Geheimnisse und die ganze Datenbank | Das Paket liegt auf einer Freigabe, wird kopiert oder gesichert | age mit scrypt; erzeugte Passphrase mit 240 Bit oder mindestens 20 Zeichen; Geheimnisse nur in verschlüsselten Teilen; die Seite bittet, das Paket nach dem Umzug zu löschen; Erstellen und Löschen im Prüfprotokoll; eine Meldung auf der DSM-Oberfläche jedes Administrators für jedes erstellte Paket | 9 | 2 | 4 | 72 |
| M12 | Ein Link oder eine Spezialdatei in Webroot oder Datenordner | root liest eine Datei außerhalb der Installation ins Paket | Von `http` untergeschoben | Durchgang über Verzeichnis-Handles ohne Links zu folgen; Links und Spezialdateien werden gezählt, nicht gelesen | 8 | 1 | 1 | 8 |
| M20 | Paket halb geschrieben | Ein unbrauchbares Paket | Platte voll, Abzug scheitert | Der Ordner bleibt 0700, bis er vollständig ist; bei einem Fehler wird er entfernt; die Liste zeigt `vollständig` anhand der Größen im Manifest | 4 | 3 | 1 | 12 |
| M3 | Paket unvollständig kopiert oder verändert | Import eines kaputten oder fremden Pakets | Kopie abgebrochen, Plattenfehler, Manipulation | Die Prüfung öffnet jeden Teil, vergleicht Größe und SHA-256 mit dem Manifest und das Manifest mit seiner verschlüsselten Kopie; age lehnt ein verändertes Byte ab | 8 | 2 | 1 | 16 |
| M22 | Paket enthält Einträge, die den Programmordner verlassen | root würde beim Import außerhalb des Webroots schreiben | Verändertes Paket | Die Prüfung liest das Archiv nach den Regeln des Imports und zeigt abgelehnte Einträge als Problem | 9 | 1 | 1 | 9 |
| M23 | Das neue NAS wird während eines Umzugs übernommen | Anfragen an das alte NAS als gekoppeltes Gerät | Fehler oder Einbruch auf dem neuen NAS | Höchstens sieben Tage; jede Änderung auf dem alten NAS braucht dessen eigenes Passwort; das alte NAS listet und widerruft das Gerät; Prüfprotokoll auf beiden Seiten | 8 | 1 | 3 | 24 |
| M24 | Ein Rechner dazwischen gibt sich als altes NAS aus | Paket oder Passwort gehen an die falsche Stelle | Veränderter DNS-Eintrag, ein fremdes NAS antwortet | Der SHA-256 des Zertifikats aus dem Kopplungscode wird verglichen, sein öffentlicher Schlüssel für jede Anfrage gepinnt | 9 | 1 | 1 | 9 |
| M25 | Eine Kopie bricht ab | Unvollständiges Paket auf dem neuen NAS | Netz, altes NAS ausgeschaltet | Die Kopie geht dort weiter, wo sie stand (nur Anhängen an der vorhandenen Größe); vollständig erst, wenn jede Größe zum Manifest passt; die Prüfung vergleicht die Prüfsummen | 4 | 3 | 1 | 12 |
| M19 | Der Import schreibt über etwas dieses NAS | Eine andere Website, ein Profil oder eine Datenbank kaputt | Gleicher Name, Ordner oder Datenbank | Nichts Vorhandenes wird überschrieben; ersetzt wird nur, was ein früherer Import desselben Webroots angelegt hat (eigene Aufzeichnung des Helfers); Geheimnisse mit anderem Wert stoppen den Import | 8 | 2 | 1 | 16 |
| M26 | Eine Probe wird für die laufende Installation gehalten | Nutzer arbeiten auf dem neuen NAS, während das alte noch bedient | Probe online gelassen | Eine Probe bleibt im Wartungsmodus und bekommt keine Aufgabe für Hintergrundjobs | 7 | 2 | 2 | 28 |
| M1 | Beide NAS bedienen gleichzeitig | Daten laufen auseinander | Wartungsmodus auf dem alten NAS ausgeschaltet, DNS halb umgestellt | Der Endstand schaltet den Wartungsmodus an und die Aufgaben aus; die Installation gilt als umgezogen, und der Manager ändert nichts an ihr bis zum Rückweg, der vor den Änderungen des neuen NAS warnt | 9 | 2 | 3 | 54 |
| M2 | Datenordner beim Umschalten unvollständig | Dateien fehlen, die die Datenbank kennt | Letzte Kopie vergessen oder abgebrochen | Der Endstand-Import vergleicht Zählwerte je Ordner und Stichproben-Prüfsummen und stoppt bei jeder Abweichung | 9 | 3 | 2 | 54 |
| M15 | Eine Probe wird für den Endstand gehalten | Die letzten Änderungen fehlen | Verwechslung | Die Art steht im verschlüsselten Manifest; nur ein Endstand geht online, eine Probe bleibt im Wartungsmodus | 8 | 2 | 1 | 16 |
| M16 | Hintergrundjobs laufen auf beiden NAS | Doppelte Mails, Jobs auf den falschen Daten | Aufgabe angelassen | Der Endstand stoppt die Aufgaben des alten NAS; die Aufgabe des neuen NAS entsteht erst mit dem Endstand-Import | 5 | 2 | 2 | 20 |
| M27 | Eigene Datenbank-Container auf dem neuen NAS nicht gestartet | Import stoppt an der Datenbank | Eigenes Compose-Projekt des Nutzers | Die Prüfung nennt das Projekt vor dem Import; der Datenbank-Schritt wartet darauf und sagt, was zu starten ist | 4 | 3 | 1 | 12 |
| M3 | Falsche Ordner-Zuordnung | Nextcloud sieht leeren Speicher, Freigaben verwaist | Volume oder Freigabe anders benannt | Die Prüfung nutzt die Ordner hier; der Import verschiebt jede Stelle, die einen Ordner nennt, und benennt den Speicher des Datenordners um, sodass Nextcloud denselben Speicher behält (getestet: ein Scan findet nichts Neues oder Entferntes) | 9 | 2 | 2 | 36 |
| M28 | nginx liefert nach einem Umzug gesperrte Ordner aus | `config.php` oder Daten von außen lesbar | nginx beachtet `.htaccess` nicht, Regeln fehlen auf dem neuen NAS | Der Import schreibt und testet die Regeln des Managers, bevor das Portal entsteht; scheitert das, stoppt der Import ohne Adresse | 10 | 1 | 1 | 10 |
| M29 | Der Import ändert im Paket MariaDB 10 eine Datenbank eines anderen Programms | Eine andere Website ist defekt | Gleicher Name von Datenbank oder Benutzer | Vorhandenes wird nicht geändert: Ein Konto dieses Namens oder eine Datenbank mit Tabellen stoppt den Import, bevor etwas angelegt wird; geleert wird nur eine Datenbank, die ein früherer Import desselben Webroots gefüllt hat | 8 | 2 | 1 | 16 |
| M30 | Der App-Container startet, bevor seine Daten da sind | Das Image installiert eine neue Nextcloud oder aktualisiert gegen eine leere Datenbank | Falsche Reihenfolge, eine frühere Probe läuft noch | Der Import hält das Projekt zuerst an, startet dann Datenbank und Redis allein, füllt die Datenbank und startet die App zuletzt; die Reihenfolge ist getestet | 9 | 2 | 1 | 18 |
| M31 | Zwei Compose-Projekte nutzen einen Datenbank-Ordner | Datenbank startet nicht oder nimmt Schaden | Projektordner beim Umzug umbenannt, Projektname nicht | Projekt und Container werden mit dem Ordner umbenannt; ein Test vergleicht das Ergebnis mit der Datei, die der Manager selbst schreibt | 9 | 1 | 2 | 18 |
| M32 | Geheimer Schlüssel der regelmäßigen Sicherungen verloren | Keine Sicherung lässt sich öffnen | Nicht oder nur auf dem NAS aufbewahrt | Speichern verlangt die Bestätigung, dass der Schlüssel aufbewahrt ist; die Seite sagt, dass er nirgends gespeichert wird und getrennt vom NAS gehört; für spätere Sicherungen lässt sich jederzeit ein neues Paar setzen | 8 | 3 | 3 | 72 |
| M33 | Regelmäßige Sicherungen hören unbemerkt auf | Die neueste Sicherung ist alt, wenn man sie braucht | Ordner weg, Volume voll | Die Seite zeigt die letzte Sicherung und den Grund eines Fehlers; nach sechs Stunden folgt ein neuer Versuch; den ersten Fehler zeigt auch die DSM-Oberfläche; ältere Sicherungen gehen erst nach einer neuen | 7 | 3 | 3 | 63 |
| M34 | Das Verwerfen einer Probe entfernt etwas Wertvolles | Daten oder eine laufende Installation verloren | Falsche Installation, Ordner ersetzt, Probe ging in Betrieb | Nur was der Helfer aufgezeichnet hat, nach Gerät und Inode; der Datenordner muss nachweislich getrennt liegen; Endstand und Installationen außerhalb des Wartungsmodus werden abgelehnt; Passwort und Bestätigung nötig | 10 | 1 | 1 | 10 |
| M35 | Ein altes Paket wird über die laufende Installation importiert | Alles seit dem Umzug ist verloren | Falsches Paket gewählt | Ist der Endstand in Betrieb, gilt sein Ordner für jedes Paket als belegt; der Helfer lehnt außerdem selbst ab, solange die Installation nicht im Wartungsmodus ist | 10 | 1 | 1 | 10 |
| M21 | Abzug nicht konsistent | Tabellen aus verschiedenen Zeitpunkten | Schreibzugriffe während des Abzugs | `--single-transaction`; der Endstand für den Umstieg entsteht im Wartungsmodus (spätere Version) | 6 | 2 | 3 | 36 |

## Größte verbleibende Risiken

1. **S5 (80):** Der root-Helfer ist das größte Angriffsziel. Er wird klein und
   typisiert gehalten, und seine Eingabeprüfungen sind durch Property-Tests
   abgedeckt.
2. **M32 (72):** Ohne den geheimen Schlüssel lässt sich keine regelmäßige
   Sicherung öffnen; er wird einmal angezeigt und gehört getrennt vom NAS
   aufbewahrt.
3. **M7 (72):** Ein Umzugspaket enthält jedes Geheimnis; es ist
   verschlüsselt, aber seine Sicherheit hängt an der Passphrase und daran,
   dass das Paket nach dem Umzug gelöscht wird.
4. **I7 (72):** Das Datenbankpasswort ist während der ersten Installation
   kurz sichtbar.
5. **F5 (72):** Eine Änderung von Hand in einem verwalteten Block zwischen
   Vorschau und Anwenden wird überschrieben. Rückgängig bringt sie zurück.
6. **U3 (60):** DSM-Updates verändern die Umgebung immer wieder; die
   Abweichungsprüfung findet das, muss aber für neue DSM-Versionen aktuell
   gehalten werden.

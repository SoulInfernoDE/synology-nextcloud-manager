# Änderungen

[English](CHANGELOG.md)

Alle Versionen vor 1.0.0 sind Vorabversionen.

## 0.2.0

- Neue Einstellungsseite für jede Installation, auch übernommene:
  PHP-Grenzen, Zeitzone, Telefonregion, Wartungsfenster, Protokoll, Ordner,
  vertrauenswürdige Domains, die Adresse für Links und Hintergrundjobs
  (DSM-Aufgabe, Webcron oder AJAX). Die Datenbankart wird angezeigt; der
  Umzug auf eine andere Art ist geplant.
- Die Redis-Aufgaben lassen sich einzeln schalten: Dateisperren, gemeinsamer
  Cache, Anmeldesitzungen und der lokale Cache, mit wählbarer
  Redis-Datenbanknummer.
- Redis-Quellen: ein Container des Managers (ein eigenes Projekt, wenn das
  Datenbankprojekt jemand anderem gehört), das SynoCommunity-Paket (der
  Manager ergänzt Socket, Passwort und Speicherwerte in einem markierten
  Block) oder ein anderer Redis-Server mit eigenem Passwort. DSMs
  `synocached` und das Redis des Virtual Machine Manager werden erkannt und
  nie angeboten.
- Ein Redis-Wechsel startet und prüft das neue Redis, ändert dann
  config.php, dann PHP und prüft erneut; Rückgängig stellt Dateien,
  PHP-Profil und die gespeicherten Einstellungen wieder her und stoppt
  Container, die der Wechsel angelegt hat.
- Behoben: Paket-Updates entfernten die Boot-Aufgabe des Helfers, sodass er
  nach dem nächsten Neustart fehlte. Bestätigen Sie den Helfer nach dem
  Update von 0.1.0 bitte noch einmal, wenn der Manager darum bittet.
- Behoben: Pläne setzen ein unverändertes Redis-Passwort nicht erneut, und
  ein Redis ohne Passwort entfernt das alte aus config.php.

## 0.1.0

- Erste Vorabversion: Installationsassistent, Übernahme, Prüfungen mit
  Korrekturen, Vorschau, Sicherung und Rückgängig, Updates,
  Abweichungsprüfung, Diagnosebericht, Root-Helfer, Apps für Desktop und
  Android, API, Rust-Client und Svelte-Ansichten.

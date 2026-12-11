# Barrierefreiheit und einfache Bedienung

[English](ACCESSIBILITY.md)

Der Manager ist für Menschen gemacht, die keine Administratoren sind. Diese
Seite zeigt, was für Version 0.1 geprüft wurde und was noch offen ist.

## Sprache

- Jeder Text kommt aus den Fluent-Katalogen in `locales/`. Englisch ist Basis
  und Rückfallsprache, Deutsch ist vollständig (`node tools/check-i18n.mjs`
  prüft beide).
- Befunde sagen, was nicht stimmt, **warum es wichtig ist** und was die
  Lösung tut, in kurzen Sätzen ohne Fachjargon. Technische Werte (aktuell und
  empfohlen) stehen neben dem Text, nicht an seiner Stelle.
- Die deutsche Fassung verwendet durchgehend die höfliche Form („Sie“).

## Führung

- Die Übersicht beginnt mit einer Ampel und einem Satz: alles in Ordnung,
  etwas ansehen oder ein Problem.
- Jede Änderung zeigt zuerst eine Vorschau und lässt sich rückgängig machen;
  riskante Änderungen sind gekennzeichnet und brauchen noch einmal das
  Passwort.
- Der Installationsassistent fragt je Schritt nur eine Sache, bietet eine
  empfohlene Wahl an und prüft die Eingaben vor dem nächsten Schritt.
- Lange Aufträge zeigen jeden Schritt mit seinem Zustand, und ein
  fehlgeschlagener Auftrag lässt sich fortsetzen.

## Tastatur und Bildschirmleser

- Alle Aktionen sind Schaltflächen oder Links und mit der Tastatur
  erreichbar; der Fokus ist immer sichtbar (Ring über `:focus-visible`).
- Dialoge holen den Fokus hinein, halten ihn dort, schließen sich mit Escape
  und geben den Fokus an die Schaltfläche zurück, die sie geöffnet hat.
- Fehler werden angesagt (`role="alert"`), kurze Meldungen zurückhaltend
  (`role="status"`); ungültige Felder tragen `aria-invalid` und haben einen
  Hinweis daneben.
- Symbole sind entweder Schmuck (`aria-hidden`) oder haben eine
  Beschriftung; die Ampel hat auch Text, Farbe ist also nie das einzige
  Signal.
- Der QR-Code zum Koppeln wird immer zusammen mit dem Code als Text
  gezeigt.

## Farbe und Bewegung

- Helles und dunkles Design; beide folgen standardmäßig DSM oder dem System.
- Der Kontrast von Text und Statusfarben zu ihrem Hintergrund wurde in beiden
  Designs mit 4,9:1 oder mehr gemessen (WCAG 2.2 AA).
- `prefers-reduced-motion` schaltet Animationen aus.

## Aufbau

- Das Layout funktioniert ab 360 px Breite (Telefon); auf schmalen
  Bildschirmen rückt die Navigation über den Inhalt. Schaltflächen sind
  mindestens 40 px hoch.

## Offen

- Noch kein Test mit einem Bildschirmleser auf einem echten Android-Gerät.
- Das DSM-Fenster übernimmt den eigenen Rahmen von DSM; auf ihn hat der
  Manager keinen Einfluss.

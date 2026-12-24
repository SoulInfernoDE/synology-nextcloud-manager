# Änderungen

[English](CHANGELOG.md)

Alle Versionen vor 1.0.0 sind Vorabversionen.

## 0.6.25

- Behoben: Die Android-App von 0.6.24 ließ sich nicht bauen, deshalb ist 0.6.24
  nie erschienen. 0.6.25 bringt alle ihre Änderungen.

## 0.6.24

- Neu: **ein Viewer für den Diagnosebericht.** Er zeigt Versionen, Warnungen der
  Einrichtungsprüfungen und Fehler im Protokoll auf einen Blick, danach alles
  nach Themen mit verständlichen Namen, Einstellungen als Liste statt als
  Rohtext. Platzhalter für Namen und Adressen sind markiert, und eine Suche über
  den ganzen Bericht zeigt vor dem Weitergeben, ob Ihr Name noch darin steht.
- Der Viewer öffnet auch Berichte, die Ihnen andere geschickt haben. Die Datei
  wird nur auf Ihrem Gerät gelesen.
- Die Apps finden den Manager unter einem zweiten Paketnamen, als Vorbereitung
  auf ein Paket bei SynoCommunity.

## 0.6.23

- Verbessert: **„Weitere Protokollmeldungen“ steht am Ende der Seite
  „Protokolle“.** Die Einträge des Log-Viewers haben einen eigenen Bildlauf,
  damit alles danach erreichbar bleibt.

## 0.6.22

- Verbessert: **die Logos auf der Expertenseite im dunklen Design.** Die Kacheln
  dahinter sind gedämpft statt grellweiß, und alle Logos sind etwas größer. Ihre
  Farben bleiben die originalen.

## 0.6.21

- Neu: **ein Log-Viewer** auf der Seite „Protokolle“. Er zeigt das Protokoll von
  Nextcloud und die von nginx, Apache und PHP nach Tagen, das Neueste zuerst,
  mit Stufe, App und Meldung; aufgeklappt stehen dort Anfrage, Stelle im Code
  und die Aufrufe davor. Sie können suchen und nur Warnungen oder Fehler zeigen.
- Namen, Adressen und Pfade sind verborgen, bis Sie sie mit Ihrem Passwort
  anfordern.
- Neu: **das Protokoll von Nextcloud leeren** mit einem Knopf, normalerweise
  nach einer gepackten Kopie daneben. Die Datei bleibt dieselbe, Nextcloud
  schreibt also weiter. Gelingt die Kopie nicht, wird nichts geleert.
- Der Viewer öffnet auch die Kopien, von Hand angelegte
  (`nextcloud.log.old`, `.gz`) und die ältere Datei von Nextcloud selbst, und
  löscht sie auf Wunsch.

## 0.6.20

- Neu: **Logos neben den Überschriften der Expertenseite,** in ihren
  Originalfarben und einheitlich groß: PHP, Redis, Apache oder nginx, Nextcloud
  und bei der Datenbank die, die diese Nextcloud nutzt (MariaDB, MySQL,
  PostgreSQL oder SQLite).

## 0.6.19

- **Protokollmeldungen sagen, wann und was:** letzte und erste Zeit, wie viele
  in den letzten 24 Stunden, der Text des neuesten Eintrags, seine Bedeutung,
  soweit bekannt, und ob es um diese Nextcloud oder eine andere Website auf dem
  NAS geht. Bisher las der Manager die Zeiten gar nicht.
- Neu: **„Erledigt“ räumt auf.** Eine Meldung oder alle werden ausgeblendet;
  kommt dieselbe wieder, erscheint sie wieder. Die Protokolldateien bleiben,
  wie sie sind.
- Meldungen ohne neuen Eintrag seit einer Woche, harmlose und solche anderer
  Websites sind keine Befunde mehr, sie stehen nur noch in der Liste darunter.
- Mehr Meldungen von nginx sind erklärt, und „So geht es“ nennt den Ort der
  vollständigen Zeilen, statt eine App zu verdächtigen.
- Behoben: **Bestandene Prüfungen heißen nach dem, was stimmt,** nicht mehr nach
  dem gesuchten Problem („occ und Hintergrundjobs fehlt …“), und lassen sich
  aufklappen, um nachzulesen, was geprüft wurde.
- Neu: **Die Apps sagen, wenn ihre Version und die des Pakets verschieden
  sind**, und welche von beiden zu aktualisieren ist.

## 0.6.18

- Neu: **Der Manager aktualisiert die Container von Datenbank und Redis.** Ein
  Befund auf den Seiten Datenbank und Leistung nennt ein neueres Image, mit
  Knopf: Vorschau, Passwort, das Image wird geladen und der Container damit
  neu gestartet. Startet er nicht, kommen altes Image und alte Datei zurück.
- **MariaDB geht höchstens bis zu der Reihe, die Nextcloud** für die
  installierte Version empfiehlt (11.8 für Nextcloud 33 bis 35, 12.3 für 36),
  nur auf Langzeitversionen und nie zurück. Ein Tag wie `latest`, der weiter
  ist, wird durch die empfohlene Reihe ersetzt. Ein Schritt in eine andere
  Reihe sichert vorher die Datenbank und braucht `MARIADB_AUTO_UPGRADE`; er
  lässt sich nicht rückgängig machen. Redis folgt dem verwendeten Tag.
- **„Nextcloud aktualisieren“ kann beides im selben Lauf aktualisieren**, vor
  Nextcloud.
- Das gilt für die Container des Managers und für ein eigenes Compose-Projekt;
  in der Compose-Datei ändert sich nur die Image-Zeile. Die Versionen kommen
  von Docker Hub, ohne Konto gelesen, höchstens zweimal am Tag.
- Behoben: Antwortete die Datenbank während einer Prüfung nicht (etwa direkt
  nach dem Neuaufbau ihres Containers), fehlten ihre Befunde ohne Hinweis.
  Die Prüfung sagt das jetzt.

## 0.6.17

- Neu: **Die Datenbankseite erklärt die Ergebnisse der Datenbankprüfungen von
  Nextcloud.** Eine Tabelle nennt, was Nextcloud meldet, und sagt, was es
  bedeutet: harmlos, Fehlalarm, alter Stand oder wirklich langsam.
- **„Slow query ratio“ bekommt seinen Grund und einen Knopf.** Mit
  `log_queries_not_using_indexes` zählt MariaDB jede Abfrage ohne Index als
  langsam, egal wie schnell sie war. Der Manager merkt das jetzt auch bei
  ausgeschaltetem Slow-Log, sagt es und kann es beenden („Einarbeiten“ bei
  einer Datenbank, die Sie selbst betreiben).
- Nach dem Ausschalten dieser Einstellung bleibt der alte Zählerstand bis zum
  Neustart der Datenbank stehen. Der Manager vergleicht mehrere Prüfungen und
  unterscheidet einen alten Stand von wirklich langsamen Abfragen.
- Behoben: Der empfohlene Wert „Slow-Log aus“ ließ diese Einstellung an, der
  Fehlalarm blieb also.

## 0.6.16

- Neu: **Die Android-App scannt den Kopplungscode.** Wählen Sie „QR-Code
  scannen“, halten Sie die Kamera auf den Code im Fenster des Managers in DSM,
  und das Telefon ist gekoppelt. Nichts ist abzutippen, und der Code bringt die
  Adressen für zu Hause und für unterwegs mit.
- Gelesen wird der Code auf dem Telefon selbst; kein Bild wird gespeichert oder
  gesendet, und keine Google-Bibliothek ist beteiligt. Android fragt erst dann
  nach der Kamera, wenn Sie scannen. Ohne sie geben Sie wie bisher den
  Kopplungstext oder den kurzen Code ein.
- Die Kamera geht aus, sobald der Code gelesen ist, beim Abbrechen und wenn die
  App in den Hintergrund geht.

## 0.6.15

- Behoben: **Der Knopf „Einarbeiten“ fehlte nach einem Update des Managers.**
  Die Seiten zeigten die Befunde der alten Version bis zur nächsten
  regelmäßigen Prüfung, und das kann einen Tag dauern. Der Manager prüft jetzt
  gleich nach dem eigenen Update von selbst neu.
- **Kann der Manager einen Wert nicht einarbeiten, steht der Grund direkt am
  Befund**, nicht mehr nur unter „So geht es“. Das gilt auch, wenn er unter der
  Adresse in der `config.php` keinen Container findet; bisher sagte er dazu
  nichts. Ist die Installation noch nicht übernommen, sagt die Seite auch das.
- „Einarbeiten“ geht jetzt auch bei einem Redis, das seine `redis.conf` über
  den Entrypoint, einen Shell-Befehl oder einen relativen Pfad bekommt, bei
  Valkey, bei einer `redis.conf`, die jeder schreiben darf, wie es auf DSM oft
  vorkommt, und bei einer Adresse in der Form `unix://`.
- Behoben: **Der kurze Kopplungscode aus dem Fenster in DSM ging in der App
  nicht** („Die Anfrage war nicht gültig“), weil er nicht sagt, wo das NAS ist.
  Die App fragt jetzt dazu nach der Adresse. Ein neuer Knopf in DSM kopiert den
  ganzen Kopplungstext; damit ist nichts abzutippen.
- Die App nimmt die Adresse so, wie sie im Browser steht, auch mit Pfad oder
  ohne `https://`, und sagt, was an einer unbrauchbaren nicht stimmt.
- Das Kopieren geht auch, wenn DSM unverschlüsselt geöffnet ist.

## 0.6.14

- Behoben: **Ein Android-Gerät konnte kurz nach dem Einschalten keine Meldungen
  mehr bekommen**, ohne dass es jemand merkte. Der Push-Dienst von Google
  vergisst eine neue Anmeldung manchmal, vor allem wenn die App kurz vorher
  entfernt und neu installiert wurde. Die App sieht jetzt einmal zwei Minuten
  nach dem Einschalten und bei jedem Start nach, ob die Anmeldung noch gilt,
  und meldet sich sonst selbst neu an.
- Auch die Testmeldung meldet das Gerät bei Bedarf neu an, statt nur zu sagen,
  dass es nicht mehr angemeldet ist.

## 0.6.13

- Neu: **Meldungen auf Ihrem Android-Gerät.** Ein gekoppeltes Telefon oder
  Tablet sagt Ihnen, wenn die regelmäßige Prüfung ein neues Problem findet
  oder eine regelmäßige Sicherung fehlschlägt, auch bei geschlossener App. Sie
  schalten das in der App unter „Geräte und Fernzugriff“ ein; eine
  Testmeldung zeigt sofort, ob es klappt.
- **Nichts einzurichten und kein Konto nötig:** Ihr NAS weckt das Gerät über
  den Push-Dienst von Google mit einem eigenen Schlüssel und ohne zu sagen,
  warum. Die App fragt dann über die gekoppelte Verbindung direkt bei Ihrem
  NAS nach. Google sieht, dass und wann es etwas Neues gibt, nie, was es ist.
  Die App fragt nicht regelmäßig nach und verbraucht deshalb weder Akku noch
  Datenvolumen.
- Ist das NAS von unterwegs nicht erreichbar, sagt das Gerät, dass es etwas
  Neues gibt, und holt es später nach.
- Die Geräteliste zeigt, welche Geräte Meldungen bekommen. Das Widerrufen
  eines Geräts beendet auch sie.
- Geräte ohne Google-Dienste lassen sich nicht wecken. Die Meldungen auf dem
  DSM-Desktop bleiben, wie sie sind.
- Behoben: **Die Android-App bekam nie eine Verbindung zum NAS**, in keiner
  bisherigen Version. Sie blieb bei der Prüfung des Zertifikats stehen.
- Behoben: Die Android-App nannte sich Version 1.0.

## 0.6.12

- Neu: **„Einarbeiten“ für ein Redis oder eine Datenbank, die Sie selbst
  betreiben.** Wo der Manager bisher nur Zeilen zum Kopieren zeigte, kann er
  genau diese Werte jetzt in die Einstellungen Ihres Containers eintragen: in
  den Startbefehl in Ihrer Compose-Datei oder in die Einstellungsdatei, die
  der Container liest. Sie sehen die Änderung vorher, sie braucht Ihr
  Passwort, lässt sich rückgängig machen, und alles andere in der Datei bleibt,
  wie es ist. Danach startet der Dienst neu; kommt er mit den neuen Werten
  nicht hoch, geht die Datei zurück und er läuft wie vorher.
- Kann der Manager das nicht sicher tun, nennt er den Grund, zum Beispiel weil
  die Compose-Datei Änderungen enthält, die der Container noch nicht hat, oder
  weil ein neueres Image mit gestartet würde. Die Zeilen zum Kopieren gibt es
  weiterhin.
- Auf der Einstellungsseite lassen sich Werte für Ihre eigene Datenbank
  genauso umsetzen. „Soll-Zustand umsetzen“ auf der Expertenseite lässt Ihre
  eigenen Dienste in Ruhe.
- Neu: **Der Kopplungscode enthält die Adresse aus dem Internet.** Apps
  versuchen zuerst das lokale Netz und nehmen diese Adresse, wenn das NAS dort
  nicht zu finden ist, beim Koppeln und bei jeder späteren Verbindung. Die
  Adresse stammt aus DSM (externer Zugriff oder DDNS) und lässt sich auf der
  Geräteseite ändern. Schon gekoppelte Apps erfahren sie beim nächsten Start
  im lokalen Netz.
- Apps erfahren auch, wenn das Zertifikat von DSM erneuert wurde, und müssen
  deshalb nicht neu gekoppelt werden.
- Behoben: Ein Update des Pakets konnte den Root-Helfer mitten in einer
  Änderung beenden. Er arbeitet sie jetzt erst fertig.

## 0.6.11

- Neu: **Die Anmeldung mit einem DSM-Konto koppelt die App jetzt.** Sie bleibt
  ohne Ihr Passwort verbunden und erscheint unter „Geräte“, markiert als
  dieses Gerät. Das lässt sich bei der Anmeldung abschalten und später auf der
  Geräteseite nachholen. „Verbindung trennen“ entfernt die Kopplung auch auf
  dem NAS. Der Schlüssel bleibt wie beim Kopplungscode im Passwortspeicher des
  Rechners oder Telefons.
- Behoben: **Die Apps waren englisch, obwohl DSM und System deutsch sind.**
  Einer App, die keine Sprache nennt, meldete das NAS „Englisch“. Die Apps
  richten sich jetzt nach der Sprache des Rechners oder Telefons, danach nach
  der von DSM.
- Neu: **Die Expertenseite hat rund 85 Felder statt 9**, in Gruppen und mit
  Suche: PHP, Prozesse, Zwischenspeicher, Datenbank, Redis, allgemeine
  Einstellungen von Nextcloud, Sitzungen, Teilen und Aufbewahrung,
  Vorschaubilder, Protokolle, Webserver und Hintergrundjobs. Werte, die
  Nextcloud selbst festlegt, zeigen, was gerade gilt; der Manager lässt sie in
  Ruhe, bis Sie einen auswählen.
- Behoben: Ein auf der Expertenseite geänderter Wert blieb wirkungslos, wenn
  die übernommene Installation ihn vorher nicht gesetzt hatte. Teile, die der
  Manager belässt, wie er sie gefunden hat, sind dort jetzt gekennzeichnet und
  lassen sich ihm dort übergeben.
- Behoben: **Ein Klick auf „Protokolle“ bewirkte nichts**, wenn zwei Meldungen
  in den Protokollen gekürzt gleich aussahen. Listen an anderen Stellen hatten
  dieselbe Schwäche. Lässt sich eine Seite doch einmal nicht anzeigen, steht
  das jetzt da.
- Behoben: Das Koppeln mit einem Code wurde in der Desktop-App unter Linux nie
  fertig.

## 0.6.10

- Behoben: **Die Desktop-App unter Linux erkannte einen dunklen Desktop
  nicht.** Ihre Webansicht erkennt nur Themen, deren Name auf „-dark“ endet;
  „Mint-Y-Dark-Aqua“ von Linux Mint galt zum Beispiel als hell. Die App fragt
  jetzt den Desktop selbst nach seiner Einstellung für Hell oder Dunkel und
  richtet sich nach dem Thema, wenn der Desktop keine solche Einstellung hat.
- Neu: Bei „Automatisch“ **folgt die App, wenn das System zwischen Hell und
  Dunkel wechselt**, während sie offen ist; das Fenster in DSM ebenso.
- Behoben: Die Seite zum Verbinden mit einem NAS war auf jedem System immer
  hell. Sie benutzt jetzt dieselbe Einstellung wie der Rest.

## 0.6.9

- Neu: **Nach einem Update von DSM, des PHP-Pakets oder von Nextcloud ist die
  nächste regelmäßige Prüfung gründlich**, für jede Installation einzeln. Auch
  kleine Updates zählen, ebenso ein Update von Nextcloud außerhalb des
  Managers. Haben sich DSM oder PHP geändert, kommt die Prüfung bald nach dem
  Neustart (ab zehn Minuten, sobald Datenbank und Redis antworten) statt erst
  nach Stunden. Ein Neustart ohne Änderung löst nichts aus.
- Neu: **Eine Meldung auf dem DSM-Desktop, wenn die regelmäßige Prüfung ein
  neues Problem findet**, einmal pro Problem, mehrere zusammen in einer. Sie
  nennt nur die Installation und die Anzahl. Was Sie selbst so festgelegt oder
  bewusst belassen haben, wird nicht gemeldet, ebenso nicht, was schon vor
  dieser Version da war.
- Die Prüfung liest nur: Von selbst wird nichts geändert oder behoben, und sie
  braucht keine zusätzlichen Rechte in DSM. Bei „Nie“ läuft nichts.
- Behoben: Eine Prüfung, die direkt nach einem DSM-Update scheiterte, wurde
  nicht nachgeholt.
- Behoben: Ein einziger unterbrochener Auftrag verhinderte die regelmäßige
  Prüfung dauerhaft.

## 0.6.8

- Behoben: **Eine Änderung nur von `open_basedir` entfernte alle PHP-Werte
  des Profils in Web Station** (Speicherlimit, Upload-Größe, Redis-Sitzungen
  und so weiter). Betroffen waren die Versionen 0.4.5 bis 0.6.7, wenn nur die
  Verbesserung „Ordner, die PHP öffnen darf (open_basedir)“ angewendet wurde.
  „Rückgängig“ brachte die Werte immer zurück. Der Manager ersetzt ein
  vorhandenes Profil jetzt nie mehr, er ändert es nur.
- Neu: **Eine Prüfung findet ein PHP-Profil, das seine Werte verloren hat**,
  und „Beheben“ schreibt die Werte, die Ihr Soll noch kennt.
- Neu: **Eine Prüfung findet ein PHP-Profil ohne `redis`**, obwohl Nextcloud
  Redis benutzt: Jede Seite endet dann mit „Internal Server Error“. Das
  passiert, wenn das Profil in Web Station gespeichert wird, während `redis`
  in dessen Liste fehlt. „Beheben“ schaltet `redis` im Profil ein und trägt
  es in die Liste ein; alle anderen Werte bleiben.

## 0.6.7

- Neu: **Die Erweiterung `redis` in Web Station wieder anbieten.** Nach einem
  Update des PHP-Pakets führt Web Station `redis` nicht mehr auf, und wer das
  PHP-Profil dort speichert, verliert es. Der Befund hat jetzt einen Knopf:
  Er trägt den einen Eintrag in die Liste des Pakets ein, mit Vorschau,
  Sicherung und Rückgängig. Web Station zeigt `redis` sofort an, behält es
  beim Speichern, und nichts startet neu. Das nächste PHP-Update kann es
  wieder entfernen; eine Prüfung sagt es Ihnen.

## 0.6.6

- Neu: **Niemand bleibt mit einem Befund allein.** Jeder hat einen Knopf, der
  wirklich etwas ändert, oder eine Anleitung „So geht es“ mit den Schritten
  und Zeilen zum Kopieren: für ein selbst betriebenes Redis oder eine eigene
  Datenbank, für Meldungen von Nextcloud, für Protokolle und Updates. Auch
  Verbesserungen für Ihre eigene Datenbank haben sie.
- Neu: Ein Standard-Kontingent, das Nextcloud falsch liest (etwa `200,3 MB`),
  lässt sich korrigieren; Sie tragen ein, was gemeint war.
- Behoben: **Ein falscher Wert, der schon vor der Übernahme da war, sperrte
  jede andere Änderung**, darunter ein solches Kontingent. Abgelehnt werden
  jetzt nur noch Fehler, die Sie neu eintragen.
- Behoben: Manche Knöpfe führten zu einer leeren Vorschau, zum Beispiel für
  HTTPS, den lokalen Cache oder eine fehlende DSM-Aufgabe bei einer
  übernommenen Installation. Sie funktionieren jetzt.
- Neu: **Die Vorschau für PHP der Kommandozeile nennt, was sie überschreibt.**
  Setzt eine eigene Datei in `cli/conf.d` (etwa `user_settings.ini`) einen
  Wert schon, zeigt die Vorschau den bisherigen und den neuen Wert und die
  Datei, aus der der bisherige stammt, zum Beispiel `memory_limit: 20G (aus
  user_settings.ini) → 2G`. Vorher verglich sie nur mit der eigenen Datei des
  Managers und verschwieg das.
- Was Ihre Dateien schon setzen, wird nicht noch einmal geschrieben:
  Erweiterungen, eine Zeitzone mit gleichen Regeln und mehr APCu-Speicher als
  nötig. Ihre Dateien werden nur gelesen, nie geändert. Setzt eine Datei, die
  PHP später liest, einen Wert anders, sagt die Vorschau das.
- Wer einen einzelnen Wert ändert, etwa den Speicher für occ, bekommt genau
  diesen geschrieben; der Rest der Kommandozeile bleibt wie vorgefunden.
- Neue Prüfung: **occ und Hintergrundjobs dürfen mehr Speicher nehmen, als das
  NAS hat** (`memory_limit` der Kommandozeile), mit der Datei, in der das
  steht.
- Verschwindet eine eigene Datei, findet eine Prüfung, was fehlt, und der
  Manager kann es setzen. Umzugspakete nehmen mit, was Ihre Dateien ergänzen.
- Behoben: War die ini-Datei weg, die APCu oder Redis für occ lud, scheiterte
  die Prüfung selbst und sagte nichts Brauchbares. Jetzt findet sie die
  fehlenden Erweiterungen, und der Manager kann sie setzen.
- Ein solches Speicherlimit über dem Arbeitsspeicher bleibt nach der
  Übernahme eine Warnung, bis Sie sich entscheiden, es zu behalten. Hinweise
  einer Vorschau erscheinen jetzt auch, wenn es nichts zu ändern gibt.

## 0.6.5

- Behoben: **Verbesserungen empfehlen nicht mehr, was schon da ist.**
  Kernelwerte, DSM-Aufgabe, PHP für occ und der Webserver wurden nur mit dem
  eigenen Block des Managers verglichen, eigene Zeilen zählten nicht. Jetzt
  sieht der Manager nach, was wirklich gilt, egal wer es eingetragen hat.
  Eine Karte erscheint nur, wenn etwas fehlt, und nennt jeden Wert: jetzt
  und empfohlen.
- Eine Änderung der Kernelwerte schreibt nur, was fehlt. Eigene Zeilen in
  `/etc/sysctl.conf` bleiben und werden nicht wiederholt.
- „Weitere PHP-Werte“ und „Weitere Nextcloud-Werte“ nennen ebenfalls jeden
  Wert und lassen weg, was ohnehin Nextclouds Standard ist. Die Vorschau
  enthält genau das, was die Karte nennt; vorher fehlten dort einige
  Nextcloud-Werte stillschweigend.
- Behoben: Wie lange Aktivitäten aufbewahrt werden, stand an einer Stelle,
  die Nextcloud nie liest. Es wird jetzt als Systemwert gesetzt.
- Die Karte „Einstellungen von Datenbank und Redis“ entfällt. Ein einzelner
  Wert der Datenbank, von Redis, der Hintergrundjobs oder der Speicher für
  occ lässt sich jetzt direkt ändern, auch in Bausteinen, die der Manager wie
  vorgefunden gelassen hatte.

## 0.6.4

- Behoben: **Eine laufende Installation ließ sich überschreiben.** War der
  Endstand in Betrieb, hätte ein weiterer Import für denselben Ordner, etwa
  einer alten Probe, Programm und Datenbank ersetzt. Das lehnen der Manager
  und sein root-Helfer jetzt beide ab.
- Behoben: Eine Probe war einen Moment lang erreichbar, bevor der
  Wartungsmodus anging. Jetzt ist sie von Anfang an im Wartungsmodus.
- Neu: **Ein mittendrin stehen gebliebener Import lässt sich verwerfen**
  (Seite „Umzug auf ein neues NAS“). Er sperrt auch keinen neuen Versuch
  mehr, wenn eine Suche seinen halben Programmordner gefunden hat.
- Neu: Nach einem Import zeigt der Manager, was in der Datenbank von
  Nextcloud noch **Ordner des alten NAS** nennt: externe Speicher vom Typ
  „Lokal“, deren Ordner es hier nicht gibt, und Einstellungen von Apps. Er
  zeigt sie nur und ändert nichts.
- Laufen Ihre eigenen Datenbank-Container nicht, sagt der Import das jetzt,
  statt nur einen internen Code zu nennen.
- Die Übersicht zeigt **Verbesserungen** ganz unten. Zustand, Hinweise und
  die Bereiche bleiben so über der langen Liste im Blick.

## 0.6.3

- Neu: **Eine Meldung auf der DSM-Oberfläche für jeden Administrator**, wenn
  ein Umzugspaket erstellt wurde, wenn eine regelmäßige
  Konfigurationssicherung erstellt wurde und wenn eine fehlgeschlagen ist.
  Per E-Mail lässt DSM solche Meldungen nur von Paketen senden, die Synology
  signiert hat; sie erscheinen deshalb nur in DSM.
- Die Meldung über ein Paket sendet der root-Helfer selbst; der übrige Teil
  des Managers kann sie nicht weglassen.
- Eine fehlschlagende Sicherung wird einmal gemeldet, nicht bei jedem neuen
  Versuch.

## 0.6.2

- Neu: **Probe verwerfen** (Seite „Umzug auf ein neues NAS“ der Probe).
  Entfernt, was der Probe-Import angelegt hat: den Dienst in Web Station mit
  seiner Adresse, das PHP-Profil, den Programmordner, die Container des
  Managers aus diesem Import und den Inhalt der Datenbank. Der Datenordner
  wird nie angefasst. Eine Installation, die in Betrieb oder nicht im
  Wartungsmodus ist, wird abgelehnt.
- Behoben: Bei Datenbank und Redis in einem eigenen Compose-Projekt verlangte
  ein zweiter Import (der Endstand nach einer Probe) ein root-Passwort, das
  der Manager nicht hat, und brach ab. Jetzt leert das Konto der Installation
  seine Datenbank selbst.
- Behoben: Ein Importschritt wurde nach zehn Minuten aufgegeben, zu kurz für
  eine große Datenbank. Er hat jetzt so lange Zeit wie das Erstellen des
  Pakets.

## 0.6.1

- Neu: **Regelmäßige Konfigurationssicherung** (Seite „Umzug auf ein neues
  NAS“). Alle paar Tage erstellt der Manager zu einer gewählten Stunde ein
  Umzugspaket der Installation: alles außer dem Datenordner. Überzählige
  Sicherungen werden entfernt, nur die dieses Plans und erst, wenn eine neue
  da ist.
- Die Sicherungen werden für einen öffentlichen Schlüssel verschlüsselt. Der
  Manager erzeugt das Schlüsselpaar, zeigt den geheimen Schlüssel einmal und
  behält nur den öffentlichen. So kann er Sicherungen erstellen, aber nicht
  öffnen. Es sind quantensichere age-Schlüssel.
- Prüfen und Importieren eines Pakets nehmen statt der Passphrase auch den
  geheimen Schlüssel.
- Eine fehlgeschlagene Sicherung wird auf der Seite angezeigt und nach sechs
  Stunden erneut versucht; ein NAS, das ausgeschaltet war, holt sie nach.

## 0.6.0

- Neu: **Auch Container-Installationen ziehen um**, wenn der Manager sie
  eingerichtet hat. Das Paket enthält das Compose-Projekt, den
  Programmordner, die Datenbank und die Adresse des Reverse Proxys. Auf dem
  neuen NAS startet der Import zuerst die Datenbank und Nextcloud zuletzt,
  sodass das Image nie eine neue Nextcloud installiert oder gegen eine leere
  Datenbank aktualisiert.
- Der Import vergleicht die Nextcloud im Image mit der Installation, bevor
  er das Programm einrichtet: Ein älteres Image wird abgelehnt, ein neueres
  aktualisiert Nextcloud beim ersten Start.
- Compose-Projekte, die nicht der Manager geschrieben hat, werden nicht
  verpackt: Ihre Datei liefe auf dem neuen NAS als root.
- Behoben: Bekam der Projektordner auf dem neuen NAS einen anderen Namen,
  behielt das Compose-Projekt seinen alten. Die nächste Änderung des
  Managers hätte ein zweites Projekt auf demselben Datenbank-Ordner
  gestartet. Projekt und Container folgen jetzt dem Namen des Ordners.

## 0.5.8

- Neu: **Auch Installationen, deren Datenbank im Paket MariaDB 10 von
  Synology läuft, ziehen um.** Der Import legt dort Datenbank und Benutzer
  an. Dafür fragt er einmal nach dem Passwort von root in MariaDB, das nicht
  gespeichert wird; lassen Sie es leer, wenn Sie beide selbst angelegt
  haben. Konten und Datenbanken anderer Programme werden nie geändert.
- Die Einstellungen des Managers für MariaDB 10 werden übernommen, wenn es
  noch keine gibt; starten Sie MariaDB 10 danach im Paket-Zentrum neu.
- Lehnt MariaDB 10 auf dem neuen NAS das Datenbank-Passwort der Installation
  ab (das Paket verlangt Sonderzeichen), sagt der Import das.

## 0.5.7

- Neu: **Auch Installationen mit nginx ziehen um** (Seite „Umzug auf ein
  neues NAS“). Der Import legt einen nginx-Dienst an und schreibt die Regeln
  des Managers für Nextcloud, bevor die Adresse online geht. Eigene Regeln
  sind nicht im Paket; die Prüfung sagt das, und Sie ergänzen sie danach
  wieder.
- Neu: **Redis aus dem Paket von SynoCommunity.** Die Prüfung sagt, ob das
  Paket auf dem neuen NAS installiert ist; der Import übernimmt Socket,
  Passwort und Speichergrenze und startet das Paket neu. Einstellungen, die
  der Manager dort schon für eine andere Installation pflegt, bleiben, wie
  sie sind.
- Den Apache-Block des Managers übernehmen nur noch Installationen, die
  Apache nutzen.
- Behoben: Nach einem Probe-Import meldete die Prüfung eines neueren Pakets
  den Ordner der Probe selbst als belegt, und die Seite bot dann keinen
  Import an. Nach einer Probe ließ sich der Endstand so nicht über die Seite
  einrichten.

## 0.5.6

- Neu: **andere Ordner auf dem neuen NAS** (Seite „Umzug auf ein neues
  NAS“, „Andere Ordner auf diesem NAS“ nach dem Prüfen eines Pakets). Liegt
  Programm-, Daten- oder Projektordner auf dem neuen NAS an anderer Stelle,
  tragen Sie sie ein und prüfen erneut: Der Import verschiebt die Ordner im
  Soll, in config.php, in den Dateien des Managers, im PHP-Profil und in den
  Blöcken und benennt den Speicher des Datenordners in der Datenbank von
  Nextcloud um, sodass Dateien, Freigaben und Versionen bleiben, wo sie
  waren.
- Ein PHP-Profil, dessen Name auf dem neuen NAS vergeben ist, entsteht unter
  dem Namen mit angehängtem `-moved`; das Soll folgt ihm.
- Behoben: Der Import erzeugte das PHP-Profil des Dienstes noch einmal aus
  dem Soll und ersetzte so das gerade übernommene Profil; der Dienst
  bekommt jetzt genau das importierte Profil.
- Behoben: Ein Import, der nach dem Dienst und vor dem Portal stoppte, ließ
  das Portal beim nächsten Lauf weg.

## 0.5.5

- Neu: Umzug einer Installation, deren **Datenbank und Redis in einem
  eigenen Compose-Projekt** laufen (nicht in einem des Managers), wie bei
  vielen von Hand eingerichteten Systemen. Die Prüfung nennt dieses
  Projekt; bringen Sie es ohne seinen Datenbank-Ordner auf das neue NAS und
  starten Sie es mit leerer Datenbank. Der Import füllt dann die Datenbank
  über den Socket, den config.php nennt, und startet selbst keine
  Compose-Datei, sodass nichts aus einem Paket als root läuft.

## 0.5.4

- Neu: **Endstand und Umschalten**. Auf dem alten NAS schaltet „Endstand
  für den Umstieg“ den Wartungsmodus an und die Aufgaben für
  Hintergrundjobs der Installation aus, bevor das Paket entsteht (beides
  kommt bei einem Fehler zurück). Die Installation gilt dann als umgezogen:
  Der Manager ändert nichts mehr an ihr und zeigt, wann sie umgezogen ist.
- Auf dem neuen NAS wird der Endstand wie eine Probe eingerichtet, aber der
  Datenordner muss genau zum Paket passen (Zählwerte je Ordner und
  Stichproben-Prüfsummen); dann geht er mit seiner Aufgabe für
  Hintergrundjobs online. Leiten Sie danach die Adresse auf das neue NAS.
- Der Rückweg: „Hierher zurückholen“ auf dem alten NAS schaltet den
  Wartungsmodus aus und die Hintergrundjobs wieder an, mit dem Hinweis,
  dass die Änderungen des neuen NAS dort fehlen.
- Den Endstand auf dem alten NAS kann man auch über die Kopplung vom neuen
  NAS aus erstellen.

## 0.5.3

- Neu: **Probe-Import auf dem neuen NAS** (Seite „Umzug auf ein neues NAS“,
  nach dem Prüfen eines Pakets). Der Manager richtet die Installation aus
  dem Paket mit denselben Ordnern, derselben Adresse und denselben
  Geheimnissen ein: Geheimnisse, Projektdateien sowie Datenbank- und
  Redis-Container des Managers, das PHP-Profil, wie Web Station es hatte,
  die PHP-Einstellungen der Kommandozeile und die Blöcke des Managers, den
  Programmordner mit allen Apps und Links, config.php, die Datenbank, Dienst
  und Portal von Web Station, gehärtete Rechte. Sie wird mit dem Soll des
  Pakets übernommen.
- Eine Probe bleibt im Wartungsmodus und bekommt keine Aufgabe für
  Hintergrundjobs, damit das alte NAS weiter bedient. Der Datenordner muss
  schon auf dem neuen NAS liegen; Abweichungen zum Paket werden gemeldet.
- Nichts, was auf dem neuen NAS schon existiert, wird überschrieben. Ein
  Import darf für ein neueres Paket über einen früheren laufen: Ersetzt
  werden nur Webroot, PHP-Profil und Datenbank, die ein Import angelegt hat.

## 0.5.2

- Neu: **Umzugspaket vom alten NAS holen** (Seite „Umzug auf ein neues
  NAS“, „Vom alten NAS holen“). Das neue NAS koppelt sich mit einem
  Kopplungscode aus dem Fenster des alten NAS (Geräte und Fernzugriff, „Für
  ein anderes NAS (Umzug)“) wie eine App: Das Zertifikat des alten NAS wird
  gepinnt, und das neue NAS bekommt einen eigenen Schlüssel.
- Über die Kopplung listet das neue NAS die Installationen und Pakete des
  alten, lässt dort ein neues Paket erstellen (das alte NAS fragt nach
  seinem eigenen Passwort, das durchgereicht und nicht gespeichert wird)
  und kopiert ein Paket stückweise in einen eigenen Ordner; eine
  angehaltene Kopie geht dort weiter, wo sie stand. Geholte Pakete werden
  aufgelistet und lassen sich gleich prüfen.
- Die Kopplung für einen Umzug gilt höchstens sieben Tage und endet auf
  beiden Seiten, wenn das alte NAS auf dem neuen vergessen wird; ein Gerät
  darf seine eigene Kopplung immer widerrufen.

- Behoben: Ein angehaltener Auftrag, der ein Umzugspaket kopiert oder
  erstellt, ließ sich ohne Passwortbestätigung fortsetzen; jetzt braucht er
  sie wie jede andere Änderung.

## 0.5.1

- Neu: **Umzugspaket auf dem neuen NAS prüfen** (Seite „Umzug auf ein neues
  NAS“). Ist der Paketordner auf das neue NAS kopiert, öffnet der Manager
  mit der Passphrase jeden Teil, vergleicht Größe und Prüfsumme mit dem
  Manifest, liest das Programm-Archiv nach den Regeln, die der Import
  anwenden wird, und zeigt, was das Paket enthält (Versionen, Adresse,
  Ordner, Webserver, Apps, Größen, die Namen der Geheimnisse, nie ihre
  Werte).
- Die Prüfung vergleicht das Paket mit dem neuen NAS: PHP-Version, Web
  Station, Apache, Container Manager, Volumes und Platz, schon belegter
  Ordner oder belegte Adresse, Architektur und was Sie selbst mitnehmen
  (Datenordner und Zertifikat). Noch wird nichts eingerichtet oder
  geändert.
- Eine falsche Passphrase, ein fehlender oder beschädigter Teil und ein
  verändertes Manifest bekommen je eine eigene Meldung.
- Die API liefert die Dateien eines Pakets in Stücken von bis zu 4 MiB,
  die Grundlage, um ein Paket in der nächsten Version direkt vom alten NAS
  zu holen.

## 0.5.0

- Neu: **Umzugspaket** für den Umzug auf ein neues NAS (Seite „Umzug auf ein
  neues NAS“). Es enthält alles, was eine Installation in Web Station
  braucht, um auf einem anderen Synology-NAS genau wie vorher zu laufen,
  außer dem Datenordner: config.php mit allen Geheimnissen, das
  gespeicherte Soll, Dienst, Portal und PHP-Profil von Web Station, so wie
  Web Station sie hat, Container, Einstellungen und Aufgabe für
  Hintergrundjobs des Managers, den Programmordner mit allen Apps, einen
  konsistenten Datenbankabzug sowie Zählwerte und Prüfsummen des
  Datenordners.
- Jeder Teil mit Geheimnissen wird beim Schreiben mit age (scrypt)
  verschlüsselt; der Abzug liegt nie unverschlüsselt auf einer Platte. Die
  Passphrase erzeugt der Manager (240 Bit), oder der Nutzer wählt eine
  eigene (mindestens 20 Zeichen); sie wird nirgends gespeichert. Die
  Installation läuft weiter, an ihr ändert sich nichts.
- Pakete werden mit Größe, Version und Vollständigkeit aufgelistet und
  lassen sich löschen. Erstellen und Löschen brauchen die
  Passwortbestätigung.
- Das Einrichten aus dem Paket auf dem neuen NAS folgt in den nächsten
  Versionen; bis dahin ist ein Paket eine verschlüsselte Sicherung der
  kompletten Konfiguration, und jeder Teil lässt sich mit `age -d` öffnen.

## 0.4.5

- Behoben: Eine einzelne Verbesserung („Beheben“ bei einer Prüfung,
  „Anzeigen und anwenden“) plante den ganzen Bereich gegen das gespeicherte
  Soll. Ein Soll aus der Zeit vor 0.4.0 enthielt noch Vorlagenwerte, die die
  Installation nie hatte (etwa APCu 128M oder `max_input_time` 3600), und
  diese gingen unbemerkt mit. Eine einzelne Verbesserung ändert jetzt nur
  ihre eigenen Werte; der Rest bleibt, wie er auf dem NAS ist, und auch der
  Helfer lässt ihn so.
- Behoben: Ein PHP-Wert, den das Web-Station-Profil nicht setzt (etwa die
  Zeitzone, die das PHP-Paket mitbringt), wurde seit 0.4.3 ins Profil
  geschrieben. Er bleibt jetzt ungesetzt, wenn PHPs Vorgabe schon dem Soll
  entspricht; die nächste Prüfung korrigiert ältere Sollwerte von selbst,
  ohne Änderung am NAS. Eine leere Profilbeschreibung bleibt leer.
- Behoben: Seit 0.4.3 schickte eine PHP-Änderung auch die eigenen
  Profilwerte des Nutzers an den Helfer; einer, den die Positivliste des
  Helfers nicht kennt (etwa `auto_prepend_file`), ließ jede PHP-Änderung
  ablehnen. Jetzt gehen nur die eigenen Werte des Managers an den Helfer;
  alles andere übernimmt er aus Web Station.
- Die Einstellungsseite zeigt, wie viele Werte nicht angewendet sind, und
  kann das Soll auf den aktuellen Stand setzen, für einen Wert oder für
  alle; APCu-Speicher und `max_input_time` haben eigene Felder (-1 =
  unbegrenzt).

## 0.4.4

- Die `open_basedir`-Empfehlung ist kürzer: Ein Ordner unterhalb eines
  anderen in der Liste fällt weg (PHP erlaubt alles unterhalb eines
  Eintrags), und nur echte Netzwerkschnittstellen werden aufgenommen (eine
  Netzwerkkarte oder eine virtuelle, die aktiv ist); die internen
  Open-vSwitch-Einträge `ovs-system` und `syno_ovs_bonds` kommen nicht mehr
  hinzu.
- Ein `open_basedir`, das alle nötigen Ordner der Installation erlaubt und
  nichts zusammenklebt, gilt als „nur bei Bedarf“, nicht mehr als „ändern
  empfohlen“.
- Verbesserungen zeigen aktuellen und empfohlenen Wert auf eigenen Zeilen;
  bei einer Liste wie `open_basedir` nur, was dazukommt und was wegfällt.
  Auch `open_basedir` lässt sich vor der Vorschau anpassen.

## 0.4.3

- Behoben: Eine Änderung der PHP-Einstellungen ersetzte das ganze
  Web-Station-Profil. PHP-Werte, die der Manager nicht setzt (etwa
  `max_file_uploads`), zusätzliche Erweiterungen und die Beschreibung des
  Profils gingen verloren, und seine Schalter wurden auf feste Werte
  gesetzt, ohne dass die Vorschau es zeigte. Der Manager ändert jetzt nur
  seine eigenen Werte; der Helfer legt sie auf das Profil, wie Web Station
  es in diesem Moment hat. Die Vorschau zeigt auch Beschreibung und
  Schalter.
- Behoben: Eine Redis-Sitzungszeile in anderer Schreibweise galt auf einem
  echten NAS weiter als abweichend, weil das beobachtete Passwort maskiert
  ist; ein maskiertes Passwort steht jetzt für das, das der Manager nennt.
- Ein PHP-Profil, das auch andere Websites nutzen, wird in der Vorschau
  genannt, mit dem Angebot, der Installation zuerst ein eigenes Profil zu
  geben: eine Kopie nur für sie, kein Wert ändert sich, eine
  nginx-Konfiguration des Managers zieht zum neuen Pool mit.
- Eine Verbesserung lässt sich vor der Vorschau anpassen: Der empfohlene
  Wert ist eingetragen und kann geändert werden, wenn er nicht zur Umgebung
  passt; es gelten dieselben Prüfungen wie auf der Einstellungsseite.

## 0.4.2

- Updates werden nicht mehr nach einer Stunde abgebrochen: Nextclouds
  Updater, `occ upgrade` und andere lange `occ`-Befehle sowie die
  Datenbanksicherung vor einem Update dürfen bis zu 24 Stunden laufen, nur
  als Sicherheitsnetz. Vorher gab der Manager nach einer Stunde auf,
  während die Sicherung weiterlief, und ein Upgrade einer großen
  Installation konnte mittendrin abbrechen.
- Speicher wird gegen das NAS geprüft: Ein `memory_limit` über dem
  Arbeitsspeicher des NAS (oder unbegrenzt) ist eine Warnung und eine
  empfohlene Verbesserung, weil eine einzelne fehlerhafte Anfrage das ganze
  NAS lahmlegen könnte; Uploads betrifft das nicht. OPcache, APCu, die
  PHP-Worker, der Datenbankpuffer und Redis zusammen werden mit dem
  Arbeitsspeicher verglichen (Hinweis ab 75 %, Warnung ab 90 %). Größere
  Werte, die passen, bleiben „kein Handlungsbedarf“.

## 0.4.1

- Behoben: Die Empfehlung nannte den Datenbank-Socket in der
  Ordnerstruktur des Managers (`…/sockets/mysqld/mysqld.sock`) statt des
  Sockets aus `dbhost`, für den Datenbank-Socket in PHP und für
  `open_basedir`. Früher gespeicherte Sollwerte lernen den Socket bei der
  nächsten Prüfung.
- Behoben: Ein Redis-`session.save_path` in anderer Reihenfolge oder mit
  `weight=1` galt als abweichend und wäre bei der nächsten Änderung der
  PHP-Einstellungen umgeschrieben worden. Er wird jetzt nach seiner
  Bedeutung verglichen und bleibt so, wie er geschrieben ist; der Helfer
  lässt `weight` zu.

## 0.4.0

- Übernehmen ändert nichts: Werte, die die Einstellungsseite nicht zeigt
  (OPcache, Sitzungssperren, der Datenbank-Socket), `open_basedir`, nicht
  gesetzte Nextcloud-Werte (etwa wie lange Aktivitäten aufbewahrt werden)
  und die Bausteine, die der Manager nicht eingerichtet hat (PHP der
  Kommandozeile, Webserver-Block, Kernelwerte, Ihre DSM-Aufgabe,
  Einstellungen von Datenbank und Redis), bleiben wie vorgefunden. Ein Test
  plant nach dem Übernehmen jeden Bereich und erwartet keine Änderung; auf
  dem Testsystem gilt das für jede Installation.
- Verbesserungen statt „alles beheben“: Die Übersicht zeigt, wo die
  Installation von der Empfehlung abweicht, nach Bedeutung geordnet. Jede
  wird einzeln mit einer Vorschau genau dieser Änderung angewendet oder so
  gelassen; eine so gelassene wird erst wieder angeboten, wenn sich die
  Empfehlung ändert. Ein Befund zu einer Einstellung wird genauso behoben.
  „Mit empfohlenen Werten übernehmen“ und „Alles Empfohlene beheben“ gibt
  es nicht mehr.
- Ein Assistent, wenn keine Installation gefunden wird: erneut suchen, den
  Ordner der Installation angeben oder Nextcloud neu einrichten.
- Vor 0.4.0 übernommene Installationen werden bei der nächsten Prüfung
  geschützt: Was der Manager anders schreiben würde, bleibt wie vorgefunden.
- Behoben: Datenbank-Socket für PHP und `open_basedir` nutzten die
  Ordnerstruktur des Managers statt des Sockets aus `dbhost`; die Datei für
  die Kommandozeile lud Erweiterungen doppelt; HSTS wurde an einem Portal,
  das es schon hat, erneut gesetzt; ein kritischer Befund wurde zum
  Hinweis, wenn das Soll des Nutzers ihn verursachte; ein Redis-Container in
  einem anderen Projekt als die Datenbank galt als Teil des
  Datenbankprojekts.

## 0.3.0

- Gefundene Installationen: „Abweichungen durchgehen“ zeigt jede Einstellung,
  die von der Empfehlung abweicht, geordnet nach „Ändern empfohlen“
  (Stabilität, Datensicherheit), „Kann sinnvoll sein“ (Geschwindigkeit,
  Platz) und „Nur bei Bedarf“. Voreingestellt ist „So lassen“; nur
  empfohlene Änderungen sind vorausgewählt, und ein Wert, der größer als
  empfohlen ist, gilt nicht als Grund zur Änderung. „So übernehmen, wie sie
  ist“ bleibt. Derselbe Durchgang steht auf der Einstellungsseite.
- Einstellungsseite: ein Datenbankbereich für MariaDB (Puffer, Verbindungen,
  größtes Paket, temporäre Tabellen, Transaktionsisolation, Binärlog und
  seine Tage, Protokoll langsamer Abfragen) mit Ist, Soll und Empfehlung.
  Der Manager wendet ihn auf seinen eigenen Container und Synologys Paket
  MariaDB 10 an. Eine eigene Datenbank ändert er nie: Ihr Soll wird
  verglichen, und die Seite liefert die Zeilen für Ihre eigene
  Konfiguration.
- Redis: „noeviction“ statt „volatile-lru“ als Standard, weil Nextcloud
  Dateisperren und Sitzungen eine Ablaufzeit gibt und eine verdrängende
  Richtlinie eine Sperre verwerfen kann. Redis bekommt standardmäßig mehr
  Speicher (128 MB bis 2 GB je nach Arbeitsspeicher und Vorlage), die
  Übersicht warnt ab 80 % und meldet ab 95 % ein Problem, und eine
  verdrängende Richtlinie wird gemeldet, solange Sperren oder Sitzungen in
  Redis liegen. Früher gespeicherte Sollwerte behalten ihre Richtlinie und
  zeigen „Empfehlung geändert“.

## 0.2.2

- Behoben: Der Diagnosebericht brach mit „truncated-name“ ab, wenn die
  Beschreibung einer Reverse-Proxy-Regel oder eines Zertifikats einen
  verkürzten Namen enthielt (etwa eine Domain ohne Endung oder einen
  abgekürzten Markennamen). Die Anonymisierung ersetzt jetzt auch solche
  Formen, und eine abgebrochene Prüfung nennt das Feld (nie den Wert).

## 0.2.1

- Die Apps für Desktop und Android und der Rust-Client nutzen für TLS
  aws-lc-rs statt des veralteten ring-Anbieters. Server, die ihn kennen,
  bekommen einen Post-Quanten-Schlüsselaustausch (X25519MLKEM768); DSM nutzt
  weiter X25519. Das DSM-Paket ist nicht betroffen.
- Behoben: Nach der ersten Anmeldung blieb das Fenster bei „Wird geladen“,
  bis die Suche und die Prüfung jeder Installation fertig waren. Die Seite
  erscheint jetzt sofort und zeigt den Fortschritt der Suche;
  Installationen erscheinen, sobald sie gefunden sind. Antwortet das NAS
  30 Sekunden lang nicht, sagt die Seite das und bietet einen neuen Versuch
  an.
- Behoben: „Erneut suchen“ zeigte weder Fortschritt noch Fehler, wenn keine
  Installation bekannt war, und lud die Liste nicht neu.
- Behoben: Die Zeitgrenzen des Helfers beendeten ein Programm nicht, wenn
  dessen Unterprogramme weiterliefen; eine Suche oder Prüfung konnte so
  hängen bleiben.
- Behoben: Ein Redis-Container aus einem eigenen Compose-Projekt erschien
  als fremder Container oder galt als Container des Managers. Der Manager
  vergleicht jetzt die Adresse in der `config.php` mit den Containern,
  zeigt, welche Installation welches Redis nutzt, führt Ihres als „Eigenes
  Redis“, ändert es nie und übernimmt sein Passwort aus der `config.php`.
  Mit 0.2.0 gespeicherte Sollwerte werden bei der nächsten Prüfung
  berichtigt.
- Die Einstellungsseite prüft, ob SynoCommunity im Paket-Zentrum als
  Paketquelle eingetragen ist, und bietet an, sie hinzuzufügen (mit
  Passwortbestätigung). Installiert wird dabei nichts.

## 0.2.0

- Neue Einstellungsseite für jede Installation, auch übernommene:
  PHP-Grenzen, Zeitzone, Telefonregion, Wartungsfenster, Protokoll, Ordner,
  vertrauenswürdige Domains, die Adresse für Links und Hintergrundjobs
  (DSM-Aufgabe, Webcron oder AJAX). Die Datenbankart wird angezeigt; der
  Umzug auf eine andere Art ist geplant.
- Die Einstellungsseite ist der Sollzustand der Installation: Zu jeder
  Einstellung zeigt sie den aktuellen Wert, das Soll und die Empfehlung,
  mit „Empfehlung übernehmen“ pro Einstellung und Gruppe. Speichern ändert
  nichts; die Übersicht zeigt noch nicht angewendete Einstellungen und
  wendet sie an. Prüfungen vergleichen mit dem Soll: eine angewendete
  eigene Wahl ist ein Hinweis („von Ihnen so festgelegt“) statt einer
  Warnung; eine geänderte Empfehlung wird angezeigt, ohne Ihr Soll zu
  ändern.
- Zeitzonen: die Zonengruppe von DSM mit ihren IANA-Zonen; Zonen mit
  gleichen Regeln gelten als gleich (Europe/Berlin und Europe/Amsterdam);
  PHP muss die Zone von DSM nutzen, weil Web Station sie erzwingt; Container
  bekommen die Zone als `TZ`, MariaDB folgt mit `SYSTEM`; die Zeitzone des
  Nextcloud-Protokolls ist eine eigene Einstellung. Die Zeitzone von DSM
  selbst wird nie geändert.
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

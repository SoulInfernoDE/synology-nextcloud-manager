# Tests

[English](TESTING.md)

## Automatische Tests

```bash
cargo test --workspace          # unit, property and contract tests
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check                # advisories, licenses, sources
npm run check                   # svelte-check without warnings
npm audit
npm run licenses                # licenses of the npm packages
node tools/check-i18n.mjs       # catalogs complete and every key used exists
```

| Bereich | Wo | Was |
|---|---|---|
| Regeln, Pläne, Generatoren | `crates/ncm-core/src/**` | Unit-Tests für jeden Befund, jeden Planschritt und jede erzeugte Datei (Apache, nginx, PHP, compose, cron, sysctl, occ) |
| Übernahme | `crates/ncm-core/tests/adopt.rs` | Übernehmen ändert nichts: Jeder Bereich, geplant für ein übernommenes, von Hand eingerichtetes System wie im Produktivbetrieb, ein frisches und das eigene Projekt des Managers, ergibt keinen Schritt; eine übernommene Empfehlung ändert nur diesen Wert |
| Property-Tests | `crates/ncm-core/tests/fuzz.rs` | Parser stürzen nie ab (kein Panic); das Unkenntlichmachen verbirgt Mailadressen, Adressen und Hostnamen auch nach dem Kürzen; verwaltete Blöcke sind idempotent; der Helfer lehnt Pfade außerhalb der Volumes ab, ebenso occ-Befehle außerhalb der Liste und Cron-Aufgaben, die etwas anderes als `cron.php` starten; erzeugte nginx-Regeln behalten die Sperrregeln |
| Agent | `crates/ncm-agent/src/**` | Authentifizierung, Signaturen, Zwischenspeicher gegen Wiederholungen, Ratenbegrenzung, Passwortbestätigung, Aufträge, Zustandsdateien, aktuelles OpenAPI-Dokument |
| Diagnosebericht | `crates/ncm-agent/src/helper/ops.rs` | Der Anonymisierer des Berichtsskripts auf DSM-ähnlichen Dateien: verkürzte Namen und Domains ohne Endung in Beschreibungen werden ersetzt, die Prüfung bleibt sauber |
| Umzugspaket | `crates/ncm-core/src/movepkg.rs`, `crates/ncm-agent/src/helper/movepkg.rs` | Teile öffnen sich nur mit der Passphrase und werden nie überschrieben; das Programm-Archiv lässt `config.php`, den Datenordner, `@eaDir` und Links, die den Ordner verlassen, weg und behält die relativen Links von Nextcloud; der Bestand zählt je Ordner oben, findet `.ncdata` oder `.ocdata` und nimmt Prüfsummen von Stichproben; der Helfer lehnt Ziele in der Installation, kurze Passphrasen und den Endstand ab; die Prüfung öffnet jeden Teil, findet ein verändertes Byte, eine falsche Passphrase und Archiv-Einträge, die der Import ablehnt, und ihre Zusammenfassung enthält keinen geheimen Wert |
| Anderes NAS als Quelle | `crates/ncm-core/src/pairing.rs`, `crates/ncm-agent/src/remote.rs`, `contract.rs::a_new_nas_fetches_a_package_from_the_old_one` | Der öffentliche Schlüssel eines echten Zertifikats gleicht dem, was `openssl` liefert; andere Adressen als das Gateway über HTTPS werden abgelehnt; zwei Mock-NAS koppeln sich (Code einmal verwendbar, höchstens sieben Tage auf beiden Seiten), das Passwort des alten NAS wird durchgereicht, dort ein Paket erstellt und stückweise Byte für Byte kopiert, nur an der vorhandenen Größe angehängt, die Quelle widerruft sich selbst; keine Passphrase und kein Passwort in Aufträgen, Zustand oder Prüfprotokoll |
| Import | `crates/ncm-agent/src/helper/moveimport.rs`, `contract.rs::a_trial_import_*` | Programme werden nach den Regeln mit ihren Links entpackt; `..`, absolute Links, Links nach außen, Spezialdateien, harte Links und `config.php` stoppen den Import; ein untergeschobener Link im Webroot wird nicht verfolgt und nichts überschrieben; der Auftrag führt jeden Teil in Reihenfolge aus, eine Probe bleibt ohne Aufgabe im Wartungsmodus, wird übernommen und darf erneut laufen; der Endstand stoppt Wartungsmodus und Aufgaben auf dem alten NAS, markiert es als umgezogen (Änderungen abgelehnt), sein Import verlangt gleiche Daten und geht mit seiner Aufgabe online, und der Rückweg braucht das Passwort |
| API-Vertrag | `crates/ncm-mockdsm/tests/contract.rs` | Der echte Agent gegen ein nachgebildetes NAS (Helfer und DSM-Passwortprüfung simuliert); jede Antwort wird gegen `docs/openapi.json` geprüft |
| API-Fuzzing | `contract.rs::api_fuzzing` | 600 zufällige Anfragen (Methoden, Pfade, Inhalte, Header) gegen das Gateway; kein 5xx, jeder Fehler ist ein `ApiError` |

Die Vertragstests decken die Anmelderegeln ab (Administrator,
Nicht-Administrator, Code der 2-Faktor-Authentifizierung, begrenzte
Versuche), dazu die Prüfungen im Gateway (Origin, Client-Header, offene
Routen), den Ablauf Prüfen → Planen → Anwenden → Rückgängig, die Kopplung und
signierte Anfragen sowie wiederholte Anfragen und widerrufene Geräte.

## Ende-zu-Ende-Tests auf einem virtuellen DSM

Jedes Release wird auf einem virtuellen DSM 7.4 (x86_64) mit Web Station,
PHP 8.4 und Container Manager getestet. Szenarien:

1. **Paket installieren** und den Helfer erlauben (Passwortbestätigung,
   Startaufgabe). Einen neueren signierten Build installieren: Der Helfer
   nimmt ihn ohne neue Freigabe an.
2. **Eine bestehende native Installation übernehmen** (Apache), mit den
   empfohlenen Werten, alle Lösungen anwenden, die Antworten des Webservers
   prüfen (`status.php` 200, `config/` 404), dann **rückgängig machen** und
   vergleichen.
3. **Abweichungen:** Die CLI-ini, den sysctl-Block und den Apache-Block
   löschen, wie es ein DSM-Update tun würde; die Abweichungsprüfung findet
   alle drei, und das erneute Anwenden behebt sie.
4. **Neue native Installation mit nginx:** Assistent, Download mit
   Prüfsumme, Fortsetzen nach einem fehlgeschlagenen Schritt. Danach
   antworten `config/`, `lib/`, `3rdparty/`, `occ`, `console.php`,
   `.htaccess`, `composer.json`, `build/`, `templates/` und `data/` mit 404,
   WebDAV mit 401, die Anmeldeseite mit 200, und alle Sicherheits-Header
   sowie HSTS sind vorhanden.
5. **Neue Installation in Container Manager** hinter dem Reverse Proxy von
   DSM: Status, Anmeldung, WebDAV und `config/` wie oben.
6. **Nextcloud** um eine Nebenversion **aktualisieren**, mit
   Datenbanksicherung; alle Schritte erledigt, Instanz wieder aus dem
   Wartungsmodus.
7. **Diagnosebericht:** über das DSM-Fenster herunterladen und prüfen, dass
   kein Name, keine Adresse, keine Mailadresse und kein Geheimnis des
   Testsystems darin steht.
8. **Fernzugriff:** HTTPS mit Zertifikats-Pinning, DSM-Anmeldung,
   Passwortbestätigung, Kopplung, signierte Anfragen; ein schon benutzter
   Kopplungscode und ein widerrufenes Gerät werden abgelehnt.

9. **Mehrere Installationen auf einer PHP-Version:** Das volle Profil wird
   nacheinander auf jede angewendet, die anderen laufen weiter; Rückgängig
   eines Container-Plans startet die Container mit den alten Einstellungen neu.

10. **Einstellungsseite einer übernommenen Installation**, deren
    Datenbankprojekt jemand anderem gehört: APCu → Redis-Container in einem
    eigenen Projekt (mit Sitzungen), Rückgängig; Container →
    SynoCommunity-Paket (Block mit Socket, Passwort und Speicher),
    Rückgängig stellt die eigenen Einstellungen des Pakets wieder her;
    Sitzungen aus und ein; ein anderer Redis-Server über TCP ohne Passwort
    (das alte Passwort verschwindet aus config.php); ganz ohne Redis,
    Rückgängig; PHP-, Nextcloud- und Hintergrundjob-Werte, Rückgängig. Nach
    jedem Schritt antwortet die Seite mit 200, die Anmeldung mit 200 und
    WebDAV mit 401, und Redis hält Schlüssel in den gewählten
    Datenbanknummern.

11. **Paket-Update und Neustart:** Beim Update von 0.1.0 auf 0.2.0 entfernt
    das alte Paket die Aufgabe des Helfers; der Manager bemerkt das und
    bittet einmal um Bestätigung des Helfers. Ein Update innerhalb von 0.2.0
    behält die Aufgabe, und nach einem Neustart von DSM startet der Helfer
    von selbst und jede Installation antwortet mit 200.

12. **Sollzustand und Zeitzonen:** „wie sie ist“ übernommen, ist ein
    kleinerer PHP-Speicher als empfohlen ein Hinweis („von Ihnen so
    festgelegt“), ein noch nicht angewendetes Soll zählt die Übersicht, und
    es bleibt eine Warnung; Europe/Berlin gilt als angewendet, während DSM
    Europe/Amsterdam schreibt, Europe/London wird mit Begründung abgelehnt,
    eine unbekannte Zone ebenfalls; Speichern, Anwenden und Rückgängig holen
    das Soll von vor dem Speichern zurück; eine Zonenänderung bei einer
    verwalteten Installation schreibt auch `TZ` für die Container und
    startet sie neu.

13. **Erste Anmeldung, eigenes Redis und Paketquelle:** Ist noch keine
    Installation gespeichert, erscheint die Seite, während die Suche läuft;
    eine zweite Suche schließt sich der ersten an. Eine Installation, deren
    Redis aus einem Compose-Projekt des Nutzers stammt, wird als „Eigenes
    Redis“ mit dem Passwort aus der `config.php` übernommen, ein von 0.2.0
    gespeicherter Sollwert wird berichtigt, und das Passwort steht in keiner
    Antwort. SynoCommunity wird aus den Paketquellen entfernt, das wird
    bemerkt, und sie wird einmal und nicht doppelt hinzugefügt.

14. **Durchgang, Datenbank und Redis-Speicher:** Eine gefundene Installation
    wird mit „So lassen“ als Voreinstellung durchgegangen, nur empfohlene
    Änderungen sind ausgewählt; mehr PHP-Speicher als empfohlen ist „kein
    Handlungsbedarf“. Der Datenbankbereich wird auf den Container des
    Managers angewendet (Konfiguration, Neustart) und bietet für die
    Datenbank eines anderen Projekts nur die Zeilen an (kein Schritt, zählt
    nicht als nicht angewendet). Redis meldet 80 %/95 % und eine
    verdrängende Richtlinie.

15. **Übernehmen ändert nichts:** Jede Installation des Testsystems wird so
    übernommen, wie sie ist, und jeder Bereich wird geplant: kein Schritt.
    Nur die open_basedir-Empfehlung zu übernehmen ändert nur diese Zeile.
    Eine Suche in einem angegebenen Ordner findet die Installation dort; ein
    Soll aus 0.3.0 bekommt bei der nächsten Prüfung, was es festhält, ohne
    Änderung am NAS. Ein Soll mit dem Datenbank-Host `localhost` lernt den
    Socket aus `dbhost`, und PHPs aktueller Socket bleibt wie vorgefunden,
    bis die Empfehlung übernommen wird.

16. **Speicher gegen das NAS:** Ein `memory_limit` über dem Arbeitsspeicher
    des NAS oder `-1` ist eine Warnung und eine empfohlene Verbesserung;
    OPcache, APCu, die PHP-Worker, der Datenbankpuffer und Redis zusammen
    werden ab 75 % des Arbeitsspeichers gemeldet. Updater, lange
    `occ`-Befehle und die Sicherung vor einem Update laufen mit einer Grenze
    von 24 Stunden; der Agent wartet zehn Minuten länger.

17. **PHP-Profil geändert, nicht ersetzt:** Ein Wert, den der Manager nicht
    setzt (`max_file_uploads`), eine zusätzliche Erweiterung und eine eigene
    Beschreibung im Web-Station-Profil bleiben nach einer PHP-Änderung
    erhalten; die Vorschau zeigt nur die geänderte Zeile. Ein mit einem
    anderen Dienst geteiltes Profil wird in der Vorschau genannt; „eigenes
    Profil“ kopiert es als `NC-<Name>`, gibt es nur dem Nextcloud-Dienst und
    ändert keinen Wert. Eine auf einen anderen Wert angepasste Verbesserung
    (OPcache 192 statt 256) plant diesen Wert; ein Wert, den die Prüfungen
    ablehnen, wird vor jeder Vorschau genannt.

18. **Aufgeräumtes `open_basedir`:** Steht ein Socket-Ordner in der Liste,
    kommen seine Unterordner für MariaDB und Redis nicht dazu;
    `ovs-system` von Open vSwitch wird nicht aufgenommen; eine vollständige
    Liste gilt als „nur bei Bedarf“, und die Verbesserung nennt nur die
    Ordner, die dazukommen und wegfallen.

19. **Einzelne Verbesserung bei altem Soll:** Mit einem Soll von APCu 128M
    und `max_input_time` 3600, während das Profil 513M und -1 hat, plant das
    Beheben von `memory_limit` nur `memory_limit`; die Einstellungsseite
    zeigt die beiden als nicht angewendet, und „Soll auf den aktuellen Stand
    setzen“ gleicht sie an. Eine Zeitzone, die das Profil nicht setzt, kommt
    nicht hinzu.

20. **Umzugspaket:** Für eine vom Manager eingerichtete Installation in Web
    Station (Dienst, Portal, eigenes PHP-Profil, Projekt mit MariaDB und
    Redis) entsteht ein Paket in etwa 20 Sekunden bei 800 MB
    Programmdateien; Ordner und Teile gehören `root:administrators`
    (0750/0640). Ein unabhängiges Programm mit der age-Bibliothek prüft jede
    Prüfsumme, weist eine falsche Passphrase ab und findet `config.php` mit
    `instanceid`, `passwordsalt`, `secret` und Datenbankpasswort, Dienst,
    Portal und Profil von Web Station, die Projektdateien, die Blöcke, die
    Aufgabe für Hintergrundjobs, 51 Apps, das Programm mit seinen 121
    relativen Links und ohne `config.php`, einen konsistenten Abzug und den
    Bestand. Nextcloud ist danach nicht im Wartungsmodus, kein Abzug liegt
    unverschlüsselt auf einer Platte, und die Passphrase steht in keiner
    Datei des Managers. Das Entfernen eines Pakets mit einer fremden Datei
    im Ordner lässt diese Datei und den Ordner stehen.

21. **Paket prüfen:** Ein in einen anderen Ordner kopiertes Paket wird in
    etwa 15 Sekunden bei 825 MB geöffnet; die Zusammenfassung zeigt alle
    28.759 Dateien und 121 Links, nichts abgelehnt, die Namen von vier
    Geheimnissen und keinen ihrer Werte. Eine falsche Passphrase, ein
    verändertes Byte im Abzug und ein fehlender Teil scheitern je mit einer
    eigenen Meldung. Über den Helfer gelesene Stücke des Manifests ergeben
    die Datei unverändert; ein Pfad mit `..` wird abgelehnt. Vom Agenten auf
    dem NAS geprüft, von dem das Paket stammt, ist der belegte Webroot ein
    Problem und die belegte Adresse ein Hinweis, alles andere passt; die
    Passphrase steht in keiner Datei des Managers.

22. **Holen zwischen zwei NAS:** Ein zweites Test-DSM (ein Klon des ersten)
    ist das neue NAS. Gesteuert von einem kleinen Programm, das den Code des
    Agenten als root ausführt (nur die Passwortbestätigungen der
    HTTP-Routen bleiben außen vor): Der öffentliche Schlüssel des
    RSA-Zertifikats von DSM wird gepinnt und von `curl` angenommen, ein
    falscher Pin abgewiesen, signierte Anfragen passieren DSMs nginx und
    das CGI-Gateway, 825 MB werden in 48 Sekunden stückweise kopiert, und
    die Kopie öffnet sich auf dem neuen NAS mit der Passphrase mit jeder
    Datei und jedem Link. Das Vergessen des alten NAS widerruft das Gerät
    dort über das echte Gateway, ohne Passwort.

23. **Probe-Import zwischen zwei NAS:** Auf dem zweiten Test-DSM wird die
    Installation bis auf ihren Datenordner entfernt (als wäre er mit rsync
    kopiert). Der Probe-Import eines Pakets vom ersten DSM dauert etwa 70
    Sekunden: Datenordner gleich, Container gesund, Profil und Blöcke, 825
    MB Programm, `config.php`, Datenbank, Dienst und Portal. Danach gleichen
    Version, Benutzer, Apps und `instanceid`/`passwordsalt`/`secret` dem
    alten NAS; über das neue Portal antworten `status.php` und die Anmeldung
    mit 200, `config/config.php` mit 404, WebDAV mit 401, und die
    Integritätsprüfung von Nextcloud ist sauber. Ein zweiter Import über den
    ersten ersetzt Programm, Konfiguration und Datenbank und findet den
    Dienst vor.

24. **Umschalten zwischen zwei NAS:** Der Endstand auf dem ersten DSM
    schaltet den Wartungsmodus an und seine `cron.php`-Aufgabe aus. Nachdem
    der Datenordner noch einmal kopiert ist, findet der Endstand-Import auf
    dem zweiten DSM ihn gleich, geht online und legt seine Aufgabe an:
    Wartungsmodus aus, `status.php` und Anmeldung 200, `config/config.php`
    404, WebDAV 401, saubere Integritätsprüfung, `cron.php` läuft. Der
    Rückweg auf dem ersten DSM schaltet den Wartungsmodus aus und die
    Aufgabe wieder an.

25. **Eigene Datenbank-Container:** Die produktionsähnliche Installation des
    Test-DSM (nativ, MariaDB und Redis in einem nicht vom Manager angelegten
    Compose-Projekt, Datenordner in diesem Projekt) zieht auf das zweite DSM,
    wo das Projekt mit leerem Datenbank-Ordner gestartet wurde. Die Prüfung
    nennt das eigene Projekt, der Import startet keine Compose-Datei und
    füllt die Datenbank; danach gleichen Benutzer, Apps, Web-Antworten und
    Integritätsprüfung dem alten NAS.

26. **Andere Ordner:** Programm-, Daten- und Projektordner eines Pakets
    bekommen auf dem zweiten DSM andere Ordner. `config.php`, die
    Compose-Dateien und das `open_basedir` des PHP-Profils nennen nur die
    neuen Ordner, das Profil bekommt `-moved`, weil sein Name vergeben war,
    der Speicher des Datenordners wird mit derselben numerischen ID
    umbenannt, ein Scan findet nichts Neues oder Entferntes, Web-Antworten
    und Integritätsprüfung sind wie vorher. Ein Durchlauf, der nach dem
    Dienst und vor dem Portal stoppte, bekommt das Portal beim nächsten.

27. **nginx und das Redis-Paket:** Eine nginx-Installation wird auf dem
    Test-DSM aus ihrem Paket ein zweites Mal eingerichtet, mit anderen
    Ordnern und anderer Adresse. Der neue Dienst ist ein nginx-Dienst mit den
    Regeln des Managers und dem Socket des übernommenen PHP-Profils;
    `config/`, `data/` und `occ` antworten mit 404, die Anmeldeseite mit 200,
    WebDAV mit 401, während der Probe mit 503. Benutzer, Apps und
    Integritätsprüfung gleichen der ersten Installation. Das Redis-Paket
    bekommt den Block des Managers und antwortet mit dem übernommenen
    Passwort; Apache-Block und Einstellungen der Kommandozeile bleiben, wie
    sie waren.

28. **Paket MariaDB 10:** Eine Installation, deren Datenbank in Synologys
    Paket läuft, wird aus ihrem Umzugspaket neben einem leeren MariaDB 10
    eingerichtet. Ohne und mit falschem root-Passwort stoppt der Import an
    der Datenbank und legt nichts an; mit dem richtigen legt er ein Konto an,
    das eine Datenbank nutzen darf, und füllt sie; Benutzer, Apps,
    Web-Antworten und Integritätsprüfung gleichen der Quelle, ein Dateiscan
    findet nichts Neues oder Entferntes. Ein erneuter Import braucht kein
    root-Passwort. Ein Konto gleichen Namens mit anderem Passwort stoppt den
    Import, seine Datenbank bleibt. Das Datenbank-Passwort enthält ein
    Hochkomma und einen Rückstrich; keines der Passwörter steht in einem
    Protokoll oder im Zustand.

29. **Container-Installation:** Eine vom Manager eingerichtete Installation
    zieht auf dem Test-DSM in einen anderen Projektordner und einen anderen
    Datenordner um. Projekt und Container heißen nach dem neuen Ordner;
    Datenbank und Redis starten vor der App; die Reverse-Proxy-Regel entsteht
    neu. Benutzer, Apps, Web-Antworten und Integritätsprüfung gleichen der
    Quelle, ein Dateiscan findet nichts Neues oder Entferntes, und ein
    erneuter Import über die laufende Probe funktioniert. Der Endstand
    schaltet auf der Quelle den Wartungsmodus an und die Aufgabe aus; sein
    Import stoppt, solange der Datenordner älter ist, und geht danach mit
    einer Aufgabe für den neuen Container online. Der Rückweg gibt der
    Quelle Aufgabe und Adresse zurück.

30. **Regelmäßige Sicherungen:** Für eine Installation in Web Station und
    eine in Containern lassen drei Sicherungen eines Plans, der zwei
    aufhebt, die beiden neuesten stehen. Nur der geheime Schlüssel öffnet
    sie, kein anderer und nicht der öffentliche; er steht weder im Zustand
    noch in einem Auftrag. Fehlt der Zielordner, wird der Fehler vermerkt,
    und die früheren Sicherungen bleiben. Beide Installationen laufen
    weiter.

31. **Eine Probe verwerfen:** Für eine nginx-Installation mit dem Projekt des
    Managers, eine mit einem eigenen Compose-Projekt des Nutzers und eine in
    Containern wird eine Probe importiert und verworfen. Dienste, Portale und
    Profile von Web Station sind wie vorher, Programm-, Projekt- und
    Datenbank-Ordner sind weg, und jede Datei des Datenordners hat dieselbe
    Prüfsumme. Die eigenen Container des Nutzers laufen mit leerer Datenbank
    weiter, und zweimaliges Importieren klappt dort, obwohl der Manager das
    root-Passwort nicht kennt. Eine Installation, die keine Probe ist, und
    eine Probe außerhalb des Wartungsmodus lehnt der Helfer selbst ab.

32. **Meldungen in DSM:** Das gebaute Paket lässt sich über ein älteres
    installieren (das Paket-Zentrum lehnt Pakete ab, die einen Synology
    vorbehaltenen Baustein anfordern). Das installierte Programm erstellt ein
    Paket, und jeder Administrator bekommt eine Meldung, ohne die Passphrase.
    Eine gelungene regelmäßige Sicherung ergibt eine Meldung, zwei Fehler
    hintereinander zusammen eine.

33. **Abgebrochene und wiederholte Importe:** Ein Import ohne laufende
    Datenbank bleibt stehen, wird gelistet, war durchgehend im Wartungsmodus
    und lässt sich spurlos verwerfen. Nach Probe und Endstand werden die alte
    Probe und das Endstand-Paket abgelehnt, auch im Wartungsmodus, und der
    direkt gefragte Helfer lehnt jeden schreibenden Teil ab; was nach dem
    Umzug geschrieben wurde, ist noch da. Ein externer Speicher und eine
    Einstellung mit einem Ordner des alten NAS werden gelistet, eine
    Einstellung mit ähnlich benanntem Ordner nicht.

34. **Nichts wird doppelt empfohlen:** Eine übernommene Installation mit
    eigenen Zeilen in `/etc/sysctl.conf` (mit und ohne Leerzeichen) und der
    richtigen DSM-Aufgabe bekommt dafür weder Karte noch Befund, und wer den
    Baustein trotzdem übergibt, bekommt einen leeren Plan. Fehlt ein Wert,
    nennen Karte und Befund genau diesen, der Block enthält nur ihn, und die
    eigenen Zeilen bleiben unverändert.

35. **Eine eigene Datei für PHP der Kommandozeile:** Mit einer
    `user_settings.ini`, die APCu und Redis lädt und 20G erlaubt, ist der
    Speicher eine Warnung, die die Datei nennt. Die Vorschau zeigt 20G, die
    Datei und den neuen Wert, schreibt genau diese Zeile, und `occ` läuft ohne
    „already loaded“. Der nächste Plan ist leer, die Datei des Nutzers
    unverändert. Ohne die Datei werden die fehlenden Erweiterungen gefunden
    und kommen zurück; ein Umzugspaket enthält sie.

36. **Behebung oder Anleitung:** Eine übernommene Installation mit eigenem
    Redis, eigener Datenbank und dem Kontingent `200,3 MB`: Jeder Befund hat
    eines von beiden, jeder Knopf führt zu einer Vorschau mit dieser
    Änderung, und das Kontingent wird als `200.3 MB` gesetzt. Vorher hatte es
    jede andere Vorschau gesperrt.

37. **Die Erweiterung `redis` in Web Station:** Mit Synologys Originalliste
    hat der Befund einen Knopf; danach führt die API von Web Station `redis`
    auf, alle anderen Einträge sind unverändert, und ein zweiter Lauf ändert
    nichts. Rückgängig bringt das Original Byte für Byte zurück und lässt eine
    Liste in Ruhe, die ein Update inzwischen ersetzt hat.

38. **Ein PHP-Profil behält seine Werte:** `open_basedir` allein angewendet
    lässt alle 21 Werte des Profils, wie sie waren. Ein Profil, dessen Werte
    weg sind, wird gefunden, und die Behebung holt sie aus dem Soll zurück.
    Ein ohne `redis` gespeichertes Profil lässt die Website mit 500 antworten;
    die Behebung ändert nur die Erweiterung und die Liste, und die Website
    antwortet wieder.

39. **Nach einem Update:** Ist eine andere Version von DSM oder des PHP-Pakets
    gemerkt, prüft das installierte Paket nach dem Start von selbst gründlich,
    und nach dem nächsten Start nicht noch einmal. Im Wartungsmodus oder ohne
    Datenbank wartet es und holt die Prüfung nach. Ein absichtlich erzeugtes
    Problem ergibt eine Meldung auf dem Desktop, die nächste Prüfung keine,
    und eine weitere, wenn es behoben war und wiederkommt. Auf dem NAS wird
    nichts geändert.

40. **Hell und Dunkel in der Desktop-App (Linux):** Ist der Desktop dunkel
    eingestellt und das Thema „Mint-Y-Dark-Aqua“, startet die App dunkel, bei
    einem hellen Desktop hell. Das gilt auch mit einem älteren
    Einstellungsportal, ohne Portal (nach dem Namen des Themas) und als
    AppImage, das ein eigenes Thema setzt. Einem Wechsel im laufenden Betrieb
    folgt sie in beide Richtungen.

41. **Die App koppelt sich selbst:** Nach der Anmeldung mit einem DSM-Konto
    steht das Gerät mit seinem Namen in der Liste; ein Neustart der App
    verbindet ohne Passwort, und „Verbindung trennen“ nimmt es von der Liste.
    Ohne Passwortspeicher klappt die Anmeldung trotzdem, und die Geräteseite
    nennt den Grund für die fehlende Kopplung.
42. **Sprache der Apps:** Ein deutscher Desktop bekommt Deutsch, ein Desktop
    ohne Sprache die von DSM, auch wenn DSM auf „wie der Browser“ steht.
43. **Expertenseite:** Jedes Feld ändert nur seinen Wert im JSON-Text; ein
    geleertes freiwilliges Feld verschwindet daraus. Angewendete Werte kommen
    in Nextcloud an.

44. **Werte für einen eigenen Dienst des Nutzers:** Bei Redis und Datenbank in
    einem Compose-Projekt, das nicht vom Manager stammt, zeigt die Vorschau nur
    den Befehl des Dienstes. Nach dem Anwenden gelten die Werte; „Rückgängig“
    ergibt Byte für Byte dieselbe Datei mit derselben Zugriffsliste. Startet
    der Dienst mit einem Wert nicht, sind am Ende die alte Datei und ein
    laufender Dienst da. Eine Compose-Datei mit anderen Änderungen wird mit
    Begründung abgelehnt. Der Grund steht am Befund; nach einem Update des
    Managers entstehen die Befunde innerhalb einer Minute neu.
45. **Adresse aus dem Internet:** Der Kopplungscode nennt die lokale Adresse
    zuerst und die Internetadresse zuletzt. Antwortet unter der ersten
    niemand, koppelt die App unter der nächsten. Eine gekoppelte App erfährt
    eine geänderte Adresse beim nächsten Start.

46. **Meldungen auf Android:** In der App eingeschaltet, kommt eine Testmeldung
    bei offener App, im Hintergrund und bei geschlossener App an. Ein neues
    Problem der regelmäßigen Prüfung ergibt eine Meldung mit Name und Anzahl
    in der Sprache des Geräts. Ist das NAS nicht erreichbar, sagt das Gerät,
    dass es etwas Neues gibt, und zeigt es, sobald das NAS antwortet. Nach dem
    Ausschalten oder Widerrufen kommt nichts mehr an. Verwirft Google die
    Anmeldung, meldet sich das Gerät selbst neu an: bei einer Testmeldung
    sofort, sonst zwei Minuten nach dem Einschalten oder beim nächsten Start.
    Google stellt einem Gerät 20 Anstöße am Stück zu, danach einen alle drei
    Minuten: Viele Testmeldungen kommen verspätet an.

47. **Scannen auf Android:** Die App scannt den QR-Code aus dem Fenster in DSM
    und ist gekoppelt. Ein fremder Code wird als solcher genannt, und das
    Scannen geht weiter. Ohne die Erlaubnis sagt die Seite, wo man sie gibt. Die
    Kamera ist danach, beim Abbrechen, mit der Zurück-Taste und im Hintergrund
    aus.

48. **Datenbankprüfungen von Nextcloud:** Ist `log_queries_not_using_indexes` an,
    nennt die Datenbankseite „Slow query ratio“ einen Fehlalarm, ob das Slow-Log
    an ist oder nicht, und bietet an, ihn zu beenden. Ohne Neustart
    ausgeschaltet, wird daraus nach genügend Abfragen ein alter Stand; nach
    einem Neustart ist er weg. Die Leseraten heißen harmlos.

49. **Images von Datenbank und Redis:** Ein neuerer Patch von MariaDB wird
    angeboten und eingespielt; der Container läuft damit, die Compose-Datei
    unterscheidet sich nur in der Image-Zeile, und Rückgängig bringt das alte
    Image zurück. `latest` über der Empfehlung wird zur empfohlenen Reihe. Ein
    Schritt in eine andere Reihe sichert vorher und braucht
    `MARIADB_AUTO_UPGRADE`. „Nextcloud aktualisieren“ nimmt sie mit.

50. **Log-Viewer:** Er listet das Protokoll von Nextcloud und die des
    Webservers auf und liest sie. Leeren legt eine gepackte Kopie an, die dem
    alten Protokoll gleicht, Besitzer und Inode bleiben, und Nextcloud schreibt
    weiter. Die Kopie lässt sich lesen, durchsuchen und löschen; eine
    Verknüpfung neben dem Protokoll wird abgelehnt.

51. **Viewer für Berichte:** Er öffnet einen Bericht des NAS und einen aus einer
    Datei, zeigt Versionen, Einrichtungsprüfungen und Fehler, listet
    Einstellungen auf, und die Suche meldet, dass der Name des Administrators
    nicht darin steht. Andere Dateien werden abgelehnt.

Testadressen verwenden `example.test`; es ist kein echtes System beteiligt.

# Releases und Signaturen

[English](RELEASING.md)

## Versionsnummern

Vorabversionen `0.x.y`, bis der Manager lange Zeit auf vielen Systemen
gelaufen ist; danach `1.0.0`. Die SPK-Version lautet `x.y.z-BBBB` mit einer
Build-Nummer. Workspace, `ui/views`, `ui/app` und `crates/ncm-app` tragen
dieselbe Version.

## Was ein Release enthält

| Datei | Inhalt |
|---|---|
| `NCManager-<version>-<build>-noarch.spk` | DSM-Paket für x86_64, aarch64 und armv7 |
| `ncmanager_<version>_amd64.deb`, `_arm64.deb`, `.rpm`, `.AppImage` | Linux-App (x86_64 und aarch64) |
| `ncmanager-<version>-windows-x64-setup.exe`, `-windows-x64.msi` | Windows-App |
| `ncmanager-<version>-macos-universal.dmg` | macOS-App (nicht notarisiert) |
| `ncmanager-<version>-android-universal.apk` | Android-App |
| `SHA256SUMS.txt`, `SHA256SUMS.txt.sig` | Prüfsummen und ihre Signatur |
| `release-signing.pem` | Öffentlicher Release-Schlüssel |

## Wie es gebaut wird

`.github/workflows/release.yml` läuft bei einem Tag `v*`: Tests und
Prüfungen, die drei statischen Builds des Agenten, das SPK, die Desktop-Apps
unter Linux, Windows und macOS und das Android-APK. Der Veröffentlichungsjob
braucht `docs/release-notes/<tag>.md` und signiert die Prüfsummen.

GitHub findet für einen Job manchmal keinen Rechner (vor allem für macOS)
und bricht ihn ab. `.github/workflows/retry-runner.yml` startet dann die
fehlgeschlagenen Jobs dieses Release-Laufs neu, höchstens dreimal, aber nur,
wenn kein fehlgeschlagener Job je einen Rechner bekam; einen echten
Build-Fehler sieht sich ein Mensch an.

Geheimnisse des Repositorys:

| Geheimnis | Verwendung |
|---|---|
| `RELEASE_SIGNING_KEY` | Privater ECDSA-P-256-Schlüssel (PEM): signiert jede Programmdatei des Agenten im SPK und `SHA256SUMS.txt` |
| `ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD` | PKCS#12-Keystore (base64) für das APK |

Die öffentliche Hälfte des Release-Schlüssels ist in den Agenten eingebaut
(`crates/ncm-agent/share/release-signing.pem`). Die Startaufgabe des
root-Helfers nimmt eine neue Programmdatei des Pakets nur dann ohne neue
Freigabe an, wenn ihre Signatur mit diesem Schlüssel stimmt.

## Download prüfen

```bash
openssl dgst -sha256 -verify release-signing.pem \
  -signature SHA256SUMS.txt.sig SHA256SUMS.txt
sha256sum --ignore-missing -c SHA256SUMS.txt
```

## Vor 1.0.0

Jede Version vor 1.0.0 erscheint als Vorabversion (Beta). 1.0.0 kommt erst,
wenn alle Punkte erfüllt sind:

- [ ] Mindestens drei Monate 0.x-Versionen ohne offenen bekannten Fehler, der
      Daten verliert oder die Sicherheit betrifft.
- [ ] Rückmeldungen von echten Installationen auf x86_64- und ARM-Modellen,
      mit Apache, nginx und dem Container-Weg, auch mit übernommenen älteren
      Installationen.
- [ ] Zwei DSM-Updates und ein Nextcloud-Hauptversionsupdate auf echten
      Systemen mit Abweichungsprüfung und Update-Ablauf überstanden.
- [ ] Rückgängig auf echten Systemen für jede Art von Korrektur getestet.
- [ ] Desktop-Apps unter Linux, Windows und macOS getestet, die Android-App
      auf mindestens zwei Geräten, einschließlich Kopplung und Änderungen aus
      der Ferne.
- [ ] Test mit Bildschirmleser (NVDA oder Orca, TalkBack) und ein Test mit
      Menschen, die keine Administratoren sind.
- [ ] Zweite Sicherheitsprüfung von Root-Helfer und API nach den Änderungen
      der 0.x-Zeit; kein offener Fund über „niedrig“.
- [ ] Das Datenbankpasswort erscheint bei der ersten Installation nicht mehr
      auf der Kommandozeile.
- [ ] Übersetzungen für jede veröffentlichte Sprache vollständig;
      Release-Notizen und README aktuell.
- [ ] Signierschlüssel gesichert und eine Wiederherstellung getestet.

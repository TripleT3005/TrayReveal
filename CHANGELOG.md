# Changelog

All notable changes to TrayReveal, grouped by version in the style of [Keep a Changelog](https://keepachangelog.com/). The section of each version is used as its release notes. Changes on `dev` that are not released yet are collected under [Unreleased] and move into the section of the next version.

Alle wichtigen Änderungen an TrayReveal, gegliedert nach Version im Stil von [Keep a Changelog](https://keepachangelog.com/de/). Der Abschnitt einer Version wird als ihre Release-Notizen verwendet. Änderungen auf `dev`, die noch nicht veröffentlicht sind, stehen unter [Unreleased] und wandern mit der nächsten Version in deren Abschnitt.

## [1.2.0] - 2026-12-13

### English

#### Added
- The tray menu shows the version of TrayReveal at the bottom and opens the page of the latest release; when a newer version is available, the item reads **Update available: x.y.z**. It replaces the item **Download version …**.

#### Fixed
- **Start with Windows** now shows whether TrayReveal really starts with Windows: if autostart was switched off in Task Manager or under Settings → Apps → Startup, the item is no longer checked, and switching it on makes TrayReveal start with Windows again. Uninstalling also removes this Windows setting.
- Uninstalling while TrayReveal is running no longer leaves `TrayReveal.exe` and the program folder behind: the uninstaller closes TrayReveal and waits until it has exited. It only closes TrayReveal from this installation, so a portable copy in another folder keeps running.

#### Security
- Updated *serde_json* to 1.0.157, which fixes a crash on specially crafted JSON (RUSTSEC-2026-0650). TrayReveal reads JSON only in the update check, from GitHub.
- The update check only reads the version number from GitHub's answer and no longer takes a link from it.

### Deutsch

#### Neu
- Das Tray-Menü zeigt unten die Version von TrayReveal und öffnet die Seite des neuesten Releases; gibt es eine neuere Version, heißt der Menüpunkt **Update verfügbar: x.y.z**. Er ersetzt den Menüpunkt **Version … herunterladen**.

#### Behoben
- **Mit Windows starten** zeigt jetzt an, ob TrayReveal wirklich mit Windows startet: Wurde der Autostart im Task-Manager oder unter Einstellungen → Apps → Autostart abgeschaltet, ist der Menüpunkt nicht mehr angehakt, und Einschalten lässt TrayReveal wieder mit Windows starten. Die Deinstallation entfernt auch diese Windows-Einstellung.
- Die Deinstallation lässt `TrayReveal.exe` und den Programmordner nicht mehr zurück, wenn TrayReveal noch läuft: Sie beendet TrayReveal und wartet, bis es beendet ist. Sie beendet nur TrayReveal aus dieser Installation, eine portable Kopie in einem anderen Ordner läuft weiter.

#### Sicherheit
- *serde_json* auf 1.0.157 aktualisiert, das einen Absturz bei präpariertem JSON behebt (RUSTSEC-2026-0650). TrayReveal liest JSON nur bei der Update-Prüfung von GitHub.
- Die Update-Prüfung liest aus der Antwort von GitHub nur noch die Versionsnummer und übernimmt daraus keinen Link mehr.

## [1.1.7] - 2026-12-07

### English

#### Changed
- The tray menu opens faster: the language list reads only the name from each language file instead of loading every language completely.
- The exe no longer needs the Visual C++ Redistributable, because the C runtime is now built in.

#### Fixed
- The installer no longer creates a Start menu entry when it is run with `/NOICONS`.
- TrayReveal no longer freezes when a tray program is started from a network share that is offline; it skips network paths when it checks whether programs still exist.
- The "Tray icon shown" notification only appears when TrayReveal actually showed the icon, no longer for new icons that Windows already shows on the taskbar by itself.
- If Windows keeps changing the tray icon settings without a pause, TrayReveal now applies its settings after at most 3 seconds instead of waiting for the next periodic check, which could take up to 15 minutes.
- Notifications about icons that TrayReveal shows right at its start, and the notice that the tray icon settings cannot be accessed, now appear; until now they were sent before TrayReveal's own tray icon existed and got lost.
- Switching off **Check for updates** while a check is running no longer shows an update notification afterwards, and switching it on again shows an update that was already found right away instead of up to a day later.
- A custom language file without `language.name` appears in the language list under its code instead of under the name of its fallback language.

#### Security
- TrayReveal loads Windows libraries only from the system folder, so a planted DLL next to the program (for example in the Downloads folder) is no longer loaded.
- Internal hardening: placeholders in texts are filled in a single pass, so a value from another program or from a release tag that contains a placeholder such as `{count}` is never replaced itself.

### Deutsch

#### Geändert
- Das Tray-Menü öffnet sich schneller: Für die Sprachliste wird aus jeder Sprachdatei nur noch der Name gelesen, statt jede Sprache vollständig zu laden.
- Die exe braucht das Visual C++ Redistributable nicht mehr, weil die C-Laufzeit jetzt eingebaut ist.

#### Behoben
- Der Installer legt mit `/NOICONS` keinen Startmenü-Eintrag mehr an.
- TrayReveal hängt nicht mehr, wenn ein Tray-Programm von einer nicht erreichbaren Netzwerkfreigabe gestartet wurde; bei Netzwerkpfaden prüft es nicht mehr, ob das Programm noch existiert.
- Die Benachrichtigung „Tray-Icon eingeblendet“ erscheint nur noch, wenn TrayReveal das Icon tatsächlich eingeblendet hat, nicht mehr bei neuen Icons, die Windows schon von sich aus in der Taskleiste zeigt.
- Ändert Windows die Einstellungen der Tray-Icons ohne Pause, wendet TrayReveal seine Einstellungen jetzt nach spätestens 3 Sekunden an, statt auf die nächste regelmäßige Prüfung zu warten, die bis zu 15 Minuten dauern konnte.
- Benachrichtigungen über Icons, die TrayReveal direkt beim Start einblendet, und der Hinweis, dass auf die Einstellungen der Tray-Icons nicht zugegriffen werden kann, erscheinen jetzt; bisher wurden sie verschickt, bevor das eigene Tray-Icon existierte, und gingen verloren.
- Wird **Nach Updates suchen** abgeschaltet, während gerade geprüft wird, erscheint danach kein Update-Hinweis mehr, und nach dem Wiedereinschalten wird ein schon gefundenes Update sofort angezeigt statt erst bis zu einen Tag später.
- Eine eigene Sprachdatei ohne `language.name` erscheint in der Sprachliste unter ihrem Code statt unter dem Namen ihrer Rückfallsprache.

#### Sicherheit
- TrayReveal lädt Windows-Bibliotheken nur noch aus dem Systemordner; eine neben dem Programm abgelegte DLL (z. B. im Download-Ordner) wird nicht mehr geladen.
- Interne Härtung: Platzhalter in Texten werden in einem Durchgang ausgefüllt, sodass ein Wert aus einem anderen Programm oder aus einem Release-Tag, der einen Platzhalter wie `{count}` enthält, nie selbst ersetzt wird.

## [1.1.6] - 2026-12-05

### English

#### Changed
- The update check reads GitHub's release information with the serde_json library instead of an own parser, which also handles escaped characters and nested fields correctly.

### Deutsch

#### Geändert
- Die Update-Prüfung liest die Release-Infos von GitHub mit der Bibliothek serde_json statt mit einem eigenen Parser; dadurch werden auch maskierte Zeichen und verschachtelte Felder richtig behandelt.

## [1.1.5] - 2026-12-04

### English

#### Added
- Every release file comes with a build provenance attestation, verifiable with `gh attestation verify`.

#### Changed
- Updated third-party components: windows-sys 0.101.0.

### Deutsch

#### Neu
- Jede Release-Datei hat einen Herkunftsnachweis, prüfbar mit `gh attestation verify`.

#### Geändert
- Fremdkomponenten aktualisiert: windows-sys 0.101.0.

## [1.1.4] - 2026-11-24

### English

#### Added
- Release packages and the setup include the licenses of all third-party components in `THIRD-PARTY-LICENSES.txt`.

### Deutsch

#### Neu
- Release-Pakete und Setup enthalten die Lizenzen aller Fremdkomponenten in `THIRD-PARTY-LICENSES.txt`.

## [1.1.3] - 2026-11-01

### English

#### Fixed
- The setup shows the TrayReveal icon instead of the generic installer icon.

### Deutsch

#### Behoben
- Das Setup zeigt das TrayReveal-Icon statt des allgemeinen Installer-Icons.

## [1.1.2] - 2026-10-31

### English

#### Fixed
- The hint in the exception list now speaks of marked apps instead of checked icons, matching the red cross.

### Deutsch

#### Behoben
- Der Hinweis in der Ausnahmeliste spricht jetzt von markierten Apps statt von angehakten Icons, passend zum roten X.

## [1.1.1] - 2026-10-31

### English

#### Changed
- Release notes now come from this changelog in English and German.

#### Fixed
- Notifications show a sharp logo instead of the scaled-up tray icon.

### Deutsch

#### Geändert
- Die Release-Notizen kommen jetzt auf Englisch und Deutsch aus diesem Changelog.

#### Behoben
- Hinweise zeigen ein scharfes Logo statt des hochskalierten Tray-Icons.

## [1.1.0] - 2026-10-30

### English

#### Added
- Installer (`…-setup.exe`) for the current user or all users, with Start menu entry, optional autostart and the usual silent installation parameters; the portable ZIP is still available.
- The exception list shows the icon of each app.
- **Undo last change** reverts the last action from the menu (mode, show/hide all, exceptions).
- Optional update check: once a day TrayReveal asks GitHub for the latest release and announces a new version with a notification and a menu item that opens the release page. Nothing is downloaded or installed automatically; it can be turned off in the menu.
- Five new texts in all 51 languages.

#### Changed
- Exceptions are marked with a red cross over the app icon instead of a check mark.

### Deutsch

#### Neu
- Installer (`…-setup.exe`) für den aktuellen Benutzer oder alle Benutzer, mit Startmenü-Eintrag, optionalem Autostart und den üblichen Parametern für eine stille Installation; das portable ZIP gibt es weiterhin.
- Die Ausnahmeliste zeigt das Icon jeder App.
- **Letzte Änderung rückgängig machen** nimmt die letzte Aktion aus dem Menü zurück (Modus, alle ein-/ausblenden, Ausnahmen).
- Abschaltbare Update-Prüfung: Einmal täglich fragt TrayReveal bei GitHub nach dem neuesten Release und meldet eine neue Version mit einem Hinweis und einem Menüpunkt, der die Release-Seite öffnet. Es wird nichts automatisch heruntergeladen oder installiert; abschaltbar im Menü.
- Fünf neue Texte in allen 51 Sprachen.

#### Geändert
- Ausnahmen sind mit einem roten X über dem App-Icon markiert statt mit einem Haken.

## [1.0.0] - 2026-10-30

### English

#### Added
- 51 languages: the base languages of Windows, German dialects and a few fun languages. Translations were generated by Claude (AI); reviewed ones are listed in `LANGUAGES.md`.
- Right-to-left menus for Arabic and Hebrew.
- Missing texts fall back to a declared language (German for the dialects), otherwise to English.

#### Changed
- First stable release.
- New logo in green.

### Deutsch

#### Neu
- 51 Sprachen: die Basissprachen von Windows, deutsche Dialekte und einige Spaßsprachen. Die Übersetzungen wurden von Claude (KI) erzeugt; geprüfte stehen in `LANGUAGES.md`.
- Menüs von rechts nach links für Arabisch und Hebräisch.
- Fehlende Texte kommen aus einer festgelegten Rückfallsprache (Deutsch bei den Dialekten), sonst aus Englisch.

#### Geändert
- Erste stabile Version.
- Neues Logo in Grün.

## [0.3.0] - 2026-10-30

### English

#### Added
- Entries whose program has been missing for three days in a row are removed from the Windows tray settings.
- Apps with the same name are numbered in the exception list.

#### Fixed
- After an app update, the most recently changed older version decides whether the new one is shown; before, any visible older version won.

### Deutsch

#### Neu
- Einträge, deren Programm drei Tage am Stück fehlt, werden aus den Tray-Einstellungen von Windows entfernt.
- Gleichnamige Apps werden in der Ausnahmeliste durchnummeriert.

#### Behoben
- Nach einem App-Update entscheidet die zuletzt geänderte ältere Version, ob die neue eingeblendet wird; vorher gewann jede sichtbare ältere Version.

## [0.2.0] - 2026-10-30

### English

#### Added
- The menu follows the light or dark mode of the taskbar.

#### Fixed
- Unchecking an exception shows the app again.

### Deutsch

#### Neu
- Das Menü folgt dem hellen oder dunklen Modus der Taskleiste.

#### Behoben
- Wird der Haken einer Ausnahme entfernt, wird die App wieder eingeblendet.

## [0.1.0] - 2026-10-30

### English

#### Added
- First pre-release: tray app with the modes Off, Show new icons and Always show all icons, one-time show/hide all, exceptions, recognition of app updates, notifications, autostart and English and German texts.

### Deutsch

#### Neu
- Erste Vorabversion: Tray-App mit den Modi Aus, Neue Icons einblenden und Immer alle Icons einblenden, einmaligem Ein-/Ausblenden aller Icons, Ausnahmen, Erkennung von App-Updates, Hinweisen, Autostart sowie englischen und deutschen Texten.

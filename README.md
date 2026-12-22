<p align="center"><img src="ui/icon.png" width="140" alt="MovieLibrary-Logo"></p>

# MovieLibrary

MovieLibrary ist eine Film- und Serienbibliothek für Windows. Die App liest lokale Ordner und NAS-Freigaben (SMB) ein, lädt Metadaten und Cover von TMDB und spielt Filme und Serien mit dem eingebauten Player (mpv) ab.

Fertige Programme gibt es auf der [Releases-Seite](https://github.com/xNeophytex/MovieLibrary/releases): einen Installer und eine portable ZIP-Datei. Dieses Repository enthält den Quellcode; im Repository selbst liegen keine Programme.

## Download

- **Installer:** `MovieLibrary_0.6.0_x64-setup.exe` – installiert MovieLibrary für den aktuellen Benutzer (keine Adminrechte nötig), inklusive mpv und Startmenü-Eintrag.
- **Portable:** `MovieLibrary_0.6.0_portable_x64.zip` – entpacken und `MovieLibrary.exe` starten. Der Ordner `mpv` muss daneben liegen.

Voraussetzungen: Windows 10 oder 11 (64 Bit) und die WebView2-Runtime (bei Windows 11 vorinstalliert). Die Programme sind nicht code-signiert; Windows SmartScreen kann beim ersten Start warnen.

## Funktionen

- Filme und Serien aus mehreren lokalen Ordnern und NAS-Freigaben scannen – auch gleichzeitig; neue Dateien im Ordner werden automatisch erkannt
- Metadaten, Cover, Beschreibungen, Besetzung und Trailer von TMDB über einen eigenen API-Schlüssel (in den Einstellungen); die App funktioniert auch ohne TMDB
- Eingebauter Player auf Basis von mpv: Tonspuren, Untertitel (passende `.srt`-Dateien werden vorgeschlagen), Wiedergabegeschwindigkeit, Schlaf-Timer, Bild-in-Bild und Vollbild
- Filter nach Status, Genre, Jahr, Länge, Bewertung und Auflösung, Sortierung sowie Suche über Filme, Serien, Folgen, Schauspieler und Crew
- Favoriten, Merkzettel (Export als CSV oder Text), Verlauf, „Weiterschauen“ und „Heute neu“ für neu hinzugelegte Folgen
- Sammlungen (TMDB-Filmreihen), Kalender kommender Folgen, Altersfreigabe (FSK) pro Profil und Profile mit PIN
- Verwaltung: Speicherübersicht, größte Filme, doppelte Filme (Papierkorb oder endgültig löschen) und Liste fehlender Daten
- Backup und Wiederherstellung der Datenbank
- Sprache der Oberfläche: Deutsch, English oder Systemsprache (Standard: Deutsch auf deutschem Windows, sonst Englisch); neu geladene TMDB-Metadaten und Serienstatus folgen der gewählten Sprache (gespeicherte Metadaten behalten ihre Sprache; „Alle Metadaten neu laden“ holt sie in der neuen Sprache)
- Updates über GitHub-Releases: automatisch im Hintergrund oder manuell mit Hinweis und „Jetzt installieren“-Button (Einstellungen → Updates); die Updates sind nicht code-signiert. Bei der portablen Version installiert das Update eine neue Version für den aktuellen Benutzer – für eine portable Aktualisierung die neue ZIP-Datei entpacken.

## Technik

- **Backend:** Tauri 2 mit Rust, SQLite (rusqlite), mpv-Steuerung, SMB/UNC-Zugriff, TMDB
- **Oberfläche:** HTML, CSS und reines JavaScript in `ui/`, ohne Framework
- **Voraussetzungen zum Bauen:** Windows 10/11, WebView2-Runtime, Node.js, Rust mit MSVC-Toolchain und `mpv.exe`

## Schnellstart (Entwicklung)

1. Abhängigkeiten installieren: `npm install`
2. `mpv.exe` (Windows-Build von [mpv.io](https://mpv.io/installation/)) nach `portable/mpv/mpv.exe` legen
3. `npm run dev` startet die App im Entwicklungsmodus

## Bauen

1. Abhängigkeiten installieren: `npm install`
2. `mpv.exe` nach `portable/mpv/mpv.exe` legen. Die Datei wird in das Paket aufgenommen und für die Wiedergabe gebraucht.
3. Bauen:
   - `npm run build:installer` – erstellt den NSIS-Installer unter `src-tauri/target/release/bundle/nsis/`
   - `npm run build:portable` – erstellt die portable Exe `src-tauri/target/release/MovieLibrary.exe`
4. Tests: `cd src-tauri && cargo test`

Die Icons lassen sich mit `python scripts/gen-icons.py` neu erzeugen (benötigt Pillow). Quelle ist `src-tauri/icon-source.png`.

## Daten und Speicherorte

- Bibliothek, Einstellungen und Profile: `%APPDATA%\de.filme.app\library.db` (SQLite)
- Cover-Cache: `%APPDATA%\de.filme.app\cache`
- Die App-Kennung `de.filme.app` bleibt aus Kompatibilitätsgründen erhalten, damit vorhandene Daten und NAS-Zugangsdaten weiter funktionieren.
- Der TMDB-API-Schlüssel wird in der lokalen Datenbank gespeichert.

## Projektstruktur

- `src-tauri/src/` – Rust-Backend (Scanner, Datenbank, TMDB, Player, Netzwerk)
- `ui/` – Oberfläche (`index.html`, `app.js`, `i18n.js`, `styles.css`, `icon.png`)
- `scripts/` – Icon-Generator
- `portable/` – nicht im Repository (Build-Ausgaben, alte Installer und mpv)

## Lizenz

MIT – siehe [LICENSE](LICENSE).

<p align="center"><img src="ui/icon.png" width="140" alt="MovieLibrary logo"></p>

# MovieLibrary

**Choose language / Sprache wählen:** [<kbd>English</kbd>](#english) · [<kbd>Deutsch</kbd>](#deutsch)

## Screenshots

The screenshots show the English interface with a demo library (fictional titles and artwork) from version 0.6.0. · Die Screenshots zeigen die englische Oberfläche mit einer Demo-Bibliothek (fiktive Titel und Grafik) aus Version 0.6.0.

<table>
  <tr>
    <td><img src="screenshots/discover.png" alt="Discover with Continue Watching and Recently Added"></td>
    <td><img src="screenshots/movie-details.png" alt="Movie details with poster, overview and cast"></td>
  </tr>
  <tr>
    <td><img src="screenshots/series.png" alt="Show page with seasons and episodes"></td>
    <td><img src="screenshots/settings.png" alt="Settings with language and update options"></td>
  </tr>
</table>

## English

MovieLibrary is a movie and TV show library for Windows. The app scans local folders and NAS shares (SMB), loads metadata and posters from TMDB, and plays movies and shows in the built-in player (mpv).

The apps for Android phones/tablets and Fire TV are in [xNeophytex/MovieLibrary-Android](https://github.com/xNeophytex/MovieLibrary-Android).

Ready-to-use builds are available on the [Releases page](https://github.com/xNeophytex/MovieLibrary/releases): an installer and a portable ZIP file. This repository contains the source code; the repository itself does not include any programs.

### Download

- **Installer:** `MovieLibrary_0.7.0_x64-setup.exe` – installs MovieLibrary for the current user (no admin rights needed), including mpv and a Start menu entry.
- **Portable:** `MovieLibrary_0.7.0_portable_x64.zip` – unpack and start `MovieLibrary.exe`. The `mpv` folder must be next to it.

Requirements: Windows 10 or 11 (64-bit) and the WebView2 runtime (preinstalled on Windows 11). The programs are not code-signed; Windows SmartScreen may warn on first start.

### Features

- Scan movies and shows from several local folders and NAS shares – at the same time; new files in a folder are detected automatically
- Find SMB devices on the local network (NetBIOS and WS-Discovery): in the source dialog, click "Search network", pick a device and enter user name and password; share names can be loaded automatically
- Metadata, posters, descriptions, cast and trailers from TMDB with your own API key (in Settings); the app also works without TMDB
- Built-in player based on mpv: audio tracks, subtitles (matching `.srt` files are suggested), playback speed, sleep timer, picture-in-picture and fullscreen
- Filters for status, genre, year, runtime, rating and resolution, sorting, and search across movies, shows, episodes, actors and crew
- My Lists with categories, favorites, watchlist (export as CSV or text), recently added and history; custom categories (own lists of movies and shows per profile) are created, renamed and deleted in Settings and shown in "My Lists" as list or tiles; "Continue Watching" and "New Today" for newly added episodes
- Settings via the gear icon left of the profile in the sidebar (no longer in the main menu)
- Collections (TMDB movie series), calendar of upcoming episodes, age rating (FSK) per profile and profiles with PIN
- Management: storage overview, largest movies, duplicate movies (recycle bin or permanent delete) and a list of missing data
- Backup and restore of the database
- Interface language: German, English or system language (default: German on German Windows, otherwise English); newly loaded TMDB metadata and show status follow the chosen language (stored metadata keeps its language; "Reload all metadata" fetches it in the new language)
- Updates via GitHub releases: automatically in the background or manually with a notice and an "Install now" button (Settings → Updates); the updates are not code-signed. For the portable version, an update installs a new version for the current user – for a portable update, unpack the new ZIP file.

### Technology

- **Backend:** Tauri 2 with Rust, SQLite (rusqlite), mpv control, SMB/UNC access, TMDB
- **Interface:** HTML, CSS and plain JavaScript in `ui/`, no framework
- **Requirements to build:** Windows 10/11, WebView2 runtime, Node.js, Rust with MSVC toolchain and `mpv.exe`

### Quick start (development)

1. Install dependencies: `npm install`
2. Put `mpv.exe` (Windows build from [mpv.io](https://mpv.io/installation/)) at `portable/mpv/mpv.exe`
3. `npm run dev` starts the app in development mode

### Build

1. Install dependencies: `npm install`
2. Put `mpv.exe` at `portable/mpv/mpv.exe`. The file is included in the package and required for playback.
3. Build:
   - `npm run build:installer` – creates the NSIS installer under `src-tauri/target/release/bundle/nsis/`
   - `npm run build:portable` – creates the portable executable `src-tauri/target/release/MovieLibrary.exe`
4. Tests: `cd src-tauri && cargo test`

The icons can be regenerated with `python scripts/gen-icons.py` (requires Pillow). The source is `src-tauri/icon-source.png`.

### Data and storage locations

- Library, settings and profiles: `%APPDATA%\de.filme.app\library.db` (SQLite)
- Poster cache: `%APPDATA%\de.filme.app\cache`
- The app identifier `de.filme.app` is kept for compatibility so existing data and NAS credentials keep working.
- The TMDB API key is stored in the local database.

### Project structure

- `src-tauri/src/` – Rust backend (scanner, database, TMDB, player, network)
- `ui/` – interface (`index.html`, `app.js`, `i18n.js`, `styles.css`, `icon.png`)
- `scripts/` – icon generator
- `screenshots/` – screenshots of the English interface (demo library)
- `portable/` – not in the repository (build outputs, old installers and mpv)

### License

MIT – see [LICENSE](LICENSE).

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20me-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/xneophytex)

---

## Deutsch

MovieLibrary ist eine Film- und Serienbibliothek für Windows. Die App liest lokale Ordner und NAS-Freigaben (SMB) ein, lädt Metadaten und Cover von TMDB und spielt Filme und Serien mit dem eingebauten Player (mpv) ab.

Die Apps für Android-Handys/Tablets und Fire TV gibt es in [xNeophytex/MovieLibrary-Android](https://github.com/xNeophytex/MovieLibrary-Android).

Fertige Programme gibt es auf der [Releases-Seite](https://github.com/xNeophytex/MovieLibrary/releases): einen Installer und eine portable ZIP-Datei. Dieses Repository enthält den Quellcode; im Repository selbst liegen keine Programme.

### Download

- **Installer:** `MovieLibrary_0.7.0_x64-setup.exe` – installiert MovieLibrary für den aktuellen Benutzer (keine Adminrechte nötig), inklusive mpv und Startmenü-Eintrag.
- **Portable:** `MovieLibrary_0.7.0_portable_x64.zip` – entpacken und `MovieLibrary.exe` starten. Der Ordner `mpv` muss daneben liegen.

Voraussetzungen: Windows 10 oder 11 (64 Bit) und die WebView2-Runtime (bei Windows 11 vorinstalliert). Die Programme sind nicht code-signiert; Windows SmartScreen kann beim ersten Start warnen.

### Funktionen

- Filme und Serien aus mehreren lokalen Ordnern und NAS-Freigaben scannen – auch gleichzeitig; neue Dateien im Ordner werden automatisch erkannt
- SMB-Geräte im lokalen Netzwerk finden (NetBIOS und WS-Discovery): im Quellen-Dialog auf „Im Netzwerk suchen“ klicken, Gerät auswählen und Benutzername/Passwort eingeben; Freigaben lassen sich automatisch laden
- Metadaten, Cover, Beschreibungen, Besetzung und Trailer von TMDB über einen eigenen API-Schlüssel (in den Einstellungen); die App funktioniert auch ohne TMDB
- Eingebauter Player auf Basis von mpv: Tonspuren, Untertitel (passende `.srt`-Dateien werden vorgeschlagen), Wiedergabegeschwindigkeit, Schlaf-Timer, Bild-in-Bild und Vollbild
- Filter nach Status, Genre, Jahr, Länge, Bewertung und Auflösung, Sortierung sowie Suche über Filme, Serien, Folgen, Schauspieler und Crew
- Meine Listen mit Kategorien, Favoriten, Merkzettel (Export als CSV oder Text), Neu hinzugekommen und Verlauf; eigene Kategorien (eigene Listen mit Filmen und Serien pro Profil) werden in den Einstellungen angelegt, umbenannt und gelöscht und in „Meine Listen“ als Liste oder Kacheln angezeigt; „Weiterschauen“ und „Heute neu“ für neu hinzugelegte Folgen
- Einstellungen über das Zahnrad links neben dem Profil in der Seitenleiste (nicht mehr im Hauptmenü)
- Sammlungen (TMDB-Filmreihen), Kalender kommender Folgen, Altersfreigabe (FSK) pro Profil und Profile mit PIN
- Verwaltung: Speicherübersicht, größte Filme, doppelte Filme (Papierkorb oder endgültig löschen) und Liste fehlender Daten
- Backup und Wiederherstellung der Datenbank
- Sprache der Oberfläche: Deutsch, English oder Systemsprache (Standard: Deutsch auf deutschem Windows, sonst Englisch); neu geladene TMDB-Metadaten und Serienstatus folgen der gewählten Sprache (gespeicherte Metadaten behalten ihre Sprache; „Alle Metadaten neu laden“ holt sie in der neuen Sprache)
- Updates über GitHub-Releases: automatisch im Hintergrund oder manuell mit Hinweis und „Jetzt installieren“-Button (Einstellungen → Updates); die Updates sind nicht code-signiert. Bei der portablen Version installiert das Update eine neue Version für den aktuellen Benutzer – für eine portable Aktualisierung die neue ZIP-Datei entpacken.

### Technik

- **Backend:** Tauri 2 mit Rust, SQLite (rusqlite), mpv-Steuerung, SMB/UNC-Zugriff, TMDB
- **Oberfläche:** HTML, CSS und reines JavaScript in `ui/`, ohne Framework
- **Voraussetzungen zum Bauen:** Windows 10/11, WebView2-Runtime, Node.js, Rust mit MSVC-Toolchain und `mpv.exe`

### Schnellstart (Entwicklung)

1. Abhängigkeiten installieren: `npm install`
2. `mpv.exe` (Windows-Build von [mpv.io](https://mpv.io/installation/)) nach `portable/mpv/mpv.exe` legen
3. `npm run dev` startet die App im Entwicklungsmodus

### Bauen

1. Abhängigkeiten installieren: `npm install`
2. `mpv.exe` nach `portable/mpv/mpv.exe` legen. Die Datei wird in das Paket aufgenommen und für die Wiedergabe gebraucht.
3. Bauen:
   - `npm run build:installer` – erstellt den NSIS-Installer unter `src-tauri/target/release/bundle/nsis/`
   - `npm run build:portable` – erstellt die portable Exe `src-tauri/target/release/MovieLibrary.exe`
4. Tests: `cd src-tauri && cargo test`

Die Icons lassen sich mit `python scripts/gen-icons.py` neu erzeugen (benötigt Pillow). Quelle ist `src-tauri/icon-source.png`.

### Daten und Speicherorte

- Bibliothek, Einstellungen und Profile: `%APPDATA%\de.filme.app\library.db` (SQLite)
- Cover-Cache: `%APPDATA%\de.filme.app\cache`
- Die App-Kennung `de.filme.app` bleibt aus Kompatibilitätsgründen erhalten, damit vorhandene Daten und NAS-Zugangsdaten weiter funktionieren.
- Der TMDB-API-Schlüssel wird in der lokalen Datenbank gespeichert.

### Projektstruktur

- `src-tauri/src/` – Rust-Backend (Scanner, Datenbank, TMDB, Player, Netzwerk)
- `ui/` – Oberfläche (`index.html`, `app.js`, `i18n.js`, `styles.css`, `icon.png`)
- `scripts/` – Icon-Generator
- `screenshots/` – Screenshots der englischen Oberfläche (Demo-Bibliothek)
- `portable/` – nicht im Repository (Build-Ausgaben, alte Installer und mpv)

### Lizenz

MIT – siehe [LICENSE](LICENSE).

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20me-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/xneophytex)

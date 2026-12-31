/* MovieLibrary – Sprachumschaltung (Deutsch / English / Systemsprache).
   Die Oberfläche bleibt deutsch geschrieben; diese Datei übersetzt Textknoten und
   Attribute (placeholder, title, aria-label, alt) im DOM, auch nachträglich eingefügte.
   Neue Texte werden über einen MutationObserver erfasst, die Sprache lässt sich jederzeit wechseln. */
(function (root) {
  'use strict';

  const SETTINGS = ['system', 'de', 'en'];

  // ---------- Wörterbuch Deutsch → Englisch (exakte Treffer) ----------
  const EN = {
    // Navigation / Rahmen
    'Deine Mediathek': 'Your media library',
    'Hauptmenü': 'Main menu',
    'Entdecken': 'Discover',
    'Filme': 'Movies',
    'Serien': 'Shows',
    'Folgen': 'Episodes',
    'Sammlungen': 'Collections',
    'Kalender': 'Calendar',
    'Meine Listen': 'My Lists',
    'Einstellungen': 'Settings',
    'Profil': 'Profile',
    'Nutzerprofil': 'User profile',
    'Aktualisieren': 'Refresh',
    'Speicherorte neu einlesen': 'Reload locations',
    'Filme, Serien, Folgen, Schauspieler …': 'Movies, shows, episodes, actors …',
    'Filme, Serien, Folgen und Schauspieler durchsuchen': 'Search movies, shows, episodes and actors',
    'Zurück': 'Back',
    '‹ Zurück': '‹ Back',
    '‹ Zurück zu Serien': '‹ Back to shows',
    'Schließen': 'Close',
    'Abbrechen': 'Cancel',
    'Speichern': 'Save',
    'Entfernen': 'Remove',
    'Löschen': 'Delete',
    'Wählen': 'Select',
    'Anlegen': 'Create',
    'Umbenennen': 'Rename',
    'Bearbeiten': 'Edit',
    'Öffnen': 'Open',
    'Übernehmen': 'Use',
    'Suchen': 'Search',
    'Suche': 'Search',
    'OK': 'OK',
    'Details': 'Details',
    'Anzeigen': 'Show',
    'Wird geladen …': 'Loading …',
    'Wird gesucht …': 'Searching …',
    'Bitte warten …': 'Please wait …',
    'von TMDB': 'from TMDB',
    'Fehlt': 'Missing',
    'Fehlend': 'Missing',

    // Player
    'Player': 'Player',
    'Player schließen': 'Close player',
    'Film-Details': 'Movie details',
    'Abspielen': 'Play',
    'Abspielen / Pause': 'Play / Pause',
    'Abspielen oder Pause': 'Play or pause',
    'Nicht in der Bibliothek': 'Not in your library',
    'Empfehlungen werden geladen …': 'Loading recommendations …',
    'Die heruntergeladene Datei ist unvollständig.': 'The downloaded file is incomplete.',
    'Abmelden': 'Sign out',
    'Datei': 'File',
    'Folge': 'Episode',
    'Freigabe': 'Share',
    'Speicherort': 'Location',
    'Tag': 'Day',
    'Teil': 'Part',
    'Teile': 'Parts',
    'Titel': 'Title',
    'Abspielposition': 'Playback position',
    '10 Sekunden zurück': 'Back 10 seconds',
    '10 Sekunden vor': 'Forward 10 seconds',
    'Vorherige Folge': 'Previous episode',
    'Nächste Folge': 'Next episode',
    'Tonspur': 'Audio track',
    'Ton': 'Audio',
    'Ton an/aus': 'Sound on/off',
    'Ton an oder aus': 'Sound on or off',
    'Untertitel': 'Subtitles',
    'Untertitel: Aus': 'Subtitles: Off',
    'Lautstärke': 'Volume',
    'Wiedergabegeschwindigkeit': 'Playback speed',
    'Tempo: 0,5×': 'Speed: 0.5×',
    'Tempo: 0,75×': 'Speed: 0.75×',
    'Tempo: 1×': 'Speed: 1×',
    'Tempo: 1,25×': 'Speed: 1.25×',
    'Tempo: 1,5×': 'Speed: 1.5×',
    'Tempo: 1,75×': 'Speed: 1.75×',
    'Tempo: 2×': 'Speed: 2×',
    'Schlaf-Timer': 'Sleep timer',
    'Timer: Aus': 'Timer: Off',
    'Timer: 15 Min.': 'Timer: 15 min',
    'Timer: 30 Min.': 'Timer: 30 min',
    'Timer: 45 Min.': 'Timer: 45 min',
    'Timer: 60 Min.': 'Timer: 60 min',
    'Timer: Nach dieser Folge': 'Timer: After this episode',
    'Bild-in-Bild': 'Picture-in-Picture',
    'Vollbild': 'Fullscreen',
    'Vollbild (F)': 'Fullscreen (F)',
    'Passende Untertitel gefunden:': 'Matching subtitles found:',
    'Schlaf-Timer: Wiedergabe stoppt nach dieser Folge.': 'Sleep timer: playback stops after this episode.',
    'Schlaf-Timer: Wiedergabe pausiert.': 'Sleep timer: playback paused.',
    'Schlaf-Timer: Wiedergabe beendet.': 'Sleep timer: playback stopped.',
    'Der Player (mpv) fehlt. Lege mpv.exe unter portable\\mpv\\mpv.exe ab.': 'The player (mpv) is missing. Put mpv.exe in portable\\mpv\\mpv.exe.',

    // Listen / Status
    'Alle': 'All',
    'Ungesehen': 'Unwatched',
    'Angefangen': 'In Progress',
    'Gesehen': 'Watched',
    'Favorit': 'Favorite',
    'Favoriten': 'Favorites',
    'Merkzettel': 'Watchlist',
    'Neu hinzugekommen': 'Recently Added',
    'Verlauf': 'History',
    'Favoriten, Merkzettel, Neuzugänge und Verlauf': 'Favorites, watchlist, new arrivals and history',
    'Kategorien, Favoriten, Merkzettel, Neuzugänge und Verlauf': 'Categories, favorites, watchlist, new arrivals and history',
    'Weiterschauen': 'Continue Watching',
    'Heute neu': 'New Today',
    'Zuletzt hinzugefügt': 'Recently Added',
    'Suchergebnisse': 'Search results',
    'Fortschritt zurücksetzen': 'Reset progress',
    'Weiter': 'Continue',
    'Nochmal': 'Play again',
    'Gemerkt': 'On watchlist',
    'Merken': 'Add to watchlist',
    'Weiter ab': 'Resume from',
    'Trailer': 'Trailer',
    '▶ Trailer': '▶ Trailer',
    'Specials': 'Specials',
    'Besetzung': 'Cast',
    'Besetzung:': 'Cast:',
    'Regie:': 'Director:',
    'Erstellt von:': 'Created by:',

    // Entdecken / leer
    'Deine Film-Bibliothek ist leer': 'Your movie library is empty',
    'Füge einen Ordner mit Filmen und Serien hinzu – oder verbinde deinen NAS im Netzwerk. Die App erkennt Titel, Staffeln, Folgen und Cover automatisch.':
      'Add a folder with movies and shows – or connect your NAS on the network. The app detects titles, seasons, episodes and posters automatically.',
    'Metadaten (Cover, Beschreibungen) kommen auf Wunsch von TMDB. Den kostenlosen Schlüssel trägst du in den Einstellungen ein.':
      'Metadata (posters, descriptions) comes from TMDB on request. You can enter the free key in the settings.',
    'Ordner hinzufügen': 'Add folder',
    'NAS verbinden': 'Connect NAS',
    'Noch keine Filme gefunden.': 'No movies found yet.',
    'Keine Videos gefunden': 'No videos found',
    'In deinen Speicherorten wurden noch keine Filme oder Serien gefunden. Prüfe die Ordner oder aktualisiere die Bibliothek.':
      'No movies or shows were found in your locations yet. Check the folders or refresh the library.',
    'Speicherorte': 'Locations',
    'Überrasch mich': '🎲 Surprise me',
    '🎲 Überrasch mich': '🎲 Surprise me',
    'Einen zufälligen Film öffnen': 'Open a random movie',
    '🎲 Zufällige Serie': '🎲 Random show',
    'Eine zufällige Serie öffnen': 'Open a random show',
    '🎲 Zufällige Folge': '🎲 Random episode',
    'Nichts gefunden. Prüfe die Schreibweise.': 'Nothing found. Check the spelling.',
    'Nichts gefunden': 'Nothing found',
    'Keine Filme oder Serien gefunden.': 'No movies or shows found.',
    'Noch keine Filme': 'No movies yet',
    'Füge einen Ordner oder NAS hinzu. Filme werden automatisch erkannt.': 'Add a folder or NAS. Movies are detected automatically.',
    'Keine Filme gefunden. Prüfe Suche oder Filter.': 'No movies found. Check the search or filters.',
    'Noch keine Serien': 'No shows yet',
    'Serien werden an Namen wie': 'Shows are detected by names like',
    'erkannt. Lege deine Folgen in Ordnern wie „Dark/Staffel 1/“ ab.': '. Put your episodes in folders like “Dark/Season 1/”.',
    'Keine Serien gefunden. Prüfe Suche oder Filter.': 'No shows found. Check the search or filters.',
    'Serie wird geladen …': 'Loading show …',
    'S01E01': 'S01E01',
    'Film': 'Movie',
    'Serie': 'Show',
    'Filmreihen aus deiner Bibliothek': 'Movie series from your library',
    'Noch keine Sammlungen': 'No collections yet',
    'Filmreihen wie die Matrix-Sammlung werden automatisch über TMDB gruppiert, sobald die Metadaten geladen sind.':
      'Movie series like the Matrix collection are grouped automatically via TMDB once the metadata is loaded.',

    // Filter
    'Nach Status filtern (gesehen oder ungesehen)': 'Filter by status (watched or unwatched)',
    'Nach Genre filtern': 'Filter by genre',
    'Nach Jahr filtern': 'Filter by year',
    'Nach Länge filtern': 'Filter by runtime',
    'Nach Bewertung filtern': 'Filter by rating',
    'Nach Auflösung filtern': 'Filter by resolution',
    'Sortierung': 'Sort order',
    'Alle Genres': 'All genres',
    'Alle Jahre': 'All years',
    'Alle Längen': 'All runtimes',
    'Unter 90 Min.': 'Under 90 min',
    '90 bis 119 Min.': '90 to 119 min',
    '120 bis 149 Min.': '120 to 149 min',
    'Ab 150 Min.': '150 min and up',
    'Alle Bewertungen': 'All ratings',
    'Ab 8 Sternen': '8 stars and up',
    'Ab 7 Sternen': '7 stars and up',
    'Ab 6 Sternen': '6 stars and up',
    'Ohne Bewertung': 'No rating',
    'Alle Auflösungen': 'All resolutions',
    'SD / Sonstiges': 'SD / Other',
    'Sortierung: Titel': 'Sort: Title',
    'Sortierung: Jahr': 'Sort: Year',
    'Sortierung: Bewertung': 'Sort: Rating',
    'Sortierung: Dauer': 'Sort: Runtime',
    'Sortierung: Zuletzt hinzugefügt': 'Sort: Recently added',
    'Sortierung: Zuletzt gesehen': 'Sort: Recently watched',
    'Filter zurücksetzen': 'Reset filters',
    'Ansicht': 'View',
    'Karten-Ansicht': 'Card view',
    'Kompakte Liste': 'Compact list',

    // Profile
    'Nutzerprofile': 'User profiles',
    'Jedes Profil hat eigenen Fortschritt, Verlauf, Favoriten, Merkzettel, eigene Kategorien, Wiedergabegeschwindigkeit und Merkposition. Mit einer PIN (4 bis 8 Ziffern) lässt sich ein Profil schützen. Über die Altersfreigabe (FSK) siehst du in einem Profil nur Titel bis zur gewählten Freigabe; Titel ohne bekannte Freigabe werden dann ausgeblendet.':
      'Each profile has its own progress, history, favorites, watchlist, categories, playback speed and resume position. A PIN (4 to 8 digits) protects a profile. With an age rating (FSK), a profile only shows titles up to the selected rating; titles without a known rating are hidden.',
    'Aktiv': 'Active',
    'Mit PIN geschützt': 'Protected by PIN',
    'Altersfreigabe: nur Titel bis FSK': 'Age rating: only titles up to FSK',
    'Alle Altersfreigaben': 'All age ratings',
    'Nur Titel bis zu dieser Altersfreigabe anzeigen': 'Only show titles up to this age rating',
    'PIN setzen': 'Set PIN',
    'PIN ändern': 'Change PIN',
    'PIN entfernen': 'Remove PIN',
    'Standard-Profil wird angelegt …': 'Creating default profile …',
    'Neues Profil, z. B. Familie': 'New profile, e.g. Family',
    'Neuer Name für das Profil:': 'New name for the profile:',
    'Profil umbenannt.': 'Profile renamed.',
    'Profil löschen?': 'Delete profile?',
    'Bitte einen Namen für das neue Profil angeben.': 'Please enter a name for the new profile.',
    'Altersfreigabe aufgehoben.': 'Age rating removed.',
    'PIN': 'PIN',
    'Neue PIN': 'New PIN',
    'Aktuelle PIN': 'Current PIN',
    'Neue PIN (4 bis 8 Ziffern)': 'New PIN (4 to 8 digits)',
    'PIN eingeben': 'Enter PIN',
    'Entsperren': 'Unlock',
    'PIN speichern': 'Save PIN',
    'PIN ist falsch.': 'PIN is incorrect.',
    'Die PIN muss aus 4 bis 8 Ziffern bestehen.': 'The PIN must have 4 to 8 digits.',
    'Die neue PIN muss aus 4 bis 8 Ziffern bestehen.': 'The new PIN must have 4 to 8 digits.',
    'Serie als gesehen markiert.': 'Show marked as watched.',
    'Staffel als gesehen markiert.': 'Season marked as watched.',
    'Serie als ungesehen markiert.': 'Show marked as unwatched.',
    'Staffel als ungesehen markiert.': 'Season marked as unwatched.',
    'Fortschritt zurückgesetzt.': 'Progress reset.',

    // Einstellungen
    'Allgemein': 'General',
    'Verwaltung': 'Management',
    'Wiedergabe, Profile, Kategorien, Metadaten und Daten': 'Playback, profiles, categories, metadata and data',
    'Ordner und NAS verwalten': 'Manage folders and NAS',
    'Speicher, größte und doppelte Filme': 'Storage, largest and duplicate movies',
    'Seite beim Öffnen': 'Page on startup',
    'Wiedergabe & Ansicht': 'Playback & view',
    'Ansicht für Filme und Serien': 'View for movies and shows',
    'Karten (Grid)': 'Cards (grid)',
    'Kompakte Liste (Einstellungen)': 'Compact list',
    'Nächste Folge automatisch starten': 'Start the next episode automatically',
    'Nächste Folge startet automatisch.': 'The next episode starts automatically.',
    'Nächste Folge startet nicht mehr automatisch.': 'The next episode no longer starts automatically.',
    'Beim Öffnen im Vollbild starten': 'Start in fullscreen',
    'Beim Öffnen wird im Vollbild gestartet.': 'The app starts in fullscreen.',
    'Vollbild beim Öffnen ausgeschaltet.': 'Fullscreen on startup turned off.',
    'Bibliothek beim Öffnen neu einlesen': 'Reload library on startup',
    'Bibliothek wird beim Öffnen aktualisiert.': 'The library is refreshed on startup.',
    'Bibliothek wird beim Öffnen nicht automatisch aktualisiert.': 'The library is not refreshed automatically on startup.',
    'Neue Dateien werden zusätzlich automatisch erkannt: Die App überwacht die eingeschalteten Ordner und liest sie bei Änderungen neu ein.':
      'New files are also detected automatically: the app watches the enabled folders and reloads them when they change.',
    'Startseite gespeichert.': 'Start page saved.',
    'Metadaten von TMDB': 'Metadata from TMDB',
    'Metadaten ändern': 'Edit metadata',
    'TMDB-Eintrag wählen': 'Choose TMDB entry',
    'Cover, Beschreibungen, Jahre, Genres, Folgenamen, Trailer sowie Besetzung und Regie kommen von TMDB (The Movie Database). Dafür brauchst du einen kostenlosen API-Schlüssel.':
      'Posters, descriptions, years, genres, episode names, trailers as well as cast and crew come from TMDB (The Movie Database). You need a free API key for that.',
    'API-Schlüssel': 'API key',
    'TMDB-API-Schlüssel (v3) oder Lesetoken (v4)': 'TMDB API key (v3) or read token (v4)',
    'Den Schlüssel bekommst du kostenlos auf themoviedb.org (Einstellungen → API). Ohne Schlüssel bleiben Dateiname und Farbverlauf.':
      'You can get the key for free at themoviedb.org (Settings → API). Without a key, the file name and color gradient remain.',
    'Schlüssel prüfen': 'Check key',
    'Jetzt Metadaten laden': 'Load metadata now',
    'Alle Metadaten neu laden': 'Reload all metadata',
    'Lädt Metadaten, Trailer und Besetzung für alle Titel neu von TMDB': 'Reloads metadata, trailers and cast for all titles from TMDB',
    'Nach dem Aktualisieren automatisch Metadaten laden': 'Load metadata automatically after refreshing',
    'Metadaten und Bilder von TMDB. Gefundene Titel werden zur Suche an TMDB gesendet.': 'Metadata and images from TMDB. Found titles are sent to TMDB for the search.',
    'Schlüssel gespeichert.': 'Key saved.',
    'Schlüssel entfernt.': 'Key removed.',
    'Bitte zuerst einen Schlüssel eingeben.': 'Please enter a key first.',
    'Der Schlüssel funktioniert.': 'The key works.',
    'Metadaten werden neu geladen …': 'Reloading metadata …',
    'Metadaten übernommen.': 'Metadata applied.',
    'Metadaten entfernt.': 'Metadata removed.',
    'Bibliothek': 'Library',
    'Prüfe die Liste und ergänze die fehlenden Daten.': 'Check the list and fill in the missing data.',
    'Fehlende Daten öffnen': 'Open missing metadata',
    'Jetzt aktualisieren': 'Refresh now',
    'Speicherorte verwalten': 'Manage locations',
    'Beim Aktualisieren werden alle eingeschalteten Speicherorte neu gelesen. Neue Dateien erscheinen automatisch, gelöschte verschwinden. Deine Favoriten und Fortschritte bleiben erhalten.':
      'Refreshing reloads all enabled locations. New files appear automatically, deleted ones disappear. Your favorites and progress are kept.',
    'Der eingebaute Player (mpv) ist bereit. Er spielt alle gängigen Formate – auch MKV, H.265, AVI und DTS-Ton.':
      'The built-in player (mpv) is ready. It plays all common formats – including MKV, H.265, AVI and DTS audio.',
    'Der Player (mpv) wurde nicht gefunden.': 'The player (mpv) was not found.',
    'Lege': 'Put',
    'unter': 'in',
    'neben die MovieLibrary.exe ab.': 'next to MovieLibrary.exe.',
    'Tastenkürzel im Player: Leertaste = Pause, ← / → = 10 Sekunden zurück/vor, ↑ / ↓ = Lautstärke, M = Ton an/aus, F / F11 = Vollbild, P = Bild-in-Bild, Esc = Player schließen. Gewählte Tonspur und Untertitel werden pro Film bzw. Serie gemerkt. Die Wiedergabegeschwindigkeit (0,5× bis 2×) stellst du in der Steuerleiste ein; sie wird pro Profil gemerkt. Der Schlaf-Timer findest du ebenfalls in der Steuerleiste (Minuten oder „Nach dieser Folge“).':
      'Player shortcuts: Space = pause, ← / → = 10 seconds back/forward, ↑ / ↓ = volume, M = sound on/off, F / F11 = fullscreen, P = Picture-in-Picture, Esc = close player. The selected audio track and subtitles are remembered per movie or show. You can set the playback speed (0.5× to 2×) in the control bar; it is remembered per profile. The sleep timer is also in the control bar (minutes or “After this episode”).',
    'Daten & Speicher': 'Data & storage',
    'Verlauf & Fortschritt löschen': 'Delete history & progress',
    'Favoriten löschen': 'Delete favorites',
    'Bilder neu laden': 'Reload images',
    'Bibliothek zurücksetzen': 'Reset library',
    '„Bilder neu laden“ entfernt Cover, Beschreibungen und Folgenbilder; sie werden beim nächsten Metadaten-Lauf neu geladen. Eigene Cover bleiben erhalten. „Bibliothek zurücksetzen“ entfernt alle Speicherorte, Favoriten, Profile-Daten und den Verlauf – deine Dateien bleiben unberührt.':
      '“Reload images” removes posters, descriptions and episode images; they are reloaded on the next metadata run. Custom covers are kept. “Reset library” removes all locations, favorites, profile data and history – your files stay untouched.',
    'Sichere Fortschritt, Profile, Favoriten, Merkzettel, Speicherorte und Einstellungen in einer Datei und stelle sie daraus wieder her.':
      'Save progress, profiles, favorites, watchlist, locations and settings to a file and restore them from it.',
    'Backup speichern': 'Save backup',
    'Backup wiederherstellen': 'Restore backup',
    'Backup wiederherstellen?': 'Restore backup?',
    'Alle aktuellen Daten (Bibliothek, Fortschritt, Profile, Merkzettel, Einstellungen) werden durch das Backup ersetzt. Vorher wird automatisch eine Sicherung im Datenordner abgelegt.':
      'All current data (library, progress, profiles, watchlist, settings) is replaced by the backup. A safety copy is saved in the data folder first.',
    'Wiederherstellen': 'Restore',
    'Backup wiederhergestellt.': 'Backup restored.',
    'Beim Wiederherstellen wird vorher automatisch eine Sicherung im Datenordner abgelegt (backup-vor-wiederherstellung.db).':
      'Before restoring, a safety copy is saved automatically in the data folder (backup-vor-wiederherstellung.db).',
    'Verlauf & Fortschritt löschen?': 'Delete history & progress?',
    'Alle Fortschritte, Wiedergabepositionen und der Verlauf des aktiven Profils werden gelöscht. Favoriten und Bibliothek bleiben erhalten.':
      'All progress, playback positions and the history of the active profile are deleted. Favorites and library are kept.',
    'Verlauf gelöscht.': 'History deleted.',
    'Favoriten löschen?': 'Delete favorites?',
    'Alle Filme und Serien des aktiven Profils werden aus den Favoriten entfernt.': 'All movies and shows of the active profile are removed from favorites.',
    'Favoriten gelöscht.': 'Favorites deleted.',
    'Bilder & Beschreibungen neu laden?': 'Reload images & descriptions?',
    'Cover, Beschreibungen und Folgenbilder werden gelöscht und beim nächsten Metadaten-Lauf neu von TMDB geladen.':
      'Posters, descriptions and episode images are deleted and reloaded from TMDB on the next metadata run.',
    'Neu laden': 'Reload',
    'Bilder werden beim nächsten Metadaten-Lauf neu geladen.': 'Images will be reloaded on the next metadata run.',
    'Bibliothek zurücksetzen?': 'Reset library?',
    'Alle Speicherorte, Favoriten, Fortschritte, Merkzettel und Metadaten werden aus der App entfernt. Deine Dateien auf dem Gerät oder NAS bleiben unberührt.':
      'All locations, favorites, progress, watchlist and metadata are removed from the app. Your files on the device or NAS stay untouched.',
    'Zurücksetzen': 'Reset',
    'Bibliothek zurückgesetzt.': 'Library reset.',

    // Sprache (neu)
    'Sprache': 'Language',
    'Sprache der Oberfläche': 'Interface language',
    'Systemsprache (Standard)': 'System language (default)',
    'Deutsch': 'German',
    '„Systemsprache“ übernimmt die Windows-Sprache. Bei anderen Sprachen als Deutsch wird Englisch verwendet. Metadaten von TMDB werden in der gewählten Sprache geladen.':
      '“System language” follows the Windows language. Languages other than German use English. TMDB metadata is loaded in the selected language.',
    'Sprache gespeichert.': 'Language saved.',

    // Updates (neu)
    'Updates': 'Updates',
    'Aktuelle Version:': 'Current version:',
    'Update-Verhalten': 'Update behavior',
    'Manuell: Hinweis anzeigen, Installation auf Klick': 'Manual: show a notice, install on click',
    'Automatisch: Updates im Hintergrund herunterladen und installieren': 'Automatic: download and install updates in the background',
    'Jetzt nach Updates suchen': 'Check for updates now',
    'Jetzt installieren': 'Install now',
    'Später': 'Later',
    'Suche nach Updates …': 'Checking for updates …',
    'Noch nicht geprüft.': 'Not checked yet.',
    'Du hast die neueste Version.': 'You have the latest version.',
    'Update-Verhalten gespeichert.': 'Update behavior saved.',
    'Die App prüft beim Start und danach regelmäßig, ob auf GitHub eine neue Version erschienen ist. Updates kommen von github.com/xNeophytex/MovieLibrary/releases.':
      'The app checks on startup and regularly afterwards whether a new version was published on GitHub. Updates come from github.com/xNeophytex/MovieLibrary/releases.',
    'Update wird heruntergeladen und installiert …': 'Downloading and installing update …',
    'Update wird installiert, die App startet neu …': 'Installing update, the app will restart …',

    // Listen
    'Noch keine Favoriten': 'No favorites yet',
    'Klicke auf das Herz bei einem Film oder einer Serie, um sie hier zu sammeln.': 'Click the heart on a movie or show to collect it here.',
    'Merkzettel ist leer': 'Watchlist is empty',
    'Merke dir Filme und Serien über „Merken“ im Detail, auf der Serienseite oder im Rechtsklick-Menü. Sie erscheinen dann hier.':
      'Save movies and shows with “Add to watchlist” in the details, on the show page or in the right-click menu. They appear here.',
    'Als CSV exportieren': 'Export as CSV',
    'Als Text exportieren': 'Export as text',
    'Merkzettel als CSV-Datei speichern': 'Save watchlist as CSV file',
    'Merkzettel als Textdatei speichern': 'Save watchlist as text file',
    'Heute': 'Today',
    'Gestern': 'Yesterday',
    'Keine neuen Einträge passen zur Suche.': 'No new entries match the search.',
    'Sobald Filme oder Serien gefunden werden, erscheinen sie hier mit Datum.': 'As soon as movies or shows are found, they appear here with a date.',
    'Verlauf leeren': 'Clear history',
    'Noch nichts gesehen': 'Nothing watched yet',
    'Sobald du einen Film oder eine Folge abspielst, erscheint sie hier – mit Fortschritt und letzter Position.':
      'As soon as you play a movie or an episode, it appears here – with progress and last position.',
    'Details öffnen': 'Open details',
    'Keine Titel gefunden': 'No titles found',

    // Suche
    'Tippe oben in das Suchfeld, um Filme, Serien, Folgen und Schauspieler zu finden.': 'Type in the search field above to find movies, shows, episodes and actors.',
    'Schauspieler & Crew': 'Cast & Crew',

    // Serienseite
    'Erstausstrahlung:': 'First aired:',
    'Zuletzt ausgestrahlt:': 'Last aired:',
    'Keine Beschreibung vorhanden. Über „Metadaten ändern“ kannst du den passenden TMDB-Eintrag wählen.':
      'No description available. With “Edit metadata” you can choose the matching TMDB entry.',
    'Keine Beschreibung vorhanden. Über „Metadaten ändern“ kannst du bei TMDB suchen.':
      'No description available. With “Edit metadata” you can search on TMDB.',
    'Serie als gesehen': 'Mark show as watched',
    'Serie zurücksetzen': 'Reset show',
    'Eigenes Cover wählen': 'Choose custom cover',
    'Eigenes Cover entfernen': 'Remove custom cover',
    'Eigenes Cover gesetzt.': 'Custom cover set.',
    'Eigenes Cover entfernt.': 'Custom cover removed.',
    'Cover wählen': 'Choose cover',
    'Staffel ungesehen': 'Mark season unwatched',
    'Staffel als gesehen': 'Mark season watched',
    'Serie öffnen': 'Open show',
    'Serienseite öffnen': 'Open show page',
    'Serie als gesehen markieren': 'Mark show as watched',
    'Als gesehen markieren': 'Mark as watched',
    'Als ungesehen markieren': 'Mark as unwatched',
    'Kein TMDB-Treffer – wähle den Eintrag von Hand oder setze ein eigenes Cover.': 'No TMDB match – choose the entry manually or set a custom cover.',
    'Extern öffnen': 'Open externally',
    'Im Explorer zeigen': 'Show in Explorer',
    'Kein Installationspaket': 'No installer',

    // Kontextmenü
    'Aus Favoriten entfernen': 'Remove from favorites',
    'Zu Favoriten hinzufügen': 'Add to favorites',
    'Vom Merkzettel entfernen': 'Remove from watchlist',
    'Auf den Merkzettel': 'Add to watchlist',
    'Nächste ungesehene Folge abspielen': 'Play next unwatched episode',

    // Kalender
    'Kommende Folgen laufender Serien laut TMDB': 'Upcoming episodes of running shows according to TMDB',
    'Metadaten aktualisieren': 'Refresh metadata',
    'Keine kommenden Folgen': 'No upcoming episodes',
    'Für Serien, die laut TMDB noch laufen, erscheinen hier die nächsten Ausstrahlungstermine. Lade die Metadaten, falls noch keine Termine bekannt sind.':
      'For shows that are still running according to TMDB, the next air dates appear here. Load the metadata if no dates are known yet.',
    'Noch nicht vorhanden': 'Not available yet',
    'Morgen': 'Tomorrow',

    // Fehlende Daten
    'Fehlende Daten': 'Missing Metadata',
    'Alle Titel sind vollständig': 'All titles are complete',
    'Alle Filme und Serien haben Metadaten, Beschreibung und Cover.': 'All movies and shows have metadata, description and poster.',
    'Metadaten neu laden': 'Reload metadata',
    'Alles vollständig': 'Everything complete',
    'Keine Metadaten': 'No metadata',
    'Keine Beschreibung': 'No description',
    'Kein Cover': 'No poster',

    // Speicherorte
    'Noch keine Speicherorte': 'No locations yet',
    'Füge lokale Ordner hinzu oder verbinde deinen NAS im Netzwerk (SMB). Die App liest alle Filme und Serien darin ein.':
      'Add local folders or connect your NAS on the network (SMB). The app reads all movies and shows in them.',
    'Lokal': 'Local',
    'NAS': 'NAS',
    'Eingeschaltet': 'Enabled',
    'Ausgeschaltet': 'Disabled',
    'Speicherort ein- oder ausschalten': 'Enable or disable location',
    'Nur dieser Ordner': 'This folder only',
    'Mit Unterordnern': 'Include subfolders',
    'Gelesen': 'Read',
    'Noch nicht gelesen': 'Not read yet',
    'Fehlende Dateien': 'Missing files',
    'Diese Filme und Folgen wurden früher gefunden, liegen aber nicht mehr auf der Platte. Sie erscheinen nicht mehr in Filme und Serien.':
      'These movies and episodes were found earlier, but are no longer on disk. They no longer appear in Movies and Shows.',
    'Speicherort entfernen?': 'Remove location?',
    'Speicherort entfernt.': 'Location removed.',
    'Speicherort hinzugefügt. Bibliothek wird gelesen …': 'Location added. Reading library …',
    'NAS-Ordner hinzugefügt. Bibliothek wird gelesen …': 'NAS folder added. Reading library …',
    'Speicherort hinzufügen': 'Add location',
    'Speicherort bearbeiten': 'Edit location',
    'Lokaler Ordner': 'Local folder',
    'NAS (Netzwerk)': 'NAS (network)',
    'Art des Speicherorts': 'Type of location',
    'Name': 'Name',
    'Name (optional)': 'Name (optional)',
    'z. B. Filme Festplatte': 'e.g. Movies drive',
    'z. B. NAS Filme': 'e.g. NAS movies',
    'Unterordner einbeziehen': 'Include subfolders',
    'Der Ordner und alle Unterordner werden nach Filmen und Serien durchsucht.': 'The folder and all subfolders are searched for movies and shows.',
    'Nur Dateien direkt in diesem Ordner werden gelesen. Unterordner bleiben außen vor.': 'Only files directly in this folder are read. Subfolders are skipped.',
    'Der gewählte Ordner und alle Unterordner werden nach Filmen und Serien durchsucht.': 'The selected folder and all subfolders are searched for movies and shows.',
    'Nur Dateien direkt im gewählten Ordner werden gelesen. Unterordner bleiben außen vor.': 'Only files directly in the selected folder are read. Subfolders are skipped.',
    'Ordner ausschließen (optional)': 'Exclude folders (optional)',
    'z. B. Trailer, Privat, Serien/Test': 'e.g. Trailers, Private, Shows/Test',
    'Ordnernamen oder relative Pfade, getrennt durch Komma oder Zeilenumbruch. Dateien darin werden nicht eingelesen (z. B. private Filme oder Trailer).':
      'Folder names or relative paths, separated by comma or line break. Files in them are not read (e.g. private movies or trailers).',
    'Ordner': 'Folder',
    'z. B. D:\\Filme oder C:\\Users\\Name\\Videos': 'e.g. D:\\Movies or C:\\Users\\Name\\Videos',
    'Durchsuchen …': 'Browse …',
    'Wähle einen Ordner mit Filmen und/oder Serien.': 'Choose a folder with movies and/or shows.',
    'Ordner mit Filmen und Serien wählen': 'Choose a folder with movies and shows',
    'NAS-Adresse': 'NAS address',
    'z. B. 192.168.1.50 oder nas.local': 'e.g. 192.168.1.50 or nas.local',
    'Im Netzwerk suchen': 'Search network',
    'Suche im Netzwerk …': 'Searching network …',
    'Gefundene Geräte (wählen):': 'Found devices (choose):',
    'Keine SMB-Geräte im Netzwerk gefunden. Läuft das Gerät im gleichen Netzwerk?': 'No SMB devices found on the network. Is the device on the same network?',
    'Benutzername': 'User name',
    'z. B. Benutzer': 'e.g. User',
    'Passwort': 'Password',
    'Verbinden & Freigaben anzeigen': 'Connect & show shares',
    'Freigabe wählen': 'Choose share',
    'Freigabe (Name)': 'Share (name)',
    'z. B. Filme': 'e.g. Movies',
    'Ordner anzeigen': 'Show folders',
    '‹ Übergeordnet': '‹ Up one level',
    'Keine Unterordner – dieser Ordner wird eingetragen.': 'No subfolders – this folder will be added.',
    'Eingetragen wird:': 'Will be added:',
    '. Klicke einen Unterordner an, um hineinzugehen.': '. Click a subfolder to open it.',
    'Die Dateien bleiben an ihrem Platz.': 'The files stay where they are.',
    'Das Passwort wird im Windows-Anmeldespeicher abgelegt.': 'The password is stored in the Windows credential manager.',
    'Hinzufügen & scannen': 'Add & scan',
    'Bitte einen Ordner angeben.': 'Please enter a folder.',
    'Bitte NAS-Adresse und Freigabe angeben.': 'Please enter NAS address and share.',
    'Bitte den Namen der Freigabe angeben.': 'Please enter the share name.',
    'Bitte die NAS-Adresse eingeben.': 'Please enter the NAS address.',
    'Verbunden.': 'Connected.',
    'Gespeichert.': 'Saved.',

    // Metadaten-Dialog
    'Suche bei TMDB nach': 'Search TMDB for',
    'und wähle den passenden Eintrag.': 'and choose the matching entry.',
    '(Serie)': '(show)',
    '(Film)': '(movie)',
    'Titel suchen …': 'Search title …',
    'Metadaten entfernen': 'Remove metadata',
    'Keine Beschreibung.': 'No description.',
    'Keine Treffer gefunden. Versuche einen anderen Suchbegriff (z. B. nur den Haupttitel).': 'No matches found. Try another search term (e.g. only the main title).',

    // Verwaltung
    'Neu berechnen': 'Recalculate',
    'Daten werden berechnet …': 'Calculating data …',
    'Gesamtgröße': 'Total size',
    'Noch keine Dateien in der Bibliothek.': 'No files in the library yet.',
    'Keine Filme gefunden.': 'No movies found.',
    'Keine doppelten Filme gefunden. Als doppelt gelten Filme mit demselben TMDB-Treffer oder mit gleichem Titel und Jahr.':
      'No duplicate movies found. Movies with the same TMDB match or the same title and year count as duplicates.',
    'Speicher-Übersicht': 'Storage overview',
    'Größte Filme': 'Largest movies',
    'Doppelte Filme': 'Duplicate movies',
    'In den Papierkorb': 'Move to Recycle Bin',
    'Datei in den Windows-Papierkorb verschieben': 'Move file to the Windows Recycle Bin',
    'Endgültig löschen': 'Delete permanently',
    'Datei endgültig löschen': 'Delete file permanently',
    'Datei endgültig löschen?': 'Delete file permanently?',
    'In den Papierkorb verschieben?': 'Move to Recycle Bin?',
    'Datei endgültig gelöscht.': 'File deleted permanently.',
    'Datei in den Papierkorb verschoben.': 'File moved to the Recycle Bin.',

    // Fehlermeldungen Oberfläche
    'Aktualisieren: Nicht alle Speicherorte konnten gelesen werden.': 'Refresh: not all locations could be read.',
    'Nicht alle Speicherorte konnten gelesen werden:': 'Not all locations could be read:',
    'Keine Filme in der Bibliothek.': 'No movies in the library.',
    'Keine Serien in der Bibliothek.': 'No shows in the library.',
    'Keine Folge vorhanden.': 'No episode available.',
    'Bitte einen Ordner angeben.': 'Please enter a folder.',
    'Ungültige Update-Datei.': 'Invalid update file.',
    'Update wird heruntergeladen …': 'Downloading update …',
    'Update wird installiert …': 'Installing update …',

    // Fehlermeldungen Backend (Rust)
    'Intern gesperrt. Bitte erneut versuchen.': 'Internal lock. Please try again.',
    'Scan wurde unerwartet beendet.': 'Scan ended unexpectedly.',
    'Es läuft bereits eine Aktualisierung.': 'A refresh is already running.',
    'Aktualisierung wurde abgebrochen.': 'Refresh was cancelled.',
    'Status gesperrt.': 'Status locked.',
    'Kein TMDB-Schlüssel hinterlegt. Trag ihn in den Einstellungen ein.': 'No TMDB key saved. Enter it in the settings.',
    'Kein TMDB-Schlüssel hinterlegt.': 'No TMDB key saved.',
    'Netzwerkpfade bitte über „NAS verbinden“ eintragen.': 'Please add network paths via “Connect NAS”.',
    'Dieser Ordner ist bereits eingetragen.': 'This folder is already added.',
    'Dieser Ordner auf dem NAS ist bereits eingetragen.': 'This folder on the NAS is already added.',
    'PIN ist falsch.': 'PIN is incorrect.',
    'Ungültiger Eintrag.': 'Invalid entry.',
    'Bilddatei wurde nicht gefunden.': 'Image file was not found.',
    'Bitte eine Bilddatei wählen (JPG, PNG oder WEBP).': 'Please choose an image file (JPG, PNG or WEBP).',
    'Verschieben in den Papierkorb wurde abgebrochen.': 'Moving to the Recycle Bin was cancelled.',
    'Papierkorb wird nur unter Windows unterstützt.': 'The Recycle Bin is only supported on Windows.',
    'Film wurde nicht gefunden.': 'Movie was not found.',
    'Nur Filme können hier entfernt werden.': 'Only movies can be removed here.',
    'Ordner nicht gefunden.': 'Folder not found.',
    'TMDB-Schlüssel ungültig. Bitte in den Einstellungen prüfen.': 'TMDB key is invalid. Please check it in the settings.',
    'Nicht gefunden.': 'Not found.',
    'Der Schlüssel funktioniert.': 'The key works.',
    'Keine Verbindung zu TMDB. Bitte die Internetverbindung prüfen.': 'No connection to TMDB. Please check the internet connection.',
    'Bibliothek wurde nicht gefunden.': 'Library was not found.',
    'Keine Verbindung zu GitHub: Internetverbindung prüfen.': 'No connection to GitHub: check the internet connection.',
    'Profil nicht gefunden.': 'Profile was not found.',
    'Das Standard-Profil kann nicht gelöscht werden.': 'The default profile cannot be deleted.',
    'Ein Profil mit diesem Namen existiert bereits.': 'A profile with this name already exists.',
    'Die PIN muss aus 4 bis 8 Ziffern bestehen.': 'The PIN must have 4 to 8 digits.',
    'Die aktuelle PIN ist falsch.': 'The current PIN is incorrect.',
    'Das Profil ist mit einer PIN geschützt.': 'The profile is protected by a PIN.',
    'Bitte einen Namen angeben.': 'Please enter a name.',
    'Der Name darf höchstens 40 Zeichen lang sein.': 'The name can have at most 40 characters.',
    'Maximal 8 Profile.': 'At most 8 profiles.',
    'Backup-Datei ist ungültig.': 'Backup file is invalid.',
    'Der Vorgang wurde abgebrochen.': 'The action was cancelled.',
    'Datei wurde nicht gefunden.': 'File was not found.',
    'Kein Update verfügbar.': 'No update available.',
    'Es läuft bereits eine Update-Installation.': 'An update installation is already running.',
    'Ungültige Download-Adresse für das Update.': 'Invalid download address for the update.',
    'Ungültige Versionsangabe für das Update.': 'Invalid version for the update.',
    'Update-Datei ist zu groß.': 'Update file is too large.',
    'Die heruntergeladene Datei ist kein gültiges Installationsprogramm.': 'The downloaded file is not a valid installer.',
    'Anmeldung fehlgeschlagen. Benutzername oder Passwort ist falsch.': 'Login failed. User name or password is wrong.',
    'Aktuelle PIN ist falsch.': 'Current PIN is incorrect.',
    'Backup-Datei nicht gefunden.': 'Backup file not found.',
    'Bild ist leer.': 'Image is empty.',
    'Bitte den Namen der Freigabe eingeben (z. B. Filme).': 'Please enter the share name (e.g. Movies).',
    'Bitte die Adresse des NAS eingeben (z. B. 192.168.1.50).': 'Please enter the NAS address (e.g. 192.168.1.50).',
    'Bitte einen Namen für das Profil angeben.': 'Please enter a name for the profile.',
    'Das ist keine gültige Backup-Datei.': 'This is not a valid backup file.',
    'Das Netzwerk antwortet nicht.': 'The network is not responding.',
    'Datei konnte nicht abgespielt werden. Das Format wird nicht unterstützt oder die Datei ist beschädigt.':
      'Could not play the file. The format is not supported or the file is damaged.',
    'Der Player antwortet nicht.': 'The player is not responding.',
    'Der Profilname ist zu lang (höchstens 40 Zeichen).': 'The profile name is too long (max 40 characters).',
    'Der Server blockiert den Gastzugriff. Prüfe Benutzername und Passwort oder erlaube Gastzugriff am NAS.':
      'The server blocks guest access. Check user name and password or allow guest access on the NAS.',
    'Die Backup-Datei ist beschädigt.': 'The backup file is damaged.',
    'Die Backup-Datei passt nicht zu dieser App (Tabelle fehlt).': 'The backup file does not belong to this app (table missing).',
    'Die Backup-Datei stammt aus einer älteren Version und kann nicht wiederhergestellt werden.':
      'The backup file is from an older version and cannot be restored.',
    'Die NAS-Adresse enthält ungültige Zeichen.': 'The NAS address contains invalid characters.',
    'Dieser Titel ist für das aktive Profil nicht freigegeben.': 'This title is not allowed for the active profile.',
    'Ein Profil mit diesem Namen gibt es schon.': 'A profile with this name already exists.',
    'Eintrag wurde nicht gefunden.': 'Entry was not found.',
    'Es besteht schon eine Verbindung zu diesem Server mit einem anderen Benutzer. Trenne sie im Explorer und versuche es erneut.':
      'A connection to this server already exists with another user. Disconnect it in Explorer and try again.',
    'Falsches Passwort.': 'Wrong password.',
    'Freigabe nicht gefunden. Prüfe den Namen der Freigabe.': 'Share not found. Check the share name.',
    'Hauptfenster nicht gefunden.': 'Main window not found.',
    'Keine Untertiteldatei angegeben.': 'No subtitle file specified.',
    'Mindestens ein Profil muss bleiben.': 'At least one profile must remain.',
    'Netzwerkpfad nicht gefunden.': 'Network path not found.',
    'Nur unter Windows verfügbar.': 'Only available on Windows.',
    'Player-Fenster konnte nicht erstellt werden.': 'Could not create the player window.',
    'Player-Fenster konnte nicht platziert werden.': 'Could not position the player window.',
    'Profil wurde nicht gefunden.': 'Profile was not found.',
    'Serie wurde nicht gefunden.': 'Show was not found.',
    'Server nicht gefunden. Ist der NAS eingeschaltet und im gleichen Netzwerk?': 'Server not found. Is the NAS turned on and on the same network?',
    'Ungültige Altersfreigabe.': 'Invalid age rating.',
    'Ungültiger Film.': 'Invalid movie.',
    'Ungültiger Unterordner.': 'Invalid subfolder.',
    'Untertiteldatei wurde nicht gefunden.': 'Subtitle file was not found.',
    'Zugriff verweigert. Prüfe Benutzername und Passwort.': 'Access denied. Check user name and password.',
    'Player gesperrt': 'Player locked',
    'Zeitüberschreitung beim Fenster': 'Window timeout',
    'Release-Version konnte nicht gelesen werden.': 'Could not read the release version.',
    'Kein Installationspaket im Release gefunden.': 'No installer found in the release.',
    'Erzwungen': 'Forced',
    'Hörgeschädigt': 'Hearing impaired',
    'Englisch': 'English',
    'Französisch': 'French',
    'Spanisch': 'Spanish',
    'Türkisch': 'Turkish',

    // Kategorien
    'Kategorien': 'Categories',
    'Neue Kategorie': 'New category',
    'Kategorie-Name': 'Category name',
    'Kategorie umbenennen': 'Rename category',
    'Kategorie löschen?': 'Delete category?',
    'Kategorie löschen': 'Delete category',
    'Kategorie angelegt.': 'Category created.',
    'Kategorie umbenannt.': 'Category renamed.',
    'Kategorie gelöscht.': 'Category deleted.',
    'Neue Kategorie, z. B. Kinder': 'New category, e.g. Kids',
    'Neuer Name für die Kategorie:': 'New category name:',
    'Alle Kategorien': 'All categories',
    '‹ Alle Kategorien': '‹ All categories',
    'Noch keine Kategorien': 'No categories yet',
    'Kategorien legst du in den Einstellungen an. Ordne Titel über „Kategorien“ im Film- oder Serien-Detail zu.': 'Create categories in Settings. Assign titles via “Categories” in the movie or show details.',
    'Kategorien sind eigene Listen für Filme und Serien, z. B. „Kinder“ oder „Action“. Ordne Titel über „Kategorien“ im Film- oder Serien-Detail zu. Neue Kategorien legst du hier an; in „Meine Listen“ werden sie nur angezeigt.': 'Categories are your own lists for movies and shows, e.g. “Kids” or “Action”. Assign titles via “Categories” in the movie or show details. Create new categories here; in “My Lists” they are only shown.',
    'Noch keine Kategorien.': 'No categories yet.',
    'Anzeige in „Meine Listen“': 'View in “My Lists”',
    'Anzeige in Meine Listen': 'View in My Lists',
    'Liste': 'List',
    'Kacheln': 'Tiles',
    'Noch keine Titel in dieser Kategorie': 'No titles in this category yet',
    'Ordne Filme und Serien über „Kategorien“ im Film- oder Serien-Detail zu.': 'Assign movies and shows via “Categories” in the movie or show details.',
    'Keine Kategorien vorhanden. Lege unten eine neue an.': 'No categories yet. Create a new one below.',
    'Wähle eine oder mehrere Kategorien für diesen Titel.': 'Choose one or more categories for this title.',
    'Bitte einen Namen für die Kategorie angeben.': 'Please enter a category name.',
    'Kategorie wurde nicht gefunden.': 'Category was not found.',
    'Titel wurde nicht gefunden.': 'Title was not found.',
    'Mehr als 50 Kategorien pro Profil sind nicht möglich.': 'At most 50 categories per profile.',
    'Favoriten, Merkzettel, Kategorien, Neuzugänge und Verlauf': 'Favorites, watchlist, categories, new additions and history',
  };

  const DICT = new Map(Object.entries(EN));

  // ---------- Regeln für zusammengesetzte Texte ----------
  const pluralWord = (n, word) => {
    const base = {
      'Film': 'movie', 'Filme': 'movie', 'Serie': 'show', 'Serien': 'show',
      'Folge': 'episode', 'Folgen': 'episode', 'Staffel': 'season', 'Staffeln': 'season',
      'Titel': 'title', 'Eintrag': 'entry', 'Einträge': 'entry', 'Ordner': 'folder',
      'Sammlung': 'collection', 'Sammlungen': 'collection', 'Teil': 'part', 'Teile': 'part',
      'Treffer': 'match', 'Datei': 'file', 'Dateien': 'file', 'Speicherort': 'location',
      'Speicherorte': 'location', 'Freigabe': 'share', 'Freigaben': 'share',
      'Favorit': 'favorite', 'Min.': 'min', 'Std.': 'hr',
    }[word];
    if (!base) return null;
    const pluralMap = {
      movie: 'movies', show: 'shows', episode: 'episodes', season: 'seasons', title: 'titles',
      entry: 'entries', folder: 'folders', collection: 'collections', part: 'parts', match: 'matches',
      file: 'files', location: 'locations', share: 'shares', favorite: 'favorites', min: 'min', hr: 'hr',
    };
    return `${n} ${String(n) === '1' ? base : pluralMap[base]}`;
  };

  const PREFIX_EN = {
    'Bibliothek konnte nicht geladen werden: ': 'Could not load library: ',
    'Speicherorte konnten nicht geladen werden: ': 'Could not load locations: ',
    'Suche im Netzwerk fehlgeschlagen: ': 'Network search failed: ',
    'Serie konnte nicht geladen werden: ': 'Could not load show: ',
    'Übersicht konnte nicht geladen werden: ': 'Could not load overview: ',
    'Aktualisieren fehlgeschlagen: ': 'Refresh failed: ',
    'Aktualisieren: ': 'Refresh: ',
    'Aktualisiert: ': 'Refreshed: ',
    'Abspielen fehlgeschlagen: ': 'Playback failed: ',
    'Bild-in-Bild fehlgeschlagen: ': 'Picture-in-Picture failed: ',
    'Untertitel konnte nicht geladen werden: ': 'Could not load subtitles: ',
    'Metadaten: ': 'Metadata: ',
    'Update-Prüfung fehlgeschlagen: ': 'Update check failed: ',
    'Download fehlgeschlagen': 'Download failed',
    'Update-Ordner konnte nicht angelegt werden: ': 'Could not create update folder: ',
    'Update-Datei konnte nicht angelegt werden: ': 'Could not create update file: ',
    'Update-Datei konnte nicht geschrieben werden: ': 'Could not write update file: ',
    'Download abgebrochen: ': 'Download cancelled: ',
    'Installer konnte nicht gestartet werden: ': 'Could not start installer: ',
    'Release-Antwort konnte nicht gelesen werden: ': 'Could not read release response: ',
    'TMDB-Antwort konnte nicht gelesen werden: ': 'Could not read TMDB response: ',
    'Keine Verbindung zu GitHub: ': 'No connection to GitHub: ',
    'Datenbank konnte nicht geöffnet werden: ': 'Could not open database: ',
    'Datenbank konnte nicht vorbereitet werden: ': 'Could not prepare database: ',
    'Einstellung konnte nicht gespeichert werden: ': 'Could not save setting: ',
    'Speicherort konnte nicht gelesen werden: ': 'Could not read location: ',
    'Speicherort konnte nicht gespeichert werden: ': 'Could not save location: ',
    'Aufräumen fehlgeschlagen: ': 'Cleanup failed: ',
    'Eigenes Cover konnte nicht gespeichert werden: ': 'Could not save custom cover: ',
    'Fortschritt konnte nicht gespeichert werden: ': 'Could not save progress: ',
    'Favorit konnte nicht gespeichert werden: ': 'Could not save favorite: ',
    'Favorit konnte nicht entfernt werden: ': 'Could not remove favorite: ',
    'Merkzettel konnte nicht gespeichert werden: ': 'Could not save watchlist: ',
    'Merkzettel konnte nicht geändert werden: ': 'Could not change watchlist: ',
    'Kategorie konnte nicht angelegt werden: ': 'Could not create category: ',
    'Kategorie konnte nicht umbenannt werden: ': 'Could not rename category: ',
    'Kategorie konnte nicht gelöscht werden: ': 'Could not delete category: ',
    'Kategorie konnte nicht gespeichert werden: ': 'Could not save category: ',
    'Kategorie konnte nicht geändert werden: ': 'Could not change category: ',
    'Zurücksetzen fehlgeschlagen: ': 'Reset failed: ',
    'Profil konnte nicht angelegt werden: ': 'Could not create profile: ',
    'Film konnte nicht entfernt werden: ': 'Could not remove movie: ',
    'Vorhandene Backup-Datei konnte nicht ersetzt werden: ': 'Could not replace the existing backup file: ',
    'Backup fehlgeschlagen: ': 'Backup failed: ',
    'Backup konnte nicht geöffnet werden: ': 'Could not open backup: ',
    'Backup konnte nicht gelesen werden: ': 'Could not read backup: ',
    'Wiederherstellen fehlgeschlagen: ': 'Restore failed: ',
    'Ordner nicht gefunden: ': 'Folder not found: ',
    'Datei nicht gefunden: ': 'File not found: ',
    'Datei wurde nicht gefunden: ': 'File was not found: ',
    'Datei konnte nicht gelöscht werden: ': 'Could not delete file: ',
    'Cover konnte nicht kopiert werden: ': 'Could not copy cover: ',
    'Export fehlgeschlagen: ': 'Export failed: ',
    'Windows-Anmeldespeicher nicht verfügbar: ': 'Windows credential store not available: ',
    'Passwort konnte nicht gespeichert werden: ': 'Could not save password: ',
    'Ordner konnte nicht gelesen werden: ': 'Could not read folder: ',
    'Hauptfenster nicht erreichbar: ': 'Main window not reachable: ',
    'Kein TMDB-Schlüssel: ': 'No TMDB key: ',
  };
  const PREFIX_RE = new RegExp('^(' + Object.keys(PREFIX_EN).map((k) => k.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|') + ')([\\s\\S]*)$');
  const NESTED_PREFIX_EN = {
    'Update-Prüfung fehlgeschlagen: ': 'Update check failed: ',
    'Download fehlgeschlagen: ': 'Download failed: ',
  };

  function trEn(s, depth) {
    if (s == null) return s;
    depth = depth || 0;
    const exact = DICT.get(s);
    if (exact !== undefined) return exact;
    const str = String(s);
    if (!str) return str;
    for (let i = 0; i < RULES.length; i++) {
      const m = RULES[i][0].exec(str);
      if (m) return RULES[i][1].apply(null, m);
    }
    // "A: B"-Präfixe (z. B. Fehlermeldungen mit angehängtem Backend-Text)
    const pm = PREFIX_RE.exec(str);
    if (pm) {
      const pre = PREFIX_EN[pm[1]];
      let preOut = pre;
      for (const k of Object.keys(NESTED_PREFIX_EN)) {
        if (pm[1].startsWith(k)) { preOut = NESTED_PREFIX_EN[k]; break; }
      }
      const rest = pm[2];
      if (!rest) return preOut.trimEnd();
      const restOut = depth < 4 ? trEn(rest, depth + 1) : rest;
      return preOut + restOut;
    }
    // Zusammengesetzte Teile mit Trennern einzeln übersetzen
    if (depth < 3) {
      for (const sep of [' · ', ', ', ' – ', ' / ']) {
        if (str.includes(sep)) {
          const parts = str.split(sep);
          let changed = false;
          const out = parts.map((p) => { const q = trEn(p, depth + 1); if (q !== p) changed = true; return q; });
          if (changed) return out.join(sep);
        }
      }
    }
    return str;
  }

  const RULES = [
    // ---------- Kategorien ----------
    [/^(\d+) (Kategorie|Kategorien)$/, (m, n, w) => `${n} ${String(n) === '1' ? 'category' : 'categories'}`],
    [/^(\d+) (Eintrag|Einträge) in dieser Kategorie$/, (m, n, w) => `${pluralWord(n, w)} in this category`],
    [/^Kategorien für „(.+)“$/, (m, t) => `Categories for “${t}”`],
    [/^Die Kategorie „(.+)“ gibt es schon\.$/, (m, n) => `A category named “${n}” already exists.`],
    [/^Kategorie „(.+)“ angelegt und zugeordnet\.$/, (m, n) => `Category “${n}” created and assigned.`],
    [/^Kategorie „(.+)“ angelegt\.$/, (m, n) => `Category “${n}” created.`],
    [/^Kategorie „(.+)“ gelöscht\.$/, (m, n) => `Category “${n}” deleted.`],
    [/^Zu „(.+)“ hinzugefügt\.$/, (m, n) => `Added to “${n}”.`],
    [/^Aus „(.+)“ entfernt\.$/, (m, n) => `Removed from “${n}”.`],
    [/^„(.+)“ wird gelöscht\. Die Filme und Serien bleiben in der Bibliothek\.$/, (m, n) => `“${n}” will be deleted. The movies and shows stay in the library.`],
    // ---------- Fehlermeldungen / Präfixe ----------
    [/^GitHub antwortet mit Fehler (\d+)\.$/, (m, c) => `GitHub returned error ${c}.`],
    [/^TMDB antwortet mit Fehler (\d+)\.$/, (m, c) => `TMDB returned error ${c}.`],
    [/^Öffnen fehlgeschlagen \(Code (\d+)\)\.$/, (m, c) => `Failed to open (code ${c}).`],
    [/^Datei konnte nicht abgespielt werden \((.*)\)\.$/, (m, e) => `Could not play the file (${e}).`],
    [/^Tabelle (.+): (.*)$/, (m, t, e) => `Table ${t}: ${e}`],
    [/^Anmeldung hat geklappt, aber die Freigaben konnten nicht automatisch gelesen werden\. Bitte den Namen der Freigabe von Hand eintragen\. \((.*)\)$/, (m, e) => `Login worked, but the shares could not be read automatically. Please enter the share name manually. (${e})`],
    [/^\((Serie|Film)\) und wähle den passenden Eintrag\.$/, (m, k) => `(${k === 'Serie' ? 'show' : 'movie'}) and choose the matching entry.`],
    [/^(S\d+E\d+) · Folge (\d+)$/, (m, e, n) => `${e} · Episode ${n}`],
    [/^Abspielen: (S\d+E\d+)(?: – (.+))?$/, (m, e, t) => `Play: ${e}${t ? ' – ' + t : ''}`],
    [/^Weiter: (S\d+E\d+)(?: – (.+))?$/, (m, e, t) => `Resume: ${e}${t ? ' – ' + t : ''}`],
    [/^(TMDB-Eintrag wählen|Metadaten ändern) …$/, (m, a) => (a === 'TMDB-Eintrag wählen' ? 'Choose TMDB entry' : 'Edit metadata') + ' …'],
    [/^z\. B\. (.+)$/, (m, x) => `e.g. ${trEn(x)}`],
    [/^(.*), zuletzt (gesehen|hinzugefügt) zuerst$/, (m, a, b) => `${trEn(a)} – ${b === 'gesehen' ? 'last watched first' : 'last added first'}`],
    [/^(\d+) (Eintrag|Einträge), zuletzt (gesehen|hinzugefügt) zuerst$/, (m, n, w, b) => `${pluralWord(n, w)} – ${b === 'gesehen' ? 'last watched first' : 'last added first'}`],
    [/^(\d+) (Eintrag|Einträge) – vorgemerkt zum Schauen$/, (m, n, w) => `${pluralWord(n, w)} – saved to watch`],
    [/^(\d+) von (\d+) (Filmen|Serien) angezeigt$/, (m, a, b, w) => `${a} of ${b} ${w === 'Filmen' ? 'movies' : 'shows'} shown`],
    [/^(\d+) von (\d+) gesehen$/, (m, a, b) => `${a} of ${b} watched`],
    [/^(\d+) Treffer$/, (m, n) => pluralWord(n, 'Treffer')],
    [/^(\d+)× vorhanden$/, (m, n) => `${n} copies`],
    [/^(\d+) (Datei|Dateien) gefunden$/, (m, n, w) => `${pluralWord(n, w)} found`],
    [/^(\d+) (Freigabe|Freigaben) gefunden\. Wähle eine aus\.$/, (m, n, w) => `${pluralWord(n, w)} found. Choose one.`],
    [/^Ordner überwacht: (\d+) neue (Datei|Dateien) gefunden\.$/, (m, n, w) => `Folder watched: ${pluralWord(n, w)} found.`],
    [/^(\d+) (Titel) (braucht|brauchen) Metadaten oder ein Cover\.$/, (m, n, w, v) => `${n} ${v === 'braucht' ? 'title needs' : 'titles need'} metadata or a cover.`],
    [/^(\d+) (Titel) (braucht|brauchen) Metadaten, Beschreibung oder ein Cover$/, (m, n, w, v) => `${n} ${v === 'braucht' ? 'title needs' : 'titles need'} metadata, description or a cover`],
    [/^(\d+) Titel in deiner Bibliothek$/, (m, n) => pluralWord(n, 'Titel') + ' in your library'],
    [/^(\d+) (Ordner) ausgeschlossen$/, (m, n, w) => `${pluralWord(n, w)} excluded`],
    [/^(\d+) (Sammlung|Sammlungen) aus deiner Bibliothek$/, (m, n, w) => `${pluralWord(n, w)} in your library`],
    [/^(\d+) (Speicherort|Speicherorte) · (\d+) Filme · (\d+) Folgen$/, (m, a, w, b, c) => `${pluralWord(a, w)} · ${b} movies · ${c} episodes`],
    [/^(\d+) Ordner$/, (m, n) => pluralWord(n, 'Ordner')],
    [/^(\d+) (Ordner) ausgeschlossen$/, (m, n, w) => `${pluralWord(n, w)} excluded`],
    [/^(\d+) Filme · (\d+) Folgen$/, (m, a, b) => `${a} movies · ${b} episodes`],
    [/^(\d+) Filme · (\d+) Serien · (\d+) Folgen$/, (m, a, b, c) => `${a} movies · ${b} shows · ${c} episodes`],
    [/^Top (\d+)$/, (m, n) => `Top ${n}`],
    [/^(\d+) Favorit$/, (m, n) => `${n} favorite`],
    [/^(\d+) (fehlt)$/, (m, n) => `${n} missing`],

    // ---------- Updates ----------
    [/^Update verfügbar: Version (.+)$/, (m, v) => `Update available: version ${v}`],
    [/^Du hast die neueste Version \((.+)\)\.$/, (m, v) => `You have the latest version (${v}).`],
    [/^Update (.+) wird heruntergeladen … (\d+) %$/, (m, v, p) => `Downloading update ${v} … ${p}%`],
    [/^Update (.+) wird heruntergeladen und installiert …$/, (m, v) => `Downloading and installing update ${v} …`],
    [/^Update (.+) wird installiert, die App startet neu …$/, (m, v) => `Installing update ${v}, the app will restart …`],

    // ---------- Scan / Metadaten ----------
    [/^Speicherorte werden gelesen … (\d+) von (\d+)(?: · (.*))? · (\d+) (Datei|Dateien) gefunden$/, (m, a, b, act, n, w) => `Reading locations … ${a} of ${b}${act ? ' · ' + act : ''} · ${pluralWord(n, w)} found`],
    [/^Lade Metadaten … (\d+) von (\d+|\?)$/, (m, a, b) => `Loading metadata … ${a} of ${b}`],
    [/^Metadaten geladen: (\d+) gefunden, (\d+) ohne Treffer(?:, (\d+) fehlgeschlagen)?$/, (m, a, b, c) => `Metadata loaded: ${a} found, ${b} without match${c ? ', ' + c + ' failed' : ''}`],
    [/^(\d+) gefunden, (\d+) ohne Treffer, (\d+) fehlgeschlagen$/, (m, a, b, c) => `${a} found, ${b} without match, ${c} failed`],

    // ---------- Toasts / Dialoge ----------
    [/^Aktuelle und neue PIN für „(.*)“\.$/, (m, n) => `Current and new PIN for “${n}”.`],
    [/^Neue PIN für „(.*)“ \(4 bis 8 Ziffern\)\.$/, (m, n) => `New PIN for “${n}” (4 to 8 digits).`],
    [/^Gib die aktuelle PIN für „(.*)“ ein\.$/, (m, n) => `Enter the current PIN for “${n}”.`],
    [/^„(.*)“ ist mit einer PIN geschützt\.$/, (m, n) => `“${n}” is protected by a PIN.`],
    [/^PIN für „(.*)“ (entfernt|gesetzt|geändert)\.$/, (m, n, w) => `PIN for “${n}” ${w === 'entfernt' ? 'removed' : w === 'gesetzt' ? 'set' : 'changed'}.`],
    [/^Profil gewechselt: (.*)$/, (m, n) => `Profile switched: ${n}`],
    [/^Profil „(.*)“ angelegt\.$/, (m, n) => `Profile “${n}” created.`],
    [/^Profil „(.*)“ gelöscht\.$/, (m, n) => `Profile “${n}” deleted.`],
    [/^„(.*)“ und alle Fortschritte, Favoriten, Merkzettel und Kategorien dieses Profils werden gelöscht\.$/, (m, n) => `“${n}” and all progress, favorites, watchlist and categories of this profile will be deleted.`],
    [/^„(.*)“ wird aus der Bibliothek entfernt\. Die Dateien auf dem Gerät oder NAS bleiben unberührt\.$/, (m, n) => `“${n}” will be removed from the library. The files on the device or NAS stay untouched.`],
    [/^„(.*)“ wird endgültig von der Festplatte gelöscht und aus der Bibliothek entfernt\. Die anderen Kopien bleiben erhalten\.$/, (m, n) => `“${n}” will be permanently deleted from disk and removed from the library. The other copies stay.`],
    [/^„(.*)“ wird in den Windows-Papierkorb verschoben und aus der Bibliothek entfernt\. Die anderen Kopien bleiben erhalten\.$/, (m, n) => `“${n}” will be moved to the Windows Recycle Bin and removed from the library. The other copies stay.`],
    [/^PIN ist falsch\.$/, () => 'PIN is incorrect.'],
    [/^Altersfreigabe gesetzt: nur Titel bis FSK (\d+)\.$/, (m, a) => `Age rating set: only titles up to FSK ${a}.`],
    [/^Backup gespeichert: (.*)$/, (m, p) => `Backup saved: ${p}`],
    [/^Merkzettel exportiert: (.*)$/, (m, p) => `Watchlist exported: ${p}`],
    [/^Schlaf-Timer: stoppt in (\d+) Minuten\.$/, (m, n) => `Sleep timer: stopping in ${n} minutes.`],
    [/^Heute neu: (.*)$/, (m, r) => `New today: ${r}`],
    [/^Sammlung: (.*)$/, (m, n) => `Collection: ${n}`],
    [/^Ergebnisse für „(.*)“$/, (m, q) => `Results for “${q}”`],
    [/^In deiner Bibliothek gibt es keine weiteren Filme oder Serien mit „(.*)“\.$/, (m, n) => `There are no other movies or shows with “${n}” in your library.`],
    [/^Keine Filme, Serien, Folgen oder Personen zu „(.*)“ gefunden\.$/, (m, q) => `No movies, shows, episodes or people found for “${q}”.`],
    [/^Mehr von (.*)$/, (m, n) => `More from ${n}`],
    [/^Nächste Folge abspielen \((S\d+E\d+)\)$/, (m, e) => `Play next episode (${e})`],
    [/^Nächste ungesehene Folge (S\d+E\d+) abspielen$/, (m, e) => `Play next unwatched episode ${e}`],
    [/^Ordner in „(.*)“$/, (m, n) => `Folders in “${n}”`],
    [/^Bild-in-Bild: (.*)$/, (m, t) => `Picture-in-Picture: ${t}`],
    [/^Trailer: (.*)$/, (m, t) => `Trailer: ${t}`],
    [/^Spur (\d+)$/, (m, n) => `Track ${n}`],
    [/^(.+) \(Datei\)$/, (m, a) => `${trEn(a)} (file)`],
    [/^\.? ?Folge (\d+) fehlt$/, (m, n) => `Episode ${n} missing`],
    [/^Folge (\d+)$/, (m, n) => `Episode ${n}`],
    [/^· Folge (\d+)$/, (m, n) => `· Episode ${n}`],
    [/^· (\d+) fehlt$/, (m, n) => `· ${n} missing`],
    [/^Staffel (\d+)$/, (m, n) => `Season ${n}`],
    [/^Weiter ab ([\d:]+)$/, (m, t) => `Resume from ${t}`],
    [/^in (\d+) Tagen$/, (m, n) => `in ${n} days`],
    [/^vor (\d+) Min\.$/, (m, n) => `${n} min ago`],
    [/^vor (\d+) Std\.$/, (m, n) => `${n} hr ago`],
    [/^vor (\d+) (Tag|Tagen)$/, (m, n, w) => `${n} ${w === 'Tag' ? 'day' : 'days'} ago`],
    [/^gerade eben$/, () => 'just now'],
    [/^Ausstrahlung: (.*)$/, (m, d) => `Air date: ${d}`],
    [/^Erstausstrahlung: (.*)$/, (m, d) => `First aired: ${trEn(d)}`],
    [/^Zuletzt ausgestrahlt: (.*)$/, (m, d) => `Last aired: ${trEn(d)}`],
    [/^⚠ (\d+) (Datei|Dateien) (fehlt|fehlen) – nicht mehr auf der Platte vorhanden\.$/, (m, n, w, v) => `⚠ ${pluralWord(n, w)} ${v === 'fehlt' ? 'is' : 'are'} missing – no longer on disk.`],
    [/^Nächste Folge automatisch$/, () => 'Next episode automatically'],
    [/^Ähnliche (Filme|Serien)$/, (m, w) => `Similar ${w === 'Filme' ? 'movies' : 'shows'}`],
    [/^(\d+) (Film|Filme|Serie|Serien|Folge|Folgen|Staffel|Staffeln|Titel|Eintrag|Einträge|Ordner|Sammlung|Sammlungen|Teil|Teile|Treffer|Datei|Dateien|Speicherort|Speicherorte|Freigabe|Freigaben|Favorit|Min\.|Std\.)$/, (m, n, w) => pluralWord(n, w) || m],
    [/^(.+) (fehlt|fehlen)$/, (m, a) => `${a} missing`],
    [/^(\d+) neu$/, (m, n) => `${n} new`],
    [/^(\d+) entfernt$/, (m, n) => `${n} removed`],
    [/^(\d+) Std\. (\d+) Min\.$/, (m, h, mnt) => `${h} hr ${mnt} min`],
    [/^(.+) aus deiner Bibliothek$/, (m, a) => `${trEn(a)} in your library`],
    [/^Ausgeschlossen: (.*)$/, (m, x) => `Excluded: ${x}`],
    [/^Altersfreigabe für (.*)$/, (m, x) => `Age rating for ${x}`],
    [/^Altersfreigabe \(FSK\)$/, () => 'Age rating (FSK)'],
    [/^Altersfreigabe: nur Titel bis FSK (.*)$/, (m, x) => `Age rating: only titles up to FSK ${x}`],
    [/^Nur Titel bis FSK (.*)$/, (m, x) => `Only titles up to FSK ${x}`],
    [/^Läuft noch$/, () => 'Returning'],
    [/^Beendet$/, () => 'Ended'],
    [/^Abgebrochen$/, () => 'Cancelled'],
    [/^In Produktion$/, () => 'In Production'],
    [/^Geplant$/, () => 'Planned'],
  ];

  // ---------- Engine ----------
  const state = { setting: 'system', lang: 'de', listener: null };
  const ATTRS = ['placeholder', 'title', 'aria-label', 'alt'];
  const SKIP_SEL = 'code, #profile-select, .poster-initials, #pc-title, #pc-sub';
  const SKIP_TAGS = 'script, style, noscript, iframe';
  const SKIP_CONTENT_TAGS = 'textarea';

  function detectSystem() {
    try {
      const list = (typeof navigator !== 'undefined' && (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language])) || [];
      const first = String(list[0] || 'de').toLowerCase();
      return first.startsWith('de') ? 'de' : 'en';
    } catch (e) {
      return 'de';
    }
  }

  function effective(setting) {
    if (setting === 'de' || setting === 'en') return setting;
    return detectSystem();
  }

  function translate(s) {
    if (state.lang !== 'en') return s;
    try {
      return trEn(s);
    } catch (e) {
      return s;
    }
  }

  let observer = null;
  let applying = false;
  const textMap = typeof WeakMap !== 'undefined' ? new WeakMap() : null;
  const attrMap = typeof WeakMap !== 'undefined' ? new WeakMap() : null;

  function splitWs(raw) {
    const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(raw);
    return m ? { lead: m[1], core: m[2], trail: m[3] } : { lead: '', core: raw, trail: '' };
  }

  function nodeSkipped(el) {
    if (!el) return true;
    try {
      return !!(el.closest && (el.closest(SKIP_SEL) || el.closest(SKIP_TAGS)));
    } catch (e) {
      return false;
    }
  }

  function processTextNode(node) {
    if (!textMap) return;
    const parent = node.parentElement;
    if (nodeSkipped(parent)) return;
    try { if (parent && parent.closest && parent.closest(SKIP_CONTENT_TAGS)) return; } catch (e) { /* egal */ }
    const raw = node.data;
    let rec = textMap.get(node);
    if (state.lang !== 'en') {
      if (rec && raw === rec.out && rec.orig !== rec.out) node.data = rec.orig;
      return;
    }
    if (rec) {
      if (raw === rec.out) return;
      rec = null;
    }
    const w = splitWs(raw);
    if (!w.core) return;
    const outCore = trEn(w.core);
    // Beginnt die Übersetzung mit Satzzeichen, entfällt das Leerzeichen vor einem vorangehenden Inline-Element (z. B. <code>).
    const lead = outCore && /^[.,;:!?]/.test(outCore) ? '' : w.lead;
    const out = lead + outCore + w.trail;
    textMap.set(node, { orig: raw, out });
    if (out !== raw) node.data = out;
  }

  function processAttr(el, name) {
    if (!attrMap || !el || el.nodeType !== 1) return;
    if (nodeSkipped(el)) return;
    const cur = el.getAttribute(name);
    if (cur == null) return;
    let store = attrMap.get(el);
    let rec = store && store[name];
    if (state.lang !== 'en') {
      if (rec && cur === rec.out && rec.orig !== rec.out) el.setAttribute(name, rec.orig);
      return;
    }
    if (rec) {
      if (cur === rec.out) return;
      rec = null;
    }
    const out = trEn(cur);
    if (!store) { store = {}; attrMap.set(el, store); }
    store[name] = { orig: cur, out };
    if (out !== cur) el.setAttribute(name, out);
  }

  function walk(node) {
    if (!node) return;
    if (node.nodeType === 3) { processTextNode(node); return; }
    if (node.nodeType !== 1 && node.nodeType !== 9 && node.nodeType !== 11) return;
    if (node.nodeType === 1) {
      let skip = false;
      try { skip = node.matches(SKIP_SEL) || node.matches(SKIP_TAGS); } catch (e) { skip = false; }
      if (skip) return;
      for (let i = 0; i < ATTRS.length; i++) {
        if (node.hasAttribute(ATTRS[i])) processAttr(node, ATTRS[i]);
      }
      try { if (node.matches && node.matches(SKIP_CONTENT_TAGS)) return; } catch (e) { /* egal */ }
    }
    for (let c = node.firstChild; c; c = c.nextSibling) walk(c);
  }

  function flushSelf() {
    if (observer) observer.takeRecords();
  }

  function applyAll() {
    if (typeof document === 'undefined' || !document.body) return;
    applying = true;
    try {
      walk(document.body);
    } finally {
      flushSelf();
      applying = false;
    }
  }

  function onMutations(muts) {
    if (applying) return;
    applying = true;
    try {
      for (let i = 0; i < muts.length; i++) {
        const m = muts[i];
        if (m.type === 'childList') {
          for (let j = 0; j < m.addedNodes.length; j++) walk(m.addedNodes[j]);
        } else if (m.type === 'characterData') {
          processTextNode(m.target);
        } else if (m.type === 'attributes' && m.attributeName) {
          processAttr(m.target, m.attributeName);
        }
      }
    } finally {
      flushSelf();
      applying = false;
    }
  }

  function startObserver() {
    if (typeof document === 'undefined' || typeof MutationObserver === 'undefined' || observer || !document.body) return;
    observer = new MutationObserver(onMutations);
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: ATTRS,
    });
  }

  function emitChange() {
    if (typeof state.listener === 'function') {
      try { state.listener(state.lang); } catch (e) { /* egal */ }
    }
  }

  function setSetting(setting) {
    const s = SETTINGS.indexOf(setting) >= 0 ? setting : 'system';
    state.setting = s;
    const lang = effective(s);
    const changed = lang !== state.lang;
    state.lang = lang;
    if (typeof document !== 'undefined' && document.documentElement) {
      document.documentElement.lang = lang;
      if (document.body) applyAll();
    }
    if (changed) emitChange();
    return lang;
  }

  function refresh() {
    applyAll();
  }

  const api = {
    settings: SETTINGS.slice(),
    translate: translate,
    t: translate,
    tr: translate,
    setSetting: setSetting,
    getSetting: function () { return state.setting; },
    lang: function () { return state.lang; },
    locale: function () { return state.lang === 'en' ? 'en-US' : 'de-DE'; },
    onChange: function (fn) { state.listener = fn; },
    refresh: refresh,
    _prefixEn: PREFIX_EN,
  };

  if (typeof root !== 'undefined') root.I18N = api;
  if (typeof module !== 'undefined' && module.exports) module.exports = api;

  if (typeof document !== 'undefined') {
    const boot = function () {
      startObserver();
      if (typeof document !== 'undefined' && document.body) applyAll();
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
  }
})(typeof window !== 'undefined' ? window : globalThis);

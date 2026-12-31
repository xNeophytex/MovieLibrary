/* MovieLibrary – Film- und Serienbibliothek (lokal & NAS)
   Oberfläche: reines JavaScript, Kommunikation mit dem Rust-Backend über Tauri. */
(() => {
  'use strict';

  const { invoke, convertFileSrc } = window.__TAURI__.core;

  // Native prompt (Profil umbenennen) in der aktiven Sprache anzeigen
  const nativePrompt = typeof window.prompt === 'function' ? window.prompt.bind(window) : null;
  if (nativePrompt) {
    window.prompt = (message, def) => nativePrompt(window.I18N ? window.I18N.t(message) : message, def);
  }

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
  const esc = (s) =>
    String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const PLAY_ICON = '<svg viewBox="0 0 24 24"><path d="M8 5.5v13l11-6.5z"/></svg>';
  const PAUSE_ICON = '<svg viewBox="0 0 24 24"><rect x="6.5" y="5" width="4" height="14" rx="1"/><rect x="13.5" y="5" width="4" height="14" rx="1"/></svg>';
  const FOLDER_ICON = '<svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>';
  const NAS_ICON = '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><circle cx="7.2" cy="7.5" r=".9"/><circle cx="7.2" cy="16.5" r=".9"/></svg>';
  const HEART_ICON = '<svg viewBox="0 0 24 24"><path d="M12 20.5s-7.5-4.6-9.3-9.1C1.3 7.9 3.6 4.5 7 4.5c2 0 3.6 1.1 5 2.9 1.4-1.8 3-2.9 5-2.9 3.4 0 5.7 3.4 4.3 6.9-1.8 4.5-9.3 9.1-9.3 9.1z"/></svg>';
  const BOOKMARK_ICON = '<svg viewBox="0 0 24 24"><path d="M7 4h10a1 1 0 0 1 1 1v15l-6-3.6L6 20V5a1 1 0 0 1 1-1z"/></svg>';
  const X_ICON = '<svg viewBox="0 0 24 24"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>';
  const TAG_ICON = '<svg viewBox="0 0 24 24"><path d="M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9z"/><circle cx="7.5" cy="7.5" r="1.4"/></svg>';

  const START_VIEWS = [
    { id: 'discover', label: 'Entdecken' },
    { id: 'movies', label: 'Filme' },
    { id: 'series', label: 'Serien' },
    { id: 'collections', label: 'Sammlungen' },
    { id: 'calendar', label: 'Kalender' },
    { id: 'lists', label: 'Meine Listen' },
    { id: 'settings', label: 'Einstellungen' },
  ];
  // Alte Startseiten (0.4/0.5) auf die neuen Bereiche mit Reiter abbilden
  const LEGACY_START_VIEWS = {
    favorites: ['lists', 'favorites'], watchlist: ['lists', 'watchlist'], recent: ['lists', 'recent'], history: ['lists', 'history'],
    stats: ['settings', 'stats'], sources: ['settings', 'sources'],
  };

  const state = {
    view: 'discover',
    seriesKey: null,
    seriesDetail: null,
    personName: '',
    personBack: 'movies',
    search: '',
    listsTab: 'categories', settingsTab: 'general', categoryId: null, catDialog: null,
    library: { movies: [], series: [], continue: [], history: [], missing: [], collections: [], newToday: [], calendar: [], incomplete: { movies: [], series: [], count: 0 }, counts: {} },
    sources: [],
    settings: {
      tmdbKey: '', autoEnrich: true, volume: 100, startView: 'discover',
      autoPlayNext: true, scanOnStart: false, startFullscreen: false, layout: 'grid', categoryView: 'list', playbackSpeed: 1, activeProfile: 1, profiles: [],
      lang: 'system', updateMode: 'manual',
    },
    update: {
      checking: false, installing: false, available: false, latestVersion: '', downloadUrl: '', size: 0,
      status: 'idle', error: null, percent: null, dismissedVersion: '', lastCheckAt: 0,
    },
    searchResults: null, searchLoading: false, searchBack: 'discover', searchToken: 0, searchTimer: null,
    notifiedNew: new Set(), initialized: false,
    scan: { running: false },
    stats: null,
    statsLoading: false,
    recsToken: 0,
    unlockedProfiles: new Set(),
    pinDialog: null,
    appInfo: { version: '', dataDir: '', mpvFound: false },
    ui: {
      movieStatus: 'all', movieGenre: '', movieYear: '', movieRuntime: '', movieRating: '', movieRes: '', movieSort: 'title',
      seriesStatus: 'all', seriesGenre: '', seriesYear: '', seriesRating: '', seriesSort: 'title',
    },
    scanBusy: false,
    enrich: { running: false, finished: false, total: 0, done: 0, found: 0, not_found: 0, failed: 0, error: null, message: null },
    enrichTimer: null,
    detailItem: null,
    sourceDialog: null,
    metaDialog: null,
    player: {
      open: false, state: null, timer: null, draggingSeek: false, draggingVol: false,
      lastTrackKey: '', lastSubHintKey: '', errorShown: false, closing: false, eofHandled: false, lastItemId: null,
      sleepMode: 'off', sleepTimer: null, sleepEnds: null, pip: false,
    },
  };

  // ---------- Kleine Helfer ----------

  const GRADIENTS = [
    ['#5b2a6e', '#1d1233'],
    ['#7a3b1e', '#2b1508'],
    ['#1f3a6e', '#0e1730'],
    ['#6e2440', '#2a0f1f'],
    ['#2a5a4a', '#0f241f'],
    ['#4a3a6e', '#181230'],
    ['#6e5a1e', '#2a2208'],
    ['#23496e', '#0d1b2e'],
  ];
  function gradientFor(text) {
    let h = 0;
    for (const ch of String(text || '')) h = (h * 31 + ch.codePointAt(0)) >>> 0;
    const g = GRADIENTS[h % GRADIENTS.length];
    return `--g1:${g[0]};--g2:${g[1]}`;
  }
  function initials(title) {
    const words = String(title || '').replace(/[^\p{L}\p{N} ]/gu, ' ').split(/\s+/).filter(Boolean);
    if (!words.length) return '?';
    if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
    return (words[0][0] + words[1][0]).toUpperCase();
  }
  function posterUrl(p) {
    if (!p) return '';
    try { return convertFileSrc(p, 'cover'); } catch { return ''; }
  }
  function pad2(n) { return String(Number(n) || 0).padStart(2, '0'); }
  function epLabel(season, episode) { return `S${pad2(season)}E${pad2(episode)}`; }
  function fmt(sec) {
    sec = Math.max(0, Math.floor(Number(sec) || 0));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
    return h > 0 ? `${h}:${pad2(m)}:${pad2(s)}` : `${m}:${pad2(s)}`;
  }
  const localeTag = () => (window.I18N ? window.I18N.locale() : 'de-DE');
  const isEnglish = () => !!(window.I18N && window.I18N.lang() === 'en');
  function fmtDuration(mins) {
    mins = Math.round(Number(mins) || 0);
    if (mins <= 0) return '';
    const h = Math.floor(mins / 60), m = mins % 60;
    const en = isEnglish();
    if (h && m) return en ? `${h} hr ${m} min` : `${h} Std. ${m} Min.`;
    if (h) return en ? `${h} hr` : `${h} Std.`;
    return en ? `${m} min` : `${m} Min.`;
  }
  function fmtDate(iso) {
    if (!iso) return '';
    const d = new Date(iso + 'T00:00:00');
    if (isNaN(d.getTime())) return iso;
    return d.toLocaleDateString(localeTag(), { day: '2-digit', month: '2-digit', year: 'numeric' });
  }
  function fmtBytes(bytes) {
    let n = Number(bytes) || 0;
    if (n < 1024) return `${n} B`;
    const units = ['KB', 'MB', 'GB', 'TB'];
    let i = -1;
    do { n /= 1024; i++; } while (n >= 1024 && i < units.length - 1);
    return `${n.toLocaleString(localeTag(), { maximumFractionDigits: n >= 100 ? 0 : 1 })} ${units[i]}`;
  }
  function parseExcludes(text) {
    const seen = new Set();
    const out = [];
    for (const raw of String(text || '').split(/[\n,;]+/)) {
      const v = raw.trim();
      if (!v) continue;
      const k = v.toLowerCase();
      if (seen.has(k)) continue;
      seen.add(k);
      out.push(v);
    }
    return out;
  }
  function fmtDay(ts) {
    const d = new Date(ts * 1000);
    if (isNaN(d.getTime())) return '';
    return d.toLocaleDateString(localeTag(), { weekday: 'long', day: '2-digit', month: 'long', year: 'numeric' });
  }
  function timeAgo(ts) {
    if (!ts) return '';
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - ts);
    const en = isEnglish();
    if (diff < 60) return en ? 'just now' : 'gerade eben';
    if (diff < 3600) { const n = Math.floor(diff / 60); return en ? `${n} min ago` : `vor ${n} Min.`; }
    if (diff < 86400) { const n = Math.floor(diff / 3600); return en ? `${n} hr ago` : `vor ${n} Std.`; }
    if (diff < 86400 * 30) { const n = Math.floor(diff / 86400); return en ? `${n} ${n === 1 ? 'day' : 'days'} ago` : `vor ${n} ${n === 1 ? 'Tag' : 'Tagen'}`; }
    return new Date(ts * 1000).toLocaleDateString(localeTag());
  }
  const sortLocale = () => (window.I18N ? window.I18N.lang() : 'de');
  const byTitle = (a, b) => String(a.title || '').localeCompare(String(b.title || ''), sortLocale(), { sensitivity: 'base', numeric: true });
  function gridClass() { return 'movie-grid' + (state.settings.layout === 'list' ? ' is-list' : ''); }

  function sortItems(list, mode) {
    const arr = [...list];
    const numDesc = (key) => (a, b) => {
      const av = (a[key] === null || a[key] === undefined || a[key] === '') ? null : Number(a[key]);
      const bv = (b[key] === null || b[key] === undefined || b[key] === '') ? null : Number(b[key]);
      if ((av === null || isNaN(av)) && (bv === null || isNaN(bv))) return byTitle(a, b);
      if (av === null || isNaN(av)) return 1;
      if (bv === null || isNaN(bv)) return -1;
      return bv - av || byTitle(a, b);
    };
    switch (mode) {
      case 'year': return arr.sort(numDesc('year'));
      case 'rating': return arr.sort(numDesc('rating'));
      case 'runtime': return arr.sort(numDesc('runtime'));
      case 'added': return arr.sort(numDesc('addedAt'));
      case 'played': return arr.sort(numDesc('lastPlayedAt'));
      default: return arr.sort(byTitle);
    }
  }
  function movieStatusOf(m) {
    const pb = m.progress;
    if (pb && pb.watched) return 'watched';
    if (pb && pb.position > 0) return 'started';
    return 'unwatched';
  }
  function seriesStatusOf(s) {
    if (s.episodes > 0 && s.watched >= s.episodes) return 'watched';
    if (s.watched > 0 || (s.started || 0) > 0) return 'started';
    return 'unwatched';
  }
  function movieSearchText(m) {
    const cast = (m.cast || []).map((c) => `${c.name || ''} ${c.character || ''}`).join(' ');
    return `${m.title} ${m.parsedTitle || ''} ${cast} ${(m.directors || []).join(' ')}`;
  }
  function seriesSearchText(s) {
    const cast = (s.cast || []).map((c) => `${c.name || ''} ${c.character || ''}`).join(' ');
    return `${s.title} ${s.parsedTitle || ''} ${cast} ${(s.creators || []).join(' ')}`;
  }

  // ---------- Toasts & Bestätigung ----------

  function toast(msg, kind = 'info') {
    const root = $('#toasts');
    const el = document.createElement('div');
    el.className = `toast toast-${kind}`;
    el.textContent = msg;
    root.appendChild(el);
    setTimeout(() => {
      el.classList.add('toast-out');
      setTimeout(() => el.remove(), 280);
    }, 3800);
  }

  let confirmResolver = null;
  function confirmDialog({ title, text, ok = 'Entfernen', danger = true }) {
    return new Promise((resolve) => {
      confirmResolver = resolve;
      $('#confirm-title').textContent = title;
      $('#confirm-text').textContent = text;
      const btn = $('#confirm-ok');
      btn.textContent = ok;
      btn.className = 'btn ' + (danger ? 'btn-danger' : 'btn-primary');
      $('#confirm-modal').classList.remove('hidden');
    });
  }
  function resolveConfirm(val) {
    $('#confirm-modal').classList.add('hidden');
    if (confirmResolver) {
      const r = confirmResolver;
      confirmResolver = null;
      r(val);
    }
  }

  // ---------- Daten laden ----------

  async function loadLibrary() {
    try {
      state.library = await invoke('get_library');
      updateNavCounts();
      render();
      notifyNewToday();
      if (state.view === 'settings' && state.settingsTab === 'stats') loadStats();
    } catch (e) {
      toast('Bibliothek konnte nicht geladen werden: ' + e, 'error');
    }
  }
  async function loadSources() {
    try {
      state.sources = await invoke('list_sources');
      updateNavCounts();
    } catch (e) {
      toast('Speicherorte konnten nicht geladen werden: ' + e, 'error');
    }
  }
  async function loadSettings() {
    try {
      state.settings = await invoke('get_settings');
      const legacy = LEGACY_START_VIEWS[state.settings.startView];
      if (legacy) {
        state.settings.startView = legacy[0];
        if (legacy[0] === 'lists') state.listsTab = legacy[1];
        else state.settingsTab = legacy[1];
      }
    } catch { /* Standardwerte */ }
  }
  async function refreshEnrichStatus() {
    try { state.enrich = await invoke('enrich_status'); } catch { /* egal */ }
  }
  function updateNavCounts() {
    const c = state.library.counts || {};
    const set = (id, v) => { const el = $(id); if (el) el.textContent = v ? String(v) : ''; };
    set('#nav-count-movies', c.movies || 0);
    set('#nav-count-series', c.series || 0);
    set('#nav-count-collections', (state.library.collections || []).length);
    set('#nav-count-calendar', (state.library.calendar || []).length);
  }
  function updateProfileSelect() {
    const sel = $('#profile-select');
    if (!sel) return;
    const profiles = state.settings.profiles || [];
    sel.innerHTML = profiles.map((p) => `<option value="${p.id}" ${p.id === state.settings.activeProfile ? 'selected' : ''}>${esc(p.name)}</option>`).join('');
  }

  function setupLibraryEvents() {
    try {
      if (!window.__TAURI__ || !window.__TAURI__.event) return;
      window.__TAURI__.event.listen('library-changed', async (ev) => {
        const p = (ev && ev.payload) || {};
        await Promise.all([loadSources(), loadLibrary()]);
        if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
        if (p.added > 0) toast(`Ordner überwacht: ${p.added} ${p.added === 1 ? 'neue Datei' : 'neue Dateien'} gefunden.`, 'success');
      });
    } catch { /* egal */ }
  }

  // ---------- Filter & Suche ----------

  function matchesSearch(text) {
    const q = state.search.trim().toLowerCase();
    if (!q) return true;
    return String(text || '').toLowerCase().includes(q);
  }
  function filteredMovies() {
    return state.library.movies.filter((m) => matchesSearch(movieSearchText(m)));
  }
  function filteredSeries() {
    return state.library.series.filter((s) => matchesSearch(seriesSearchText(s)));
  }
  function runtimeBucket(rt, bucket) {
    const r = Number(rt) || 0;
    if (!r) return false;
    switch (bucket) {
      case 'short': return r < 90;
      case 'mid': return r >= 90 && r < 120;
      case 'long': return r >= 120 && r < 150;
      case 'epic': return r >= 150;
      default: return true;
    }
  }
  function ratingMatches(rating, filter) {
    const r = Number(rating) || 0;
    if (!filter) return true;
    if (filter === 'none') return !rating;
    return r >= Number(filter);
  }
  function resBucket(res) {
    const r = String(res || '').toLowerCase();
    if (r === '2160p' || r === '4k') return '2160p';
    if (r === '1080p') return '1080p';
    if (r === '720p') return '720p';
    return 'sd';
  }
  function movieListItems() {
    const ui = state.ui;
    let list = filteredMovies();
    if (ui.movieStatus !== 'all') list = list.filter((m) => movieStatusOf(m) === ui.movieStatus);
    if (ui.movieGenre) list = list.filter((m) => (m.genres || []).includes(ui.movieGenre));
    if (ui.movieYear) list = list.filter((m) => String(m.year ?? '') === ui.movieYear);
    if (ui.movieRuntime) list = list.filter((m) => runtimeBucket(m.runtime, ui.movieRuntime));
    if (ui.movieRating) list = list.filter((m) => ratingMatches(m.rating, ui.movieRating));
    if (ui.movieRes) list = list.filter((m) => resBucket(m.resolution) === ui.movieRes);
    return sortItems(list, ui.movieSort);
  }
  function seriesListItems() {
    const ui = state.ui;
    let list = filteredSeries();
    if (ui.seriesStatus !== 'all') list = list.filter((s) => seriesStatusOf(s) === ui.seriesStatus);
    if (ui.seriesGenre) list = list.filter((s) => (s.genres || []).includes(ui.seriesGenre));
    if (ui.seriesYear) list = list.filter((s) => String(s.year ?? '') === ui.seriesYear);
    if (ui.seriesRating) list = list.filter((s) => ratingMatches(s.rating, ui.seriesRating));
    return sortItems(list, ui.seriesSort);
  }

  function filterBarHtml(kind) {
    const isMovie = kind === 'movie';
    const all = isMovie ? state.library.movies : state.library.series;
    const ui = state.ui;
    const status = isMovie ? ui.movieStatus : ui.seriesStatus;
    const genre = isMovie ? ui.movieGenre : ui.seriesGenre;
    const year = isMovie ? ui.movieYear : ui.seriesYear;
    const rating = isMovie ? ui.movieRating : ui.seriesRating;
    const runtime = isMovie ? ui.movieRuntime : '';
    const res = isMovie ? ui.movieRes : '';
    const sort = isMovie ? ui.movieSort : ui.seriesSort;
    const attrs = (key) => `data-change="${kind}-filter" data-key="${key}"`;
    const genres = Array.from(new Set(all.flatMap((x) => x.genres || []))).sort((a, b) => a.localeCompare(b, sortLocale()));
    const years = Array.from(new Set(all.map((x) => x.year).filter(Boolean))).sort((a, b) => b - a);
    const ratingOpts = [['', 'Alle Bewertungen'], ['8', 'Ab 8 Sternen'], ['7', 'Ab 7 Sternen'], ['6', 'Ab 6 Sternen'], ['none', 'Ohne Bewertung']];
    const active = status !== 'all' || !!genre || !!year || !!rating || !!runtime || !!res || sort !== 'title';
    const layout = state.settings.layout === 'list' ? 'list' : 'grid';
    return `<div class="filter-bar">
      <div class="filter-group">
        <select class="filter-select" ${attrs('status')} aria-label="Nach Status filtern (gesehen oder ungesehen)">
          <option value="all" ${status === 'all' ? 'selected' : ''}>Alle</option>
          <option value="unwatched" ${status === 'unwatched' ? 'selected' : ''}>Ungesehen</option>
          <option value="started" ${status === 'started' ? 'selected' : ''}>Angefangen</option>
          <option value="watched" ${status === 'watched' ? 'selected' : ''}>Gesehen</option>
        </select>
        <select class="filter-select" ${attrs('genre')} aria-label="Nach Genre filtern">
          <option value="">Alle Genres</option>
          ${genres.map((g) => `<option value="${esc(g)}" ${genre === g ? 'selected' : ''}>${esc(g)}</option>`).join('')}
        </select>
        <select class="filter-select" ${attrs('year')} aria-label="Nach Jahr filtern">
          <option value="">Alle Jahre</option>
          ${years.map((y) => `<option value="${y}" ${year === String(y) ? 'selected' : ''}>${y}</option>`).join('')}
        </select>
        ${isMovie ? `<select class="filter-select" ${attrs('runtime')} aria-label="Nach Länge filtern">
          <option value="" ${runtime === '' ? 'selected' : ''}>Alle Längen</option>
          <option value="short" ${runtime === 'short' ? 'selected' : ''}>Unter 90 Min.</option>
          <option value="mid" ${runtime === 'mid' ? 'selected' : ''}>90 bis 119 Min.</option>
          <option value="long" ${runtime === 'long' ? 'selected' : ''}>120 bis 149 Min.</option>
          <option value="epic" ${runtime === 'epic' ? 'selected' : ''}>Ab 150 Min.</option>
        </select>` : ''}
        <select class="filter-select" ${attrs('rating')} aria-label="Nach Bewertung filtern">
          ${ratingOpts.map(([v, l]) => `<option value="${v}" ${rating === v ? 'selected' : ''}>${l}</option>`).join('')}
        </select>
        ${isMovie ? `<select class="filter-select" ${attrs('res')} aria-label="Nach Auflösung filtern">
          <option value="" ${res === '' ? 'selected' : ''}>Alle Auflösungen</option>
          <option value="2160p" ${res === '2160p' ? 'selected' : ''}>2160p (4K)</option>
          <option value="1080p" ${res === '1080p' ? 'selected' : ''}>1080p</option>
          <option value="720p" ${res === '720p' ? 'selected' : ''}>720p</option>
          <option value="sd" ${res === 'sd' ? 'selected' : ''}>SD / Sonstiges</option>
        </select>` : ''}
        <select class="filter-select" ${attrs('sort')} aria-label="Sortierung">
          <option value="title" ${sort === 'title' ? 'selected' : ''}>Sortierung: Titel</option>
          <option value="year" ${sort === 'year' ? 'selected' : ''}>Sortierung: Jahr</option>
          <option value="rating" ${sort === 'rating' ? 'selected' : ''}>Sortierung: Bewertung</option>
          <option value="runtime" ${sort === 'runtime' ? 'selected' : ''}>Sortierung: Dauer</option>
          <option value="added" ${sort === 'added' ? 'selected' : ''}>Sortierung: Zuletzt hinzugefügt</option>
          <option value="played" ${sort === 'played' ? 'selected' : ''}>Sortierung: Zuletzt gesehen</option>
        </select>
        ${active ? `<button class="btn btn-ghost btn-sm filter-reset" type="button" data-action="reset-filters" data-kind="${kind}">Filter zurücksetzen</button>` : ''}
      </div>
      <div class="view-toggle" role="group" aria-label="Ansicht">
        <button type="button" class="${layout === 'grid' ? 'active' : ''}" data-action="set-layout" data-layout="grid" title="Karten-Ansicht" aria-label="Karten-Ansicht">▦</button>
        <button type="button" class="${layout === 'list' ? 'active' : ''}" data-action="set-layout" data-layout="list" title="Kompakte Liste" aria-label="Kompakte Liste">☰</button>
      </div>
    </div>`;
  }

  // ---------- Bausteine ----------

  function favButtonHtml(on, kind, ref, modal) {
    return `<button class="fav-toggle ${on ? 'is-fav' : ''}" type="button" data-action="fav" data-kind="${esc(kind)}" data-ref="${esc(ref)}" data-on="${on ? '1' : '0'}"${modal ? ' data-modal="detail"' : ''} aria-label="Favorit" title="Favorit">${HEART_ICON}</button>`;
  }
  function posterHtml(item, opts = {}) {
    const title = item.title || '';
    const url = item.poster ? posterUrl(item.poster) : '';
    const img = url ? `<img class="poster-img" src="${esc(url)}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">` : '';
    const pb = item.progress;
    let bar = '';
    if (pb && pb.duration > 0 && !pb.watched && pb.position > 0) {
      const pct = Math.min(100, Math.round((pb.position / pb.duration) * 100));
      bar = `<div class="poster-progress"><span style="width:${pct}%"></span></div>`;
    }
    return `<div class="poster" style="${gradientFor(title)}">
      <div class="poster-fallback"><span class="poster-initials">${esc(initials(title))}</span></div>
      ${img}
      <div class="poster-shade"></div>
      <div class="poster-top">${opts.badges || ''}</div>
      ${opts.fav !== undefined ? favButtonHtml(opts.fav, opts.favKind, opts.favRef, false) : ''}
      <div class="poster-play">${PLAY_ICON}</div>
      ${bar}
    </div>`;
  }
  function movieCard(m) {
    const badges = m.resolution ? `<span class="badge badge-res">${esc(m.resolution)}</span>` : '';
    return `<article class="card" tabindex="0" role="button" data-action="open-movie" data-id="${m.id}" data-ctx="movie" data-ctx-id="${m.id}" aria-label="${esc(m.title)}">
      ${posterHtml(m, { badges, fav: m.fav, favKind: 'movie', favRef: String(m.id) })}
      <div class="card-body">
        <h3 class="card-title">${esc(m.title)}</h3>
        <p class="card-sub">${esc([m.year, m.genres && m.genres[0]].filter(Boolean).join(' · ') || 'Film')}</p>
      </div>
    </article>`;
  }
  function seriesSub(s) {
    const st = s.seasons === 1 ? '1 Staffel' : `${s.seasons} Staffeln`;
    const ep = s.episodes === 1 ? '1 Folge' : `${s.episodes} Folgen`;
    return `${st} · ${ep}`;
  }
  function seriesCard(s) {
    const nu = s.nextUp;
    const nextBtn = nu
      ? `<button class="card-next-btn" type="button" data-action="play-item" data-id="${nu.itemId}" title="Nächste ungesehene Folge abspielen" aria-label="Nächste ungesehene Folge ${epLabel(nu.season, nu.episode)} abspielen">${PLAY_ICON}<span>${esc(epLabel(nu.season, nu.episode))}${nu.episodeTitle ? ' · ' + esc(nu.episodeTitle) : ' · Folge ' + esc(nu.episode)}</span></button>`
      : '';
    const statusChip = s.statusLabel ? ` · ${esc(s.statusLabel)}` : '';
    const fresh = (s.newToday || []).map((n) => epLabel(n.season, n.episode)).join(', ');
    const freshChip = fresh ? `<div class="card-new">Heute neu: ${esc(fresh)}</div>` : '';
    return `<article class="card" tabindex="0" role="button" data-action="open-series" data-key="${esc(s.key)}" data-ctx="series" data-ctx-key="${esc(s.key)}" aria-label="${esc(s.title)}">
      ${posterHtml(s, { fav: s.fav, favKind: 'series', favRef: s.key })}
      <div class="card-body">
        <h3 class="card-title">${esc(s.title)}</h3>
        <p class="card-sub">${esc(seriesSub(s))}${statusChip}</p>
        ${freshChip}
        ${nextBtn}
      </div>
    </article>`;
  }
  function continueCard(it) {
    const isEp = it.kind === 'episode';
    const title = isEp ? (it.seriesTitle || it.title) : it.title;
    const badges = isEp ? `<span class="badge badge-ep">${epLabel(it.season, it.episode)}</span>` : (it.resolution ? `<span class="badge badge-res">${esc(it.resolution)}</span>` : '');
    const sub = isEp
      ? `${epLabel(it.season, it.episode)} · ${it.episodeTitle || 'Folge ' + it.episode}`
      : [it.year, it.resolution].filter(Boolean).join(' · ');
    return `<article class="card rail-card" tabindex="0" role="button" data-action="play-item" data-id="${it.id}">
      ${posterHtml(it, { badges })}
      <div class="card-body">
        <h3 class="card-title">${esc(title)}</h3>
        <p class="card-sub">${esc(sub || '')}</p>
        <button class="link-btn card-reset" type="button" data-action="reset-progress" data-id="${it.id}" title="Fortschritt zurücksetzen">Fortschritt zurücksetzen</button>
      </div>
    </article>`;
  }
  function personBtn(name) {
    return `<button class="link-btn person-link" type="button" data-action="open-person" data-name="${esc(name)}">${esc(name)}</button>`;
  }
  function castBlockHtml(cast, label) {
    if (!cast || !cast.length) return '';
    return `<div class="detail-cast">
      <span class="cast-label">${esc(label)}:</span>
      <div class="cast-list">${cast.map((c) => `<button class="cast-chip" type="button" data-action="open-person" data-name="${esc(c.name)}"><strong>${esc(c.name)}</strong>${c.character ? `<em>${esc(c.character)}</em>` : ''}</button>`).join('')}</div>
    </div>`;
  }

  // ---------- Ansichten ----------

  function render() {
    if (state.player.open) return;
    const activeNav = state.view === 'person' ? '' : state.view === 'fixlist' ? 'settings' : state.view;
    $$('.nav-item').forEach((b) => b.classList.toggle('active', b.dataset.nav === activeNav));
    const gear = $('#settings-btn');
    if (gear) gear.classList.toggle('active', state.view === 'settings' || state.view === 'fixlist');
    const view = $('#view');
    switch (state.view) {
      case 'discover': view.innerHTML = renderDiscover(); break;
      case 'movies': view.innerHTML = renderMovies(); break;
      case 'series': view.innerHTML = state.seriesKey ? renderSeriesPage() : renderSeriesList(); break;
      case 'lists': view.innerHTML = renderLists(); break;
      case 'person': view.innerHTML = renderPerson(); break;
      case 'search': view.innerHTML = renderSearch(); break;
      case 'collections': view.innerHTML = renderCollections(); break;
      case 'calendar': view.innerHTML = renderCalendar(); break;
      case 'fixlist': view.innerHTML = renderFixlist(); break;
      case 'settings': view.innerHTML = renderSettings(); break;
      default: view.innerHTML = '';
    }
    syncUpdateUi();
  }

  function emptyActionsHtml() {
    return `<div class="empty-actions">
      <button class="btn btn-primary btn-lg" type="button" data-action="source-add-folder">Ordner hinzufügen</button>
      <button class="btn btn-ghost btn-lg" type="button" data-action="source-add-nas">NAS verbinden</button>
    </div>`;
  }

  function missingHintHtml() {
    const missing = state.library.missing || [];
    if (!missing.length) return '';
    return `<button class="notice-bar" type="button" data-action="goto-missing">
      <span>⚠ ${missing.length} ${missing.length === 1 ? 'Datei fehlt' : 'Dateien fehlen'} – nicht mehr auf der Platte vorhanden.</span>
      <strong>Anzeigen</strong>
    </button>`;
  }

  function renderDiscover() {
    const lib = state.library;
    const counts = lib.counts || {};
    const total = (counts.movies || 0) + (counts.series || 0) + (counts.episodes || 0);
    if (total === 0) {
      if (!(state.sources || []).length) {
        return `<div class="empty empty-start">
          <div class="empty-icon">${FOLDER_ICON}</div>
          <h2>Deine Film-Bibliothek ist leer</h2>
          <p>Füge einen Ordner mit Filmen und Serien hinzu – oder verbinde deinen NAS im Netzwerk. Die App erkennt Titel, Staffeln, Folgen und Cover automatisch.</p>
          ${emptyActionsHtml()}
          <p class="muted small">Metadaten (Cover, Beschreibungen) kommen auf Wunsch von TMDB. Den kostenlosen Schlüssel trägst du in den Einstellungen ein.</p>
        </div>`;
      }
      return `<div class="view-head"><div><h1 class="view-title">Entdecken</h1><p class="view-sub">Noch keine Filme gefunden.</p></div></div>
        <div class="empty">
          <div class="empty-icon">${FOLDER_ICON}</div>
          <h2>Keine Videos gefunden</h2>
          <p>In deinen Speicherorten wurden noch keine Filme oder Serien gefunden. Prüfe die Ordner oder aktualisiere die Bibliothek.</p>
          <div class="empty-actions">
            <button class="btn btn-primary btn-lg" type="button" data-action="refresh">Aktualisieren</button>
            <button class="btn btn-ghost btn-lg" type="button" data-action="goto-sources">Speicherorte</button>
          </div>
        </div>`;
    }

    const searching = state.search.trim().length > 0;
    const cont = lib.continue.filter((it) => {
      if (!searching) return true;
      return matchesSearch(`${it.title} ${it.seriesTitle || ''} ${it.episodeTitle || ''}`);
    });
    const recentMovies = filteredMovies().sort((a, b) => (b.addedAt || 0) - (a.addedAt || 0));
    const recentSeries = filteredSeries().sort((a, b) => (b.addedAt || 0) - (a.addedAt || 0));
    const recent = [
      ...recentMovies.map((m) => ({ kind: 'movie', at: m.addedAt || 0, html: movieCard(m), title: m.title })),
      ...recentSeries.map((s) => ({ kind: 'series', at: s.addedAt || 0, html: seriesCard(s), title: s.title })),
    ].sort((a, b) => b.at - a.at);

    const sub = `${counts.movies || 0} Filme · ${counts.series || 0} Serien · ${counts.episodes || 0} Folgen`;
    let html = `<div class="view-head"><div><h1 class="view-title">Entdecken</h1><p class="view-sub">${sub}</p></div>
      <div class="view-head-actions">${lib.movies.length ? '<button class="btn btn-ghost" type="button" data-action="random-movie" title="Einen zufälligen Film öffnen">🎲 Überrasch mich</button>' : ''}</div></div>`;
    html += missingHintHtml();

    if (searching) {
      html += `<section class="section"><div class="section-head"><h2 class="section-title">Suchergebnisse</h2><span class="section-sub">${recent.length} Treffer</span></div>
        ${recent.length ? `<div class="${gridClass()}">${recent.map((r) => r.html).join('')}</div>` : '<p class="muted">Nichts gefunden. Prüfe die Schreibweise.</p>'}</section>`;
      return html;
    }

    if (cont.length) {
      html += `<section class="section">
        <div class="section-head"><h2 class="section-title">Weiterschauen</h2></div>
        <div class="rail">${cont.map(continueCard).join('')}</div>
      </section>`;
    }
    const fresh = lib.newToday || [];
    if (fresh.length) {
      html += `<section class="section">
        <div class="section-head"><h2 class="section-title">Heute neu</h2><span class="section-sub">${fresh.length} ${fresh.length === 1 ? 'Folge' : 'Folgen'}</span></div>
        <div class="newtoday-list">${fresh.map((n) => `<div class="newtoday-row">
          <div class="newtoday-info"><strong>${esc(n.seriesTitle)}</strong><span>Heute neu: ${esc(epLabel(n.season, n.episode))}${n.episodeTitle ? ' – ' + esc(n.episodeTitle) : ''}</span></div>
          <button class="btn btn-primary btn-sm" type="button" data-action="play-item" data-id="${n.itemId}">${PLAY_ICON}<span>Abspielen</span></button>
        </div>`).join('')}</div>
      </section>`;
    }
    html += `<section class="section">
      <div class="section-head"><h2 class="section-title">Zuletzt hinzugefügt</h2></div>
      ${recent.length ? `<div class="${gridClass()}">${recent.slice(0, 24).map((r) => r.html).join('')}</div>` : '<p class="muted">Keine Filme oder Serien gefunden.</p>'}
    </section>`;
    return html;
  }

  function renderMovies() {
    const all = state.library.movies;
    const items = movieListItems();
    const head = `<div class="view-head"><div><h1 class="view-title">Filme</h1><p class="view-sub">${items.length === all.length ? `${all.length} ${all.length === 1 ? 'Film' : 'Filme'}` : `${items.length} von ${all.length} Filmen angezeigt`}</p></div>
      <div class="view-head-actions">${all.length ? '<button class="btn btn-ghost" type="button" data-action="random-movie" title="Einen zufälligen Film öffnen">🎲 Überrasch mich</button>' : ''}</div></div>`;
    if (!all.length) {
      return head + `<div class="empty"><div class="empty-icon">${FOLDER_ICON}</div><h2>Noch keine Filme</h2><p>Füge einen Ordner oder NAS hinzu. Filme werden automatisch erkannt.</p>${emptyActionsHtml()}</div>`;
    }
    const bar = filterBarHtml('movie');
    if (!items.length) return head + bar + '<p class="muted">Keine Filme gefunden. Prüfe Suche oder Filter.</p>';
    return head + bar + `<div class="${gridClass()}">${items.map(movieCard).join('')}</div>`;
  }

  function renderSeriesList() {
    const all = state.library.series;
    const items = seriesListItems();
    const head = `<div class="view-head"><div><h1 class="view-title">Serien</h1><p class="view-sub">${items.length === all.length ? `${all.length} ${all.length === 1 ? 'Serie' : 'Serien'}` : `${items.length} von ${all.length} Serien angezeigt`}</p></div>
      <div class="view-head-actions">${all.length ? '<button class="btn btn-ghost" type="button" data-action="random-series" title="Eine zufällige Serie öffnen">🎲 Zufällige Serie</button>' : ''}</div></div>`;
    if (!all.length) {
      return head + `<div class="empty"><div class="empty-icon">${NAS_ICON}</div><h2>Noch keine Serien</h2><p>Serien werden an Namen wie <code>S01E01</code> erkannt. Lege deine Folgen in Ordnern wie „Dark/Staffel 1/“ ab.</p>${emptyActionsHtml()}</div>`;
    }
    const bar = filterBarHtml('series');
    if (!items.length) return head + bar + '<p class="muted">Keine Serien gefunden. Prüfe Suche oder Filter.</p>';
    return head + bar + `<div class="${gridClass()}">${items.map(seriesCard).join('')}</div>`;
  }

  function nextUpLabel(s, nextUp) {
    if (!nextUp) return 'Abspielen';
    const d = state.seriesDetail;
    let epTitle = '';
    if (d && d.seasons) {
      for (const grp of d.seasons) {
        for (const ep of grp.episodes) {
          if (ep.id === nextUp.itemId) epTitle = ep.episodeTitle || '';
        }
      }
    }
    const prefix = s.watched > 0 ? 'Weiter' : 'Abspielen';
    return `${prefix}: ${epLabel(nextUp.season, nextUp.episode)}${epTitle ? ' – ' + epTitle : ''}`;
  }

  function seasonLabel(n) {
    if (n === 0) return 'Specials';
    return `Staffel ${n}`;
  }

  function episodeRow(ep) {
    const seasonKey = state.seriesKey || '';
    if (ep.missing) {
      const title = ep.episodeTitle || `Folge ${ep.episode}`;
      const meta = [
        epLabel(ep.season, ep.episode),
        ep.airDate ? fmtDate(ep.airDate) : '',
        ep.epRuntime ? `${ep.epRuntime} Min.` : '',
      ].filter(Boolean).join(' · ');
      const thumb = ep.still
        ? `<img src="${esc(posterUrl(ep.still))}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">`
        : `<span>${epLabel(ep.season, ep.episode)}</span>`;
      return `<article class="episode-row is-missing" aria-disabled="true">
        <div class="ep-number">${ep.episode ?? ''}</div>
        <div class="ep-thumb" style="${gradientFor(title)}">${thumb}</div>
        <div class="ep-info">
          <h3 class="ep-title">${esc(title)} <span class="missing-tag">Folge ${ep.episode} fehlt</span></h3>
          <p class="ep-meta">${esc(meta)}</p>
          ${ep.episodeOverview ? `<p class="ep-desc">${esc(ep.episodeOverview)}</p>` : ''}
        </div>
        <div class="ep-side"><span class="chip chip-missing">Fehlt</span></div>
      </article>`;
    }
    const watched = !!(ep.progress && ep.progress.watched);
    const pct = ep.progress && ep.progress.duration > 0 && !watched ? Math.round((ep.progress.position / ep.progress.duration) * 100) : 0;
    const title = ep.episodeTitle || `Folge ${ep.episode}`;
    const thumb = ep.still
      ? `<img src="${esc(posterUrl(ep.still))}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">`
      : `<span>${epLabel(ep.season, ep.episode)}</span>`;
    const meta = [
      epLabel(ep.season, ep.episode),
      ep.airDate ? fmtDate(ep.airDate) : '',
      ep.epRuntime ? `${ep.epRuntime} Min.` : '',
    ].filter(Boolean).join(' · ');
    return `<article class="episode-row ${watched ? 'is-watched' : ''}" tabindex="0" role="button" data-action="play-item" data-id="${ep.id}" data-ctx="episode" data-key="${esc(seasonKey)}" data-path="${esc(ep.path || '')}" data-watched="${watched ? '1' : '0'}" data-progress="${(watched || pct > 0) ? '1' : '0'}">
      <div class="ep-number">${ep.episode ?? ''}</div>
      <div class="ep-thumb" style="${gradientFor(title)}">${thumb}</div>
      <div class="ep-info">
        <h3 class="ep-title">${esc(title)}</h3>
        <p class="ep-meta">${esc(meta)}</p>
        ${ep.episodeOverview ? `<p class="ep-desc">${esc(ep.episodeOverview)}</p>` : ''}
        ${pct > 0 ? `<div class="ep-progress"><span style="width:${pct}%"></span></div>` : ''}
      </div>
      <div class="ep-side">
        <button class="ep-watched-btn ${watched ? 'is-watched' : ''}" type="button" data-action="toggle-watched" data-id="${ep.id}" data-watched="${watched ? '1' : '0'}" title="${watched ? 'Als ungesehen markieren' : 'Als gesehen markieren'}">${watched ? '✓' : ''}</button>
        <div class="ep-play">${PLAY_ICON}</div>
      </div>
    </article>`;
  }

  function renderSeriesPage() {
    const d = state.seriesDetail;
    if (!d) return '<div class="loading-block"><div class="spinner"></div><span>Serie wird geladen …</span></div>';
    const s = d.series;
    const localEps = (d.seasons || []).flatMap((grp) => grp.episodes.filter((e) => !e.missing));
    const watchedCount = localEps.filter((e) => e.progress && e.progress.watched).length;
    const allWatched = localEps.length > 0 && watchedCount === localEps.length;
    const favBtn = `<button class="btn btn-ghost btn-lg ${s.fav ? 'is-fav' : ''}" type="button" data-action="fav" data-kind="series" data-ref="${esc(s.key)}" data-on="${s.fav ? '1' : '0'}" data-modal="detail">${HEART_ICON} Favorit</button>`;
    const wlBtn = `<button class="btn btn-ghost btn-lg ${s.wl ? 'is-wl' : ''}" type="button" data-action="toggle-watchlist" data-kind="series" data-ref="${esc(s.key)}" data-on="${s.wl ? '1' : '0'}">${BOOKMARK_ICON} ${s.wl ? 'Gemerkt' : 'Merken'}</button>`;
    const catBtn = `<button class="btn btn-ghost btn-lg" type="button" data-action="open-cats" data-kind="series" data-ref="${esc(s.key)}" data-title="${esc(s.title)}">${TAG_ICON} Kategorien</button>`;
    const trailerBtn = s.trailer ? `<button class="btn btn-ghost btn-lg" type="button" data-action="play-trailer" data-key="${esc(s.trailer)}" data-title="${esc(s.title)}">▶ Trailer</button>` : '';
    const anyProgress = localEps.some((e) => e.progress && (e.progress.watched || e.progress.position > 0));
    const markAllBtn = localEps.length && !allWatched ? `<button class="btn btn-ghost btn-lg" type="button" data-action="set-series-watched" data-key="${esc(s.key)}" data-watched="1">Serie als gesehen</button>` : '';
    const resetSeriesBtn = localEps.length && anyProgress ? `<button class="btn btn-ghost btn-lg" type="button" data-action="set-series-watched" data-key="${esc(s.key)}" data-watched="0">Serie zurücksetzen</button>` : '';
    const randomEpBtn = localEps.length ? `<button class="btn btn-ghost btn-lg" type="button" data-action="random-episode">🎲 Zufällige Folge</button>` : '';
    const coverBtns = `<button class="btn btn-ghost btn-lg" type="button" data-action="pick-cover" data-kind="series" data-ref="${esc(s.key)}">Eigenes Cover wählen</button>${s.customCover ? `<button class="btn btn-ghost btn-lg" type="button" data-action="remove-cover" data-kind="series" data-ref="${esc(s.key)}">Eigenes Cover entfernen</button>` : ''}`;
    const ended = ['Ended', 'Canceled', 'Cancelled'].includes(s.status);
    const statusBadge = s.statusLabel ? `<span class="badge badge-pill badge-status ${ended ? 'is-ended' : 'is-running'}">${esc(s.statusLabel)}</span>` : '';
    const dates = [
      s.firstAir ? `Erstausstrahlung: ${fmtDate(s.firstAir)}` : '',
      s.lastAir ? `Zuletzt ausgestrahlt: ${fmtDate(s.lastAir)}` : '',
    ].filter(Boolean).join(' · ');
    const badges = [
      s.year ? `<span class="badge badge-pill">${s.year}</span>` : '',
      statusBadge,
      `<span class="badge badge-pill">${esc(seriesSub(s))}</span>`,
      `<span class="badge badge-pill">${watchedCount} von ${localEps.length} gesehen</span>`,
      s.rating ? `<span class="badge badge-pill">★ ${Number(s.rating).toFixed(1)}</span>` : '',
      s.ageRating != null ? `<span class="badge badge-pill badge-age" title="Altersfreigabe (FSK)">FSK ${s.ageRating}</span>` : '',
    ].join('');
    const hero = `<button class="back-link" type="button" data-action="back-series">‹ Zurück zu Serien</button>
      <div class="series-hero" style="${gradientFor(s.title)}">
        ${s.backdrop ? `<div class="series-hero-bg" style="background-image:url('${esc(posterUrl(s.backdrop))}')"></div>` : ''}
        <div class="series-hero-poster">${posterHtml(s, {})}</div>
        <div class="series-hero-info">
          <div class="detail-badges">${badges}</div>
          <h1 class="series-hero-title">${esc(s.title)}</h1>
          ${s.genres && s.genres.length ? `<p class="series-genres">${s.genres.map(esc).join(' · ')}</p>` : ''}
          ${dates ? `<p class="series-dates">${esc(dates)}</p>` : ''}
          ${s.creators && s.creators.length ? `<p class="series-creators"><span>Erstellt von:</span> ${s.creators.map(personBtn).join(', ')}</p>` : ''}
          <p class="series-overview">${s.overview ? esc(s.overview) : '<span class="muted">Keine Beschreibung vorhanden. Über „Metadaten ändern“ kannst du den passenden TMDB-Eintrag wählen.</span>'}</p>
          ${castBlockHtml(s.cast, 'Besetzung')}
          <div class="detail-actions">
            ${d.nextUp ? `<button class="btn btn-primary btn-lg" type="button" data-action="play-item" data-id="${d.nextUp.itemId}">${PLAY_ICON}<span>${esc(nextUpLabel(s, d.nextUp))}</span></button>` : ''}
            ${favBtn}
            ${wlBtn}
            ${catBtn}
            ${trailerBtn}
            ${randomEpBtn}
            ${coverBtns}
            ${markAllBtn}
            ${resetSeriesBtn}
            <button class="btn btn-ghost btn-lg" type="button" data-action="open-meta" data-kind="series" data-ref="${esc(s.key)}" data-title="${esc(s.title)}">${s.tmdbId ? 'Metadaten ändern' : 'TMDB-Eintrag wählen'}</button>
          </div>
          ${s.tmdbId ? '<p class="detail-tmdb">Metadaten von TMDB</p>' : ''}
        </div>
      </div>`;
    const seasons = (d.seasons || []).map((grp) => {
      const local = grp.episodes.filter((e) => !e.missing);
      const missingCount = grp.episodes.length - local.length;
      const sWatched = local.length > 0 && local.every((e) => e.progress && e.progress.watched);
      const countText = `${local.length} ${local.length === 1 ? 'Folge' : 'Folgen'}${missingCount ? ` · ${missingCount} fehlt` : ''}`;
      return `<section class="season-block">
        <h2 class="season-title">${seasonLabel(grp.season)} <span class="season-count">${countText}</span>
          ${local.length ? `<button class="btn btn-ghost btn-sm season-watch-btn" type="button" data-action="set-season-watched" data-season="${grp.season}" data-watched="${sWatched ? '0' : '1'}">${sWatched ? 'Staffel ungesehen' : 'Staffel als gesehen'}</button>` : ''}
        </h2>
        <div class="episode-list">${grp.episodes.map(episodeRow).join('')}</div>
      </section>`;
    }).join('');
    return hero + '<div id="series-recs"></div>' + seasons;
  }

  function listToolbarHtml(text, actions = '') {
    return `<div class="list-toolbar"><span class="muted small">${text}</span>${actions ? `<div class="list-toolbar-actions">${actions}</div>` : ''}</div>`;
  }

  function renderLists() {
    const tabsDef = [['categories', 'Kategorien'], ['favorites', 'Favoriten'], ['watchlist', 'Merkzettel'], ['recent', 'Neu hinzugekommen'], ['history', 'Verlauf']];
    const tab = tabsDef.some(([id]) => id === state.listsTab) ? state.listsTab : 'categories';
    const lib = state.library;
    const counts = {
      favorites: lib.movies.filter((m) => m.fav).length + lib.series.filter((s) => s.fav).length,
      watchlist: lib.movies.filter((m) => m.wl).length + lib.series.filter((s) => s.wl).length,
      categories: (lib.categories || []).length,
      recent: lib.movies.length + lib.series.length,
      history: (lib.history || []).length,
    };
    const tabBar = `<div class="tabs" role="tablist" aria-label="Meine Listen">${tabsDef.map(([id, label]) => `<button class="tab ${tab === id ? 'active' : ''}" type="button" role="tab" aria-selected="${tab === id}" data-action="lists-tab" data-tab="${id}"><span>${label}</span><em class="tab-count">${counts[id]}</em></button>`).join('')}</div>`;
    const body = tab === 'watchlist' ? renderWatchlist() : tab === 'favorites' ? renderFavorites() : tab === 'recent' ? renderRecent() : tab === 'history' ? renderHistory() : renderCategories();
    return `<div class="view-head"><div><h1 class="view-title">Meine Listen</h1><p class="view-sub">Kategorien, Favoriten, Merkzettel, Neuzugänge und Verlauf</p></div></div>${tabBar}${body}`;
  }

  function renderFavorites() {
    const fm = state.library.movies.filter((m) => m.fav && matchesSearch(movieSearchText(m))).sort(byTitle);
    const fs = state.library.series.filter((s) => s.fav && matchesSearch(seriesSearchText(s))).sort(byTitle);
    let html = listToolbarHtml(`${fs.length + fm.length} ${fs.length + fm.length === 1 ? 'Eintrag' : 'Einträge'}`);
    if (!fm.length && !fs.length) {
      return html + `<div class="empty"><div class="empty-icon">${HEART_ICON}</div><h2>Noch keine Favoriten</h2><p>Klicke auf das Herz bei einem Film oder einer Serie, um sie hier zu sammeln.</p></div>`;
    }
    if (fs.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2></div><div class="${gridClass()}">${fs.map(seriesCard).join('')}</div></section>`;
    if (fm.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2></div><div class="${gridClass()}">${fm.map(movieCard).join('')}</div></section>`;
    return html;
  }

  function renderWatchlist() {
    const wm = state.library.movies.filter((m) => m.wl && matchesSearch(movieSearchText(m))).sort(byTitle);
    const ws = state.library.series.filter((s) => s.wl && matchesSearch(seriesSearchText(s))).sort(byTitle);
    const count = wm.length + ws.length;
    const exportBtns = count
      ? `<button class="btn btn-ghost btn-sm" type="button" data-action="export-watchlist" data-format="csv" title="Merkzettel als CSV-Datei speichern">Als CSV exportieren</button><button class="btn btn-ghost btn-sm" type="button" data-action="export-watchlist" data-format="txt" title="Merkzettel als Textdatei speichern">Als Text exportieren</button>`
      : '';
    let html = listToolbarHtml(`${count} ${count === 1 ? 'Eintrag' : 'Einträge'} – vorgemerkt zum Schauen`, exportBtns);
    if (!count) {
      return html + `<div class="empty"><div class="empty-icon">${BOOKMARK_ICON}</div><h2>Merkzettel ist leer</h2><p>Merke dir Filme und Serien über „Merken“ im Detail, auf der Serienseite oder im Rechtsklick-Menü. Sie erscheinen dann hier.</p></div>`;
    }
    if (ws.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2><span class="section-sub">${ws.length}</span></div><div class="${gridClass()}">${ws.map(seriesCard).join('')}</div></section>`;
    if (wm.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2><span class="section-sub">${wm.length}</span></div><div class="${gridClass()}">${wm.map(movieCard).join('')}</div></section>`;
    return html;
  }

  function categoryById(id) {
    return (state.library.categories || []).find((c) => c.id === Number(id)) || null;
  }

  function categoryCount(c) {
    return state.library.movies.filter((m) => (m.cats || []).includes(c.id)).length + state.library.series.filter((s) => (s.cats || []).includes(c.id)).length;
  }

  function renderCategories() {
    const cats = (state.library.categories || []).slice().sort((a, b) => a.name.localeCompare(b.name, sortLocale(), { sensitivity: 'base' }));
    const current = state.categoryId ? categoryById(state.categoryId) : null;
    if (current) return renderCategoryContents(current);
    let html = listToolbarHtml(`${cats.length} ${cats.length === 1 ? 'Kategorie' : 'Kategorien'}`);
    if (!cats.length) {
      return html + `<div class="empty"><div class="empty-icon">${TAG_ICON}</div><h2>Noch keine Kategorien</h2><p>Kategorien legst du in den Einstellungen an. Ordne Titel über „Kategorien“ im Film- oder Serien-Detail zu.</p></div>`;
    }
    if (state.settings.categoryView === 'tiles') {
      const tiles = cats.map((c) => {
        const count = categoryCount(c);
        return `<button class="category-tile" type="button" data-action="category-open" data-id="${c.id}">
          <span class="category-tile-icon">${TAG_ICON}</span>
          <span class="category-tile-name">${esc(c.name)}</span>
          <span class="category-tile-count">${count} ${count === 1 ? 'Eintrag' : 'Einträge'}</span>
        </button>`;
      }).join('');
      return html + `<div class="category-tiles">${tiles}</div>`;
    }
    const rows = cats.map((c) => {
      const count = categoryCount(c);
      return `<div class="category-row">
        <button class="category-open" type="button" data-action="category-open" data-id="${c.id}">
          <span class="category-name">${esc(c.name)}</span>
          <span class="muted small">${count} ${count === 1 ? 'Eintrag' : 'Einträge'}</span>
        </button>
      </div>`;
    }).join('');
    return html + `<div class="category-list">${rows}</div>`;
  }

  function renderCategoriesSettings() {
    const cats = (state.library.categories || []).slice().sort((a, b) => a.name.localeCompare(b.name, sortLocale(), { sensitivity: 'base' }));
    const tiles = state.settings.categoryView === 'tiles';
    const rows = cats.map((c) => {
      const count = categoryCount(c);
      return `<div class="category-row">
        <span class="category-open is-static">
          <span class="category-name">${esc(c.name)}</span>
          <span class="muted small">${count} ${count === 1 ? 'Eintrag' : 'Einträge'}</span>
        </span>
        <div class="category-btns">
          <button class="btn btn-ghost btn-sm" type="button" data-action="category-rename" data-id="${c.id}" data-name="${esc(c.name)}">Umbenennen</button>
          <button class="btn btn-ghost btn-danger-ghost btn-sm" type="button" data-action="category-delete" data-id="${c.id}" data-name="${esc(c.name)}">Löschen</button>
        </div>
      </div>`;
    }).join('');
    return `<div class="panel">
      <h2>Kategorien</h2>
      <p class="panel-text">Kategorien sind eigene Listen für Filme und Serien, z. B. „Kinder“ oder „Action“. Ordne Titel über „Kategorien“ im Film- oder Serien-Detail zu. Neue Kategorien legst du hier an; in „Meine Listen“ werden sie nur angezeigt.</p>
      <div class="inline-field">
        <input id="category-new-name" class="plain-input" type="text" maxlength="40" placeholder="Neue Kategorie, z. B. Kinder" autocomplete="off">
        <button class="btn btn-primary" type="button" data-action="category-create">Anlegen</button>
      </div>
      ${cats.length ? `<div class="category-list" style="margin-top:12px">${rows}</div>` : '<p class="muted small" style="margin-top:12px">Noch keine Kategorien.</p>'}
      <div class="field" style="margin-top:16px">
        <label>Anzeige in „Meine Listen“</label>
        <div class="view-toggle text-toggle" role="group" aria-label="Anzeige in Meine Listen">
          <button type="button" class="${tiles ? '' : 'active'}" data-action="set-category-view" data-view="list">Liste</button>
          <button type="button" class="${tiles ? 'active' : ''}" data-action="set-category-view" data-view="tiles">Kacheln</button>
        </div>
      </div>
    </div>`;
  }

  function renderCategoryContents(cat) {
    const movies = state.library.movies.filter((m) => (m.cats || []).includes(cat.id) && matchesSearch(movieSearchText(m))).sort(byTitle);
    const series = state.library.series.filter((s) => (s.cats || []).includes(cat.id) && matchesSearch(seriesSearchText(s))).sort(byTitle);
    const count = movies.length + series.length;
    let html = `<button class="back-link" type="button" data-action="category-back">‹ Alle Kategorien</button>
      <div class="view-head"><div><h1 class="view-title">${esc(cat.name)}</h1><p class="view-sub">${count} ${count === 1 ? 'Eintrag' : 'Einträge'} in dieser Kategorie</p></div></div>`;
    if (!count) {
      return html + `<div class="empty"><h2>Noch keine Titel in dieser Kategorie</h2><p>Ordne Filme und Serien über „Kategorien“ im Film- oder Serien-Detail zu.</p></div>`;
    }
    if (series.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2><span class="section-sub">${series.length}</span></div><div class="${gridClass()}">${series.map(seriesCard).join('')}</div></section>`;
    if (movies.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2><span class="section-sub">${movies.length}</span></div><div class="${gridClass()}">${movies.map(movieCard).join('')}</div></section>`;
    return html;
  }

  function catContext() {
    const d = state.catDialog;
    if (!d) return null;
    if (d.kind === 'movie') {
      const m = state.library.movies.find((x) => String(x.id) === String(d.ref));
      return m ? { ...d, cats: m.cats || [] } : d;
    }
    const s = state.library.series.find((x) => x.key === d.ref);
    return s ? { ...d, cats: s.cats || [] } : d;
  }

  function renderCatDialog() {
    const d = state.catDialog;
    const panel = $('#cat-panel');
    if (!d || !panel) return;
    const cats = (state.library.categories || []).slice().sort((a, b) => a.name.localeCompare(b.name, sortLocale(), { sensitivity: 'base' }));
    const ctx = catContext();
    const on = new Set(ctx && ctx.cats ? ctx.cats.map(Number) : []);
    const list = cats.length
      ? `<div class="cat-list">${cats.map((c) => `<button class="cat-option ${on.has(c.id) ? 'is-on' : ''}" type="button" data-action="cat-toggle" data-id="${c.id}" aria-pressed="${on.has(c.id) ? 'true' : 'false'}"><span>${esc(c.name)}</span><span class="cat-check">${on.has(c.id) ? '✓' : '+'}</span></button>`).join('')}</div>`
      : '<p class="cat-dialog-sub">Keine Kategorien vorhanden. Lege unten eine neue an.</p>';
    panel.innerHTML = `
      <h2 class="cat-dialog-title" id="cat-title">Kategorien für „${esc(d.title || '')}“</h2>
      <p class="cat-dialog-sub">Wähle eine oder mehrere Kategorien für diesen Titel.</p>
      ${list}
      <div class="cat-new"><input id="cat-new-name" class="plain-input" type="text" maxlength="40" placeholder="Neue Kategorie, z. B. Kinder" autocomplete="off"><button class="btn btn-primary" type="button" data-action="cat-create">Anlegen</button></div>
      <div class="confirm-actions"><button class="btn btn-ghost" type="button" data-close="cat">Schließen</button></div>`;
  }

  function openCatDialog(kind, ref, title) {
    state.catDialog = { kind, ref: String(ref), title: title || '' };
    renderCatDialog();
    const modal = $('#cat-modal');
    if (modal) modal.classList.remove('hidden');
  }

  async function toggleCategoryItem(categoryId, kind, ref, on) {
    const cat = categoryById(categoryId);
    try {
      await invoke('category_toggle_item', { categoryId: Number(categoryId), kind, reference: String(ref), on });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    await loadLibrary();
    if (kind === 'series' && state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
    if (kind === 'movie' && state.detailItem) {
      const upd = state.library.movies.find((x) => x.id === state.detailItem.id);
      if (upd) openDetail(upd);
    }
    if (state.catDialog) renderCatDialog();
    if (cat) toast(on ? `Zu „${cat.name}“ hinzugefügt.` : `Aus „${cat.name}“ entfernt.`, 'success');
  }

  async function createCategoryFromDialog() {
    const d = state.catDialog;
    if (!d) return;
    const input = $('#cat-new-name');
    const name = input ? input.value.trim() : '';
    if (!name) { toast('Bitte einen Namen für die Kategorie angeben.', 'error'); return; }
    let id;
    try {
      id = await invoke('category_create', { name });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    try {
      await invoke('category_toggle_item', { categoryId: Number(id), kind: d.kind, reference: String(d.ref), on: true });
      toast(`Kategorie „${name}“ angelegt und zugeordnet.`, 'success');
    } catch (e) {
      toast(String(e), 'error');
    }
    await loadLibrary();
    renderCatDialog();
  }

  function renderRecent() {
    const items = [
      ...state.library.movies.map((m) => ({ kind: 'movie', at: m.addedAt || 0, html: movieCard(m), text: movieSearchText(m) })),
      ...state.library.series.map((s) => ({ kind: 'series', at: s.addedAt || 0, html: seriesCard(s), text: seriesSearchText(s) })),
    ].filter((x) => matchesSearch(x.text));
    items.sort((a, b) => b.at - a.at);
    const head = listToolbarHtml(`${items.length} ${items.length === 1 ? 'Eintrag' : 'Einträge'}, zuletzt hinzugefügt zuerst`);
    if (!items.length) {
      return head + `<div class="empty"><div class="empty-icon">${FOLDER_ICON}</div><h2>Nichts gefunden</h2><p>${state.search.trim() ? 'Keine neuen Einträge passen zur Suche.' : 'Sobald Filme oder Serien gefunden werden, erscheinen sie hier mit Datum.'}</p></div>`;
    }
    const groups = [];
    const dayKey = (ts) => { const d = new Date(ts * 1000); return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`; };
    for (const it of items) {
      const k = dayKey(it.at);
      let g = groups.find((x) => x.key === k);
      if (!g) { g = { key: k, at: it.at, items: [] }; groups.push(g); }
      g.items.push(it);
    }
    const today = new Date();
    const yest = new Date(Date.now() - 86400000);
    const sameDay = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
    return head + groups.map((g) => {
      const d = new Date(g.at * 1000);
      const label = sameDay(d, today) ? 'Heute' : sameDay(d, yest) ? 'Gestern' : fmtDay(g.at);
      return `<section class="section">
        <div class="section-head"><h2 class="section-title">${esc(label)}</h2><span class="section-sub">${d.toLocaleDateString(localeTag())}</span></div>
        <div class="${gridClass()}">${g.items.map((i) => i.html).join('')}</div>
      </section>`;
    }).join('');
  }

  function personMatches(list, name, kind) {
    const n = String(name || '').toLowerCase();
    return list.filter((x) => {
      const inCast = (x.cast || []).some((c) => String(c.name || '').toLowerCase() === n);
      const inCrew = kind === 'movie'
        ? (x.directors || []).some((d) => String(d).toLowerCase() === n)
        : (x.creators || []).some((d) => String(d).toLowerCase() === n);
      return inCast || inCrew;
    });
  }
  function renderPerson() {
    const name = state.personName || '';
    const ms = sortItems(personMatches(state.library.movies, name, 'movie'), 'year');
    const ss = sortItems(personMatches(state.library.series, name, 'series'), 'year');
    const total = ms.length + ss.length;
    const head = `<button class="back-link" type="button" data-action="back-person">‹ Zurück</button>
      <div class="view-head"><div><h1 class="view-title">${esc(name)}</h1><p class="view-sub">${total} ${total === 1 ? 'Titel' : 'Titel'} in deiner Bibliothek</p></div></div>`;
    if (!total) {
      return head + `<div class="empty"><h2>Keine Titel gefunden</h2><p>In deiner Bibliothek gibt es keine weiteren Filme oder Serien mit „${esc(name)}“.</p></div>`;
    }
    let html = head;
    if (ms.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2><span class="section-sub">${ms.length}</span></div><div class="${gridClass()}">${ms.map(movieCard).join('')}</div></section>`;
    if (ss.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2><span class="section-sub">${ss.length}</span></div><div class="${gridClass()}">${ss.map(seriesCard).join('')}</div></section>`;
    return html;
  }

  async function loadStats() {
    if (state.statsLoading) return;
    state.statsLoading = true;
    try {
      state.stats = await invoke('get_stats');
    } catch (e) {
      toast('Übersicht konnte nicht geladen werden: ' + e, 'error');
    }
    state.statsLoading = false;
    if (state.view === 'settings' && state.settingsTab === 'stats') render();
  }

  // ---------- Suche über alles ----------

  let scanPollTimer = null;
  let collectionToken = 0;

  function searchEpisodeRow(ep) {
    const watched = !!(ep.progress && ep.progress.watched);
    const pct = ep.progress && ep.progress.duration > 0 && !watched ? Math.round((ep.progress.position / ep.progress.duration) * 100) : 0;
    const title = ep.episodeTitle || ep.displayTitle || `Folge ${ep.episode}`;
    const thumb = ep.still
      ? `<img src="${esc(posterUrl(ep.still))}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">`
      : `<span>${epLabel(ep.season, ep.episode)}</span>`;
    return `<article class="episode-row ${watched ? 'is-watched' : ''}" tabindex="0" role="button" data-action="play-item" data-id="${ep.id}" data-ctx="episode" data-key="${esc(ep.seriesKey || '')}" data-path="${esc(ep.path || '')}" data-watched="${watched ? '1' : '0'}" data-progress="${(watched || pct > 0) ? '1' : '0'}">
      <div class="ep-number">${ep.episode ?? ''}</div>
      <div class="ep-thumb" style="${gradientFor(title)}">${thumb}</div>
      <div class="ep-info">
        <h3 class="ep-title">${esc(ep.seriesTitle || '')} · ${esc(epLabel(ep.season, ep.episode))} – ${esc(title)}</h3>
        <p class="ep-meta">${esc([ep.airDate ? fmtDate(ep.airDate) : '', watched ? 'Gesehen' : ''].filter(Boolean).join(' · '))}</p>
        ${ep.episodeOverview ? `<p class="ep-desc">${esc(ep.episodeOverview)}</p>` : ''}
      </div>
      <div class="ep-side"><div class="ep-play">${PLAY_ICON}</div></div>
    </article>`;
  }

  function renderSearch() {
    const q = state.search.trim();
    const head = `<div class="view-head"><div><h1 class="view-title">Suche</h1><p class="view-sub">${q ? `Ergebnisse für „${esc(q)}“` : 'Filme, Serien, Folgen und Schauspieler durchsuchen'}</p></div></div>`;
    if (!q) return head + '<p class="muted">Tippe oben in das Suchfeld, um Filme, Serien, Folgen und Schauspieler zu finden.</p>';
    if (state.searchLoading || !state.searchResults) return head + '<div class="loading-block"><div class="spinner"></div><span>Wird gesucht …</span></div>';
    const r = state.searchResults;
    if (!r.total) {
      return head + `<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><line x1="16.5" y1="16.5" x2="21" y2="21"/></svg></div><h2>Nichts gefunden</h2><p>Keine Filme, Serien, Folgen oder Personen zu „${esc(q)}“ gefunden.</p></div>`;
    }
    let html = head;
    if (r.people && r.people.length) {
      html += `<section class="section"><div class="section-head"><h2 class="section-title">Schauspieler &amp; Crew</h2><span class="section-sub">${r.people.length}</span></div><div class="cast-list">${r.people.map((p) => `<button class="cast-chip search-person" type="button" data-action="open-person" data-name="${esc(p.name)}"><strong>${esc(p.name)}</strong><em>${esc([p.movies ? `${p.movies} ${p.movies === 1 ? 'Film' : 'Filme'}` : '', p.series ? `${p.series} ${p.series === 1 ? 'Serie' : 'Serien'}` : ''].filter(Boolean).join(' · '))}</em></button>`).join('')}</div></section>`;
    }
    if (r.movies && r.movies.length) {
      html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2><span class="section-sub">${r.movies.length}</span></div><div class="${gridClass()}">${r.movies.map(movieCard).join('')}</div></section>`;
    }
    if (r.series && r.series.length) {
      html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2><span class="section-sub">${r.series.length}</span></div><div class="${gridClass()}">${r.series.map(seriesCard).join('')}</div></section>`;
    }
    if (r.episodes && r.episodes.length) {
      html += `<section class="section"><div class="section-head"><h2 class="section-title">Folgen</h2><span class="section-sub">${r.episodes.length}</span></div><div class="episode-list">${r.episodes.map(searchEpisodeRow).join('')}</div></section>`;
    }
    return html;
  }

  async function runGlobalSearch(q, token) {
    let res;
    try {
      res = await invoke('search_all', { query: q });
    } catch (e) {
      res = { movies: [], series: [], episodes: [], people: [], total: 0 };
    }
    if (token !== state.searchToken) return;
    state.searchResults = res;
    state.searchLoading = false;
    if (state.view === 'search') render();
  }

  // ---------- Sammlungen ----------

  function renderCollections() {
    const colls = state.library.collections || [];
    const head = `<div class="view-head"><div><h1 class="view-title">Sammlungen</h1><p class="view-sub">${colls.length ? `${colls.length} ${colls.length === 1 ? 'Sammlung' : 'Sammlungen'} aus deiner Bibliothek` : 'Filmreihen aus deiner Bibliothek'}</p></div></div>`;
    if (!colls.length) {
      return head + `<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24"><path d="M12 3 3 8l9 5 9-5-9-5z"/><path d="M3 12l9 5 9-5"/><path d="M3 16l9 5 9-5"/></svg></div><h2>Noch keine Sammlungen</h2><p>Filmreihen wie die Matrix-Sammlung werden automatisch über TMDB gruppiert, sobald die Metadaten geladen sind.</p></div>`;
    }
    return head + colls.map((c) => {
      const movies = (c.movieIds || []).map((id) => state.library.movies.find((m) => m.id === id)).filter(Boolean);
      if (!movies.length) return '';
      return `<section class="section"><div class="section-head"><h2 class="section-title">${esc(c.name)}</h2><span class="section-sub">${movies.length} ${movies.length === 1 ? 'Film' : 'Filme'}</span></div><div class="${gridClass()}">${movies.map(movieCard).join('')}</div></section>`;
    }).join('');
  }

  async function loadCollection(m) {
    const token = ++collectionToken;
    const el = $('#detail-collection');
    if (!el) return;
    el.innerHTML = '';
    if (!state.settings.tmdbKey || !m || !m.tmdbId) return;
    let coll = null;
    try {
      coll = await invoke('tmdb_collection', { reference: String(m.id) });
    } catch (e) {
      coll = null;
    }
    if (token !== collectionToken) return;
    if (!state.detailItem || String(state.detailItem.id) !== String(m.id)) return;
    const box = $('#detail-collection');
    if (!box) return;
    if (!coll || !coll.parts || !coll.parts.length) return;
    box.innerHTML = `<section class="section recs-section">
      <div class="section-head"><h2 class="section-title">Sammlung: ${esc(coll.name)}</h2><span class="section-sub">${coll.parts.length} ${coll.parts.length === 1 ? 'Teil' : 'Teile'}</span></div>
      <div class="rec-row">${coll.parts.map((p) => recCardHtml({ title: p.title, year: p.year, rating: p.rating, overview: p.overview, poster: p.poster, movieId: p.movieId })).join('')}</div>
    </section>`;
  }

  // ---------- Kalender ----------

  function calendarWhen(n) {
    if (n <= 0) return 'Heute';
    if (n === 1) return 'Morgen';
    return `in ${n} Tagen`;
  }

  function renderCalendar() {
    const cal = state.library.calendar || [];
    const head = `<div class="view-head"><div><h1 class="view-title">Kalender</h1><p class="view-sub">Kommende Folgen laufender Serien laut TMDB</p></div>
      <div class="view-head-actions"><button class="btn btn-ghost btn-sm" type="button" data-action="calendar-refresh">Metadaten aktualisieren</button></div></div>`;
    if (!cal.length) {
      return head + `<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2.5"/><line x1="3" y1="10" x2="21" y2="10"/><line x1="8" y1="3" x2="8" y2="7"/><line x1="16" y1="3" x2="16" y2="7"/></svg></div><h2>Keine kommenden Folgen</h2><p>Für Serien, die laut TMDB noch laufen, erscheinen hier die nächsten Ausstrahlungstermine. Lade die Metadaten, falls noch keine Termine bekannt sind.</p></div>`;
    }
    const rows = cal.map((c) => {
      const title = c.seriesTitle || '';
      const url = c.poster ? posterUrl(c.poster) : '';
      const ep = c.episodeTitle || `Folge ${c.episode}`;
      const play = c.hasFile && c.itemId
        ? `<button class="btn btn-primary btn-sm" type="button" data-action="play-item" data-id="${c.itemId}">${PLAY_ICON}<span>Abspielen</span></button>`
        : '<span class="chip chip-missing">Noch nicht vorhanden</span>';
      return `<article class="calendar-row">
        <div class="cal-date"><strong>${esc(fmtDate(c.airDate))}</strong><span class="chip">${esc(calendarWhen(c.daysUntil))}</span></div>
        <div class="cal-poster" style="${gradientFor(title)}">${url ? `<img src="${esc(url)}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">` : `<span>${esc(initials(title))}</span>`}</div>
        <div class="cal-info">
          <h3 class="ep-title">${esc(title)} · ${esc(epLabel(c.season, c.episode))} – ${esc(ep)}</h3>
          <p class="ep-meta">Ausstrahlung: ${esc(fmtDate(c.airDate))}</p>
          ${c.overview ? `<p class="ep-desc">${esc(c.overview)}</p>` : ''}
        </div>
        <div class="cal-side">
          ${play}
          <button class="btn btn-ghost btn-sm" type="button" data-action="open-series" data-key="${esc(c.seriesKey)}">Serie öffnen</button>
        </div>
      </article>`;
    }).join('');
    return head + `<div class="calendar-list">${rows}</div>`;
  }

  // ---------- Fehlende Daten ----------

  function fixRow(it) {
    const movie = it.kind === 'movie';
    const ref = movie ? String(it.id) : String(it.key);
    const kind = movie ? 'movie' : 'series';
    const url = it.poster ? posterUrl(it.poster) : '';
    const open = movie
      ? `<button class="btn btn-ghost btn-sm" type="button" data-action="open-movie" data-id="${it.id}">Details</button>`
      : `<button class="btn btn-ghost btn-sm" type="button" data-action="open-series" data-key="${esc(it.key)}">Details</button>`;
    return `<div class="fix-row">
      <div class="fix-poster" style="${gradientFor(it.title)}">${url ? `<img src="${esc(url)}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">` : `<span>${esc(initials(it.title))}</span>`}</div>
      <div class="fix-info">
        <strong>${esc(it.title)}${it.year ? ` (${it.year})` : ''}</strong>
        <div class="fix-issues">${(it.issues || []).map((x) => `<span class="chip chip-missing">${esc(x)}</span>`).join('')}</div>
      </div>
      <div class="fix-actions">
        ${open}
        <button class="btn btn-ghost btn-sm" type="button" data-action="open-meta" data-kind="${kind}" data-ref="${esc(ref)}" data-title="${esc(it.title)}">${it.tmdbId ? 'Metadaten ändern' : 'TMDB-Eintrag wählen'}</button>
        <button class="btn btn-ghost btn-sm" type="button" data-action="pick-cover" data-kind="${kind}" data-ref="${esc(ref)}">Cover wählen</button>
      </div>
    </div>`;
  }

  function renderFixlist() {
    const inc = state.library.incomplete || { movies: [], series: [], count: 0 };
    const movies = inc.movies || [];
    const series = inc.series || [];
    const count = inc.count || (movies.length + series.length);
    const head = `<div class="view-head"><div><h1 class="view-title">Fehlende Daten</h1><p class="view-sub">${count ? `${count} ${count === 1 ? 'Titel braucht' : 'Titel brauchen'} Metadaten, Beschreibung oder ein Cover` : 'Alle Titel sind vollständig'}</p></div>
      <div class="view-head-actions"><button class="btn btn-ghost btn-sm" type="button" data-action="goto-settings">‹ Zurück</button><button class="btn btn-ghost btn-sm" type="button" data-action="fixlist-reload">Metadaten neu laden</button></div></div>`;
    if (!count) {
      return head + `<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polyline points="8 12.5 11 15.5 16 9.5"/></svg></div><h2>Alles vollständig</h2><p>Alle Filme und Serien haben Metadaten, Beschreibung und Cover.</p></div>`;
    }
    let html = head;
    if (movies.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Filme</h2><span class="section-sub">${movies.length}</span></div><div class="fix-list">${movies.map(fixRow).join('')}</div></section>`;
    if (series.length) html += `<section class="section"><div class="section-head"><h2 class="section-title">Serien</h2><span class="section-sub">${series.length}</span></div><div class="fix-list">${series.map(fixRow).join('')}</div></section>`;
    return html;
  }

  // ---------- Heute neu & Scan-Fortschritt ----------

  function notifyNewToday() {
    const fresh = (state.library && state.library.newToday) || [];
    for (const n of fresh) {
      const key = `${n.seriesKey}:${n.itemId}`;
      if (state.notifiedNew.has(key)) continue;
      state.notifiedNew.add(key);
      if (state.initialized) {
        toast(`Heute neu: ${n.seriesTitle} ${epLabel(n.season, n.episode)}${n.episodeTitle ? ' – ' + n.episodeTitle : ''}`, 'info');
      }
    }
  }

  function scanProgressUpdate(st) {
    if (!st || !st.running) return;
    const t = $('#scan-progress-text');
    const b = $('#scan-progress-bar');
    if (!t || !b) return;
    const total = Number(st.total) || 0;
    const done = Number(st.done) || 0;
    const pct = total ? Math.max(6, Math.min(100, Math.round((done / total) * 100))) : 20;
    const active = (st.active || []).filter(Boolean).join(', ');
    t.textContent = `Speicherorte werden gelesen … ${done} von ${total}${active ? ' · ' + active : ''} · ${st.files || 0} ${Number(st.files) === 1 ? 'Datei' : 'Dateien'} gefunden`;
    b.style.width = pct + '%';
  }

  function scanProgressStop() {
    if (scanPollTimer) { clearInterval(scanPollTimer); scanPollTimer = null; }
    const box = $('#scan-progress');
    if (box) box.classList.add('hidden');
  }

  function scanProgressStart() {
    scanProgressStop();
    const box = $('#scan-progress');
    if (!box) return;
    box.classList.remove('hidden');
    const t = $('#scan-progress-text');
    if (t) t.textContent = 'Speicherorte werden gelesen …';
    const b = $('#scan-progress-bar');
    if (b) b.style.width = '8%';
    scanPollTimer = setInterval(async () => {
      let st;
      try { st = await invoke('scan_status'); } catch { return; }
      scanProgressUpdate(st);
    }, 200);
  }

  function renderStats() {
    const st = state.stats;
    const head = listToolbarHtml('', '<button class="btn btn-ghost btn-sm" type="button" data-action="stats-refresh">Neu berechnen</button>');
    if (!st) {
      return head + '<div class="loading-block"><div class="spinner"></div><span>Daten werden berechnet …</span></div>';
    }
    const folders = st.folders || [];
    const largest = st.largest || [];
    const dups = st.duplicates || [];
    const maxFolder = Math.max(1, ...folders.map((f) => f.size || 0));
    const summary = `<div class="stat-cards">
      <div class="stat-card"><strong>${fmtBytes(st.totalSize)}</strong><span>Gesamtgröße</span></div>
      <div class="stat-card"><strong>${st.movieCount || 0}</strong><span>Filme</span></div>
      <div class="stat-card"><strong>${st.seriesCount || 0}</strong><span>Serien</span></div>
      <div class="stat-card"><strong>${st.episodeCount || 0}</strong><span>Folgen</span></div>
    </div>`;
    const folderRows = folders.length
      ? folders.map((f) => {
          const pct = Math.max(2, Math.round(((f.size || 0) / maxFolder) * 100));
          const parts = [];
          if (f.movies) parts.push(`${f.movies} ${f.movies === 1 ? 'Film' : 'Filme'}`);
          if (f.episodes) parts.push(`${f.episodes} ${f.episodes === 1 ? 'Folge' : 'Folgen'}`);
          return `<div class="folder-row">
            <div class="folder-head"><div class="folder-name"><strong>${esc(f.folder)}</strong><span class="muted small">${esc(f.sourceLabel)}${f.path ? ` · ${esc(f.path)}` : ''}</span></div><span class="folder-size">${fmtBytes(f.size)}</span></div>
            <div class="size-bar"><span style="width:${pct}%"></span></div>
            <p class="folder-meta muted small">${esc(parts.join(' · '))}</p>
          </div>`;
        }).join('')
      : '<p class="muted">Noch keine Dateien in der Bibliothek.</p>';
    const largestRows = largest.length
      ? largest.map((m, i) => `<button class="list-row" type="button" data-action="open-movie" data-id="${m.id}">
          <span class="list-rank">${i + 1}</span>
          <span class="list-main"><strong>${esc(m.title)}</strong><span class="muted small">${esc([m.year, m.resolution].filter(Boolean).join(' · '))}</span></span>
          <span class="list-size">${fmtBytes(m.size)}</span>
        </button>`).join('')
      : '<p class="muted">Keine Filme gefunden.</p>';
    const dupHtml = dups.length
      ? dups.map((g) => `<div class="dup-group">
          <div class="dup-head"><strong>${esc(g.title)}${g.year ? ` (${g.year})` : ''}</strong><span class="chip">${g.items.length}× vorhanden</span></div>
          ${g.items.map((it) => `<div class="dup-item">
            <div class="dup-info"><code title="${esc(it.path)}">${esc(it.path)}</code><span class="muted small">${esc([it.resolution, fmtBytes(it.size)].filter(Boolean).join(' · '))}</span></div>
            <div class="dup-actions">
              <button class="btn btn-ghost btn-sm" type="button" data-action="open-movie" data-id="${it.id}">Details</button>
              <button class="btn btn-ghost btn-sm" type="button" data-action="dup-trash" data-id="${it.id}" data-path="${esc(it.path)}" title="Datei in den Windows-Papierkorb verschieben">In den Papierkorb</button>
              <button class="btn btn-ghost btn-danger-ghost btn-sm" type="button" data-action="dup-delete" data-id="${it.id}" data-path="${esc(it.path)}" title="Datei endgültig löschen">Endgültig löschen</button>
            </div>
          </div>`).join('')}
        </div>`).join('')
      : '<p class="muted">Keine doppelten Filme gefunden. Als doppelt gelten Filme mit demselben TMDB-Treffer oder mit gleichem Titel und Jahr.</p>';
    return head + summary +
      `<section class="section"><div class="section-head"><h2 class="section-title">Speicher-Übersicht</h2><span class="section-sub">${folders.length} ${folders.length === 1 ? 'Ordner' : 'Ordner'}</span></div><div class="stats-panel">${folderRows}</div></section>` +
      `<section class="section"><div class="section-head"><h2 class="section-title">Größte Filme</h2><span class="section-sub">Top ${largest.length}</span></div><div class="stats-panel list-panel">${largestRows}</div></section>` +
      `<section class="section"><div class="section-head"><h2 class="section-title">Doppelte Filme</h2><span class="section-sub">${dups.length} ${dups.length === 1 ? 'Titel' : 'Titel'}</span></div>${dupHtml}</section>`;
  }

  function renderHistory() {
    const items = state.library.history.filter((it) => {
      if (!matchesSearch(`${it.title} ${it.seriesTitle || ''} ${it.episodeTitle || ''}`)) return false;
      return true;
    });
    let html = listToolbarHtml(`${items.length} ${items.length === 1 ? 'Eintrag' : 'Einträge'}, zuletzt gesehen zuerst`, items.length ? '<button class="btn btn-ghost btn-sm" type="button" data-action="clear-history">Verlauf leeren</button>' : '');
    if (!items.length) {
      return html + `<div class="empty"><div class="empty-icon"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/></svg></div><h2>Noch nichts gesehen</h2><p>Sobald du einen Film oder eine Folge abspielst, erscheint sie hier – mit Fortschritt und letzter Position.</p></div>`;
    }
    const rows = items.map((it) => {
      const isEp = it.kind === 'episode';
      const title = isEp ? (it.seriesTitle || it.title) : it.title;
      const sub = isEp
        ? `${epLabel(it.season, it.episode)} · ${it.episodeTitle || 'Folge ' + it.episode}`
        : [it.year, it.resolution].filter(Boolean).join(' · ');
      const pb = it.progress || {};
      const watched = !!pb.watched;
      const pct = !watched && pb.duration > 0 ? Math.min(100, Math.round((pb.position / pb.duration) * 100)) : 0;
      const url = it.poster ? posterUrl(it.poster) : '';
      const openAction = isEp ? 'open-series' : 'open-movie';
      return `<div class="history-row">
        <div class="history-poster" style="${gradientFor(title)}" data-action="${openAction}" data-id="${it.id}" data-key="${esc(it.seriesKey || '')}" title="Details öffnen">
          ${url ? `<img src="${esc(url)}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">` : `<span>${esc(initials(title))}</span>`}
        </div>
        <div class="history-info">
          <h3 data-action="${openAction}" data-id="${it.id}" data-key="${esc(it.seriesKey || '')}">${esc(title)}</h3>
          <div class="history-meta">
            <span>${esc(sub || '')}</span>
            <span>${timeAgo(pb.updatedAt)}</span>
            ${watched ? '<span class="chip chip-ok">Gesehen</span>' : `<span>${fmt(pb.position)} / ${fmt(pb.duration)}</span>`}
          </div>
          ${pct > 0 ? `<div class="history-progress"><span style="width:${pct}%"></span></div>` : ''}
        </div>
        <div class="history-actions">
          <button class="btn btn-ghost btn-sm" type="button" data-action="reset-progress" data-id="${it.id}" title="Fortschritt zurücksetzen" aria-label="Fortschritt zurücksetzen">↺</button>
          <button class="btn btn-primary btn-sm" type="button" data-action="play-item" data-id="${it.id}">${PLAY_ICON}${watched ? 'Nochmal' : 'Weiter'}</button>
        </div>
      </div>`;
    }).join('');
    return html + `<div class="history-list">${rows}</div>`;
  }

  function renderSources() {
    const list = state.sources || [];
    const movies = list.reduce((a, s) => a + (s.movieCount || 0), 0);
    const episodes = list.reduce((a, s) => a + (s.episodeCount || 0), 0);
    const missing = state.library.missing || [];
    const addBtns = list.length
      ? `<button class="btn btn-ghost btn-sm" type="button" data-action="source-add-nas">NAS verbinden</button><button class="btn btn-primary btn-sm" type="button" data-action="source-add-folder">Ordner hinzufügen</button>`
      : '';
    const html = listToolbarHtml(`${list.length} ${list.length === 1 ? 'Speicherort' : 'Speicherorte'} · ${movies} Filme · ${episodes} Folgen`, addBtns);
    if (!list.length) {
      return html + `<div class="empty"><div class="empty-icon">${FOLDER_ICON}</div><h2>Noch keine Speicherorte</h2><p>Füge lokale Ordner hinzu oder verbinde deinen NAS im Netzwerk (SMB). Die App liest alle Filme und Serien darin ein.</p>${emptyActionsHtml()}</div>`;
    }
    const cards = list.map((s) => {
      const isNas = s.kind === 'nas';
      return `<div class="source-card ${s.enabled ? '' : 'is-off'}">
        <div class="source-head">
          <div class="source-icon">${isNas ? NAS_ICON : FOLDER_ICON}</div>
          <div class="source-title">
            <h3>${esc(s.label)} <span class="chip">${isNas ? 'NAS' : 'Lokal'}</span></h3>
            <p>${esc(s.path)}</p>
          </div>
          <label class="switch" title="${s.enabled ? 'Eingeschaltet' : 'Ausgeschaltet'}">
            <input type="checkbox" data-change="source-toggle" data-id="${esc(s.id)}" ${s.enabled ? 'checked' : ''} aria-label="Speicherort ein- oder ausschalten">
            <span></span>
          </label>
        </div>
        ${s.lastError ? `<p class="source-error">${esc(s.lastError)}</p>` : ''}
        <div class="source-foot">
          <span class="source-chips">
            <span class="chip">${s.movieCount || 0} Filme · ${s.episodeCount || 0} Folgen</span>
            <span class="chip">${s.recursive === false ? 'Nur dieser Ordner' : 'Mit Unterordnern'}</span>
            ${(s.excludes || []).length ? `<span class="chip" title="Ausgeschlossen: ${esc((s.excludes || []).join(', '))}">${s.excludes.length} ${s.excludes.length === 1 ? 'Ordner' : 'Ordner'} ausgeschlossen</span>` : ''}
          </span>
          <span class="muted source-when">${s.lastScanAt ? 'Gelesen ' + timeAgo(s.lastScanAt) : 'Noch nicht gelesen'}</span>
        </div>
        <div class="source-actions">
          <button class="btn btn-ghost btn-sm" type="button" data-action="source-edit" data-id="${esc(s.id)}">Bearbeiten</button>
          <button class="btn btn-ghost btn-danger-ghost btn-sm" type="button" data-action="source-delete" data-id="${esc(s.id)}">Entfernen</button>
        </div>
      </div>`;
    }).join('');
    let missingHtml = '';
    if (missing.length) {
      missingHtml = `<section class="section missing-section" id="missing-files">
        <div class="section-head"><h2 class="section-title">Fehlende Dateien</h2><span class="section-sub">${missing.length} ${missing.length === 1 ? 'Eintrag' : 'Einträge'}</span></div>
        <p class="panel-text">Diese Filme und Folgen wurden früher gefunden, liegen aber nicht mehr auf der Platte. Sie erscheinen nicht mehr in Filme und Serien.</p>
        <div class="missing-list">${missing.map((m) => {
          const title = m.kind === 'episode'
            ? `${m.title} · ${epLabel(m.season, m.episode)}${m.episodeTitle ? ' – ' + m.episodeTitle : ''}`
            : `${m.title}${m.year ? ' (' + m.year + ')' : ''}`;
          return `<div class="missing-row">
            <div class="missing-info"><strong>${esc(title)}</strong><code title="${esc(m.path)}">${esc(m.path)}</code></div>
            <span class="chip chip-missing">Fehlt</span>
          </div>`;
        }).join('')}</div>
      </section>`;
    }
    return html + `<div class="source-grid">${cards}</div>` + missingHtml;
  }

  function enrichProgressHtml(st) {
    if (!st) return '';
    if (st.running) {
      const pct = st.total ? Math.round((st.done / st.total) * 100) : 0;
      return `<div class="enrich-box"><div class="enrich-text">Lade Metadaten … ${st.done} von ${st.total || '?'}</div><div class="bar"><span style="width:${pct}%"></span></div></div>`;
    }
    if (st.error) return `<div class="test-box test-error" style="margin-bottom:12px"><div class="test-head"><strong>${esc(st.error)}</strong></div></div>`;
    if (st.finished && st.message) return `<div class="test-box test-ok" style="margin-bottom:12px"><div class="test-head"><strong>✓ ${esc(st.message)}</strong></div></div>`;
    if (st.message) return `<div class="test-box" style="margin-bottom:12px"><div class="test-head"><span>${esc(st.message)}</span></div></div>`;
    return '';
  }

  function renderSettings() {
    const tab = ['general', 'sources', 'stats'].includes(state.settingsTab) ? state.settingsTab : 'general';
    const srcCount = (state.sources || []).length;
    const tabsDef = [['general', 'Allgemein'], ['sources', 'Speicherorte'], ['stats', 'Verwaltung']];
    const subs = {
      general: 'Wiedergabe, Profile, Kategorien, Metadaten und Daten',
      sources: 'Ordner und NAS verwalten',
      stats: 'Speicher, größte und doppelte Filme',
    };
    const tabBar = `<div class="tabs" role="tablist" aria-label="Einstellungen">${tabsDef.map(([id, label]) => `<button class="tab ${tab === id ? 'active' : ''}" type="button" role="tab" aria-selected="${tab === id}" data-action="settings-tab" data-tab="${id}"><span>${label}</span>${id === 'sources' ? `<em class="tab-count">${srcCount}</em>` : ''}</button>`).join('')}</div>`;
    const body = tab === 'sources' ? renderSources() : tab === 'stats' ? renderStats() : renderSettingsGeneral();
    return `<div class="view-head"><div><h1 class="view-title">Einstellungen</h1><p class="view-sub">${subs[tab]}</p></div></div>${tabBar}${body}`;
  }

  function renderSettingsGeneral() {
    const s = state.settings;
    const info = state.appInfo;
    const c = state.library.counts || {};
    const incCount = (state.library.incomplete && state.library.incomplete.count) || 0;
    const profiles = s.profiles || [];
    return `<div class="settings-grid">
      <div class="panel">
        <h2>Wiedergabe &amp; Ansicht</h2>
        <div class="field">
          <label for="start-view">Seite beim Öffnen</label>
          <select id="start-view" data-change="start-view">
            ${START_VIEWS.map((o) => `<option value="${o.id}" ${(s.startView || 'discover') === o.id ? 'selected' : ''}>${o.label}</option>`).join('')}
          </select>
        </div>
        <div class="field">
          <label for="layout-select">Ansicht für Filme und Serien</label>
          <select id="layout-select" data-change="layout">
            <option value="grid" ${s.layout !== 'list' ? 'selected' : ''}>Karten (Grid)</option>
            <option value="list" ${s.layout === 'list' ? 'selected' : ''}>Kompakte Liste</option>
          </select>
        </div>
        <label class="check-row" style="margin-top:14px"><input type="checkbox" data-change="auto-play-next" ${s.autoPlayNext ? 'checked' : ''}><span>Nächste Folge automatisch starten</span></label>
        <label class="check-row"><input type="checkbox" data-change="start-fullscreen" ${s.startFullscreen ? 'checked' : ''}><span>Beim Öffnen im Vollbild starten</span></label>
        <label class="check-row"><input type="checkbox" data-change="scan-on-start" ${s.scanOnStart ? 'checked' : ''}><span>Bibliothek beim Öffnen neu einlesen</span></label>
        <p class="panel-text small">Neue Dateien werden zusätzlich automatisch erkannt: Die App überwacht die eingeschalteten Ordner und liest sie bei Änderungen neu ein.</p>
      </div>

      <div class="panel">
        <h2>Sprache</h2>
        <div class="field">
          <label for="lang-select">Sprache der Oberfläche</label>
          <select id="lang-select" data-change="lang">
            <option value="system" ${(s.lang || 'system') === 'system' ? 'selected' : ''}>Systemsprache (Standard)</option>
            <option value="de" ${s.lang === 'de' ? 'selected' : ''}>Deutsch</option>
            <option value="en" ${s.lang === 'en' ? 'selected' : ''}>English</option>
          </select>
          <small>„Systemsprache“ übernimmt die Windows-Sprache. Bei anderen Sprachen als Deutsch wird Englisch verwendet. Metadaten von TMDB werden in der gewählten Sprache geladen.</small>
        </div>
      </div>

      ${renderCategoriesSettings()}

      <div class="panel">
        <h2>Updates</h2>
        <p class="panel-text">Aktuelle Version: <strong>${esc(info.version || '')}</strong></p>
        <div class="field">
          <label for="update-mode">Update-Verhalten</label>
          <select id="update-mode" data-change="update-mode">
            <option value="manual" ${(s.updateMode || 'manual') === 'manual' ? 'selected' : ''}>Manuell: Hinweis anzeigen, Installation auf Klick</option>
            <option value="auto" ${s.updateMode === 'auto' ? 'selected' : ''}>Automatisch: Updates im Hintergrund herunterladen und installieren</option>
          </select>
        </div>
        <div class="settings-actions" style="margin-top:12px">
          <button class="btn btn-ghost" type="button" data-action="update-check" id="update-check-btn">Jetzt nach Updates suchen</button>
          <button class="btn btn-primary hidden" type="button" data-action="update-install" id="update-install-btn">Jetzt installieren</button>
        </div>
        <div id="update-status" class="update-status"><span>${esc(updateStatusText())}</span></div>
        <p class="panel-text small">Die App prüft beim Start und danach regelmäßig, ob auf GitHub eine neue Version erschienen ist. Updates kommen von github.com/xNeophytex/MovieLibrary/releases.</p>
      </div>

      <div class="panel">
        <h2>Nutzerprofile</h2>
        <p class="panel-text">Jedes Profil hat eigenen Fortschritt, Verlauf, Favoriten, Merkzettel, eigene Kategorien, Wiedergabegeschwindigkeit und Merkposition. Mit einer PIN (4 bis 8 Ziffern) lässt sich ein Profil schützen. Über die Altersfreigabe (FSK) siehst du in einem Profil nur Titel bis zur gewählten Freigabe; Titel ohne bekannte Freigabe werden dann ausgeblendet.</p>
        <div class="profile-list">
          ${profiles.map((p) => `<div class="profile-row ${p.active ? 'is-active' : ''}">
            <div class="profile-name"><strong>${esc(p.name)}</strong>${p.active ? '<span class="chip chip-ok">Aktiv</span>' : ''}${p.hasPin ? '<span class="chip" title="Mit PIN geschützt">PIN</span>' : ''}${p.maxAge != null ? `<span class="chip chip-age" title="Altersfreigabe: nur Titel bis FSK ${p.maxAge}">FSK ${p.maxAge}</span>` : ''}</div>
            <div class="profile-actions">
              <select class="filter-select profile-age" data-change="profile-age" data-id="${p.id}" data-name="${esc(p.name)}" aria-label="Altersfreigabe für ${esc(p.name)}" title="Nur Titel bis zu dieser Altersfreigabe anzeigen">
                <option value="" ${p.maxAge == null ? 'selected' : ''}>Alle Altersfreigaben</option>
                ${[0, 6, 12, 16, 18].map((a) => `<option value="${a}" ${p.maxAge === a ? 'selected' : ''}>FSK ${a}</option>`).join('')}
              </select>
              ${p.active ? '' : `<button class="btn btn-ghost btn-sm" type="button" data-action="profile-switch" data-id="${p.id}">Wählen</button>`}
              <button class="btn btn-ghost btn-sm" type="button" data-action="profile-rename" data-id="${p.id}" data-name="${esc(p.name)}">Umbenennen</button>
              ${p.hasPin
                ? `<button class="btn btn-ghost btn-sm" type="button" data-action="profile-pin-change" data-id="${p.id}" data-name="${esc(p.name)}">PIN ändern</button><button class="btn btn-ghost btn-sm" type="button" data-action="profile-pin-remove" data-id="${p.id}" data-name="${esc(p.name)}">PIN entfernen</button>`
                : `<button class="btn btn-ghost btn-sm" type="button" data-action="profile-pin-set" data-id="${p.id}" data-name="${esc(p.name)}">PIN setzen</button>`}
              ${profiles.length > 1 ? `<button class="btn btn-ghost btn-danger-ghost btn-sm" type="button" data-action="profile-delete" data-id="${p.id}" data-name="${esc(p.name)}">Löschen</button>` : ''}
            </div>
          </div>`).join('') || '<p class="muted small">Standard-Profil wird angelegt …</p>'}
        </div>
        <div class="inline-field" style="margin-top:12px">
          <input id="profile-new-name" class="plain-input" type="text" maxlength="40" placeholder="Neues Profil, z. B. Familie" autocomplete="off">
          <button class="btn btn-primary" type="button" data-action="profile-create">Anlegen</button>
        </div>
      </div>

      <div class="panel">
        <h2>Metadaten von TMDB</h2>
        <p class="panel-text">Cover, Beschreibungen, Jahre, Genres, Folgenamen, Trailer sowie Besetzung und Regie kommen von TMDB (The Movie Database). Dafür brauchst du einen kostenlosen API-Schlüssel.</p>
        <div class="field">
          <label for="tmdb-key">API-Schlüssel</label>
          <div class="inline-field">
            <input id="tmdb-key" class="mono" type="text" placeholder="TMDB-API-Schlüssel (v3) oder Lesetoken (v4)" value="${esc(s.tmdbKey || '')}" autocomplete="off" spellcheck="false">
            <button class="btn btn-primary" type="button" data-action="save-tmdb">Speichern</button>
          </div>
          <small>Den Schlüssel bekommst du kostenlos auf themoviedb.org (Einstellungen → API). Ohne Schlüssel bleiben Dateiname und Farbverlauf.</small>
        </div>
        <div class="settings-actions" style="margin-top:12px">
          <button class="btn btn-ghost" type="button" data-action="test-tmdb">Schlüssel prüfen</button>
          <button class="btn btn-ghost" type="button" data-action="start-enrich">Jetzt Metadaten laden</button>
          <button class="btn btn-ghost" type="button" data-action="reload-meta" title="Lädt Metadaten, Trailer und Besetzung für alle Titel neu von TMDB">Alle Metadaten neu laden</button>
        </div>
        <label class="check-row"><input type="checkbox" data-change="auto-enrich" ${s.autoEnrich ? 'checked' : ''}><span>Nach dem Aktualisieren automatisch Metadaten laden</span></label>
        <div id="enrich-line">${enrichProgressHtml(state.enrich)}</div>
        <p class="panel-text small">Metadaten und Bilder von TMDB. Gefundene Titel werden zur Suche an TMDB gesendet.</p>
      </div>

      <div class="panel">
        <h2>Bibliothek</h2>
        ${incCount ? `<div class="fix-hint"><div><strong>${incCount} ${incCount === 1 ? 'Titel braucht' : 'Titel brauchen'} Metadaten oder ein Cover.</strong><span class="muted small">Prüfe die Liste und ergänze die fehlenden Daten.</span></div><button class="btn btn-ghost btn-sm" type="button" data-action="goto-fixlist">Fehlende Daten öffnen</button></div>` : ''}
        <div class="stat-row">
          <div><strong>${c.movies || 0}</strong><span>Filme</span></div>
          <div><strong>${c.series || 0}</strong><span>Serien</span></div>
          <div><strong>${c.episodes || 0}</strong><span>Folgen</span></div>
          <div><strong>${c.missing || 0}</strong><span>Fehlend</span></div>
        </div>
        <div class="settings-actions" style="margin-top:14px">
          <button class="btn btn-ghost" type="button" data-action="refresh">Jetzt aktualisieren</button>
          <button class="btn btn-ghost" type="button" data-action="goto-sources">Speicherorte verwalten</button>
        </div>
        <p class="panel-text small">Beim Aktualisieren werden alle eingeschalteten Speicherorte neu gelesen. Neue Dateien erscheinen automatisch, gelöschte verschwinden. Deine Favoriten und Fortschritte bleiben erhalten.</p>
      </div>

      <div class="panel">
        <h2>Player</h2>
        <p class="panel-text">${info.mpvFound
          ? 'Der eingebaute Player (mpv) ist bereit. Er spielt alle gängigen Formate – auch MKV, H.265, AVI und DTS-Ton.'
          : '<strong style="color:#ffb0a0">Der Player (mpv) wurde nicht gefunden.</strong> Lege <code>mpv.exe</code> unter <code>portable\\\\mpv\\\\mpv.exe</code> neben die MovieLibrary.exe ab.'}</p>
        <p class="panel-text small">Tastenkürzel im Player: Leertaste = Pause, ← / → = 10 Sekunden zurück/vor, ↑ / ↓ = Lautstärke, M = Ton an/aus, F / F11 = Vollbild, P = Bild-in-Bild, Esc = Player schließen. Gewählte Tonspur und Untertitel werden pro Film bzw. Serie gemerkt. Die Wiedergabegeschwindigkeit (0,5× bis 2×) stellst du in der Steuerleiste ein; sie wird pro Profil gemerkt. Der Schlaf-Timer findest du ebenfalls in der Steuerleiste (Minuten oder „Nach dieser Folge“).</p>
      </div>

      <div class="panel">
        <h2>Daten &amp; Speicher</h2>
        <div class="path-box"><code title="${esc(info.dataDir || '')}">${esc(info.dataDir || '')}</code><button class="btn btn-ghost btn-sm" type="button" data-action="open-data">Öffnen</button></div>
        <div class="settings-actions">
          <button class="btn btn-ghost btn-sm" type="button" data-action="clear-history">Verlauf &amp; Fortschritt löschen</button>
          <button class="btn btn-ghost btn-sm" type="button" data-action="clear-favorites">Favoriten löschen</button>
          <button class="btn btn-ghost btn-sm" type="button" data-action="clear-images">Bilder neu laden</button>
          <button class="btn btn-ghost btn-danger-ghost btn-sm" type="button" data-action="reset-library">Bibliothek zurücksetzen</button>
        </div>
        <p class="panel-text small">„Bilder neu laden“ entfernt Cover, Beschreibungen und Folgenbilder; sie werden beim nächsten Metadaten-Lauf neu geladen. Eigene Cover bleiben erhalten. „Bibliothek zurücksetzen“ entfernt alle Speicherorte, Favoriten, Profile-Daten und den Verlauf – deine Dateien bleiben unberührt.</p>
        <h2 style="margin-top:18px">Backup</h2>
        <p class="panel-text">Sichere Fortschritt, Profile, Favoriten, Merkzettel, Speicherorte und Einstellungen in einer Datei und stelle sie daraus wieder her.</p>
        <div class="settings-actions">
          <button class="btn btn-ghost btn-sm" type="button" data-action="backup-save">Backup speichern</button>
          <button class="btn btn-ghost btn-sm" type="button" data-action="backup-restore">Backup wiederherstellen</button>
        </div>
        <p class="panel-text small">Beim Wiederherstellen wird vorher automatisch eine Sicherung im Datenordner abgelegt (backup-vor-wiederherstellung.db).</p>
      </div>
    </div>`;
  }

  function updateEnrichLine() {
    const el = $('#enrich-line');
    if (el) el.innerHTML = enrichProgressHtml(state.enrich);
  }

  // ---------- Sprache & Updates ----------

  async function applyLanguage(setting, notifyBackend = true) {
    const lang = window.I18N ? window.I18N.setSetting(setting || 'system') : 'de';
    if (notifyBackend) {
      try { await invoke('set_language', { lang }); } catch { /* egal */ }
    }
    return lang;
  }

  function updateMode() { return state.settings.updateMode === 'auto' ? 'auto' : 'manual'; }

  function updateStatusText() {
    const u = state.update;
    switch (u.status) {
      case 'checking': return 'Suche nach Updates …';
      case 'uptodate': return `Du hast die neueste Version (${state.appInfo.version || u.latestVersion || ''}).`;
      case 'available': return `Update verfügbar: Version ${u.latestVersion}`;
      case 'downloading':
        return u.percent == null
          ? `Update ${u.latestVersion} wird heruntergeladen und installiert …`
          : `Update ${u.latestVersion} wird heruntergeladen … ${u.percent} %`;
      case 'installing': return `Update ${u.latestVersion} wird installiert, die App startet neu …`;
      case 'error': return u.error || 'Noch nicht geprüft.';
      default: return 'Noch nicht geprüft.';
    }
  }

  function renderUpdateBanner() {
    const el = $('#update-banner');
    if (!el) return;
    const u = state.update;
    if (u.installing || u.status === 'downloading' || u.status === 'installing') {
      el.innerHTML = `<div class="update-banner-text"><span class="spinner update-spinner"></span><span>${esc(updateStatusText())}</span></div>`;
      el.classList.remove('hidden');
      return;
    }
    if (u.available && u.status === 'available' && u.dismissedVersion !== u.latestVersion) {
      el.innerHTML = `<div class="update-banner-text"><svg viewBox="0 0 24 24"><path d="M12 4v11"/><polyline points="7.5 10.5 12 15 16.5 10.5"/><path d="M5 19.5h14"/></svg><span>Update verfügbar: Version ${esc(u.latestVersion)}</span></div>
        <div class="update-banner-actions">
          <button class="btn btn-primary btn-sm" type="button" data-action="update-install">Jetzt installieren</button>
          <button class="btn btn-ghost btn-sm" type="button" data-action="update-dismiss">Später</button>
        </div>`;
      el.classList.remove('hidden');
      return;
    }
    el.classList.add('hidden');
    el.innerHTML = '';
  }

  function syncUpdateUi() {
    const st = $('#update-status');
    if (st) st.innerHTML = `<span>${esc(updateStatusText())}</span>`;
    const checkBtn = $('#update-check-btn');
    if (checkBtn) checkBtn.disabled = state.update.checking || state.update.installing;
    const installBtn = $('#update-install-btn');
    if (installBtn) {
      const show = state.update.available && state.update.status === 'available' && !state.update.installing;
      installBtn.classList.toggle('hidden', !show);
    }
    renderUpdateBanner();
  }

  async function checkForUpdate(opts = {}) {
    const u = state.update;
    if (u.checking || u.installing) return;
    u.checking = true;
    u.status = 'checking';
    u.error = null;
    syncUpdateUi();
    let res = null;
    let err = null;
    try {
      res = await invoke('check_update');
    } catch (e) {
      err = (e && e.message) ? String(e.message) : String(e);
    }
    u.checking = false;
    u.lastCheckAt = Date.now();
    if (err) {
      u.status = 'error';
      u.error = err;
      if (opts.manual) toast(err, 'error');
      syncUpdateUi();
      return;
    }
    u.latestVersion = (res && res.latestVersion) || '';
    u.available = !!(res && res.available);
    u.downloadUrl = (res && res.downloadUrl) || '';
    u.size = (res && res.size) || 0;
    u.error = null;
    if (u.available) {
      u.status = 'available';
      if (updateMode() === 'auto') {
        syncUpdateUi();
        await installUpdate();
        return;
      }
      if (opts.manual) toast(`Update verfügbar: Version ${u.latestVersion}`, 'info');
    } else {
      u.status = 'uptodate';
      if (opts.manual) toast(`Du hast die neueste Version (${(res && res.currentVersion) || state.appInfo.version || ''}).`, 'success');
    }
    syncUpdateUi();
  }

  async function installUpdate() {
    const u = state.update;
    if (u.installing || !u.latestVersion || !u.downloadUrl) return;
    u.installing = true;
    u.status = 'downloading';
    u.percent = null;
    u.error = null;
    syncUpdateUi();
    try {
      await invoke('install_update', { version: u.latestVersion, url: u.downloadUrl, size: u.size || 0 });
      u.status = 'installing';
      syncUpdateUi();
    } catch (e) {
      u.installing = false;
      u.status = 'available';
      const msg = (e && e.message) ? String(e.message) : String(e);
      u.error = msg;
      toast(msg, 'error');
      syncUpdateUi();
    }
  }

  function setupUpdateEvents() {
    try {
      if (!window.__TAURI__ || !window.__TAURI__.event) return;
      window.__TAURI__.event.listen('update-progress', (ev) => {
        const p = (ev && ev.payload) || {};
        const u = state.update;
        if (!u.installing) return;
        const total = Number(p.total) || 0;
        if (total > 0) u.percent = Math.min(100, Math.round((Number(p.downloaded) || 0) / total * 100));
        // Nur die Prozenttexte aktualisieren, damit der Spinner nicht bei jedem Fortschritt neu startet.
        const txt = updateStatusText();
        const st = document.querySelector('#update-status span');
        if (st) st.textContent = txt;
        const bt = document.querySelector('#update-banner .update-banner-text > span:last-child');
        if (bt) bt.textContent = txt;
      });
    } catch { /* egal */ }
  }

  function initUpdates() {
    setupUpdateEvents();
    setTimeout(() => { checkForUpdate({ auto: true }); }, 2500);
    setInterval(() => { checkForUpdate({ auto: true }); }, 3 * 60 * 60 * 1000);
  }

  // ---------- Navigation ----------

  function setView(view, opts = {}) {
    hideCtxMenu();
    if (state.player.open) {
      closePlayer(false).then(() => setView(view, opts));
      return;
    }
    state.view = view;
    if (opts.tab) {
      if (view === 'settings') state.settingsTab = opts.tab;
      if (view === 'lists') state.listsTab = opts.tab;
    }
    if (view !== 'search') {
      state.search = '';
      state.searchToken++;
      state.searchResults = null;
      state.searchLoading = false;
      const si = $('#search-input');
      if (si && si.value) si.value = '';
    }
    state.seriesKey = null;
    state.seriesDetail = null;
    if (view === 'lists') state.categoryId = null;
    if (view === 'series' && opts.key) state.seriesKey = opts.key;
    const main = $('#main');
    if (main) main.scrollTop = 0;
    render();
    if (view === 'series' && opts.key) loadSeriesDetail(opts.key);
    if (view === 'settings' && state.settingsTab === 'stats') loadStats();
  }

  async function loadSeriesDetail(key) {
    try {
      const d = await invoke('get_series', { key });
      if (state.view === 'series' && state.seriesKey === key) {
        state.seriesDetail = d;
        render();
        loadRecommendations('series', key, '#series-recs');
      }
    } catch (e) {
      toast('Serie konnte nicht geladen werden: ' + e, 'error');
      setView('series');
    }
  }

  function showBanner(errors) {
    const b = $('#banner');
    if (!errors || !errors.length) {
      b.classList.add('hidden');
      b.innerHTML = '';
      return;
    }
    b.innerHTML = `<div class="banner-icon"><svg viewBox="0 0 24 24"><path d="M12 3 2.5 20h19z"/><line x1="12" y1="9.5" x2="12" y2="14.5"/><circle cx="12" cy="17.2" r=".6" fill="currentColor"/></svg></div>
      <div class="banner-body"><strong>Nicht alle Speicherorte konnten gelesen werden:</strong>
        <ul>${errors.map((er) => `<li><span class="banner-source">${esc(er.label)}:</span> ${esc(er.message)}</li>`).join('')}</ul>
      </div>`;
    b.classList.remove('hidden');
  }

  // ---------- Scannen & Metadaten ----------

  async function runScan(opts = {}) {
    if (state.scanBusy) return;
    state.scanBusy = true;
    const btn = $('#refresh-btn');
    if (btn) { btn.classList.add('is-loading'); btn.disabled = true; }
    scanProgressStart();
    try {
      const res = await invoke('scan_library');
      showBanner(res.errors || []);
      const parts = [];
      if (res.added) parts.push(`${res.added} neu`);
      if (res.removed) parts.push(`${res.removed} entfernt`);
      parts.push(`${res.files} ${res.files === 1 ? 'Datei' : 'Dateien'} gefunden`);
      if (res.errors && res.errors.length) toast('Aktualisieren: Nicht alle Speicherorte konnten gelesen werden.', 'error');
      else if (!opts.silent || res.added || res.removed) toast('Aktualisiert: ' + parts.join(', '), 'success');
      await Promise.all([loadLibrary(), loadSources()]);
      if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
      if (state.view === 'settings') render();
      await maybeStartEnrich();
    } catch (e) {
      if (!opts.silent) toast('Aktualisieren fehlgeschlagen: ' + e, 'error');
    } finally {
      scanProgressStop();
      state.scanBusy = false;
      if (btn) { btn.classList.remove('is-loading'); btn.disabled = false; }
    }
  }

  async function maybeStartEnrich() {
    if (!state.settings.tmdbKey || !state.settings.autoEnrich) return;
    try {
      const st = await invoke('start_enrich', { force: false });
      state.enrich = st;
      if (st.running) {
        pollEnrich();
        if (state.view === 'settings') updateEnrichLine();
      } else if (state.view === 'settings') {
        updateEnrichLine();
      }
    } catch { /* egal */ }
  }

  function pollEnrich() {
    if (state.enrichTimer) return;
    state.enrichTimer = setInterval(async () => {
      let st;
      try { st = await invoke('enrich_status'); } catch { return; }
      state.enrich = st;
      if (state.view === 'settings') updateEnrichLine();
      if (!st.running) {
        clearInterval(state.enrichTimer);
        state.enrichTimer = null;
        if (st.finished) {
          if (st.error) toast('Metadaten: ' + st.error, 'error');
          else if (st.total > 0) {
            toast(`Metadaten geladen: ${st.found} gefunden, ${st.not_found} ohne Treffer${st.failed ? ', ' + st.failed + ' fehlgeschlagen' : ''}`, st.failed ? 'error' : 'success');
          }
          await loadLibrary();
          if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
          if (state.view === 'settings') render();
        }
      }
    }, 900);
  }

  // ---------- Favoriten, Gesehen, Merkzettel, Details ----------

  async function toggleFavorite(kind, ref, on) {
    try {
      await invoke('toggle_favorite', { kind, reference: String(ref), on });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    await loadLibrary();
    if (state.detailItem) {
      const upd = state.library.movies.find((x) => x.id === state.detailItem.id);
      if (upd) openDetail(upd);
    }
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
  }

  async function toggleWatchlist(kind, ref, on) {
    try {
      await invoke('toggle_watchlist', { kind, reference: String(ref), on });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    await loadLibrary();
    if (state.detailItem) {
      const upd = state.library.movies.find((x) => x.id === state.detailItem.id);
      if (upd) openDetail(upd);
    }
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
  }

  async function toggleWatched(itemId, watched) {
    try {
      await invoke('set_watched', { itemId: Number(itemId), watched });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    await loadLibrary();
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
  }

  async function setSeriesWatched(key, season, watched) {
    try {
      await invoke('set_series_watched', { seriesKey: key, season, watched });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    toast(watched ? (season == null ? 'Serie als gesehen markiert.' : 'Staffel als gesehen markiert.') : (season == null ? 'Serie als ungesehen markiert.' : 'Staffel als ungesehen markiert.'), 'success');
    await loadLibrary();
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
  }

  async function resetProgress(itemId) {
    try {
      await invoke('reset_progress', { itemId: Number(itemId) });
    } catch (e) {
      toast(String(e), 'error');
      return;
    }
    toast('Fortschritt zurückgesetzt.', 'success');
    await loadLibrary();
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
  }

  function openDetail(m) {
    if (!m) return;
    state.detailItem = m;
    const pb = m.progress;
    const continueLabel = pb && !pb.watched && pb.position >= 3 ? `Weiter ab ${fmt(pb.position)}` : 'Abspielen';
    const url = m.poster ? posterUrl(m.poster) : '';
    const badges = [
      m.year ? `<span class="badge badge-pill">${m.year}</span>` : '',
      m.resolution ? `<span class="badge badge-pill">${esc(m.resolution)}</span>` : '',
      m.runtime ? `<span class="badge badge-pill">${fmtDuration(m.runtime)}</span>` : '',
      m.rating ? `<span class="badge badge-pill">★ ${Number(m.rating).toFixed(1)}</span>` : '',
      m.ageRating != null ? `<span class="badge badge-pill badge-age" title="Altersfreigabe (FSK)">FSK ${m.ageRating}</span>` : '',
      pb && pb.watched ? '<span class="badge badge-pill">✓ Gesehen</span>' : '',
    ].join('');
    const crew = m.directors && m.directors.length
      ? `<p class="detail-crew"><span>Regie:</span> ${m.directors.map(personBtn).join(', ')}</p>` : '';
    $('#detail-panel').innerHTML = `
      <button class="icon-btn detail-close" type="button" data-close="detail" aria-label="Schließen">${X_ICON}</button>
      <div class="detail-poster" style="${gradientFor(m.title)}">
        <div class="poster-fallback"><span class="poster-initials">${esc(initials(m.title))}</span></div>
        ${url ? `<img class="poster-img" src="${esc(url)}" alt="" onerror="this.classList.add('is-broken')">` : ''}
      </div>
      <div class="detail-info">
        <div class="detail-badges">${badges}</div>
        <h2 class="detail-title">${esc(m.title)}</h2>
        ${m.genres && m.genres.length ? `<p class="detail-genres">${m.genres.map(esc).join(' · ')}</p>` : ''}
        <p class="detail-desc">${m.overview ? esc(m.overview) : '<span class="muted">Keine Beschreibung vorhanden. Über „Metadaten ändern“ kannst du bei TMDB suchen.</span>'}</p>
        ${crew}
        ${castBlockHtml(m.cast, 'Besetzung')}
        <div class="detail-path"><code title="${esc(m.path)}">${esc(m.path)}</code></div>
        <div class="detail-actions">
          <button class="btn btn-primary btn-lg" type="button" data-action="play-item" data-id="${m.id}">${PLAY_ICON}<span>${continueLabel}</span></button>
          <button class="btn btn-ghost btn-lg ${m.fav ? 'is-fav' : ''}" type="button" data-action="fav" data-kind="movie" data-ref="${m.id}" data-on="${m.fav ? '1' : '0'}" data-modal="detail">${HEART_ICON}<span>Favorit</span></button>
          <button class="btn btn-ghost btn-lg ${m.wl ? 'is-wl' : ''}" type="button" data-action="toggle-watchlist" data-kind="movie" data-ref="${m.id}" data-on="${m.wl ? '1' : '0'}" data-modal="detail">${BOOKMARK_ICON}<span>${m.wl ? 'Gemerkt' : 'Merken'}</span></button>
          <button class="btn btn-ghost btn-lg" type="button" data-action="open-cats" data-kind="movie" data-ref="${m.id}" data-title="${esc(m.title)}">${TAG_ICON}<span>Kategorien</span></button>
          ${m.trailer ? `<button class="btn btn-ghost btn-lg" type="button" data-action="play-trailer" data-key="${esc(m.trailer)}" data-title="${esc(m.title)}">▶ Trailer</button>` : ''}
          <button class="btn btn-ghost btn-lg" type="button" data-action="pick-cover" data-kind="movie" data-ref="${m.id}">Eigenes Cover wählen</button>
          ${m.customCover ? `<button class="btn btn-ghost btn-lg" type="button" data-action="remove-cover" data-kind="movie" data-ref="${m.id}">Eigenes Cover entfernen</button>` : ''}
          <button class="btn btn-ghost btn-lg" type="button" data-action="open-meta" data-kind="movie" data-ref="${m.id}" data-title="${esc(m.title)}">${m.tmdbId ? 'Metadaten ändern' : 'TMDB-Eintrag wählen'}</button>
        </div>
        ${!m.tmdbId ? '<p class="detail-no-tmdb muted small">Kein TMDB-Treffer – wähle den Eintrag von Hand oder setze ein eigenes Cover.</p>' : ''}
        <div class="detail-links">
          <button class="link-btn" type="button" data-action="open-ext" data-path="${esc(m.path)}">Extern öffnen</button>
          <span>·</span>
          <button class="link-btn" type="button" data-action="reveal" data-path="${esc(m.path)}">Im Explorer zeigen</button>
          ${(pb && (pb.position > 0 || pb.watched)) ? `<span>·</span><button class="link-btn" type="button" data-action="reset-progress" data-id="${m.id}">Fortschritt zurücksetzen</button>` : ''}
        </div>
        ${m.tmdbId ? '<p class="detail-tmdb">Metadaten von TMDB</p>' : ''}
        <div id="detail-collection"></div>
        <div class="detail-recs" id="detail-recs"></div>
      </div>`;
    $('#detail-modal').classList.remove('hidden');
    loadRecommendations('movie', String(m.id), '#detail-recs');
    loadCollection(m);
  }

  function recCardHtml(r) {
    const url = r.poster ? posterUrl(r.poster) : '';
    const img = url
      ? `<img class="poster-img" src="${esc(url)}" alt="" loading="lazy" onerror="this.classList.add('is-broken')">`
      : '';
    const sub = [r.year, r.rating ? '★ ' + Number(r.rating).toFixed(1) : ''].filter(Boolean).join(' · ');
    let action;
    if (r.movieId) action = `<button class="btn btn-ghost btn-sm" type="button" data-action="open-movie" data-id="${r.movieId}">Öffnen</button>`;
    else if (r.seriesKey) action = `<button class="btn btn-ghost btn-sm" type="button" data-action="open-series" data-key="${esc(r.seriesKey)}">Öffnen</button>`;
    else action = '<span class="chip">Nicht in der Bibliothek</span>';
    return `<article class="rec-card">
      <div class="rec-poster" style="${gradientFor(r.title)}">
        <div class="poster-fallback"><span class="poster-initials">${esc(initials(r.title))}</span></div>
        ${img}
      </div>
      <div class="rec-info">
        <h3 title="${esc(r.title)}">${esc(r.title)}</h3>
        <p>${esc(sub || '')}</p>
        ${r.overview ? `<p class="rec-desc">${esc(r.overview)}</p>` : ''}
        ${action}
      </div>
    </article>`;
  }

  async function loadRecommendations(kind, ref, selector) {
    const token = ++state.recsToken;
    const container = $(selector);
    if (!container) return;
    if (!state.settings.tmdbKey) { container.innerHTML = ''; return; }
    container.innerHTML = '<p class="recs-loading muted small">Empfehlungen werden geladen …</p>';
    let list;
    try {
      list = await invoke('get_recommendations', { kind, reference: String(ref) });
    } catch (e) {
      if (token === state.recsToken) { const c = $(selector); if (c) c.innerHTML = ''; }
      return;
    }
    if (token !== state.recsToken) return;
    if (kind === 'movie' && (!state.detailItem || String(state.detailItem.id) !== String(ref))) return;
    if (kind === 'series' && (state.view !== 'series' || state.seriesKey !== ref)) return;
    const c = $(selector);
    if (!c) return;
    if (!list || !list.length) { c.innerHTML = ''; return; }
    c.innerHTML = `<section class="section recs-section">
      <div class="section-head"><h2 class="section-title">Ähnliche ${kind === 'series' ? 'Serien' : 'Filme'}</h2><span class="section-sub">von TMDB</span></div>
      <div class="rec-row">${list.map(recCardHtml).join('')}</div>
    </section>`;
  }

  function closeModal(what) {
    const modal = $(`#${what}-modal`);
    if (modal) modal.classList.add('hidden');
    if (what === 'detail') state.detailItem = null;
    if (what === 'cat') { state.catDialog = null; const panel = $('#cat-panel'); if (panel) panel.innerHTML = ''; }
    if (what === 'source') state.sourceDialog = null;
    if (what === 'meta') state.metaDialog = null;
    if (what === 'pin') closePinModal();
    if (what === 'trailer') {
      const frame = $('#trailer-frame');
      if (frame) frame.innerHTML = '';
    }
  }

  function openTrailer(key, title) {
    if (!key) return;
    $('#trailer-title').textContent = title ? `Trailer: ${title}` : 'Trailer';
    $('#trailer-frame').innerHTML = `<iframe src="https://www.youtube-nocookie.com/embed/${encodeURIComponent(key)}?autoplay=1&rel=0" title="Trailer" allow="autoplay; encrypted-media; fullscreen; picture-in-picture" allowfullscreen frameborder="0"></iframe>`;
    $('#trailer-modal').classList.remove('hidden');
  }

  function openPerson(name) {
    if (!name) return;
    closeModal('detail');
    state.personName = name;
    if (state.view !== 'person') state.personBack = state.view === 'series' && state.seriesKey ? 'series' : (state.view === 'search' ? 'discover' : state.view);
    setView('person');
  }

  // ---------- Profile & PIN ----------

  function renderPinModal() {
    const d = state.pinDialog;
    if (!d) return;
    const cfg = {
      unlock: { title: 'PIN eingeben', text: `„${d.name}“ ist mit einer PIN geschützt.`, label: 'PIN', ok: 'Entsperren', second: null },
      set: { title: 'PIN setzen', text: `Neue PIN für „${d.name}“ (4 bis 8 Ziffern).`, label: 'Neue PIN', ok: 'PIN speichern', second: null },
      change: { title: 'PIN ändern', text: `Aktuelle und neue PIN für „${d.name}“.`, label: 'Aktuelle PIN', ok: 'PIN ändern', second: 'Neue PIN (4 bis 8 Ziffern)' },
      remove: { title: 'PIN entfernen', text: `Gib die aktuelle PIN für „${d.name}“ ein.`, label: 'Aktuelle PIN', ok: 'PIN entfernen', second: null },
    }[d.mode];
    if (!cfg) return;
    $('#pin-title').textContent = cfg.title;
    $('#pin-text').textContent = cfg.text;
    $('#pin-label').textContent = cfg.label;
    $('#pin-ok').textContent = cfg.ok;
    const f2 = $('#pin-field2');
    if (f2) f2.classList.toggle('hidden', !cfg.second);
    if (cfg.second) $('#pin-label2').textContent = cfg.second;
    const err = $('#pin-error');
    if (err) { err.textContent = d.error || ''; err.classList.toggle('hidden', !d.error); }
  }

  function openPinModal(opts) {
    state.pinDialog = { mode: opts.mode, id: Number(opts.id), name: opts.name || '', error: '' };
    const i1 = $('#pin-input');
    const i2 = $('#pin-input2');
    if (i1) i1.value = '';
    if (i2) i2.value = '';
    renderPinModal();
    $('#pin-modal').classList.remove('hidden');
    setTimeout(() => { const f = $('#pin-input'); if (f) f.focus(); }, 40);
  }

  function closePinModal() {
    state.pinDialog = null;
    $('#pin-modal').classList.add('hidden');
    updateProfileSelect();
  }

  async function switchProfileTo(id, pin) {
    state.settings = await invoke('set_profile', { id: Number(id), pin: pin || null });
    state.unlockedProfiles.add(Number(id));
    closeModal('cat');
    state.categoryId = null;
    updateProfileSelect();
    const p = (state.settings.profiles || []).find((x) => x.active);
    toast(`Profil gewechselt: ${p ? p.name : ''}`.trim(), 'success');
    await loadLibrary();
    if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
    render();
  }

  async function requestProfileSwitch(id) {
    const p = (state.settings.profiles || []).find((x) => x.id === Number(id));
    if (!p || p.id === state.settings.activeProfile) { updateProfileSelect(); return; }
    if (p.hasPin && !state.unlockedProfiles.has(p.id)) {
      updateProfileSelect();
      openPinModal({ mode: 'unlock', id: p.id, name: p.name });
      return;
    }
    try {
      await switchProfileTo(p.id);
    } catch (e) {
      toast(String(e), 'error');
      updateProfileSelect();
    }
  }

  async function pinSubmit() {
    const d = state.pinDialog;
    if (!d) return;
    const p1 = ($('#pin-input') ? $('#pin-input').value : '').trim();
    const p2 = ($('#pin-input2') ? $('#pin-input2').value : '').trim();
    const fail = (msg) => { d.error = msg; renderPinModal(); const f = $('#pin-input'); if (f) f.focus(); };
    const okDigits = (v) => /^\d{4,8}$/.test(v);
    try {
      if (d.mode === 'unlock') {
        try {
          await switchProfileTo(d.id, p1);
          closePinModal();
        } catch (e) {
          fail('PIN ist falsch.');
        }
        return;
      }
      if (d.mode === 'set') {
        if (!okDigits(p1)) { fail('Die PIN muss aus 4 bis 8 Ziffern bestehen.'); return; }
        state.settings = await invoke('set_profile_pin', { id: d.id, currentPin: null, newPin: p1 });
        toast(`PIN für „${d.name}“ gesetzt.`, 'success');
      } else if (d.mode === 'change') {
        if (!okDigits(p2)) { fail('Die neue PIN muss aus 4 bis 8 Ziffern bestehen.'); return; }
        state.settings = await invoke('set_profile_pin', { id: d.id, currentPin: p1, newPin: p2 });
        toast(`PIN für „${d.name}“ geändert.`, 'success');
      } else if (d.mode === 'remove') {
        state.settings = await invoke('set_profile_pin', { id: d.id, currentPin: p1, newPin: null });
        toast(`PIN für „${d.name}“ entfernt.`, 'success');
      }
      closePinModal();
      render();
    } catch (e) {
      fail(String(e));
    }
  }

  // ---------- Kontextmenü ----------

  function hideCtxMenu() {
    const m = $('#ctx-menu');
    if (m) { m.classList.add('hidden'); m.innerHTML = ''; }
  }
  function ctxItem(action, label, attrs = '') {
    return `<button class="ctx-item" type="button" role="menuitem" data-action="${action}" ${attrs}>${label}</button>`;
  }
  function showCtxFor(el, x, y) {
    const type = el.dataset.ctx;
    const items = [];
    if (type === 'movie') {
      const m = state.library.movies.find((it) => it.id === Number(el.dataset.ctxId));
      if (!m) return;
      const pb = m.progress || {};
      items.push(ctxItem('open-movie', 'Details öffnen', `data-id="${m.id}"`));
      items.push(ctxItem('play-item', 'Abspielen', `data-id="${m.id}"`));
      items.push(ctxItem('open-meta', m.tmdbId ? 'Metadaten ändern …' : 'TMDB-Eintrag wählen …', `data-kind="movie" data-ref="${m.id}" data-title="${esc(m.title)}"`));
      items.push('<div class="ctx-sep"></div>');
      items.push(ctxItem('toggle-watched', pb.watched ? 'Als ungesehen markieren' : 'Als gesehen markieren', `data-id="${m.id}" data-watched="${pb.watched ? '1' : '0'}"`));
      items.push(ctxItem('fav', m.fav ? 'Aus Favoriten entfernen' : 'Zu Favoriten hinzufügen', `data-kind="movie" data-ref="${m.id}" data-on="${m.fav ? '1' : '0'}"`));
      items.push(ctxItem('toggle-watchlist', m.wl ? 'Vom Merkzettel entfernen' : 'Auf den Merkzettel', `data-kind="movie" data-ref="${m.id}" data-on="${m.wl ? '1' : '0'}"`));
      if (pb.position > 0 || pb.watched) items.push(ctxItem('reset-progress', 'Fortschritt zurücksetzen', `data-id="${m.id}"`));
      if (m.directors && m.directors.length) items.push(ctxItem('open-person', `Mehr von ${esc(m.directors[0])}`, `data-name="${esc(m.directors[0])}"`));
      items.push('<div class="ctx-sep"></div>');
      items.push(ctxItem('reveal', 'Im Explorer zeigen', `data-path="${esc(m.path)}"`));
    } else if (type === 'series') {
      const s = state.library.series.find((it) => it.key === el.dataset.ctxKey);
      if (!s) return;
      const allWatched = s.episodes > 0 && s.watched >= s.episodes;
      const anyProgress = allWatched || s.watched > 0 || s.started > 0;
      items.push(ctxItem('open-series', 'Öffnen', `data-key="${esc(s.key)}"`));
      if (s.nextUp) items.push(ctxItem('play-item', `Nächste Folge abspielen (${epLabel(s.nextUp.season, s.nextUp.episode)})`, `data-id="${s.nextUp.itemId}"`));
      if (!allWatched) items.push(ctxItem('set-series-watched', 'Serie als gesehen markieren', `data-key="${esc(s.key)}" data-watched="1"`));
      if (anyProgress) items.push(ctxItem('set-series-watched', 'Serie zurücksetzen', `data-key="${esc(s.key)}" data-watched="0"`));
      items.push(ctxItem('open-meta', s.tmdbId ? 'Metadaten ändern …' : 'TMDB-Eintrag wählen …', `data-kind="series" data-ref="${esc(s.key)}" data-title="${esc(s.title)}"`));
      items.push(ctxItem('fav', s.fav ? 'Aus Favoriten entfernen' : 'Zu Favoriten hinzufügen', `data-kind="series" data-ref="${esc(s.key)}" data-on="${s.fav ? '1' : '0'}"`));
      items.push(ctxItem('toggle-watchlist', s.wl ? 'Vom Merkzettel entfernen' : 'Auf den Merkzettel', `data-kind="series" data-ref="${esc(s.key)}" data-on="${s.wl ? '1' : '0'}"`));
      if (s.creators && s.creators.length) items.push(ctxItem('open-person', `Mehr von ${esc(s.creators[0])}`, `data-name="${esc(s.creators[0])}"`));
      if (s.path) {
        items.push('<div class="ctx-sep"></div>');
        items.push(ctxItem('reveal', 'Im Explorer zeigen', `data-path="${esc(s.path)}"`));
      }
    } else if (type === 'episode') {
      const id = Number(el.dataset.id);
      if (!id) return;
      const watched = el.dataset.watched === '1';
      items.push(ctxItem('open-series', 'Serienseite öffnen', `data-key="${esc(el.dataset.key || '')}"`));
      items.push(ctxItem('play-item', 'Abspielen', `data-id="${id}"`));
      items.push('<div class="ctx-sep"></div>');
      items.push(ctxItem('toggle-watched', watched ? 'Als ungesehen markieren' : 'Als gesehen markieren', `data-id="${id}" data-watched="${watched ? '1' : '0'}"`));
      if (el.dataset.progress === '1') items.push(ctxItem('reset-progress', 'Fortschritt zurücksetzen', `data-id="${id}"`));
      if (el.dataset.path) {
        items.push('<div class="ctx-sep"></div>');
        items.push(ctxItem('reveal', 'Im Explorer zeigen', `data-path="${esc(el.dataset.path)}"`));
      }
    }
    if (!items.length) return;
    const menu = $('#ctx-menu');
    menu.innerHTML = items.join('');
    menu.style.left = '0px';
    menu.style.top = '0px';
    menu.classList.remove('hidden');
    const rect = menu.getBoundingClientRect();
    menu.style.left = Math.max(6, Math.min(x, window.innerWidth - rect.width - 6)) + 'px';
    menu.style.top = Math.max(6, Math.min(y, window.innerHeight - rect.height - 6)) + 'px';
  }

  // ---------- Speicherort-Dialog ----------

  function openSourceDialog(opts) {
    if (opts.mode === 'edit') {
      const recursive = opts.recursive !== false;
      const excludes = (opts.excludes || []).join(', ');
      state.sourceDialog = { mode: 'edit', editId: opts.id, label: opts.label, kind: opts.kind, recursive, origRecursive: recursive, excludes, origExcludes: excludes };
    } else {
      state.sourceDialog = {
        mode: 'add',
        kind: opts.kind || 'folder',
        label: '',
        recursive: true,
        excludes: '',
        path: '',
        host: '',
        user: '',
        pass: '',
        share: '',
        subpath: '',
        shares: [],
        dirs: [],
        browsed: false,
        browsePath: '',
        connected: false,
        connectMsg: null,
        error: null,
        busy: false,
        discovering: false,
        foundHosts: [],
        hostMsg: null,
        hostMsgError: false,
      };
    }
    renderSourceDialog();
    $('#source-modal').classList.remove('hidden');
    setTimeout(() => { const f = $('#source-panel input'); if (f) f.focus(); }, 40);
  }

  function syncSourceInputs() {
    const d = state.sourceDialog;
    if (!d) return;
    const val = (sel) => { const el = $(sel); return el ? el.value : null; };
    const ex = val('#sd-excludes');
    if (ex !== null) d.excludes = ex;
    if (d.mode === 'edit') {
      const l = val('#sd-label');
      if (l !== null) d.label = l;
      const rec = $('#sd-recursive');
      if (rec) d.recursive = rec.checked;
      return;
    }
    if (d.kind === 'folder') {
      const p = val('#sd-path');
      if (p !== null) d.path = p;
    } else {
      const h = val('#sd-host'); if (h !== null) d.host = h;
      const u = val('#sd-user'); if (u !== null) d.user = u;
      const pw = val('#sd-pass'); if (pw !== null) d.pass = pw;
      const sh = val('#sd-share'); if (sh !== null) d.share = sh;
    }
    const l = val('#sd-label');
    if (l !== null) d.label = l;
    const rec = $('#sd-recursive');
    if (rec) d.recursive = rec.checked;
  }

  function nasPreview(d) {
    const host = (d.host || '').trim();
    const share = (d.share || '').trim();
    let p = `\\\\${host}\\${share}`;
    if (d.subpath) p += '\\' + d.subpath;
    return p;
  }

  function sourceDialogHtml() {
    const d = state.sourceDialog;
    if (!d) return '';
    if (d.mode === 'edit') {
      return `<div class="modal-head"><h2 id="source-modal-title">Speicherort bearbeiten</h2><button class="icon-btn" type="button" data-close="source" aria-label="Schließen">${X_ICON}</button></div>
        <div class="source-form-body">
          <div class="field"><label for="sd-label">Name</label><input id="sd-label" type="text" maxlength="80" value="${esc(d.label)}"></div>
          <div class="field">
            <label class="check-row" style="margin:0"><input type="checkbox" id="sd-recursive" data-change="source-recursive" ${d.recursive ? 'checked' : ''}><span>Unterordner einbeziehen</span></label>
            <small>${d.recursive ? 'Der Ordner und alle Unterordner werden nach Filmen und Serien durchsucht.' : 'Nur Dateien direkt in diesem Ordner werden gelesen. Unterordner bleiben außen vor.'}</small>
          </div>
          <div class="field">
            <label for="sd-excludes">Ordner ausschließen (optional)</label>
            <textarea id="sd-excludes" class="plain-input" rows="2" placeholder="z. B. Trailer, Privat, Serien/Test" spellcheck="false">${esc(d.excludes || '')}</textarea>
            <small>Ordnernamen oder relative Pfade, getrennt durch Komma oder Zeilenumbruch. Dateien darin werden nicht eingelesen (z. B. private Filme oder Trailer).</small>
          </div>
        </div>
        <div class="source-form-foot"><span></span><div class="foot-right">
          <button class="btn btn-ghost" type="button" data-close="source">Abbrechen</button>
          <button class="btn btn-primary" type="button" data-action="source-save">Speichern</button>
        </div></div>`;
    }
    const folder = `<div class="field span-2">
        <label for="sd-path">Ordner <span class="req">*</span></label>
        <div class="inline-field">
          <input id="sd-path" class="mono" type="text" placeholder="z. B. D:\\Filme oder C:\\Users\\Name\\Videos" value="${esc(d.path)}" spellcheck="false">
          <button class="btn btn-ghost" type="button" data-action="pick-folder">Durchsuchen …</button>
        </div>
        <small>Wähle einen Ordner mit Filmen und/oder Serien.</small>
      </div>`;
    const foundHosts = (d.foundHosts || []);
    const hostMsg = d.hostMsg
      ? (d.hostMsgError
        ? `<div class="field span-2"><div class="test-box test-error"><div class="test-head"><strong>${esc(d.hostMsg)}</strong></div></div></div>`
        : `<div class="field span-2"><small>${esc(d.hostMsg)}</small></div>`)
      : '';
    const nas = `
      <div class="form-grid">
        <div class="field span-2">
          <label for="sd-host">NAS-Adresse <span class="req">*</span></label>
          <div class="inline-field">
            <input id="sd-host" class="mono" type="text" placeholder="z. B. 192.168.1.50 oder nas.local" value="${esc(d.host)}" spellcheck="false">
            <button class="btn btn-ghost" type="button" data-action="nas-discover" ${(d.discovering || d.busy) ? 'disabled' : ''}>${d.discovering ? 'Suche im Netzwerk …' : 'Im Netzwerk suchen'}</button>
          </div>
        </div>
        ${foundHosts.length ? `<div class="field span-2"><label>Gefundene Geräte (wählen):</label><div class="share-list">${foundHosts.map((h) => `<button class="share-chip ${d.host.trim().toLowerCase() === String(h.host || '').toLowerCase() ? 'active' : ''}" type="button" data-action="nas-pick-host" data-host="${esc(h.host)}">${esc(h.name || h.host)}${h.name && h.name !== h.host ? ` <span class="muted">(${esc(h.host)})</span>` : ''}</button>`).join('')}</div></div>` : ''}
        ${hostMsg}
        <div class="field"><label for="sd-user">Benutzername <span class="req">*</span></label><input id="sd-user" type="text" placeholder="z. B. Benutzer" value="${esc(d.user)}" autocomplete="off"></div>
        <div class="field"><label for="sd-pass">Passwort</label><input id="sd-pass" type="password" placeholder="Passwort" value="${esc(d.pass)}" autocomplete="off"></div>
        <div class="field"><label>&nbsp;</label><div><button class="btn btn-ghost" type="button" data-action="nas-connect" ${d.busy ? 'disabled' : ''}>Verbinden &amp; Freigaben anzeigen</button></div></div>
      </div>
      ${d.connectMsg ? `<div class="test-box ${d.connected ? 'test-ok' : 'test-error'}"><div class="test-head"><strong>${d.connected ? '✓ ' : ''}${esc(d.connectMsg)}</strong></div></div>` : ''}
      ${d.error ? `<div class="test-box test-error"><div class="test-head"><strong>${esc(d.error)}</strong></div></div>` : ''}
      ${d.shares.length ? `<div class="field"><label>Freigabe wählen</label><div class="share-list">${d.shares.map((sh) => `<button class="share-chip ${d.share === sh ? 'active' : ''}" type="button" data-action="nas-share" data-share="${esc(sh)}">${esc(sh)}</button>`).join('')}</div></div>` : ''}
      <div class="form-grid">
        <div class="field"><label for="sd-share">Freigabe (Name) <span class="req">*</span></label><input id="sd-share" type="text" placeholder="z. B. Filme" value="${esc(d.share)}" spellcheck="false"></div>
        <div class="field"><label>&nbsp;</label><div><button class="btn btn-ghost" type="button" data-action="nas-open-share" ${(!d.share.trim() || d.busy) ? 'disabled' : ''}>Ordner anzeigen</button></div></div>
      </div>
      ${d.browsed ? `<div class="field">
        <label>Ordner in „${esc(d.share)}“</label>
        <div class="nas-current">
          <code title="${esc(d.browsePath)}">${esc(d.browsePath)}</code>
          ${d.subpath ? '<button class="btn btn-ghost btn-sm" type="button" data-action="nas-up">‹ Übergeordnet</button>' : ''}
        </div>
        <div class="dir-list">
          ${d.dirs.length ? d.dirs.map((name) => `<button class="dir-item" type="button" data-action="nas-dir" data-name="${esc(name)}">${FOLDER_ICON}<span>${esc(name)}</span></button>`).join('') : '<span class="muted small" style="padding:6px 8px">Keine Unterordner – dieser Ordner wird eingetragen.</span>'}
        </div>
        <small>Eingetragen wird: <code>${esc(nasPreview(d))}</code>. Klicke einen Unterordner an, um hineinzugehen.</small>
      </div>` : ''}`;

    return `<div class="modal-head"><h2 id="source-modal-title">Speicherort hinzufügen</h2><button class="icon-btn" type="button" data-close="source" aria-label="Schließen">${X_ICON}</button></div>
      <div class="source-form-body">
        <div class="seg" role="group" aria-label="Art des Speicherorts">
          <button type="button" class="${d.kind === 'folder' ? 'active' : ''}" data-action="source-kind" data-kind="folder">Lokaler Ordner</button>
          <button type="button" class="${d.kind === 'nas' ? 'active' : ''}" data-action="source-kind" data-kind="nas">NAS (Netzwerk)</button>
        </div>
        ${d.kind === 'folder' ? `<div class="form-grid">${folder}</div>` : nas}
        <div class="field">
          <label class="check-row" style="margin:0"><input type="checkbox" id="sd-recursive" data-change="source-recursive" ${d.recursive ? 'checked' : ''}><span>Unterordner einbeziehen</span></label>
          <small>${d.recursive ? 'Der gewählte Ordner und alle Unterordner werden nach Filmen und Serien durchsucht.' : 'Nur Dateien direkt im gewählten Ordner werden gelesen. Unterordner bleiben außen vor.'}</small>
        </div>
        <div class="field">
          <label for="sd-excludes">Ordner ausschließen (optional)</label>
          <textarea id="sd-excludes" class="plain-input" rows="2" placeholder="z. B. Trailer, Privat, Serien/Test" spellcheck="false">${esc(d.excludes || '')}</textarea>
          <small>Ordnernamen oder relative Pfade, getrennt durch Komma oder Zeilenumbruch. Dateien darin werden nicht eingelesen (z. B. private Filme oder Trailer).</small>
        </div>
        <div class="field">
          <label for="sd-label">Name (optional)</label>
          <input id="sd-label" type="text" maxlength="80" placeholder="${d.kind === 'nas' ? 'z. B. NAS Filme' : 'z. B. Filme Festplatte'}" value="${esc(d.label)}">
        </div>
      </div>
      <div class="source-form-foot">
        <span class="muted small">${d.kind === 'folder' ? 'Die Dateien bleiben an ihrem Platz.' : 'Das Passwort wird im Windows-Anmeldespeicher abgelegt.'}</span>
        <div class="foot-right">
          <button class="btn btn-ghost" type="button" data-close="source">Abbrechen</button>
          <button class="btn btn-primary" type="button" data-action="source-save" ${d.busy ? 'disabled' : ''}>Hinzufügen &amp; scannen</button>
        </div>
      </div>`;
  }

  function renderSourceDialog() {
    const panel = $('#source-panel');
    if (!panel) return;
    panel.innerHTML = sourceDialogHtml();
  }

  async function pickFolderAction() {
    syncSourceInputs();
    const d = state.sourceDialog;
    if (!d) return;
    try {
      const p = await invoke('pick_folder', { title: 'Ordner mit Filmen und Serien wählen' });
      if (p) {
        d.path = p;
        renderSourceDialog();
      }
    } catch (e) {
      toast(String(e), 'error');
    }
  }

  async function nasDiscoverAction() {
    syncSourceInputs();
    const d = state.sourceDialog;
    if (!d || d.discovering || d.busy) return;
    d.discovering = true;
    d.hostMsg = null;
    d.hostMsgError = false;
    renderSourceDialog();
    try {
      const res = await invoke('discover_nas');
      d.foundHosts = (res && Array.isArray(res.hosts)) ? res.hosts : [];
      if (!d.foundHosts.length) d.hostMsg = 'Keine SMB-Geräte im Netzwerk gefunden. Läuft das Gerät im gleichen Netzwerk?';
    } catch (e) {
      d.foundHosts = [];
      d.hostMsg = `Suche im Netzwerk fehlgeschlagen: ${e}`;
      d.hostMsgError = true;
    }
    d.discovering = false;
    renderSourceDialog();
  }

  async function nasConnectAction() {
    syncSourceInputs();
    const d = state.sourceDialog;
    if (!d || d.busy) return;
    if (!d.host.trim()) {
      d.connected = false;
      d.connectMsg = 'Bitte die NAS-Adresse eingeben.';
      renderSourceDialog();
      return;
    }
    d.busy = true;
    d.connectMsg = null;
    d.connected = false;
    d.error = null;
    renderSourceDialog();
    try {
      const res = await invoke('nas_connect', { host: d.host, username: d.user, password: d.pass });
      d.host = res.host || d.host;
      d.shares = res.shares || [];
      d.connected = d.shares.length > 0 || !res.message;
      d.connectMsg = d.shares.length
        ? `${d.shares.length} ${d.shares.length === 1 ? 'Freigabe' : 'Freigaben'} gefunden. Wähle eine aus.`
        : (res.message || 'Verbunden.');
    } catch (e) {
      d.connected = false;
      d.connectMsg = String(e);
    }
    d.busy = false;
    renderSourceDialog();
  }

  async function nasBrowseTo(share, sub) {
    const d = state.sourceDialog;
    if (!d) return;
    d.busy = true;
    d.error = null;
    renderSourceDialog();
    try {
      const res = await invoke('nas_browse', { host: d.host, username: d.user, password: d.pass, share, subpath: sub });
      d.browsed = true;
      d.share = share;
      d.subpath = sub;
      d.browsePath = res.path;
      d.dirs = res.dirs || [];
      d.connected = true;
    } catch (e) {
      d.error = String(e);
    }
    d.busy = false;
    renderSourceDialog();
  }

  async function saveSourceDialog() {
    syncSourceInputs();
    const d = state.sourceDialog;
    if (!d || d.busy) return;
    if (d.mode === 'edit') {
      const changedRecursive = !!d.recursive !== !!d.origRecursive;
      const excludes = parseExcludes(d.excludes);
      const changedExcludes = JSON.stringify(excludes.map((x) => x.toLowerCase())) !== JSON.stringify(parseExcludes(d.origExcludes || '').map((x) => x.toLowerCase()));
      try {
        await invoke('update_source', { id: d.editId, label: d.label, recursive: !!d.recursive, excludes });
        closeModal('source');
        toast('Gespeichert.', 'success');
        await loadSources();
        render();
        if (changedRecursive || changedExcludes) await runScan();
      } catch (e) {
        toast(String(e), 'error');
      }
      return;
    }
    if (d.kind === 'folder') {
      if (!d.path.trim()) {
        toast('Bitte einen Ordner angeben.', 'error');
        return;
      }
      d.busy = true;
      renderSourceDialog();
      try {
        await invoke('add_folder_source', { path: d.path, label: d.label || null, recursive: !!d.recursive, excludes: parseExcludes(d.excludes) });
      } catch (e) {
        d.busy = false;
        renderSourceDialog();
        toast(String(e), 'error');
        return;
      }
      d.busy = false;
      closeModal('source');
      toast('Speicherort hinzugefügt. Bibliothek wird gelesen …', 'success');
      await loadSources();
      render();
      await runScan();
    } else {
      if (!d.host.trim() || !d.share.trim()) {
        toast('Bitte NAS-Adresse und Freigabe angeben.', 'error');
        return;
      }
      d.busy = true;
      renderSourceDialog();
      try {
        await invoke('add_nas_source', {
          host: d.host,
          username: d.user,
          password: d.pass,
          share: d.share,
          subpath: d.subpath,
          label: d.label || null,
          recursive: !!d.recursive,
          excludes: parseExcludes(d.excludes),
        });
      } catch (e) {
        d.busy = false;
        d.error = String(e);
        renderSourceDialog();
        return;
      }
      d.busy = false;
      closeModal('source');
      toast('NAS-Ordner hinzugefügt. Bibliothek wird gelesen …', 'success');
      await loadSources();
      render();
      await runScan();
    }
  }

  // ---------- Metadaten-Dialog ----------

  function openMetaDialog(kind, ref, title) {
    state.metaDialog = { kind, ref: String(ref), title, query: title, results: null, busy: false, error: null };
    renderMetaDialog();
    $('#meta-modal').classList.remove('hidden');
    setTimeout(() => { const f = $('#meta-query'); if (f) { f.focus(); f.select(); } }, 40);
  }

  function renderMetaDialog() {
    const m = state.metaDialog;
    const panel = $('#meta-panel');
    if (!m || !panel) return;
    let body = '';
    if (m.busy) body = '<div class="loading-block" style="padding:26px 0"><div class="spinner"></div><span>Bitte warten …</span></div>';
    else if (m.results) {
      body = m.results.length
        ? `<div class="meta-results">${m.results.map((h) => `<div class="meta-result">
            <div class="meta-result-info"><strong>${esc(h.title)}</strong> <span class="muted">${h.year || ''}</span><p>${esc(h.overview || 'Keine Beschreibung.')}</p></div>
            <button class="btn btn-ghost btn-sm" type="button" data-action="meta-pick" data-id="${h.id}">Übernehmen</button>
          </div>`).join('')}</div>`
        : '<p class="muted">Keine Treffer gefunden. Versuche einen anderen Suchbegriff (z. B. nur den Haupttitel).</p>';
    }
    panel.innerHTML = `<div class="modal-head"><h2 id="meta-modal-title">Metadaten ändern</h2><button class="icon-btn" type="button" data-close="meta" aria-label="Schließen">${X_ICON}</button></div>
      <div class="source-form-body">
        <p class="panel-text" style="margin:0">Suche bei TMDB nach <strong>${esc(m.title)}</strong> (${m.kind === 'series' ? 'Serie' : 'Film'}) und wähle den passenden Eintrag.</p>
        <div class="inline-field">
          <input id="meta-query" type="text" placeholder="Titel suchen …" value="${esc(m.query)}" spellcheck="false" style="flex:1;min-width:0;padding:9px 11px;background:rgba(0,0,0,.28);border:1px solid var(--border-strong);border-radius:10px;color:var(--text);font:inherit;font-size:13.5px;outline:none">
          <button class="btn btn-primary" type="button" data-action="meta-search">Suchen</button>
        </div>
        ${m.error ? `<div class="test-box test-error"><div class="test-head"><strong>${esc(m.error)}</strong></div></div>` : ''}
        ${body}
      </div>
      <div class="source-form-foot">
        <button class="btn btn-ghost btn-danger-ghost" type="button" data-action="meta-clear">Metadaten entfernen</button>
        <div class="foot-right"><button class="btn btn-ghost" type="button" data-close="meta">Schließen</button></div>
      </div>`;
    const input = $('#meta-query');
    if (input) input.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); metaSearchAction(); } });
  }

  async function metaSearchAction() {
    const m = state.metaDialog;
    if (!m || m.busy) return;
    const q = ($('#meta-query') ? $('#meta-query').value : '').trim();
    m.query = q;
    if (!q) return;
    m.busy = true;
    m.error = null;
    renderMetaDialog();
    try {
      m.results = await invoke('tmdb_search', { query: q, kind: m.kind });
    } catch (e) {
      m.error = String(e);
      m.results = null;
    }
    m.busy = false;
    renderMetaDialog();
  }

  async function metaPickAction(tmdbId) {
    const m = state.metaDialog;
    if (!m || m.busy) return;
    m.busy = true;
    m.error = null;
    renderMetaDialog();
    try {
      await invoke('tmdb_apply', { kind: m.kind, reference: m.ref, tmdbId: Number(tmdbId) });
    } catch (e) {
      m.busy = false;
      m.error = String(e);
      renderMetaDialog();
      return;
    }
    closeModal('meta');
    toast('Metadaten übernommen.', 'success');
    await loadLibrary();
    if (m.kind === 'series' && state.view === 'series' && state.seriesKey === m.ref) await loadSeriesDetail(m.ref);
    if (state.detailItem) {
      const upd = state.library.movies.find((x) => x.id === state.detailItem.id);
      if (upd) openDetail(upd);
    }
  }

  async function metaClearAction() {
    const m = state.metaDialog;
    if (!m) return;
    try {
      await invoke('tmdb_clear', { kind: m.kind, reference: m.ref });
    } catch (e) {
      m.error = String(e);
      renderMetaDialog();
      return;
    }
    closeModal('meta');
    toast('Metadaten entfernt.', 'success');
    await loadLibrary();
    if (m.kind === 'series' && state.view === 'series' && state.seriesKey === m.ref) await loadSeriesDetail(m.ref);
    if (state.detailItem) {
      const upd = state.library.movies.find((x) => x.id === state.detailItem.id);
      if (upd) openDetail(upd);
    }
  }

  // ---------- Player ----------

  const player = state.player;

  async function playerLayout() {
    if (!player.open) return;
    const stage = $('#player-stage');
    if (!stage) return;
    const r = stage.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    try {
      await invoke('player_layout', {
        x: Math.round(r.left * dpr),
        y: Math.round(r.top * dpr),
        width: Math.round(r.width * dpr),
        height: Math.round(r.height * dpr),
      });
    } catch { /* egal */ }
  }

  function clearSleepTimer() {
    if (player.sleepTimer) {
      clearTimeout(player.sleepTimer);
      player.sleepTimer = null;
    }
    player.sleepMode = 'off';
    player.sleepEnds = null;
  }
  function resetSleepSelect() {
    const sel = $('#pc-sleep');
    if (sel) sel.value = '';
  }
  function setSleepFromSelect(value) {
    clearSleepTimer();
    if (!value) return;
    if (value === 'episode') {
      player.sleepMode = 'episode';
      toast('Schlaf-Timer: Wiedergabe stoppt nach dieser Folge.', 'info');
      return;
    }
    const mins = Number(value);
    if (!mins || mins <= 0) return;
    player.sleepMode = 'minutes';
    player.sleepEnds = Date.now() + mins * 60000;
    player.sleepTimer = setTimeout(async () => {
      player.sleepTimer = null;
      if (!player.open) return;
      try { await invoke('player_action', { action: 'pause' }); } catch { /* egal */ }
      toast('Schlaf-Timer: Wiedergabe pausiert.', 'info');
      player.sleepMode = 'off';
      resetSleepSelect();
    }, mins * 60000);
    toast(`Schlaf-Timer: stoppt in ${mins} Minuten.`, 'info');
  }

  async function playItem(itemId) {
    closeModal('detail');
    if (!state.appInfo.mpvFound) {
      toast('Der Player (mpv) fehlt. Lege mpv.exe unter portable\\mpv\\mpv.exe ab.', 'error');
      return;
    }
    player.open = true;
    player.errorShown = false;
    player.lastTrackKey = '';
    player.lastItemId = null;
    player.eofHandled = false;
    player.state = null;
    document.body.classList.add('player-open');
    $('#topbar').classList.add('hidden');
    $('#view').classList.add('hidden');
    $('#player-view').classList.remove('hidden');
    $('#pc-title').textContent = 'Wird geladen …';
    $('#pc-sub').textContent = '';
    $('#pc-play').innerHTML = PAUSE_ICON;
    $('#pc-seek').max = '0';
    $('#pc-seek').value = '0';
    $('#pc-pos').textContent = '0:00';
    $('#pc-dur').textContent = '0:00';
    $('#pc-audio').innerHTML = '';
    $('#pc-subs').innerHTML = '';
    player.lastSubHintKey = '';
    const hintEl = $('#pc-sub-hint');
    if (hintEl) { hintEl.classList.add('hidden'); hintEl.innerHTML = ''; }
    const spdSel0 = $('#pc-speed');
    if (spdSel0) {
      const sp = String(state.settings.playbackSpeed || 1);
      spdSel0.value = Array.from(spdSel0.options).some((o) => o.value === sp) ? sp : '1';
    }
    $('#pc-prev').disabled = true;
    $('#pc-next').disabled = true;
    player.draggingSeek = false;
    player.draggingVol = false;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    await playerLayout();
    try {
      await invoke('player_open', { itemId: Number(itemId) });
    } catch (e) {
      toast('Abspielen fehlgeschlagen: ' + e, 'error');
      await closePlayer(false);
      return;
    }
    startPlayerPoll();
  }

  function startPlayerPoll() {
    stopPlayerPoll();
    player.timer = setInterval(pollPlayer, 350);
    pollPlayer();
  }
  function stopPlayerPoll() {
    if (player.timer) {
      clearInterval(player.timer);
      player.timer = null;
    }
  }

  async function pollPlayer() {
    if (!player.open) return;
    let s;
    try { s = await invoke('player_state'); } catch { return; }
    if (!player.open) return;
    player.state = s;
    if (!s.active) return;
    updatePlayerUi(s);
  }

  function trackLabel(t) {
    const parts = [];
    if (t.title) parts.push(t.title);
    if (t.lang) parts.push(String(t.lang).toUpperCase());
    let label = parts.length ? parts.join(' · ') : `Spur ${t.id}`;
    if (t.external) label += ' (Datei)';
    return label;
  }

  function updatePlayerUi(s) {
    if (s.itemId !== player.lastItemId) {
      player.lastItemId = s.itemId;
      player.eofHandled = false;
      player.lastTrackKey = '';
    }
    $('#pc-title').textContent = s.title || '';
    updatePipTitle();
    let sub = s.subtitle || '';
    if (s.loadError) {
      sub = s.loadError;
      $('#pc-sub').textContent = sub;
      if (!player.errorShown) {
        player.errorShown = true;
        toast(s.loadError, 'error');
      }
    } else if (!s.fileLoaded && s.status === 'loading') {
      $('#pc-sub').textContent = sub ? sub + ' · Wird geladen …' : 'Wird geladen …';
    } else {
      $('#pc-sub').textContent = sub;
    }
    $('#pc-play').innerHTML = s.paused ? PLAY_ICON : PAUSE_ICON;

    const dur = s.duration || 0;
    const seek = $('#pc-seek');
    if (!player.draggingSeek) {
      seek.max = String(dur || 0);
      seek.value = String(Math.min(s.position || 0, dur || 0));
      $('#pc-pos').textContent = fmt(s.position || 0);
    }
    $('#pc-dur').textContent = fmt(dur);
    if (!player.draggingVol) $('#pc-volume').value = String(Math.round(s.volume ?? 100));
    const spd = Number(s.speed) || 1;
    const spdSel = $('#pc-speed');
    if (spdSel && document.activeElement !== spdSel) {
      const sv = String(Math.round(spd * 100) / 100);
      if (Array.from(spdSel.options).some((o) => o.value === sv)) spdSel.value = sv;
    }
    $('#pc-mute').classList.toggle('is-muted', !!s.mute || (s.volume ?? 100) <= 0);
    $('#pc-prev').disabled = !s.prevId;
    $('#pc-next').disabled = !s.nextId;

    const key = JSON.stringify([s.audio || [], s.subs || [], s.sid, s.aid]);
    if (key !== player.lastTrackKey) {
      player.lastTrackKey = key;
      const audio = $('#pc-audio');
      audio.innerHTML = (s.audio || []).map((t) => `<option value="${t.id}" ${String(s.aid) === String(t.id) ? 'selected' : ''}>${esc(trackLabel(t))}</option>`).join('') || '<option value="">Ton</option>';
      audio.disabled = !(s.audio && s.audio.length);
      const subs = $('#pc-subs');
      subs.innerHTML = `<option value="no" ${String(s.sid) === 'no' ? 'selected' : ''}>Untertitel: Aus</option>` +
        (s.subs || []).map((t) => `<option value="${t.id}" ${String(s.sid) === String(t.id) ? 'selected' : ''}>${esc(trackLabel(t))}</option>`).join('');
    }

    // Passende Untertiteldateien vorschlagen, solange kein Untertitel gewählt ist
    const baseName = (p) => String(p || '').split(/[\\/]/).pop().toLowerCase();
    const suggestions = s.subtitleSuggestions || [];
    const hintActive = suggestions.length > 0 && String(s.sid) === 'no';
    const hintKey = JSON.stringify([s.itemId, hintActive, suggestions.map((x) => x.path), (s.subs || []).map((t) => [t.id, t.file])]);
    if (hintKey !== player.lastSubHintKey) {
      player.lastSubHintKey = hintKey;
      const hint = $('#pc-sub-hint');
      if (hint) {
        if (hintActive) {
          hint.classList.remove('hidden');
          hint.innerHTML = '<span>Passende Untertitel gefunden:</span>' + suggestions.slice(0, 3).map((sug) => {
            const loaded = (s.subs || []).find((t) => t.external && baseName(t.file) === baseName(sug.path));
            return `<button class="btn btn-ghost btn-sm sub-hint-btn" type="button" data-sub-id="${loaded ? loaded.id : ''}" data-sub-path="${esc(sug.path)}" title="${esc(sug.path)}">${esc(sug.label)}</button>`;
          }).join('');
        } else {
          hint.classList.add('hidden');
          hint.innerHTML = '';
        }
      }
    }

    // Ende der Datei: Schlaf-Timer „Nach dieser Folge“ oder nächste Folge automatisch
    if (s.eof && !player.eofHandled) {
      if (player.sleepMode === 'episode') {
        player.eofHandled = true;
        clearSleepTimer();
        resetSleepSelect();
        toast('Schlaf-Timer: Wiedergabe beendet.', 'info');
      } else if (state.settings.autoPlayNext && s.nextId) {
        player.eofHandled = true;
        invoke('player_action', { action: 'play_item', value: Number(s.nextId) }).catch((e) => toast(String(e), 'error'));
      }
    }
  }

  async function closePlayer(reload = true) {
    if (player.closing) return;
    player.closing = true;
    stopPlayerPoll();
    clearSleepTimer();
    resetSleepSelect();
    if (player.pip) {
      try { await invoke('set_pip', { on: false }); } catch { /* egal */ }
      player.pip = false;
    }
    document.body.classList.remove('pip-open');
    $('#player-view').classList.remove('is-pip');
    player.open = false;
    try { await invoke('player_close'); } catch { /* egal */ }
    $('#player-view').classList.add('hidden');
    $('#topbar').classList.remove('hidden');
    $('#view').classList.remove('hidden');
    document.body.classList.remove('player-open');
    player.state = null;
    player.lastTrackKey = '';
    player.lastItemId = null;
    player.eofHandled = false;
    player.closing = false;
    if (reload) {
      await loadLibrary();
      if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
    }
  }

  function adjustVolume(delta) {
    const cur = Number(player.state && player.state.volume != null ? player.state.volume : 100);
    const v = Math.max(0, Math.min(100, Math.round(cur + delta)));
    invoke('player_action', { action: 'set_volume', value: v }).catch(() => {});
    const slider = $('#pc-volume');
    if (slider) slider.value = String(v);
  }

  async function setPip(on) {
    const want = !!on;
    try {
      await invoke('set_pip', { on: want });
      player.pip = want;
    } catch (e) {
      player.pip = false;
      toast('Bild-in-Bild fehlgeschlagen: ' + e, 'error');
    }
    document.body.classList.toggle('pip-open', player.pip);
    const pv = $('#player-view');
    if (pv) pv.classList.toggle('is-pip', player.pip);
    updatePipTitle();
    setTimeout(() => { if (player.open) playerLayout(); }, 60);
    setTimeout(() => { if (player.open) playerLayout(); }, 350);
  }

  function updatePipTitle() {
    const t = $('#pip-title');
    if (!t) return;
    const s = player.state;
    t.textContent = player.pip && s && s.active ? `Bild-in-Bild: ${s.title || ''}` : 'Bild-in-Bild';
  }

  async function toggleFullscreen() {
    if (player.pip) await setPip(false);
    try { await invoke('toggle_fullscreen'); } catch (e) { toast(String(e), 'error'); }
  }

  function bindPlayerControls() {
    $('#pc-play').addEventListener('click', () => invoke('player_action', { action: 'toggle_pause' }).catch(() => {}));
    $('#pc-back').addEventListener('click', () => invoke('player_action', { action: 'seek_rel', value: -10 }).catch(() => {}));
    $('#pc-fwd').addEventListener('click', () => invoke('player_action', { action: 'seek_rel', value: 10 }).catch(() => {}));
    $('#pc-mute').addEventListener('click', () => invoke('player_action', { action: 'toggle_mute' }).catch(() => {}));
    const go = (id) => {
      if (!id) return;
      invoke('player_action', { action: 'play_item', value: Number(id) }).catch((e) => toast(String(e), 'error'));
    };
    $('#pc-prev').addEventListener('click', () => go(player.state && player.state.prevId));
    $('#pc-next').addEventListener('click', () => go(player.state && player.state.nextId));

    const seek = $('#pc-seek');
    seek.addEventListener('input', () => {
      player.draggingSeek = true;
      $('#pc-pos').textContent = fmt(parseFloat(seek.value));
    });
    seek.addEventListener('change', () => {
      player.draggingSeek = false;
      const v = parseFloat(seek.value) || 0;
      invoke('player_action', { action: 'seek', value: v }).catch(() => {});
    });
    const vol = $('#pc-volume');
    vol.addEventListener('input', () => {
      player.draggingVol = true;
      invoke('player_action', { action: 'set_volume', value: parseFloat(vol.value) || 0 }).catch(() => {});
    });
    vol.addEventListener('change', () => { player.draggingVol = false; });
    $('#pc-audio').addEventListener('change', (e) => {
      const v = e.target.value;
      if (v === '') return;
      invoke('player_action', { action: 'set_aid', value: v }).catch(() => {});
    });
    $('#pc-subs').addEventListener('change', (e) => {
      invoke('player_action', { action: 'set_sid', value: e.target.value }).catch(() => {});
    });
    const sleep = $('#pc-sleep');
    if (sleep) sleep.addEventListener('change', (e) => setSleepFromSelect(e.target.value));
    const speed = $('#pc-speed');
    if (speed) speed.addEventListener('change', (e) => {
      invoke('player_action', { action: 'set_speed', value: parseFloat(e.target.value) || 1 }).catch((err) => toast(String(err), 'error'));
    });
    $('#pc-close').addEventListener('click', () => closePlayer(true));
    const pipBtn = $('#pc-pip');
    if (pipBtn) pipBtn.addEventListener('click', () => setPip(!player.pip));
    const fsBtn = $('#pc-fullscreen');
    if (fsBtn) fsBtn.addEventListener('click', () => toggleFullscreen());
    const pipExit = $('#pc-pip-exit');
    if (pipExit) pipExit.addEventListener('click', () => setPip(false));
    const pipClose = $('#pc-pip-close');
    if (pipClose) pipClose.addEventListener('click', () => closePlayer(true));
    const subHint = $('#pc-sub-hint');
    if (subHint) subHint.addEventListener('click', (e) => {
      const b = e.target.closest('[data-sub-path]');
      if (!b) return;
      const trackId = b.dataset.subId;
      const req = trackId
        ? invoke('player_action', { action: 'set_sid', value: String(trackId) })
        : invoke('player_action', { action: 'add_subtitle', value: b.dataset.subPath });
      req.then(() => { player.lastSubHintKey = ''; }).catch((err) => toast('Untertitel konnte nicht geladen werden: ' + err, 'error'));
    });
    window.addEventListener('resize', () => { if (player.open) playerLayout(); });
  }

  // ---------- Aktionen (Klicks) ----------

  async function handleAction(el) {
    const action = el.dataset.action;
    switch (action) {
      case 'open-movie': {
        const m = state.library.movies.find((x) => x.id === Number(el.dataset.id));
        if (m) openDetail(m);
        break;
      }
      case 'open-series':
        closeModal('detail');
        setView('series', { key: el.dataset.key });
        break;
      case 'back-series':
        setView('series');
        break;
      case 'play-item': {
        const id = Number(el.dataset.id);
        if (id) await playItem(id);
        break;
      }
      case 'fav':
        await toggleFavorite(el.dataset.kind, el.dataset.ref, el.dataset.on !== '1');
        break;
      case 'toggle-watchlist':
        await toggleWatchlist(el.dataset.kind, el.dataset.ref, el.dataset.on !== '1');
        break;
      case 'open-cats':
        openCatDialog(el.dataset.kind, el.dataset.ref, el.dataset.title || '');
        break;
      case 'cat-toggle': {
        const d = state.catDialog;
        if (!d) break;
        const ctx = catContext();
        const on = !!(ctx && (ctx.cats || []).map(Number).includes(Number(el.dataset.id)));
        await toggleCategoryItem(el.dataset.id, d.kind, d.ref, !on);
        break;
      }
      case 'cat-create':
        await createCategoryFromDialog();
        break;
      case 'category-create': {
        const input = $('#category-new-name');
        const name = input ? input.value.trim() : '';
        if (!name) { toast('Bitte einen Namen für die Kategorie angeben.', 'error'); break; }
        try {
          await invoke('category_create', { name });
          toast(`Kategorie „${name}“ angelegt.`, 'success');
          await loadLibrary();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'category-open':
        state.categoryId = Number(el.dataset.id);
        { const m = $('#main'); if (m) m.scrollTop = 0; }
        render();
        break;
      case 'category-back':
        state.categoryId = null;
        render();
        break;
      case 'category-rename': {
        const oldName = el.dataset.name || '';
        const name = window.prompt('Neuer Name für die Kategorie:', oldName);
        if (!name || !name.trim() || name.trim() === oldName) break;
        try {
          await invoke('category_rename', { id: Number(el.dataset.id), name: name.trim() });
          toast('Kategorie umbenannt.', 'success');
          await loadLibrary();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'category-delete': {
        const name = el.dataset.name || 'Kategorie';
        const id = Number(el.dataset.id);
        const ok = await confirmDialog({
          title: 'Kategorie löschen?',
          text: `„${name}“ wird gelöscht. Die Filme und Serien bleiben in der Bibliothek.`,
          ok: 'Löschen',
        });
        if (!ok) break;
        try {
          await invoke('category_delete', { id });
          if (state.categoryId === id) state.categoryId = null;
          toast(`Kategorie „${name}“ gelöscht.`, 'success');
          await loadLibrary();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'toggle-watched':
        await toggleWatched(el.dataset.id, el.dataset.watched !== '1');
        break;
      case 'set-season-watched':
        if (state.seriesKey) await setSeriesWatched(state.seriesKey, Number(el.dataset.season), el.dataset.watched === '1');
        break;
      case 'set-series-watched': {
        const key = el.dataset.key || state.seriesKey;
        if (key) await setSeriesWatched(key, null, el.dataset.watched === '1');
        break;
      }
      case 'reset-progress':
        await resetProgress(el.dataset.id);
        break;
      case 'open-meta':
        openMetaDialog(el.dataset.kind, el.dataset.ref, el.dataset.title || '');
        break;
      case 'open-ext':
        try { await invoke('open_external', { path: el.dataset.path }); } catch (e) { toast(String(e), 'error'); }
        break;
      case 'reveal':
        try { await invoke('reveal_in_explorer', { path: el.dataset.path }); } catch (e) { toast(String(e), 'error'); }
        break;
      case 'play-trailer':
        openTrailer(el.dataset.key, el.dataset.title || '');
        break;
      case 'open-person':
        openPerson(el.dataset.name);
        break;
      case 'back-person':
        setView(state.personBack || 'movies');
        break;
      case 'random-movie': {
        const pool = state.view === 'movies' ? movieListItems() : state.library.movies;
        const source = pool.length ? pool : state.library.movies;
        if (!source.length) { toast('Keine Filme in der Bibliothek.', 'info'); break; }
        openDetail(source[Math.floor(Math.random() * source.length)]);
        break;
      }
      case 'random-series': {
        const pool = seriesListItems();
        const source = pool.length ? pool : state.library.series;
        if (!source.length) { toast('Keine Serien in der Bibliothek.', 'info'); break; }
        const pick = source[Math.floor(Math.random() * source.length)];
        setView('series', { key: pick.key });
        break;
      }
      case 'random-episode': {
        const d = state.seriesDetail;
        const eps = d ? (d.seasons || []).flatMap((g) => g.episodes || []).filter((e) => !e.missing && e.id) : [];
        if (!eps.length) { toast('Keine Folge vorhanden.', 'info'); break; }
        const ep = eps[Math.floor(Math.random() * eps.length)];
        await playItem(ep.id);
        break;
      }
      case 'pick-cover':
      case 'remove-cover': {
        const kind = el.dataset.kind;
        const ref = String(el.dataset.ref);
        try {
          if (action === 'pick-cover') {
            const src = await invoke('pick_image', { title: 'Eigenes Cover wählen' });
            if (!src) break;
            await invoke('set_custom_cover', { kind, reference: ref, sourcePath: src });
            toast('Eigenes Cover gesetzt.', 'success');
          } else {
            await invoke('set_custom_cover', { kind, reference: ref, sourcePath: null });
            toast('Eigenes Cover entfernt.', 'success');
          }
          await loadLibrary();
          if (kind === 'movie' && state.detailItem) {
            const upd = state.library.movies.find((x) => String(x.id) === ref);
            if (upd) openDetail(upd);
          }
          if (kind === 'series' && state.view === 'series' && state.seriesKey === ref) await loadSeriesDetail(ref);
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'export-watchlist': {
        try {
          const path = await invoke('export_watchlist', { format: el.dataset.format === 'csv' ? 'csv' : 'txt' });
          if (path) toast(`Merkzettel exportiert: ${path}`, 'success');
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'backup-save': {
        try {
          const path = await invoke('backup_database');
          if (path) toast(`Backup gespeichert: ${path}`, 'success');
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'backup-restore': {
        const ok = await confirmDialog({
          title: 'Backup wiederherstellen?',
          text: 'Alle aktuellen Daten (Bibliothek, Fortschritt, Profile, Merkzettel, Einstellungen) werden durch das Backup ersetzt. Vorher wird automatisch eine Sicherung im Datenordner abgelegt.',
          ok: 'Wiederherstellen',
          danger: false,
        });
        if (!ok) break;
        try {
          const res = await invoke('restore_database');
          if (!res) break;
          state.settings = res;
          await applyLanguage(state.settings.lang || 'system');
          state.unlockedProfiles.clear();
          state.stats = null;
          updateProfileSelect();
          await Promise.all([loadSources(), loadLibrary()]);
          render();
          toast('Backup wiederhergestellt.', 'success');
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'stats-refresh':
        state.stats = null;
        render();
        await loadStats();
        break;
      case 'reset-filters': {
        const prefix = el.dataset.kind === 'series' ? 'series' : 'movie';
        const ui = state.ui;
        ui[prefix + 'Status'] = 'all';
        ui[prefix + 'Genre'] = '';
        ui[prefix + 'Year'] = '';
        ui[prefix + 'Rating'] = '';
        ui[prefix + 'Sort'] = 'title';
        if (prefix === 'movie') { ui.movieRuntime = ''; ui.movieRes = ''; }
        render();
        break;
      }
      case 'calendar-refresh':
      case 'fixlist-reload':
        await startEnrich(true);
        break;
      case 'dup-trash':
      case 'dup-delete': {
        const permanent = action === 'dup-delete';
        const p = el.dataset.path || '';
        const ok = await confirmDialog({
          title: permanent ? 'Datei endgültig löschen?' : 'In den Papierkorb verschieben?',
          text: permanent
            ? `„${p}“ wird endgültig von der Festplatte gelöscht und aus der Bibliothek entfernt. Die anderen Kopien bleiben erhalten.`
            : `„${p}“ wird in den Windows-Papierkorb verschoben und aus der Bibliothek entfernt. Die anderen Kopien bleiben erhalten.`,
          ok: permanent ? 'Endgültig löschen' : 'In den Papierkorb',
          danger: permanent,
        });
        if (!ok) break;
        try {
          await invoke('delete_movie', { itemId: Number(el.dataset.id), permanent });
          toast(permanent ? 'Datei endgültig gelöscht.' : 'Datei in den Papierkorb verschoben.', 'success');
          await loadLibrary();
          if (state.view === 'settings' && state.settingsTab === 'stats') { state.stats = null; render(); await loadStats(); }
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'pin-submit':
        await pinSubmit();
        break;
      case 'set-layout': {
        const layout = el.dataset.layout === 'list' ? 'list' : 'grid';
        try {
          state.settings = await invoke('set_settings', { patch: { layout } });
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'set-category-view': {
        const categoryView = el.dataset.view === 'tiles' ? 'tiles' : 'list';
        try {
          state.settings = await invoke('set_settings', { patch: { categoryView } });
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'goto-missing':
        setView('settings', { tab: 'sources' });
        setTimeout(() => { const node = $('#missing-files'); if (node) node.scrollIntoView({ behavior: 'smooth', block: 'start' }); }, 120);
        break;
      case 'refresh':
        await runScan();
        break;
      case 'goto-sources':
        setView('settings', { tab: 'sources' });
        break;
      case 'goto-fixlist':
        setView('fixlist');
        break;
      case 'goto-settings':
        setView('settings', { tab: 'general' });
        break;
      case 'settings-tab':
        state.settingsTab = ['general', 'sources', 'stats'].includes(el.dataset.tab) ? el.dataset.tab : 'general';
        { const m = $('#main'); if (m) m.scrollTop = 0; }
        render();
        if (state.settingsTab === 'stats') loadStats();
        break;
      case 'lists-tab':
        state.listsTab = ['categories', 'favorites', 'watchlist', 'recent', 'history'].includes(el.dataset.tab) ? el.dataset.tab : 'categories';
        state.categoryId = null;
        { const m = $('#main'); if (m) m.scrollTop = 0; }
        render();
        break;
      case 'source-add-folder':
        openSourceDialog({ mode: 'add', kind: 'folder' });
        break;
      case 'source-add-nas':
        openSourceDialog({ mode: 'add', kind: 'nas' });
        break;
      case 'source-edit': {
        const s = (state.sources || []).find((x) => x.id === el.dataset.id);
        if (s) openSourceDialog({ mode: 'edit', id: s.id, label: s.label, kind: s.kind, recursive: s.recursive !== false, excludes: s.excludes || [] });
        break;
      }
      case 'source-delete': {
        const s = (state.sources || []).find((x) => x.id === el.dataset.id);
        if (!s) break;
        const ok = await confirmDialog({
          title: 'Speicherort entfernen?',
          text: `„${s.label}“ wird aus der Bibliothek entfernt. Die Dateien auf dem Gerät oder NAS bleiben unberührt.`,
          ok: 'Entfernen',
        });
        if (!ok) break;
        try {
          await invoke('remove_source', { id: s.id });
          toast('Speicherort entfernt.', 'success');
          await Promise.all([loadSources(), loadLibrary()]);
          render();
        } catch (e) {
          toast(String(e), 'error');
        }
        break;
      }
      case 'source-kind':
        syncSourceInputs();
        if (state.sourceDialog) { state.sourceDialog.kind = el.dataset.kind; state.sourceDialog.error = null; renderSourceDialog(); }
        break;
      case 'pick-folder':
        await pickFolderAction();
        break;
      case 'nas-discover':
        await nasDiscoverAction();
        break;
      case 'nas-pick-host': {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (!d) break;
        d.host = el.dataset.host || '';
        d.error = null;
        d.connectMsg = null;
        d.shares = [];
        d.browsed = false;
        d.hostMsg = null;
        renderSourceDialog();
        if ((d.user.trim() || d.pass) && d.host.trim()) await nasConnectAction();
        break;
      }
      case 'nas-connect':
        await nasConnectAction();
        break;
      case 'nas-share': {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (d) { d.share = el.dataset.share; await nasBrowseTo(d.share, ''); }
        break;
      }
      case 'nas-open-share': {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (!d) break;
        if (!d.share.trim()) { toast('Bitte den Namen der Freigabe angeben.', 'error'); break; }
        await nasBrowseTo(d.share.trim(), '');
        break;
      }
      case 'nas-dir': {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (!d) break;
        const name = el.dataset.name;
        const sub = d.subpath ? `${d.subpath}\\${name}` : name;
        await nasBrowseTo(d.share, sub);
        break;
      }
      case 'nas-up': {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (!d) break;
        const parts = d.subpath.split('\\').filter(Boolean);
        parts.pop();
        await nasBrowseTo(d.share, parts.join('\\'));
        break;
      }
      case 'source-save':
        await saveSourceDialog();
        break;
      case 'save-tmdb': {
        const input = $('#tmdb-key');
        const key = input ? input.value.trim() : '';
        try {
          state.settings = await invoke('set_settings', { patch: { tmdbKey: key } });
        } catch (e) {
          toast(String(e), 'error');
          break;
        }
        toast(key ? 'Schlüssel gespeichert.' : 'Schlüssel entfernt.', 'success');
        if (key && state.settings.autoEnrich) await maybeStartEnrich();
        break;
      }
      case 'test-tmdb': {
        const input = $('#tmdb-key');
        const key = input ? input.value.trim() : '';
        if (!key) { toast('Bitte zuerst einen Schlüssel eingeben.', 'error'); break; }
        el.disabled = true;
        try {
          const msg = await invoke('tmdb_check', { key });
          toast(msg || 'Der Schlüssel funktioniert.', 'success');
        } catch (e) {
          toast(String(e), 'error');
        }
        el.disabled = false;
        break;
      }
      case 'start-enrich': {
        await startEnrich(false);
        break;
      }
      case 'reload-meta': {
        await startEnrich(true);
        break;
      }
      case 'update-check':
        await checkForUpdate({ manual: true });
        break;
      case 'update-install':
        await installUpdate();
        break;
      case 'update-dismiss':
        state.update.dismissedVersion = state.update.latestVersion;
        renderUpdateBanner();
        break;
      case 'open-data':
        try { await invoke('open_data_dir'); } catch (e) { toast(String(e), 'error'); }
        break;
      case 'clear-history': {
        const ok = await confirmDialog({
          title: 'Verlauf & Fortschritt löschen?',
          text: 'Alle Fortschritte, Wiedergabepositionen und der Verlauf des aktiven Profils werden gelöscht. Favoriten und Bibliothek bleiben erhalten.',
          ok: 'Löschen',
        });
        if (!ok) break;
        try {
          await invoke('clear_history');
          toast('Verlauf gelöscht.', 'success');
          await loadLibrary();
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'clear-favorites': {
        const ok = await confirmDialog({
          title: 'Favoriten löschen?',
          text: 'Alle Filme und Serien des aktiven Profils werden aus den Favoriten entfernt.',
          ok: 'Löschen',
        });
        if (!ok) break;
        try {
          await invoke('clear_favorites');
          toast('Favoriten gelöscht.', 'success');
          await loadLibrary();
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'clear-images': {
        const ok = await confirmDialog({
          title: 'Bilder & Beschreibungen neu laden?',
          text: 'Cover, Beschreibungen und Folgenbilder werden gelöscht und beim nächsten Metadaten-Lauf neu von TMDB geladen.',
          ok: 'Neu laden',
          danger: false,
        });
        if (!ok) break;
        try {
          await invoke('clear_image_cache');
          toast('Bilder werden beim nächsten Metadaten-Lauf neu geladen.', 'success');
          await loadLibrary();
          render();
          if (state.settings.tmdbKey) await startEnrich(false);
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'reset-library': {
        const ok = await confirmDialog({
          title: 'Bibliothek zurücksetzen?',
          text: 'Alle Speicherorte, Favoriten, Fortschritte, Merkzettel und Metadaten werden aus der App entfernt. Deine Dateien auf dem Gerät oder NAS bleiben unberührt.',
          ok: 'Zurücksetzen',
        });
        if (!ok) break;
        try {
          await invoke('reset_library');
          toast('Bibliothek zurückgesetzt.', 'success');
          showBanner([]);
          await Promise.all([loadSources(), loadLibrary()]);
          setView('discover');
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'profile-switch':
        await requestProfileSwitch(Number(el.dataset.id));
        break;
      case 'profile-pin-set':
        openPinModal({ mode: 'set', id: el.dataset.id, name: el.dataset.name || '' });
        break;
      case 'profile-pin-change':
        openPinModal({ mode: 'change', id: el.dataset.id, name: el.dataset.name || '' });
        break;
      case 'profile-pin-remove':
        openPinModal({ mode: 'remove', id: el.dataset.id, name: el.dataset.name || '' });
        break;
      case 'profile-create': {
        const input = $('#profile-new-name');
        const name = input ? input.value.trim() : '';
        if (!name) { toast('Bitte einen Namen für das neue Profil angeben.', 'error'); break; }
        try {
          state.settings = await invoke('create_profile', { name });
          updateProfileSelect();
          toast(`Profil „${name}“ angelegt.`, 'success');
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'profile-rename': {
        const oldName = el.dataset.name || '';
        const name = window.prompt('Neuer Name für das Profil:', oldName);
        if (!name || !name.trim() || name.trim() === oldName) break;
        try {
          state.settings = await invoke('rename_profile', { id: Number(el.dataset.id), name: name.trim() });
          updateProfileSelect();
          toast('Profil umbenannt.', 'success');
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'profile-delete': {
        const name = el.dataset.name || 'Profil';
        const ok = await confirmDialog({
          title: 'Profil löschen?',
          text: `„${name}“ und alle Fortschritte, Favoriten, Merkzettel und Kategorien dieses Profils werden gelöscht.`,
          ok: 'Löschen',
        });
        if (!ok) break;
        try {
          state.unlockedProfiles.delete(Number(el.dataset.id));
          state.settings = await invoke('delete_profile', { id: Number(el.dataset.id) });
          updateProfileSelect();
          toast(`Profil „${name}“ gelöscht.`, 'success');
          await loadLibrary();
          if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
          render();
        } catch (e) { toast(String(e), 'error'); }
        break;
      }
      case 'meta-search':
        await metaSearchAction();
        break;
      case 'meta-pick':
        await metaPickAction(el.dataset.id);
        break;
      case 'meta-clear':
        await metaClearAction();
        break;
      default:
        break;
    }
  }

  async function startEnrich(force) {
    try {
      const st = await invoke('start_enrich', { force: !!force });
      state.enrich = st;
      updateEnrichLine();
      if (st.running) pollEnrich();
      else if (st.error) toast(st.error, 'error');
      else if (st.message) toast(st.message, 'info');
      if (st.running && force) toast('Metadaten werden neu geladen …', 'info');
    } catch (e) {
      toast(String(e), 'error');
    }
  }

  function bindEvents() {
    document.addEventListener('click', (e) => {
      if (!e.target.closest('#ctx-menu')) hideCtxMenu();
      const closeEl = e.target.closest('[data-close]');
      if (closeEl) {
        const what = closeEl.dataset.close;
        if (what === 'confirm') resolveConfirm(false);
        else if (['detail', 'source', 'meta', 'trailer', 'pin', 'cat'].includes(what)) closeModal(what);
        return;
      }
      const nav = e.target.closest('.nav-item');
      if (nav) {
        setView(nav.dataset.nav);
        return;
      }
      const el = e.target.closest('[data-action]');
      if (!el) return;
      e.preventDefault();
      hideCtxMenu();
      handleAction(el).catch((err) => toast(String(err), 'error'));
    });

    document.addEventListener('contextmenu', (e) => {
      const el = e.target.closest('[data-ctx]');
      if (!el) { hideCtxMenu(); return; }
      e.preventDefault();
      showCtxFor(el, e.clientX, e.clientY);
    });

    document.addEventListener('change', async (e) => {
      const t = e.target;
      if (!t || !t.matches) return;
      if (t.matches('[data-change="source-toggle"]')) {
        const id = t.dataset.id;
        const enabled = t.checked;
        try {
          await invoke('update_source', { id, enabled });
          await loadSources();
          render();
          if (enabled) await runScan();
          else await loadLibrary();
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="auto-enrich"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { autoEnrich: t.checked } });
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="start-view"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { startView: t.value } });
          toast('Startseite gespeichert.', 'success');
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="auto-play-next"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { autoPlayNext: t.checked } });
          toast(t.checked ? 'Nächste Folge startet automatisch.' : 'Nächste Folge startet nicht mehr automatisch.', 'success');
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="scan-on-start"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { scanOnStart: t.checked } });
          toast(t.checked ? 'Bibliothek wird beim Öffnen aktualisiert.' : 'Bibliothek wird beim Öffnen nicht automatisch aktualisiert.', 'success');
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="start-fullscreen"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { startFullscreen: t.checked } });
          await invoke('set_fullscreen', { on: t.checked });
          toast(t.checked ? 'Beim Öffnen wird im Vollbild gestartet.' : 'Vollbild beim Öffnen ausgeschaltet.', 'success');
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="profile-age"]')) {
        const maxAge = t.value === '' ? null : Number(t.value);
        try {
          state.settings = await invoke('set_profile_age', { id: Number(t.dataset.id), maxAge });
          toast(maxAge == null ? 'Altersfreigabe aufgehoben.' : `Altersfreigabe gesetzt: nur Titel bis FSK ${maxAge}.`, 'success');
          await loadLibrary();
          if (state.view === 'series' && state.seriesKey) await loadSeriesDetail(state.seriesKey);
          render();
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="layout"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { layout: t.value } });
          render();
        } catch (err) {
          toast(String(err), 'error');
        }
      } else if (t.matches('[data-change="lang"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { lang: t.value } });
        } catch (err) {
          toast(String(err), 'error');
          return;
        }
        await applyLanguage(state.settings.lang || 'system');
        // Bibliothek und Seriendetails neu laden, damit Texte aus dem Backend (z. B. Serienstatus) in der neuen Sprache erscheinen.
        try {
          state.library = await invoke('get_library');
          updateNavCounts();
          if (state.view === 'series' && state.seriesKey) state.seriesDetail = await invoke('get_series', { key: state.seriesKey });
        } catch { /* egal */ }
        render();
        toast('Sprache gespeichert.', 'success');
      } else if (t.matches('[data-change="update-mode"]')) {
        try {
          state.settings = await invoke('set_settings', { patch: { updateMode: t.value } });
        } catch (err) {
          toast(String(err), 'error');
          return;
        }
        toast('Update-Verhalten gespeichert.', 'success');
        render();
        if (state.settings.updateMode === 'auto') checkForUpdate({ auto: true });
      } else if (t.matches('[data-change="source-recursive"]')) {
        syncSourceInputs();
        const d = state.sourceDialog;
        if (d) { d.recursive = t.checked; renderSourceDialog(); }
      } else if (t.matches('[data-change="movie-filter"], [data-change="series-filter"]')) {
        const kind = t.dataset.change === 'movie-filter' ? 'movie' : 'series';
        const key = t.dataset.key;
        const field = kind + key.charAt(0).toUpperCase() + key.slice(1);
        state.ui[field] = t.value;
        render();
      } else if (t.id === 'profile-select') {
        await requestProfileSwitch(Number(t.value));
      }
    });

    const searchInput = $('#search-input');
    searchInput.addEventListener('input', (e) => {
      state.search = e.target.value;
      const q = state.search.trim();
      if (q) {
        if (state.view !== 'search') {
          state.searchBack = state.view === 'person' ? 'discover' : state.view;
          state.view = 'search';
          state.seriesKey = null;
          state.seriesDetail = null;
        }
        const token = ++state.searchToken;
        state.searchLoading = true;
        state.searchResults = null;
        render();
        clearTimeout(state.searchTimer);
        state.searchTimer = setTimeout(() => { runGlobalSearch(q, token); }, 220);
      } else {
        state.searchToken++;
        clearTimeout(state.searchTimer);
        state.searchResults = null;
        state.searchLoading = false;
        if (state.view === 'search') {
          const back = state.searchBack || 'discover';
          state.searchBack = 'discover';
          setView(back);
        } else {
          render();
        }
      }
    });

    $('#refresh-btn').addEventListener('click', () => runScan());
    $('#confirm-ok').addEventListener('click', () => resolveConfirm(true));
    $('#confirm-cancel').addEventListener('click', () => resolveConfirm(false));
    ['#pin-input', '#pin-input2'].forEach((sel) => {
      const el = $(sel);
      if (el) el.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); pinSubmit(); } });
    });
    document.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' || !e.target || !e.target.id) return;
      const map = { 'category-new-name': '[data-action="category-create"]', 'cat-new-name': '[data-action="cat-create"]' };
      const sel = map[e.target.id];
      if (!sel) return;
      e.preventDefault();
      const btn = document.querySelector(sel);
      if (btn) btn.click();
    });
    const mainScroll = $('#main');
    if (mainScroll) mainScroll.addEventListener('scroll', hideCtxMenu);

    document.addEventListener('keydown', (e) => {
      const t = e.target;
      const typing = !!(t && t.matches && t.matches('input, textarea, select, [contenteditable="true"]'));
      if (e.key === 'Escape') {
        if (!$('#pin-modal').classList.contains('hidden')) { closePinModal(); return; }
        if (!$('#confirm-modal').classList.contains('hidden')) { resolveConfirm(false); return; }
        if (!$('#cat-modal').classList.contains('hidden')) { closeModal('cat'); return; }
        if (!$('#meta-modal').classList.contains('hidden')) { closeModal('meta'); return; }
        if (!$('#source-modal').classList.contains('hidden')) { closeModal('source'); return; }
        if (!$('#trailer-modal').classList.contains('hidden')) { closeModal('trailer'); return; }
        if (!$('#ctx-menu').classList.contains('hidden')) { hideCtxMenu(); return; }
        if (player.open) {
          if (player.pip) { setPip(false); return; }
          closePlayer(true); return;
        }
        if (!$('#detail-modal').classList.contains('hidden')) { closeModal('detail'); return; }
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        searchInput.focus();
        searchInput.select();
        return;
      }
      if (player.open && !typing) {
        if (e.code === 'Space') {
          e.preventDefault();
          invoke('player_action', { action: 'toggle_pause' }).catch(() => {});
          return;
        }
        if (e.key === 'ArrowLeft') {
          e.preventDefault();
          invoke('player_action', { action: 'seek_rel', value: -10 }).catch(() => {});
          return;
        }
        if (e.key === 'ArrowRight') {
          e.preventDefault();
          invoke('player_action', { action: 'seek_rel', value: 10 }).catch(() => {});
          return;
        }
        if (e.key === 'ArrowUp') { e.preventDefault(); adjustVolume(5); return; }
        if (e.key === 'ArrowDown') { e.preventDefault(); adjustVolume(-5); return; }
        if (e.key.toLowerCase() === 'm') { invoke('player_action', { action: 'toggle_mute' }).catch(() => {}); return; }
        if (e.key.toLowerCase() === 'f' || e.key === 'F11') { e.preventDefault(); toggleFullscreen(); return; }
        if (e.key.toLowerCase() === 'p') { setPip(!player.pip); return; }
      }
      if ((e.key === 'Enter' || e.key === ' ') && !typing && t && t.matches && t.matches('.card, .episode-row')) {
        e.preventDefault();
        t.click();
      }
    });
  }

  async function init() {
    try {
      state.appInfo = await invoke('get_app_info');
      const v = $('#sidebar-version');
      if (v) v.textContent = 'Version ' + state.appInfo.version;
    } catch { /* egal */ }
    await loadSettings();
    if (window.I18N) window.I18N.onChange(() => { if (!state.initialized) return; updateProfileSelect(); render(); });
    await applyLanguage(state.settings.lang || 'system');
    if (START_VIEWS.some((o) => o.id === state.settings.startView)) state.view = state.settings.startView;
    await Promise.all([loadSources(), loadSettings(), refreshEnrichStatus()]);
    updateProfileSelect();
    await loadLibrary();
    state.initialized = true;
    bindEvents();
    bindPlayerControls();
    render();
    setupLibraryEvents();
    initUpdates();
    if (state.settings.startFullscreen) {
      invoke('set_fullscreen', { on: true }).catch(() => {});
    }
    if (state.enrich.running) pollEnrich();
    else if (state.settings.tmdbKey && state.settings.autoEnrich) maybeStartEnrich();
    if (state.settings.scanOnStart && (state.sources || []).length) {
      setTimeout(() => { runScan({ silent: true }); }, 400);
    }
  }

  init();
})();

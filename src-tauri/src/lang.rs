// Aktive Sprache für Backend-Inhalte (TMDB-Abfragen, Serienstatus).
// Die Oberfläche setzt sie beim Start und bei jedem Sprachwechsel.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Setzt die Sprache: "en" → Englisch, alles andere → Deutsch.
pub fn set(code: &str) {
    ENGLISH.store(code.trim().eq_ignore_ascii_case("en"), Ordering::Relaxed);
}

pub fn is_en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Sprachcode für TMDB-Abfragen.
pub fn tmdb_code() -> &'static str {
    if is_en() {
        "en-US"
    } else {
        "de-DE"
    }
}

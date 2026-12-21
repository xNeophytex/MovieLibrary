"""Erzeugt alle App-Icons aus dem Logo.

Quelle:
  src-tauri/icon-source.png   komplettes Logo 1024x1024 (mit Schrift)

Fuer kleine Icons wird das Emblem ohne Schrift ausgeschnitten:
  - Ausschnitt 560x560 um das Emblem
  - der Bereich der Schrift wird mit sauberem Hintergrund aufgefuellt
Ab 256 px bekommen die Icons das Logo mit Schrift.

Aufruf:  python scripts/gen-icons.py
"""
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC_FULL = ROOT / "src-tauri" / "icon-source.png"
ICONS = ROOT / "src-tauri" / "icons"
UI_ICON = ROOT / "ui" / "icon.png"

TEXT_MIN = 256  # ab dieser Groesse mit Schrift
EMBLEM_BOX = (232, 150, 792, 710)  # Emblem-Quadrat 560x560 im 1024er-Logo
TEXT_CLEAN_FROM = 478  # ab dieser Zeile im Ausschnitt beginnt die Schrift
CLEAN_ROWS = 84  # saubere Hintergrundzeilen oberhalb des Emblems

R = Image.Resampling.LANCZOS
full = Image.open(SRC_FULL).convert("RGBA")
assert full.size == (1024, 1024), full.size


def make_emblem(img):
    em = img.crop(EMBLEM_BOX)
    w, h = em.size
    clean = em.crop((0, 0, w, CLEAN_ROWS))
    px, cpx = em.load(), clean.load()
    for y in range(TEXT_CLEAN_FROM, h):
        for x in range(w):
            px[x, y] = cpx[x, (y - TEXT_CLEAN_FROM) % CLEAN_ROWS]
    return em


emblem = make_emblem(full)


def art_for(size):
    return full if size >= TEXT_MIN else emblem


def sized(img, size):
    return img.resize((size, size), R)


def save_png(size, path):
    ICONS.mkdir(parents=True, exist_ok=True)
    ICONS.joinpath(path).parent.mkdir(parents=True, exist_ok=True)
    sized(art_for(size), size).save(ICONS / path, "PNG", optimize=True)


# Tauri-Standardsatz (gross mit Schrift, klein ohne)
save_png(32, "32x32.png")
save_png(64, "64x64.png")
save_png(128, "128x128.png")
save_png(256, "128x128@2x.png")
save_png(1024, "icon.png")

# Windows-Store-Logos (werden von NSIS nicht gebraucht, gehoeren zum Standardsatz)
for name, size in {
    "Square30x30Logo.png": 30,
    "Square44x44Logo.png": 44,
    "StoreLogo.png": 50,
    "Square71x71Logo.png": 71,
    "Square89x89Logo.png": 89,
    "Square107x107Logo.png": 107,
    "Square142x142Logo.png": 142,
    "Square150x150Logo.png": 150,
    "Square284x284Logo.png": 284,
    "Square310x310Logo.png": 310,
}.items():
    save_png(size, name)

# Windows-ICO: kleine Groessen mit Emblem, 256 px mit Schrift
ico_sizes = [s for s in (16, 24, 32, 48, 64, 128) if s < TEXT_MIN]
ico_frames = [sized(emblem, s) for s in ico_sizes] + [sized(art_for(256), 256)]
ico_frames[-1].save(ICONS / "icon.ico", format="ICO", append_images=ico_frames[:-1])

# Seitenleiste/Favicon der Oberflaeche: Emblem ohne Schrift
sized(emblem, 256).save(UI_ICON, "PNG", optimize=True)

print("Icons geschrieben:", ICONS, "und", UI_ICON)

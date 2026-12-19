#!/usr/bin/env python3
# -----------------------------------------------------------------------------
# This file is part of AstroT, a Professional Astrophotography Processing Suite.
# Copyright (C) 2026 Fabio Tempera (Ft2801)
#
# AstroT is free software: you can redistribute it and/or modify it under the
# terms of the GNU General Public License as published by the Free Software
# Foundation, either version 3 of the License, or (at your option) any later
# version.
#
# AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
# WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
# A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License along with
# AstroT.  If not, see <https://www.gnu.org/licenses/>.
#
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

"""Generate `crates/astrot-ui/src/l10n_tables.rs` from the translation files of the catalogues.

The translation corpus is the union of:
  * every menu segment label of `crates/astrot-ui/src/menus.rs`
  * the UI chrome strings listed in CHROME below (panels, toolbar, common buttons)
  * the Settings dialog strings listed in SETTINGS below

For each corpus string each finished translation of the reference `.ts` files
resolved from the folder named by ASTROT_REFERENCE_TRANSLATIONS wins; missing ones
fall back to EXTRA (hand written below) and finally to the English source itself.

The committed table was generated from one snapshot of those catalogues. Running
this script against a newer snapshot is not a no-op: it adds the strings of the
release that followed, so the diff of the generated file has to be read before it
is committed. The script refuses to write when the folder is missing or when the
corpus would shrink the table, and it renames the reference product to the label
this repository uses for it.
"""

import io
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET


def ascii_lower(text):
    """Lowercase only A-Z, as `str::to_ascii_lowercase` does."""
    return "".join(chr(ord(c) + 32) if "A" <= c <= "Z" else c for c in text)


ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ASTROT = ROOT
# The catalogues of the reference application, kept outside this repository.
TS_DIR = os.environ.get("ASTROT_REFERENCE_TRANSLATIONS", "")
MENUS = os.path.join(ASTROT, "crates", "astrot-ui", "src", "menus.rs")
OUT = os.path.join(ASTROT, "crates", "astrot-ui", "src", "l10n_tables.rs")

# UI chrome: tabs, panels, toolbar, common controls.
CHROME = [
    "Console",
    "Header",
    "History",
    "Previews",
    "Search",
    "Stats",
    "Script",
    "FITS Header",
    "Undo",
    "Redo",
    "Original",
    "Run",
    "Run Script...",
    "Run Selected",
    "Refresh",
    "Clear",
    "Cancel",
    "Apply",
    "OK",
    "Settings",
    "Close",
    "Open",
    "Save",
    "Browse...",
    "Search functions...",
    "No image selected.",
    "No open views.",
    "Images:",
    "RAM:",
    "Ready.",
    "Working...",
    "Script Browser",
    "Scripts Directory:",
    "Preview:",
    "Select a script to preview it.",
    "Command Console",
    "Commands registered",
    "Collapsed Views",
    "Search Functions",
    "Image Statistics",
    "Save Log...",
    "Download Latest Cosmic Clarity Models",
    "Download ASTAP D50 Star Database",
]

# Extra chrome strings added after the first seed (second UI pass).
CHROME += [
    "Project",
    "Process",
    "Stacking",
    "Mask",
    "View",
    "Save As...",
    "Open File",
    "Set Home Directory (CWD)",
    "Open",
    "Undo (Ctrl+Z)",
    "Redo (Ctrl+Shift+Z)",
    "Zoom In",
    "Zoom Out",
    "Fit to Screen",
    "Zoom 100%",
    "Rotate Left",
    "Rotate Right",
    "Flip Horiz",
    "Flip Vert",
    "Crop / Rotate",
]

# Settings dialog pages.
SETTINGS = [
    "General",
    "Language:",
    "System Default",
    "Display",
    "Default Display Stretch:",
    "Linear",
    "Auto Stretch",
    "Histogram",
    "ArcSinh",
    "Square Root",
    "Logarithmic",
    "24-bit Autostretch (Smoother gradients)",
    "Hide Magnifier Viewer",
    "Workspace Color Profile:",
    "sRGB IEC61966-2.1",
    "Adobe RGB (1998)",
    "ProPhoto RGB",
    "Linear RGB",
    "Auto-Convert Color Profiles:",
    "Ask",
    "Never",
    "Always",
    "Paths and Integrations",
    "GraXpert Executable:",
    "StarNet Executable:",
    "ASTAP Database Folder:",
    "ASTAP Extra Args:",
    "Project Files Root:",
    "Optional manual database folder (D50/D80/etc.)",
    "Default: inside each project folder",
    "Updates",
    "Check for updates on startup",
    "Show welcome screen",
    "Cosmic Clarity Models",
    "ASTAP Star Database",
    "Select StarNet++ Executable",
    "Select ASTAP Database Folder",
    "Select GraXpert Executable",
    "Select Project Files Root Folder",
    "Executables (*.exe);;All Files (*)",
    # AstroT additions (Pipeline / Suite engine settings).
    "Engine",
    "Worker threads (0 = all cores):",
    "FITS extension:",
    "Save sample format:",
    "Swap directory (empty = off):",
    "Extra scripts directory:",
    "Stacking defaults",
    "Rejection:",
    "Normalisation:",
    "Drizzle scale:",
    "Planetary stacking",
    "Stack % best frames:",
    "Settings saved.",
    "Settings restored.",
    "Restart not required: settings apply immediately.",
    "Model directory (Cosmic Clarity/RCastro):",
    "16-bit",
    "32-bit float",
]

EXTRA = {}  # hand-written fallbacks: {source: {lang: text}}
# fmt: off
for src, it, es, fr, de in [
    ("Engine", "Motore", "Motor", "Moteur", "Engine"),
    ("RCAstro Tools (Suite)", "Strumenti RCAstro (Suite)", "Herramientas RCAstro (Suite)", "Outils RCAstro (Suite)", "RCAstro-Werkzeuge (Suite)"),
    ("RCAstro Executable:", "Eseguibile RCAstro:", "Ejecutable RCAstro:", "Executable RCAstro:", "RCAstro-Programm:"),
    ("Compute Device:", "Dispositivo di calcolo:", "Dispositivo de calculo:", "Dispositif de calcul:", "Rechengerat:"),
    ("Download All Models", "Scarica tutti i modelli", "Descargar todos los modelos", "Telecharger tous les modeles", "Alle Modelle herunterladen"),
    ("Upgrade RCAstro CLI", "Aggiorna la CLI di RCAstro", "Actualizar CLI de RCAstro", "Mettre a jour la CLI de RCAstro", "RCAstro-CLI aktualisieren"),
    ("List Devices", "Elenca dispositivi", "Listar dispositivos", "Lister les dispositifs", "Gerate auflisten"),
    ("Probe Version", "Verifica versione", "Comprobar version", "Verifier la version", "Version prufen"),
    ("Download Latest Aberration Model (GitHub)", "Scarica ultimo modello aberrazione (GitHub)", "Descargar ultimo modelo de aberracion (GitHub)", "Telecharger le dernier modele d'aberration (GitHub)", "Neuestes Aberrationsmodell herunterladen (GitHub)"),
    ("Cosmic Clarity models are not installed yet.", "I modelli Cosmic Clarity non sono ancora installati.", "Los modelos Cosmic Clarity aun no estan instalados.", "Les modeles Cosmic Clarity ne sont pas encore installes.", "Cosmic-Clarity-Modelle sind noch nicht installiert."),
    ("Installed", "Installato", "Instalado", "Installe", "Installiert"),
    ("Sky Map Projection...", "Proiezione mappa del cielo...", "Proyeccion del mapa del cielo...",
     "Projection de la carte du ciel...", "Projektion der Himmelskarte..."),

    ("Worker threads (0 = all cores):", "Thread di lavoro (0 = tutti i core):",
     "Hilos de trabajo (0 = todos los nucleos):", "Threads de travail (0 = tous les coeurs):",
     "Arbeits-Threads (0 = alle Kerne):"),
    ("FITS extension:", "Estensione FITS:", "Extension FITS:", "Extension FITS:", "FITS-Erweiterung:"),
    ("Save sample format:", "Formato campioni in salvataggio:", "Formato de muestras al guardar:",
     "Format d'echantillons en sauvegarde:", "Speicherformat der Samples:"),
    ("Swap directory (empty = off):", "Cartella swap (vuoto = disattivo):",
     "Carpeta de swap (vacio = desactivado):", "Dossier swap (vide = desactive):",
     "Swap-Verzeichnis (leer = aus):"),
    ("Extra scripts directory:", "Cartella script aggiuntiva:", "Carpeta de scripts extra:",
     "Dossier de scripts supplementaire:", "Zusaetzliches Skript-Verzeichnis:"),
    ("Stacking defaults", "Impostazioni predefinite stacking", "Valores por defecto de apilado",
     "Valeurs par defaut d'empilement", "Standardwerte fuer Stacking"),
    ("Rejection:", "Rigetto:", "Rechazo:", "Rejet:", "Ablehnung:"),
    ("Normalisation:", "Normalizzazione:", "Normalizacion:", "Normalisation:", "Normalisierung:"),
    ("Drizzle scale:", "Scala drizzle:", "Escala drizzle:", "Echelle drizzle:", "Drizzle-Skalierung:"),
    ("Planetary stacking", "Stacking planetario", "Apilado planetario", "Empilement planetaire",
     "Planetarisches Stacking"),
    ("Stack % best frames:", "Percentuale frame migliori da impilare:",
     "Porcentaje de mejores tomas a apilar:", "Pourcentage des meilleures images:",
     "Prozent bester Frames zum Stapeln:"),
    ("Settings saved.", "Impostazioni salvate.", "Ajustes guardados.", "Parametres sauvegardes.",
     "Einstellungen gespeichert."),
    ("Settings restored.", "Impostazioni ripristinate.", "Ajustes restaurados.",
     "Parametres restaures.", "Einstellungen wiederhergestellt."),
    ("Restart not required: settings apply immediately.",
     "Nessun riavvio richiesto: le impostazioni si applicano subito.",
     "No hace falta reiniciar: los ajustes se aplican al instante.",
     "Pas de redemarrage: les parametres s'appliquent immediatement.",
     "Kein Neustart noetig: Die Einstellungen wirken sofort."),
    ("Model directory (Cosmic Clarity/RCastro):", "Cartella modelli (Cosmic Clarity/RCastro):",
     "Carpeta de modelos (Cosmic Clarity/RCastro):", "Dossier des modeles (Cosmic Clarity/RCastro):",
     "Modell-Verzeichnis (Cosmic Clarity/RCastro):"),
    ("16-bit", "16 bit", "16 bits", "16 bits", "16 Bit"),
    ("32-bit float", "32 bit float", "32 bits flotante", "32 bits flottant", "32 Bit Flaeche"),
    ("Script Browser", "Browser degli script", "Explorador de scripts", "Navigateur de scripts",
     "Skript-Browser"),
    ("Scripts Directory:", "Cartella degli script:", "Carpeta de scripts:", "Dossier des scripts:",
     "Skript-Verzeichnis:"),
    ("Preview:", "Anteprima:", "Vista previa:", "Apercu:", "Vorschau:"),
    ("Select a script to preview it.", "Seleziona uno script per vederne l'anteprima.",
     "Selecciona un script para previsualizarlo.", "Selectionnez un script pour l'apercevoir.",
     "Skript zur Vorschau auswaehlen."),
    ("Command Console", "Console dei comandi", "Consola de comandos", "Console de commandes",
     "Befehlskonsole"),
    ("Refresh", "Aggiorna", "Actualizar", "Actualiser", "Aktualisieren"),
    ("Clear", "Pulisci", "Limpiar", "Effacer", "Loeschen"),
    ("Run", "Esegui", "Ejecutar", "Executer", "Ausfuehren"),
    ("Run Selected", "Esegui selezionato", "Ejecutar seleccionado", "Executer la selection",
     "Auswahl ausfuehren"),
    ("Run Script...", "Esegui script...", "Ejecutar script...", "Executer le script...",
     "Skript ausfuehren..."),
    ("Ready.", "Pronto.", "Listo.", "Pret.", "Bereit."),
    ("Working...", "Elaborazione in corso...", "Procesando...", "Traitement en cours...",
     "Arbeite..."),
    ("No image selected.", "Nessuna immagine selezionata.", "Ninguna imagen seleccionada.",
     "Aucune image selectionnee.", "Kein Bild ausgewaehlt."),
    ("No open views.", "Nessuna vista aperta.", "Ninguna vista abierta.", "Aucune vue ouverte.",
     "Keine geoeffneten Ansichten."),
    ("Images:", "Immagini:", "Imagenes:", "Images:", "Bilder:"),
    ("RAM:", "RAM:", "RAM:", "RAM:", "RAM:"),
    ("Original", "Originale", "Original", "Original", "Original"),
    ("Header", "Intestazione", "Cabecera", "En-tete", "Header"),
    ("Collapsed Views", "Viste Collassate", "Vistas contraidas", "Vues reduites", "Eingeklappte Ansichten"),
    ("Search Functions", "Cerca Funzioni", "Buscar funciones", "Rechercher des Fonctions", "Funktionen suchen"),
    ("Image Statistics", "Statistiche Immagine", "Estadisticas de la imagen", "Statistiques de l'image", "Bildstatistiken"),
    ("Save Log...", "Salva Log...", "Guardar registro...", "Sauvegarder le journal...", "Protokoll speichern..."),
    ("Project", "Progetto", "Proyecto", "Projet", "Projekt"),
    ("Mask", "Maschera", "Mascara", "Masque", "Maske"),
    ("View", "Vista", "Vista", "Affichage", "Ansicht"),
    ("Console", "Console", "Consola", "Console", "Konsole"),
    ("History", "Cronologia", "Historial", "Historique", "Verlauf"),
    ("Previews", "Anteprime", "Vistas previas", "Apercus", "Vorschauen"),
    ("Search", "Cerca", "Buscar", "Rechercher", "Suchen"),
    ("Stats", "Statistiche", "Estadisticas", "Statistiques", "Statistiken"),
    ("Script", "Script", "Script", "Script", "Skript"),
    ("FITS Header", "Intestazione FITS", "Cabecera FITS", "En-tete FITS", "FITS-Header"),
    ("Browse...", "Sfoglia...", "Examinar...", "Parcourir...", "Durchsuchen..."),
    ("New Project", "Nuovo Progetto", "Nuevo Proyecto", "Nouveau Projet", "Neues Projekt"),
    ("Open Project", "Apri Progetto", "Abrir Proyecto", "Ouvrir un Projet", "Projekt oeffnen"),
    ("Project Location:", "Posizione del Progetto:", "Ubicacion del Proyecto:", "Emplacement du Projet:", "Projektort:"),
    ("Stacking project: use the Image Stacking window (Stacking menu).", "Progetto di stacking: usa la finestra Image Stacking (menu Stacking).", "Proyecto de apilado: usa la ventana Image Stacking (menu Stacking).", "Projet d'empilement: utilisez la fenetre Image Stacking (menu Stacking).", "Stacking-Projekt: Image-Stacking-Fenster verwenden (Menu Stacking)."),
    ("Search functions...", "Cerca funzioni...", "Buscar funciones...", "Rechercher des fonctions...",
     "Funktionen suchen..."),
]:
    EXTRA[src] = {"it": it, "es": es, "fr": fr, "de": de}
# fmt: on


def ts_map(path):
    out = {}
    try:
        root = ET.parse(path).getroot()
    except OSError:
        return out
    for msg in root.iter("message"):
        src = msg.findtext("source") or ""
        tr = msg.find("translation")
        if tr is None or tr.get("type") == "unfinished":
            continue
        text = tr.text or ""
        if src and text and src not in out:
            out[src] = text
    return out


def menu_segments():
    text = io.open(MENUS, encoding="utf-8").read()
    # m(...) menu rows and sep(...) rows (a row drawn with a separator above it).
    paths = re.findall(r'\bm\("([^"]+)"', text) + re.findall(r'\bsep\("([^"]+)"', text)
    segs = set()
    for p in paths:
        for seg in p.split("/"):
            seg = seg.strip()
            if seg:
                segs.add(seg)
    return sorted(segs, key=str.lower)


BANNED = {c: "-" for c in "\u2012\u2013\u2014\u2015\u2e3a\u2e3b\ufe58\ufe31\ufe32"}

# The name this suite carries in every language. The catalogues name themselves in their own
# strings under the stem the four catalogues share; the generator renames that name on the way in,
# so that no row of the table speaks of a product other than this one.
REFERENCE_LABEL = "AstroT"
REFERENCE_SLUG = None


def sanitize(s):
    # The workspace style gate bans en/em dashes from every text file; translations
    # come verbatim from the reference catalogues, so normalize banned dashes to '-'.
    text = "".join(BANNED.get(c, c) for c in s)
    if REFERENCE_SLUG:
        text = re.sub(r"(?i)\b%s\b" % re.escape(REFERENCE_SLUG), REFERENCE_LABEL, text)
    return text


def rust_str(s):
    return '"' + sanitize(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def fail(message):
    sys.stderr.write("gen_l10n: %s\n" % message)
    return 1


def current_len():
    """How many rows the table in the repository holds, or None when it is not readable."""
    try:
        text = io.open(OUT, encoding="utf-8").read()
    except OSError:
        return None
    found = re.search(r"const TABLE_LEN: usize = (\d+);", text)
    return int(found.group(1)) if found else None


def main():
    # The catalogues of the reference live outside this repository, in the sibling checkout named
    # by the environment. Without them the corpus collapses to the menu labels of this repository
    # and the table would silently lose most of its rows, so the generator refuses to run instead
    # of writing a truncated file.
    if not TS_DIR:
        return fail(
            "ASTROT_REFERENCE_TRANSLATIONS is not set: it must name the folder of the "
            "reference catalogues (<stem>_it.ts and its three siblings). "
            "The table was not written."
        )
    # The catalogues are the four files of the folder that end in `_<lang>.ts`; the stem they share
    # is the slug of the reference application.
    global REFERENCE_SLUG
    found = {}
    for lang in ("it", "es", "fr", "de"):
        candidates = sorted(n for n in os.listdir(TS_DIR) if n.endswith("_%s.ts" % lang))
        if len(candidates) != 1:
            return fail(
                "%d catalogues ending in _%s.ts in %s, one expected. The table was not "
                "written." % (len(candidates), lang, TS_DIR)
            )
        found[lang] = candidates[0]
    stems = {found[lang][: -len("_%s.ts" % lang)] for lang in found}
    if len(stems) != 1:
        return fail(
            "the catalogues do not share one stem: %s. The table was not written." % ", ".join(sorted(found.values()))
        )
    REFERENCE_SLUG = stems.pop()
    langs = {lang: ts_map(os.path.join(TS_DIR, found[lang])) for lang in found}
    # Requirement: carry over 100% of the catalogues, so every translated string the reference
    # carries in its five languages exists in this table too.
    reference_sources = set()
    for m in langs.values():
        reference_sources.update(m.keys())
    corpus = sorted(set(menu_segments()) | set(CHROME) | set(SETTINGS) | set(EXTRA) | reference_sources, key=str.lower)
    rows = []
    for src in corpus:
        if not src.strip():
            continue
        trs = {}
        for lang, m in langs.items():
            trs[lang] = m.get(src) or EXTRA.get(src, {}).get(lang) or src
        rows.append((src, trs["it"], trs["es"], trs["fr"], trs["de"]))
    # The table is binary-searched case-insensitively, so keys equal up to case must collapse
    # into a single row (e.g. "32-bit float"/"32-bit Float"); the variant that carries a real
    # translation wins over a bare identity row.
    best = {}
    for r in rows:
        key = r[0].lower()
        identity = all(r[i] == r[0] for i in range(1, 5))
        if key not in best or (not identity and all(best[key][i] == best[key][0] for i in range(1, 5))):
            best[key] = r
    # The Rust table is searched with `to_ascii_lowercase`, so the order of the emitter has to
    # follow the same rule, or a label with a non-ASCII capital lands where the search misses it.
    rows = sorted(best.values(), key=lambda r: ascii_lower(r[0]))
    # A corpus that shrinks the table is a corpus that was read only in part: the generator stops
    # before touching the file, so a broken checkout cannot cost the translations of the project.
    previous = current_len()
    if previous is not None and len(rows) < previous:
        return fail(
            "the corpus gives %d rows against the %d of the table in the repository: the "
            "catalogues are incomplete. The table was not written." % (len(rows), previous)
        )
    lines = [
        "// AUTO-GENERATED by dev/scripts/gen_l10n.py - do not edit by hand.\n",
        "// Translations derived from the TStar translation catalogues (GPL-3.0, (C) 2026\n",
        "// Fabio Tempera) with AstroT additions.\n\n",
        "/// (origin, italian, spanish, french, german). Sorted by the origin string\n",
        "/// (case-insensitive), so `l10n::tr` can binary search.\n",
        "pub(crate) static TABLE: &[(&str, &str, &str, &str, &str)] = &[\n",
    ]
    for r in rows:
        lines.append("    (%s, %s, %s, %s, %s),\n" % tuple(rust_str(s) for s in r))
    lines.append("];\n")
    lines.append("\n/// Number of translated labels (informational; asserted by a test).\n")
    lines.append("#[allow(dead_code)]\n")
    lines.append("pub(crate) const TABLE_LEN: usize = %d;\n" % len(rows))
    content = "".join(lines)
    # The repository carries no name of the reference application. A string that still holds the
    # slug in another form (a file extension, a compound word) is one the renaming above cannot
    # reach, and it needs a row of its own: the generator stops instead of writing it out.
    stripped = re.sub(r"(?i)\b%s\b" % re.escape(REFERENCE_LABEL), "", content)
    leftover = (
        [line.strip() for line in stripped.splitlines() if REFERENCE_SLUG.lower() in line.lower()]
        if REFERENCE_SLUG
        else []
    )
    if leftover:
        return fail(
            "%d strings still carry the name of the reference, among them: %s. Add the "
            "renamed form to EXTRA. The table was not written." % (len(leftover), " | ".join(sorted(set(leftover))[:5]))
        )
    with io.open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(content)
    # The workspace gate runs `cargo fmt --check`, so the generated table has to come out in the
    # exact shape rustfmt gives it. A missing rustfmt is an error here, not a silent difference
    # that breaks the gate on the next commit.
    edition = os.path.join(ASTROT, "rustfmt.toml")
    try:
        subprocess.run(["rustfmt", "--edition", "2024", "--config-path", edition, str(OUT)], check=True)
    except OSError:
        return fail(
            "rustfmt is not installed: run `rustup component add rustfmt`. The table was "
            "written but it is not formatted."
        )
    except subprocess.CalledProcessError as err:
        return fail("rustfmt failed on %s (%s)." % (OUT, err.returncode))
    print("wrote %s with %d translations" % (OUT, len(rows)))


if __name__ == "__main__":
    sys.exit(main())

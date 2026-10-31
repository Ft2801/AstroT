// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The translations of the strings the interface adds to the reference catalogues.
//!
//! `l10n_tables.rs` is generated from the catalogues of the reference application and is never
//! edited by hand; the windows this suite adds (welcome, update, tutorial sections, the model
//! store, the script console) and the strings the reference catalogue does not carry live here.
//! `dev/scripts/check_l10n.py` fails when a string the interface translates has no row.

/// (english, italian, spanish, french, german), sorted by the English string (case-insensitive)
/// so that `l10n::tr` can binary search it after the catalogue table.
pub(crate) static EXTRA: &[(&str, &str, &str, &str, &str)] = &[
    (
        "A workspace project keeps the directory, the documents and the state of the session; every image has its own history, and any step can be selected again from the history panel.",
        "Un progetto dell'area di lavoro conserva la cartella, i documenti e lo stato della sessione; ogni immagine ha la propria cronologia e ogni passo può essere riselezionato dal pannello della cronologia.",
        "Un proyecto del espacio de trabajo conserva la carpeta, los documentos y el estado de la sesión; cada imagen tiene su propio historial y cualquier paso puede volver a seleccionarse desde el panel de historial.",
        "Un projet d'espace de travail conserve le dossier, les documents et l'état de la session ; chaque image a son propre historique, et toute étape peut être resélectionnée depuis le panneau d'historique.",
        "Ein Arbeitsbereichsprojekt bewahrt Ordner, Dokumente und Sitzungszustand; jedes Bild hat seinen eigenen Verlauf, und jeder Schritt kann im Verlaufsfenster erneut gewählt werden.",
    ),
    ("Add Layer", "Aggiungi livello", "Añadir capa", "Ajouter un calque", "Ebene hinzufügen"),
    ("AI Tools and Models", "Strumenti AI e modelli", "Herramientas de IA y modelos", "Outils IA et modèles", "KI-Werkzeuge und Modelle"),
    ("API Reference", "Riferimento API", "Referencia de la API", "Référence de l'API", "API-Referenz"),
    (
        "Astrophotography Processing Suite",
        "Suite di elaborazione astrofotografica",
        "Suite de procesado astrofotográfico",
        "Suite de traitement astrophotographique",
        "Suite zur Astrofotografie-Bearbeitung",
    ),
    (
        "AstroT - Astrophotography Processing",
        "AstroT - Elaborazione astrofotografica",
        "AstroT - Procesado astrofotográfico",
        "AstroT - Traitement astrophotographique",
        "AstroT - Astrofotografische Verarbeitung",
    ),
    (
        "AstroT checks the release feed two seconds after start-up when Settings, Check for updates on startup is on, and on demand from Help, Check for Updates. The update window shows the notes and downloads the package of this platform, verified against the published checksum.",
        "AstroT consulta il feed delle release due secondi dopo l'avvio se in Impostazioni è attivo Controlla gli aggiornamenti all'avvio, e su richiesta da Aiuto, Controlla aggiornamenti. La finestra di aggiornamento mostra le note e scarica il pacchetto di questa piattaforma, verificato con il checksum pubblicato.",
        "AstroT consulta el feed de versiones dos segundos después del inicio si en Ajustes está activo Buscar actualizaciones al iniciar, y a petición desde Ayuda, Buscar actualizaciones. La ventana de actualización muestra las notas y descarga el paquete de esta plataforma, verificado con la suma de verificación publicada.",
        "AstroT consulte le flux des versions deux secondes après le démarrage si l'option Réglages, Rechercher des mises à jour au démarrage est active, et à la demande depuis Aide, Rechercher des mises à jour. La fenêtre de mise à jour affiche les notes et télécharge le paquet de cette plateforme, vérifié par la somme de contrôle publiée.",
        "AstroT prüft den Release-Feed zwei Sekunden nach dem Start, wenn in den Einstellungen Beim Start nach Aktualisierungen suchen aktiv ist, und auf Anfrage über Hilfe, Nach Aktualisierungen suchen. Das Aktualisierungsfenster zeigt die Notizen und lädt das Paket dieser Plattform, geprüft gegen die veröffentlichte Prüfsumme.",
    ),
    (
        "AstroT is a complete astrophotography suite: the interface, the engine and every tool live in one application.",
        "AstroT è una suite astrofotografica completa: l'interfaccia, il motore e ogni strumento vivono in un'unica applicazione.",
        "AstroT es una suite astrofotografica completa: la interfaz, el motor y cada herramienta viven en una única aplicación.",
        "AstroT est une suite astrophotographique complète : l'interface, le moteur et chaque outil vivent dans une seule application.",
        "AstroT ist eine vollständige astrofotografische Suite: Oberfläche, Engine und jedes Werkzeug leben in einer einzigen Anwendung.",
    ),
    (
        "AstroT is a professional astrophotography image processing application.",
        "AstroT è un'applicazione professionale di elaborazione di immagini astrofotografiche.",
        "AstroT es una aplicación profesional de procesado de imágenes astrofotográficas.",
        "AstroT est une application professionnelle de traitement d'images astrophotographiques.",
        "AstroT ist eine professionelle Anwendung zur Bearbeitung astrofotografischer Bilder.",
    ),
    (
        "AstroT is in online mode, the release feed can be read.",
        "AstroT è in modalità online, il feed delle release è leggibile.",
        "AstroT está en modo en línea, se puede leer el feed de versiones.",
        "AstroT est en mode en ligne, le flux des versions est accessible.",
        "AstroT ist im Online-Modus, der Release-Feed ist lesbar.",
    ),
    ("AstroT is up to date", "AstroT è aggiornato", "AstroT está actualizado", "AstroT est à jour", "AstroT ist aktuell"),
    (
        "AstroT JavaScript Console",
        "Console JavaScript di AstroT",
        "Consola JavaScript de AstroT",
        "Console JavaScript d'AstroT",
        "JavaScript-Konsole von AstroT",
    ),
    (
        "AstroT reads FITS, XISF, TIFF, PNG, JPEG, SER, the major camera RAW formats and its own project files.",
        "AstroT legge FITS, XISF, TIFF, PNG, JPEG, SER, i principali formati RAW delle fotocamere e i file di progetto.",
        "AstroT lee FITS, XISF, TIFF, PNG, JPEG, SER, los principales formatos RAW de cámara y sus archivos de proyecto.",
        "AstroT lit FITS, XISF, TIFF, PNG, JPEG, SER, les principaux formats RAW d'appareil photo et ses fichiers de projet.",
        "AstroT liest FITS, XISF, TIFF, PNG, JPEG, SER, die wichtigsten Kamera-RAW-Formate und eigene Projektdateien.",
    ),
    (
        "AstroT Scripting API Reference",
        "Riferimento API di scripting di AstroT",
        "Referencia de la API de scripts de AstroT",
        "Référence de l'API de script d'AstroT",
        "Skript-API-Referenz von AstroT",
    ),
    (
        "Balance the colour (Process, Colour Calibration, SPCC or PCC).",
        "Bilancia il colore (Processo, Calibrazione colore, SPCC o PCC).",
        "Equilibra el color (Proceso, Calibración de color, SPCC o PCC).",
        "Équilibrez la couleur (Traitement, Étalonnage des couleurs, SPCC ou PCC).",
        "Die Farbe ausgleichen (Prozess, Farbkalibrierung, SPCC oder PCC).",
    ),
    ("Build", "Build", "Compilación", "Compilation", "Build"),
    (
        "Burn the catalogue annotations into the saved image",
        "Incidici le annotazioni del catalogo nell'immagine salvata",
        "Incrustar las anotaciones del catálogo en la imagen guardada",
        "Incruster les annotations du catalogue dans l'image enregistrée",
        "Katalogbeschriftungen in das gespeicherte Bild einbrennen",
    ),
    ("Check again", "Controlla di nuovo", "Comprobar de nuevo", "Vérifier à nouveau", "Erneut prüfen"),
    (
        "Check for updates",
        "Controlla gli aggiornamenti",
        "Buscar actualizaciones",
        "Rechercher des mises à jour",
        "Nach Aktualisierungen suchen",
    ),
    (
        "Check for updates now",
        "Controlla ora gli aggiornamenti",
        "Buscar actualizaciones ahora",
        "Rechercher les mises à jour maintenant",
        "Jetzt nach Aktualisierungen suchen",
    ),
    (
        "Checking for updates...",
        "Controllo degli aggiornamenti in corso...",
        "Buscando actualizaciones...",
        "Recherche de mises à jour...",
        "Suche nach Aktualisierungen...",
    ),
    ("Clear Layers", "Svuota i livelli", "Vaciar las capas", "Vider les calques", "Ebenen leeren"),
    ("Clear Output", "Svuota l'output", "Vaciar la salida", "Vider la sortie", "Ausgabe leeren"),
    (
        "Close AstroT, then start the installer. The downloaded file stays in the folder shown above.",
        "Chiudi AstroT, poi avvia il programma di installazione. Il file scaricato resta nella cartella indicata sopra.",
        "Cierra AstroT y luego inicia el instalador. El archivo descargado permanece en la carpeta indicada arriba.",
        "Fermez AstroT, puis lancez l'installateur. Le fichier téléchargé reste dans le dossier indiqué ci-dessus.",
        "Schließen Sie AstroT und starten Sie dann das Installationsprogramm. Die heruntergeladene Datei bleibt im oben angegebenen Ordner.",
    ),
    ("Colour and Stretch", "Colore e stretching", "Color y estiramiento", "Couleur et étirement", "Farbe und Streckung"),
    ("Colour calibration", "Calibrazione del colore", "Calibración del color", "Étalonnage des couleurs", "Farbkalibrierung"),
    (
        "Command line (SSF/TSS syntax), runs on the active image:",
        "Riga di comando (sintassi SSF/TSS), eseguita sull'immagine attiva:",
        "Línea de comandos (sintaxis SSF/TSS), ejecutada en la imagen activa:",
        "Ligne de commande (syntaxe SSF/TSS), exécutée sur l'image active :",
        "Befehlszeile (SSF/TSS-Syntax), ausgeführt auf dem aktiven Bild:",
    ),
    ("Commands", "Comandi", "Comandos", "Commandes", "Befehle"),
    ("Completed", "Completato", "Completado", "Terminé", "Abgeschlossen"),
    ("Credits", "Crediti", "Créditos", "Crédits", "Danksagungen"),
    ("Deep-sky stacking", "Sovrapposizione deep-sky", "Apilado de cielo profundo", "Empilement ciel profond", "Deep-Sky-Stapeln"),
    (
        "Double-click an example to insert it into the editor.",
        "Fai doppio clic su un esempio per inserirlo nell'editor.",
        "Haz doble clic en un ejemplo para insertarlo en el editor.",
        "Double-cliquez sur un exemple pour l'insérer dans l'éditeur.",
        "Doppelklicken Sie auf ein Beispiel, um es in den Editor einzufügen.",
    ),
    (
        "download the ASTAP star database from Settings to enable plate solving and photometric calibration.",
        "scarica il database stellare ASTAP dalle Impostazioni per abilitare il plate solving e la calibrazione fotometrica.",
        "descarga la base de datos estelar ASTAP desde Ajustes para habilitar la resolución de placa y la calibración fotométrica.",
        "téléchargez la base d'étoiles ASTAP dans les Réglages pour activer la résolution astrométrique et l'étalonnage photométrique.",
        "Laden Sie die ASTAP-Sterndatenbank in den Einstellungen herunter, um Plate Solving und photometrische Kalibrierung zu ermöglichen.",
    ),
    ("Drag and Drop:", "Trascina e rilascia:", "Arrastrar y soltar:", "Glisser-déposer :", "Ziehen und Ablegen:"),
    (
        "drop a file on the workspace to open it",
        "trascina un file nell'area di lavoro per aprirlo",
        "arrastra un archivo al espacio de trabajo para abrirlo",
        "déposez un fichier dans l'espace de travail pour l'ouvrir",
        "Ziehen Sie eine Datei in den Arbeitsbereich, um sie zu öffnen",
    ),
    (
        "Every tool is also a console and script command (the command syntax of the reference engine).",
        "Ogni strumento è anche un comando della console e degli script (la sintassi del motore di riferimento).",
        "Cada herramienta es también un comando de la consola y de los scripts (la sintaxis del motor de referencia).",
        "Chaque outil est aussi une commande de la console et des scripts (la syntaxe du moteur de référence).",
        "Jedes Werkzeug ist auch ein Konsolen- und Skriptbefehl (die Syntax der Referenz-Engine).",
    ),
    (
        "Example (double-click to insert)",
        "Esempio (doppio clic per inserire)",
        "Ejemplo (doble clic para insertar)",
        "Exemple (double-clic pour insérer)",
        "Beispiel (Doppelklick zum Einfügen)",
    ),
    (
        "Execute Script (Ctrl+Enter)",
        "Esegui script (Ctrl+Invio)",
        "Ejecutar script (Ctrl+Intro)",
        "Exécuter le script (Ctrl+Entrée)",
        "Skript ausführen (Strg+Eingabe)",
    ),
    ("Failed", "Fallito", "Fallido", "Échec", "Fehlgeschlagen"),
    (
        "FITS, XISF, TIFF, PNG, JPEG, SER, the major camera RAW formats and its own project files.",
        "FITS, XISF, TIFF, PNG, JPEG, SER, i principali formati RAW delle fotocamere e i file di progetto.",
        "FITS, XISF, TIFF, PNG, JPEG, SER, los principales formatos RAW de cámara y sus propios archivos de proyecto.",
        "FITS, XISF, TIFF, PNG, JPEG, SER, les principaux formats RAW d'appareil photo et ses propres fichiers de projet.",
        "FITS, XISF, TIFF, PNG, JPEG, SER, die wichtigsten Kamera-RAW-Formate und eigene Projektdateien.",
    ),
    (
        "Layers (one to eight frames)",
        "Livelli (da una a otto immagini)",
        "Capas (de una a ocho imágenes)",
        "Calques (d'une à huit images)",
        "Ebenen (ein bis acht Bilder)",
    ),
    ("Load Script File", "Carica file di script", "Cargar archivo de script", "Charger un fichier de script", "Skriptdatei laden"),
    ("Methods", "Metodi", "Métodos", "Méthodes", "Methoden"),
    ("Models...", "Modelli...", "Modelos...", "Modèles...", "Modelle..."),
    (
        "No package is published for this platform; open the release page.",
        "Non è pubblicato alcun pacchetto per questa piattaforma; apri la pagina della release.",
        "No hay ningún paquete publicado para esta plataforma; abre la página de la versión.",
        "Aucun paquet n'est publié pour cette plateforme ; ouvrez la page de la version.",
        "Für diese Plattform ist kein Paket veröffentlicht; öffnen Sie die Release-Seite.",
    ),
    ("No saved masks", "Nessuna maschera salvata", "No hay máscaras guardadas", "Aucun masque enregistré", "Keine gespeicherten Masken"),
    ("OBJECT", "OGGETTO", "OBJETO", "OBJET", "OBJEKT"),
    (
        "Open a stacked image (FITS, XISF or TIFF) from Project, Open, or drop it on the workspace.",
        "Apri un'immagine già sommata (FITS, XISF o TIFF) da Progetto, Apri, oppure trascinala nell'area di lavoro.",
        "Abre una imagen ya apilada (FITS, XISF o TIFF) desde Proyecto, Abrir, o arrástrala al área de trabajo.",
        "Ouvrez une image déjà empilée (FITS, XISF ou TIFF) depuis Projet, Ouvrir, ou déposez-la dans l'espace de travail.",
        "Öffnen Sie ein gestapeltes Bild (FITS, XISF oder TIFF) über Projekt, Öffnen, oder ziehen Sie es in den Arbeitsbereich.",
    ),
    ("Open an image", "Apri un'immagine", "Abrir una imagen", "Ouvrir une image", "Bild öffnen"),
    (
        "Open Help & Tutorial from the sidebar for every tool and every command.",
        "Apri Aiuto e tutorial dalla barra laterale per ogni strumento e ogni comando.",
        "Abre Ayuda y tutorial en la barra lateral para cada herramienta y cada comando.",
        "Ouvrez Aide et tutoriels dans la barre latérale pour chaque outil et chaque commande.",
        "Öffnen Sie Hilfe und Tutorial in der Seitenleiste für jedes Werkzeug und jeden Befehl.",
    ),
    (
        "open Settings, Models, and download the GraXpert and Cosmic Clarity bundles with the Update and Models buttons.",
        "apri Impostazioni, Aggiornamenti e modelli, e scarica i pacchetti GraXpert e Cosmic Clarity con i pulsanti Aggiorna e Modelli.",
        "abre Ajustes, Actualizaciones y modelos, y descarga los paquetes GraXpert y Cosmic Clarity con los botones Actualizar y Modelos.",
        "ouvrez Réglages, Mises à jour et modèles, et téléchargez les paquets GraXpert et Cosmic Clarity avec les boutons Mettre à jour et Modèles.",
        "Öffnen Sie Einstellungen, Aktualisierungen und Modelle, und laden Sie die GraXpert- und Cosmic-Clarity-Pakete mit den Schaltflächen Aktualisieren und Modelle herunter.",
    ),
    ("Open the folder", "Apri la cartella", "Abrir la carpeta", "Ouvrir le dossier", "Ordner öffnen"),
    ("Open the minigame", "Apri il minigioco", "Abrir el minijuego", "Ouvrir le mini-jeu", "Minispiel öffnen"),
    ("Overview", "Panoramica", "Resumen", "Aperçu", "Übersicht"),
    ("Package:", "Pacchetto:", "Paquete:", "Paquet :", "Paket:"),
    (
        "Process, Colour Calibration: SPCC with the bundled spectral database, PCC against a catalogue, and the manual background neutralisation.",
        "Processo, Calibrazione del colore: SPCC con il database spettrale incluso, PCC contro un catalogo e la neutralizzazione manuale del fondo.",
        "Proceso, Calibración del color: SPCC con la base de datos espectral incluida, PCC contra un catálogo y la neutralización manual del fondo.",
        "Traitement, Étalonnage des couleurs : SPCC avec la base spectrale fournie, PCC contre un catalogue et la neutralisation manuelle du fond.",
        "Prozess, Farbkalibrierung: SPCC mit der mitgelieferten Spektraldatenbank, PCC gegen einen Katalog und die manuelle Hintergrundneutralisierung.",
    ),
    (
        "Process, Stretch Tools: auto stretch, histogram transformation, GHS, arc-sinh, curves, and the display stretch that never touches the pixels.",
        "Processo, Strumenti di stretching: autostretch, trasformazione dell'istogramma, GHS, arc-sinh, curve e lo stretching di visualizzazione che non tocca i pixel.",
        "Proceso, Herramientas de estiramiento: autostretch, transformación del histograma, GHS, arc-sinh, curvas y el estiramiento de visualización que nunca toca los píxeles.",
        "Traitement, Outils d'étirement : autostretch, transformation d'histogramme, GHS, arc-sinh, courbes et l'étirement d'affichage qui ne touche jamais les pixels.",
        "Prozess, Streckungswerkzeuge: Autostretch, Histogrammtransformation, GHS, Arc-sinh, Kurven und die Anzeigestreckung, die die Pixel nie berührt.",
    ),
    (
        "Process, Utilities, Plate Solving: the native solver or ASTAP, and the WCS written into the header of the frame.",
        "Processo, Utilità, Plate solving: il risolutore nativo o ASTAP, e il WCS scritto nell'header dell'immagine.",
        "Proceso, Utilidades, Resolución de placa: el solucionador nativo o ASTAP, y el WCS escrito en la cabecera de la imagen.",
        "Traitement, Utilitaires, Résolution astrométrique : le solveur natif ou ASTAP, et le WCS écrit dans l'en-tête de l'image.",
        "Prozess, Werkzeuge, Plate Solving: der native Solver oder ASTAP und das in den Header geschriebene WCS.",
    ),
    (
        "Professional Astrophotography Processing Suite",
        "Suite professionale di elaborazione astrofotografica",
        "Suite profesional de procesado astrofotográfico",
        "Suite professionnelle de traitement astrophotographique",
        "Professionelle Suite zur Astrofotografie-Bearbeitung",
    ),
    ("Projects and History", "Progetti e cronologia", "Proyectos e historial", "Projets et historique", "Projekte und Verlauf"),
    ("Properties", "Proprietà", "Propiedades", "Propriétés", "Eigenschaften"),
    (
        "Refresh Scripts List",
        "Aggiorna l'elenco degli script",
        "Actualizar la lista de scripts",
        "Actualiser la liste des scripts",
        "Skriptliste aktualisieren",
    ),
    ("Registration", "Allineamento", "Registro", "Alignement", "Registrierung"),
    ("Release page", "Pagina della release", "Página de la versión", "Page de la version", "Release-Seite"),
    (
        "Remove the light pollution gradient (Process, Background Extraction).",
        "Rimuovi il gradiente di inquinamento luminoso (Processo, Estrazione del fondo).",
        "Elimina el degradado de contaminación lumínica (Proceso, Extracción de fondo).",
        "Supprimez le gradient de pollution lumineuse (Traitement, Extraction du fond).",
        "Entfernen Sie den Gradienten der Lichtverschmutzung (Prozess, Hintergrundextraktion).",
    ),
    ("Run a Script:", "Esegui uno script:", "Ejecutar un script:", "Exécuter un script :", "Skript ausführen:"),
    (
        "Run the installer",
        "Avvia il programma di installazione",
        "Ejecutar el instalador",
        "Lancer l'installateur",
        "Installationsprogramm starten",
    ),
    (
        "Run the script in the editor",
        "Esegui lo script nell'editor",
        "Ejecutar el script del editor",
        "Exécuter le script de l'éditeur",
        "Skript im Editor ausführen",
    ),
    ("Running version:", "Versione in esecuzione:", "Versión en ejecución:", "Version en cours :", "Laufende Version:"),
    ("Running...", "In esecuzione...", "Ejecutando...", "En cours...", "Läuft..."),
    ("Save Script File", "Salva file di script", "Guardar archivo de script", "Enregistrer le fichier de script", "Skriptdatei speichern"),
    (
        "Save the active image",
        "Salva l'immagine attiva",
        "Guardar la imagen activa",
        "Enregistrer l'image active",
        "Aktives Bild speichern",
    ),
    ("Scripts...", "Script...", "Scripts...", "Scripts...", "Skripte..."),
    (
        "See the API Reference tab for available commands.",
        "Vedi la scheda Riferimento API per i comandi disponibili.",
        "Consulta la pestaña Referencia de la API para los comandos disponibles.",
        "Voir l'onglet Référence de l'API pour les commandes disponibles.",
        "Siehe Registerkarte API-Referenz für die verfügbaren Befehle.",
    ),
    (
        "set the execution paths of the AI tools in Settings so the AI dialogs can launch them.",
        "imposta i percorsi degli strumenti AI nelle Impostazioni perché i dialoghi AI possano avviarli.",
        "configura las rutas de las herramientas de IA en Ajustes para que los diálogos de IA puedan iniciarlas.",
        "définissez les chemins des outils d'IA dans les Réglages pour que les boîtes de dialogue IA puissent les lancer.",
        "Legen Sie die Pfade der KI-Werkzeuge in den Einstellungen fest, damit die KI-Dialoge sie starten können.",
    ),
    (
        "Solve the field (Process, Utilities, Plate Solving) to attach the sky coordinates.",
        "Risolvi il campo (Processo, Utilità, Plate solving) per associare le coordinate celesti.",
        "Resuelve el campo (Proceso, Utilidades, Resolución de placa) para asociar las coordenadas celestes.",
        "Résolvez le champ (Traitement, Utilitaires, Résolution astrométrique) pour associer les coordonnées célestes.",
        "Lösen Sie das Feld (Prozess, Werkzeuge, Plate Solving), um die Himmelskoordinaten anzuhängen.",
    ),
    (
        "Stacking, Planet Stacking: the frame selection, the multipoint alignment, the surface and limb registration and the de-rotation of a video or a SER sequence.",
        "Stacking, Stacking planetario: la selezione delle immagini, l'allineamento multipunto, la registrazione della superficie e del lembo e la de-rotazione di un video o di una sequenza SER.",
        "Apilado, Apilado planetario: la selección de imágenes, el alineamiento multipunto, el registro de la superficie y del limbo y la derrotación de un vídeo o de una secuencia SER.",
        "Empilement, Empilement planétaire : la sélection des images, l'alignement multipoint, l'alignement de la surface et du limbe et la dérotation d'une vidéo ou d'une séquence SER.",
        "Stapeln, Planetenstapeln: die Bildauswahl, die Mehrpunkt-Ausrichtung, die Registrierung von Oberfläche und Rand sowie die Entdrehung eines Videos oder einer SER-Sequenz.",
    ),
    (
        "Stacking, Preprocessing: master bias or a synthetic offset, master dark with optional optimisation, master flat and the cosmetic correction of the reference engine.",
        "Stacking, Preprocessing: master bias o offset sintetico, master dark con ottimizzazione opzionale, master flat e la correzione cosmetica del motore di riferimento.",
        "Apilado, Preprocesado: master bias u offset sintético, master dark con optimización opcional, master flat y la corrección cosmética del motor de referencia.",
        "Empilement, Prétraitement : master bias ou offset synthétique, master dark avec optimisation facultative, master flat et la correction cosmétique du moteur de référence.",
        "Stapeln, Vorverarbeitung: Master-Bias oder synthetischer Offset, Master-Dark mit optionaler Optimierung, Master-Flat und die kosmetische Korrektur der Referenz-Engine.",
    ),
    (
        "Stacking, Registration: the star detector, the transform of the reference and the quality estimate of every frame.",
        "Stacking, Allineamento: il rilevatore di stelle, la trasformazione di riferimento e la stima di qualità di ogni immagine.",
        "Apilado, Registro: el detector de estrellas, la transformación de referencia y la estimación de calidad de cada imagen.",
        "Empilement, Alignement : le détecteur d'étoiles, la transformation de référence et l'estimation de qualité de chaque image.",
        "Stapeln, Registrierung: der Sterndetektor, die Transformation der Referenz und die Qualitätsschätzung jedes Bildes.",
    ),
    (
        "Stacking, Run Script... (the .ssf and .tss dialects)",
        "Stacking, Esegui script... (i dialetti .ssf e .tss)",
        "Apilado, Ejecutar script... (los dialectos .ssf y .tss)",
        "Empilement, Exécuter un script... (les dialectes .ssf et .tss)",
        "Stapeln, Skript ausführen... (die Dialekte .ssf und .tss)",
    ),
    (
        "Stacking, Stacking: sum, mean with the rejection algorithms, median, extremes, normalized and weighted combination, drizzle, and the quality weighting of the reference engine.",
        "Stacking, Stacking: somma, media con gli algoritmi di reiezione, mediana, estremi, combinazione normalizzata e pesata, drizzle e la pesatura per qualità del motore di riferimento.",
        "Apilado, Apilado: suma, media con los algoritmos de rechazo, mediana, extremos, combinación normalizada y ponderada, drizzle y la ponderación por calidad del motor de referencia.",
        "Empilement, Empilement : somme, moyenne avec les algorithmes de rejet, médiane, extrêmes, combinaison normalisée et pondérée, drizzle et la pondération par qualité du moteur de référence.",
        "Stapeln, Stapeln: Summe, Mittelwert mit den Ablehnungsalgorithmen, Median, Extremwerte, normalisierte und gewichtete Kombination, Drizzle und die Qualitätsgewichtung der Referenz-Engine.",
    ),
    ("Stop Script", "Ferma lo script", "Detener el script", "Arrêter le script", "Skript anhalten"),
    ("Stopped", "Fermato", "Detenido", "Arrêté", "Angehalten"),
    (
        "Stretch the image (Process, Stretch Tools, Histogram or GHS) and refine it with Curves.",
        "Stira l'immagine (Processo, Strumenti di stretching, Istogramma o GHS) e rifiniscila con le Curve.",
        "Estira la imagen (Proceso, Herramientas de estiramiento, Histograma o GHS) y perfíla con Curvas.",
        "Étirez l'image (Traitement, Outils d'étirement, Histogramme ou GHS) et affinez-la avec les Courbes.",
        "Strecken Sie das Bild (Prozess, Streckungswerkzeuge, Histogramm oder GHS) und verfeinern Sie es mit Kurven.",
    ),
    ("Templates...", "Modelli...", "Plantillas...", "Modèles...", "Vorlagen..."),
    (
        "The AI networks are not distributed with AstroT: the models command downloads the bundle you ask for, verifies its size and SHA-256 and installs it in the model store. Settings, Updates and Models shows the state of every bundle.",
        "Le reti AI non sono distribuite con AstroT: il comando models scarica il pacchetto richiesto, ne verifica dimensione e SHA-256 e lo installa nell'archivio dei modelli. Impostazioni, Aggiornamenti e modelli mostra lo stato di ogni pacchetto.",
        "Las redes de IA no se distribuyen con AstroT: el comando models descarga el paquete solicitado, verifica su tamaño y SHA-256 y lo instala en el almacén de modelos. Ajustes, Actualizaciones y modelos muestra el estado de cada paquete.",
        "Les réseaux d'IA ne sont pas distribués avec AstroT : la commande models télécharge le paquet demandé, vérifie sa taille et son SHA-256 et l'installe dans le magasin de modèles. Réglages, Mises à jour et modèles affiche l'état de chaque paquet.",
        "Die KI-Netze werden nicht mit AstroT verteilt: der Befehl models lädt das gewünschte Paket herunter, prüft Größe und SHA-256 und installiert es im Modellspeicher. Einstellungen, Aktualisierungen und Modelle zeigt den Zustand jedes Pakets.",
    ),
    (
        "The checksum of the package matches the one the release publishes.",
        "Il checksum del pacchetto corrisponde a quello pubblicato dalla release.",
        "La suma de verificación del paquete coincide con la publicada por la versión.",
        "La somme de contrôle du paquet correspond à celle publiée par la version.",
        "Die Prüfsumme des Pakets stimmt mit der im Release veröffentlichten überein.",
    ),
    (
        "The release has no notes.",
        "La release non ha note.",
        "La versión no tiene notas.",
        "La version n'a pas de notes.",
        "Das Release hat keine Notizen.",
    ),
    (
        "The session is offline.",
        "La sessione è offline.",
        "La sesión está sin conexión.",
        "La session est hors ligne.",
        "Die Sitzung ist offline.",
    ),
    ("Try again", "Riprova", "Intentar de nuevo", "Réessayer", "Erneut versuchen"),
    (
        "Type or paste a script above, then click Run.",
        "Scrivi o incolla uno script qui sopra, poi premi Esegui.",
        "Escribe o pega un script arriba y luego pulsa Ejecutar.",
        "Saisissez ou collez un script ci-dessus, puis cliquez sur Exécuter.",
        "Geben Sie oben ein Skript ein oder fügen Sie es ein und klicken Sie auf Ausführen.",
    ),
    (
        "Undo the last step of the history",
        "Annulla l'ultimo passo della cronologia",
        "Deshacer el último paso del historial",
        "Annuler la dernière étape de l'historique",
        "Den letzten Schritt des Verlaufs rückgängig machen",
    ),
    ("Update Available", "Aggiornamento disponibile", "Actualización disponible", "Mise à jour disponible", "Aktualisierung verfügbar"),
    (
        "Update check failed",
        "Controllo degli aggiornamenti non riuscito",
        "Error en la búsqueda de actualizaciones",
        "Échec de la recherche de mises à jour",
        "Aktualisierungsprüfung fehlgeschlagen",
    ),
    (
        "Update download failed",
        "Download dell'aggiornamento non riuscito",
        "Error al descargar la actualización",
        "Échec du téléchargement de la mise à jour",
        "Herunterladen der Aktualisierung fehlgeschlagen",
    ),
    ("Welcome to AstroT", "Benvenuto in AstroT", "Bienvenido a AstroT", "Bienvenue dans AstroT", "Willkommen bei AstroT"),
    (
        "Welcome to AstroT! This guide covers all features and tools available in the application.",
        "Benvenuto in AstroT! Questa guida descrive tutte le funzioni e tutti gli strumenti dell'applicazione.",
        "¡Bienvenido a AstroT! Esta guía describe todas las funciones y herramientas de la aplicación.",
        "Bienvenue dans AstroT ! Ce guide décrit toutes les fonctions et tous les outils de l'application.",
        "Willkommen bei AstroT! Diese Anleitung beschreibt alle Funktionen und Werkzeuge der Anwendung.",
    ),
    (
        "Written by Fabio Tempera (Ft2801)",
        "Scritto da Fabio Tempera (Ft2801)",
        "Escrito por Fabio Tempera (Ft2801)",
        "Écrit par Fabio Tempera (Ft2801)",
        "Geschrieben von Fabio Tempera (Ft2801)",
    ),
];

/// Number of rows, checked by the tests of `l10n` against the table itself.
#[cfg(test)]
pub(crate) const EXTRA_LEN: usize = 98;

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
// -----------------------------------------------------------------------------

// Generated from the reviewed 140-field tooltip catalog. Do not key by tooltip source
// text: every lookup is intentionally specific to the canonical command and parameter key.
#[cfg(test)]
pub(crate) const TOOLTIP_COUNT: usize = 143;

pub(crate) static TOOLTIP_ROWS: &[(&str, &str, [&str; 5])] = &[
    (
        "binxy",
        "factor",
        [
            "Integer factor of at least 1: groups pixels into square blocks of this side length. For example, 2 combines 2×2 blocks and 3 combines 3×3 blocks. The dialog offers 2 and 3; the output image has fewer pixels.",
            "Fattore intero almeno 1: raggruppa pixel in blocchi di questo lato, per esempio 2 combina blocchi 2×2 e 3 blocchi 3×3. La finestra propone 2 e 3; l’immagine risultante ha meno pixel.",
            "Factor entero de al menos 1: agrupa los píxeles en bloques cuadrados de este lado. Por ejemplo, 2 combina bloques de 2×2 y 3 bloques de 3×3. El diálogo ofrece 2 y 3; la imagen resultante tiene menos píxeles.",
            "Facteur entier d’au moins 1 : regroupe les pixels en blocs carrés de ce côté. Par exemple, 2 combine des blocs 2×2 et 3 des blocs 3×3. La fenêtre propose 2 et 3 ; l’image obtenue contient moins de pixels.",
            "Ganzzahliger Faktor von mindestens 1: fasst Pixel zu quadratischen Blöcken dieser Seitenlänge zusammen. Zum Beispiel kombiniert 2 Blöcke mit 2×2 Pixeln und 3 Blöcke mit 3×3 Pixeln. Der Dialog bietet 2 und 3 an; das Ausgabebild hat weniger Pixel.",
        ],
    ), // tip001
    (
        "binxy",
        "sum",
        [
            "Adds the pixel values in each block instead of averaging them; the sum can raise the levels of the resulting samples.",
            "Somma i valori dei pixel del blocco invece di calcolarne la media; la somma può aumentare i livelli dei campioni risultanti.",
            "Suma los valores de los píxeles de cada bloque en lugar de promediarlos; la suma puede elevar los niveles de las muestras resultantes.",
            "Additionne les valeurs des pixels de chaque bloc au lieu d’en calculer la moyenne ; la somme peut augmenter le niveau des échantillons obtenus.",
            "Addiert die Pixelwerte jedes Blocks, statt ihren Mittelwert zu bilden; die Summe kann die Pegel der resultierenden Abtastwerte erhöhen.",
        ],
    ), // tip002
    (
        "calibrate",
        "cfa",
        [
            "Indicates that the frames are an undebayered CFA mosaic; during cosmetic correction, the program compares pixels with nearby samples of the same colour.",
            "Indica che i frame sono un mosaico CFA non debayerizzato: durante la correzione cosmetica il programma confronta i pixel con campioni vicini dello stesso colore.",
            "Indica que los fotogramas son un mosaico CFA sin debayerizar; durante la corrección cosmética, el programa compara los píxeles con muestras cercanas del mismo color.",
            "Indique que les images sont une mosaïque CFA non dématricée ; lors de la correction cosmétique, le programme compare les pixels aux échantillons voisins de même couleur.",
            "Gibt an, dass die Frames ein nicht debayertes CFA-Mosaik sind; bei der kosmetischen Korrektur vergleicht das Programm Pixel mit benachbarten Abtastwerten derselben Farbe.",
        ],
    ), // tip003
    (
        "calibrate",
        "equalize_cfa",
        [
            "Equalizes the levels of the samples in the CFA flat before applying it to the frames; this option has no effect unless a flat is specified.",
            "Uniforma i livelli dei campioni nel flat CFA prima di applicarlo ai frame; senza un flat, l’opzione non ha effetto.",
            "Iguala los niveles de las muestras del flat CFA antes de aplicarlo a los fotogramas; esta opción no tiene efecto si no se especifica un flat.",
            "Égalise les niveaux des échantillons du flat CFA avant de l’appliquer aux images ; cette option n’a aucun effet si aucun flat n’est spécifié.",
            "Gleicht die Pegel der Abtastwerte im CFA-Flat aus, bevor es auf die Frames angewendet wird; ohne angegebenes Flat hat diese Option keine Wirkung.",
        ],
    ), // tip004
    (
        "calibrate",
        "fix_xtrans",
        [
            "Corrects the autofocus pixels in the loaded Bias and Dark calibration images; light frames are not modified directly.",
            "Corregge i pixel dedicati all’autofocus nelle immagini Bias e Dark caricate come calibrazione; le immagini di ripresa non vengono modificate direttamente.",
            "Corrige los píxeles dedicados al autoenfoque en las imágenes de calibración Bias y Dark cargadas; las imágenes Light no se modifican directamente.",
            "Corrige les pixels d’autofocus dans les images de calibration Bias et Dark chargées ; les images de prise de vue ne sont pas modifiées directement.",
            "Korrigiert die Autofokus-Pixel in den geladenen Bias- und Dark-Kalibrierbildern; Light-Aufnahmen werden nicht direkt verändert.",
        ],
    ), // tip005
    (
        "calibrate",
        "opt",
        [
            "Selects how the master Dark is optimized: `noise` optimizes for noise, `exp` for the exposure-time ratio, and `none` disables optimization. Both optimization modes require a Dark and are unavailable for 8-bit images.",
            "Sceglie l’ottimizzazione del master Dark: `noise` ottimizza in base al rumore, `exp` in base al rapporto tra le esposizioni e `none` la disattiva. Le due ottimizzazioni richiedono un Dark e non sono supportate su immagini a 8 bit.",
            "Elige cómo optimizar el Dark maestro: `noise` optimiza el ruido, `exp` la relación entre los tiempos de exposición y `none` desactiva la optimización. Ambos modos requieren un Dark y no están disponibles para imágenes de 8 bits.",
            "Choisit l’optimisation du Dark maître : `noise` optimise le bruit, `exp` le rapport des durées d’exposition et `none` désactive l’optimisation. Les deux modes nécessitent un Dark et ne sont pas disponibles pour les images 8 bits.",
            "Legt die Optimierung des Master-Darks fest: `noise` optimiert das Rauschen, `exp` das Verhältnis der Belichtungszeiten und `none` schaltet die Optimierung aus. Beide Optimierungsmodi benötigen ein Dark und sind für 8-Bit-Bilder nicht verfügbar.",
        ],
    ), // tip006
    (
        "calibrate",
        "prefix",
        [
            "Prefix added to the names of the calibrated frames and the resulting sequence; the initial value is `pp_`.",
            "Prefisso da aggiungere ai nomi dei frame calibrati e alla sequenza risultante; il valore iniziale è `pp_`.",
            "Prefijo que se añade a los nombres de los fotogramas calibrados y a la secuencia resultante; el valor inicial es `pp_`.",
            "Préfixe ajouté aux noms des images calibrées et à la séquence obtenue ; la valeur initiale est `pp_`.",
            "Präfix für die Namen der kalibrierten Frames und der resultierenden Sequenz; der Anfangswert ist `pp_`.",
        ],
    ), // tip007
    (
        "calibrate",
        "target",
        [
            "Choose the sequence to calibrate. Included frames are processed by default; enable All to include excluded frames as well.",
            "Scegli la sequenza da calibrare. Di norma vengono elaborati i frame inclusi; attiva Tutti per includere anche quelli esclusi.",
            "Elige la secuencia que se va a calibrar. De forma predeterminada se procesan los fotogramas incluidos; activa Todos para incluir también los excluidos.",
            "Choisissez la séquence à calibrer. Les images incluses sont traitées par défaut ; activez Tous pour inclure aussi les images exclues.",
            "Wählt die zu kalibrierende Sequenz. Standardmäßig werden eingeschlossene Frames verarbeitet; mit Alle werden auch ausgeschlossene Frames einbezogen.",
        ],
    ), // tip008
    (
        "convert_raw_fits",
        "format",
        [
            "Selects the format of the converted files: FITS, XISF or TIFF.",
            "Sceglie il formato dei file convertiti: FITS, XISF o TIFF.",
            "Elige el formato de los archivos convertidos: FITS, XISF o TIFF.",
            "Choisit le format des fichiers convertis : FITS, XISF ou TIFF.",
            "Wählt das Format der konvertierten Dateien: FITS, XISF oder TIFF.",
        ],
    ), // tip009
    (
        "convert_raw_fits",
        "bits",
        [
            "Selects the output pixel precision: 16-bit integers or 32-bit floating-point numbers.",
            "Sceglie la precisione dei pixel in uscita: interi a 16 bit oppure numeri in virgola mobile a 32 bit.",
            "Elige la precisión de los píxeles de salida: enteros de 16 bits o números en coma flotante de 32 bits.",
            "Choisit la précision des pixels en sortie : entiers 16 bits ou nombres à virgule flottante 32 bits.",
            "Wählt die Präzision der Ausgabepixel: 16-Bit-Ganzzahlen oder 32-Bit-Gleitkommazahlen.",
        ],
    ), // tip010
    (
        "convert_raw_fits",
        "debayer",
        [
            "Reconstructs RGB channels from CFA-mosaic data from colour cameras. Turn this off to keep the mosaic without debayering.",
            "Ricostruisce i canali RGB dai dati a mosaico CFA delle fotocamere a colori. Disattivalo per conservare il mosaico senza debayerizzazione.",
            "Reconstruye los canales RGB a partir de los datos del mosaico CFA de las cámaras en color. Desactívalo para conservar el mosaico sin debayerizar.",
            "Reconstruit les canaux RGB à partir des données en mosaïque CFA des caméras couleur. Désactivez cette option pour conserver la mosaïque sans dématriçage.",
            "Rekonstruiert RGB-Kanäle aus CFA-Mosaikdaten von Farbkameras. Deaktivieren, um das Mosaik ohne Debayering zu erhalten.",
        ],
    ), // tip011
    (
        "crop",
        "w",
        [
            "Width of the crop in pixels; together with X, it defines how far the area extends to the right.",
            "Larghezza del ritaglio in pixel; insieme a X definisce quanto si estende l’area verso destra.",
            "Anchura del recorte en píxeles; junto con X, determina cuánto se extiende el área hacia la derecha.",
            "Largeur du recadrage en pixels ; avec X, elle détermine jusqu’où la zone s’étend vers la droite.",
            "Breite des Ausschnitts in Pixeln; zusammen mit X legt sie fest, wie weit der Bereich nach rechts reicht.",
        ],
    ), // tip012
    (
        "crop",
        "h",
        [
            "Height of the crop in pixels; together with Y, it defines how far the area extends downward.",
            "Altezza del ritaglio in pixel; insieme a Y definisce quanto si estende l’area verso il basso.",
            "Altura del recorte en píxeles; junto con Y, determina cuánto se extiende el área hacia abajo.",
            "Hauteur du recadrage en pixels ; avec Y, elle détermine jusqu’où la zone s’étend vers le bas.",
            "Höhe des Ausschnitts in Pixeln; zusammen mit Y legt sie fest, wie weit der Bereich nach unten reicht.",
        ],
    ), // tip013
    (
        "flythrough",
        "fromx",
        [
            "Column, in pixels, of the source-image point that stays at the centre of the first frame. The dialog initializes this field to 0; it does not automatically use the image centre.",
            "Colonna, in pixel, del punto dell’immagine sorgente che resta al centro del primo frame. La finestra inizializza questo campo a 0: non viene impostato automaticamente al centro dell’immagine.",
            "Columna, en píxeles, del punto de la imagen de origen que permanece en el centro del primer fotograma. El diálogo inicializa este campo en 0; no usa automáticamente el centro de la imagen.",
            "Colonne, en pixels, du point de l’image source qui reste au centre de la première image. La fenêtre initialise ce champ à 0 ; elle ne prend pas automatiquement le centre de l’image.",
            "Spalte in Pixeln des Quellbildpunkts, der in der Mitte des ersten Frames bleibt. Der Dialog setzt dieses Feld auf 0; die Bildmitte wird nicht automatisch verwendet.",
        ],
    ), // tip014
    (
        "flythrough",
        "fromy",
        [
            "Row, in pixels, of the source-image point that stays at the centre of the first frame. The dialog initializes this field to 0; it does not automatically use the image centre.",
            "Riga, in pixel, del punto dell’immagine sorgente che resta al centro del primo frame. La finestra inizializza questo campo a 0: non viene impostato automaticamente al centro dell’immagine.",
            "Fila, en píxeles, del punto de la imagen de origen que permanece en el centro del primer fotograma. El diálogo inicializa este campo en 0; no usa automáticamente el centro de la imagen.",
            "Ligne, en pixels, du point de l’image source qui reste au centre de la première image. La fenêtre initialise ce champ à 0 ; elle ne prend pas automatiquement le centre de l’image.",
            "Zeile in Pixeln des Quellbildpunkts, der in der Mitte des ersten Frames bleibt. Der Dialog setzt dieses Feld auf 0; die Bildmitte wird nicht automatisch verwendet.",
        ],
    ), // tip015
    (
        "flythrough",
        "tox",
        [
            "Column, in pixels, of the source-image point that stays at the centre of the last frame.",
            "Colonna, in pixel, del punto dell’immagine sorgente che resta al centro dell’ultimo frame.",
            "Columna, en píxeles, del punto de la imagen de origen que permanece en el centro del último fotograma.",
            "Colonne, en pixels, du point de l’image source qui reste au centre de la dernière image.",
            "Spalte in Pixeln des Quellbildpunkts, der in der Mitte des letzten Frames bleibt.",
        ],
    ), // tip016
    (
        "flythrough",
        "toy",
        [
            "Row, in pixels, of the source-image point that stays at the centre of the last frame.",
            "Riga, in pixel, del punto dell’immagine sorgente che resta al centro dell’ultimo frame.",
            "Fila, en píxeles, del punto de la imagen de origen que permanece en el centro del último fotograma.",
            "Ligne, en pixels, du point de l’image source qui reste au centre de la dernière image.",
            "Zeile in Pixeln des Quellbildpunkts, der in der Mitte des letzten Frames bleibt.",
        ],
    ), // tip017
    (
        "flythrough",
        "tozoom",
        [
            "Sets the source-pixel-to-output-pixel ratio at the end of the path: 1 is 1:1; higher values cover a wider source field per frame.",
            "Imposta il rapporto tra pixel sorgente e pixel in uscita alla fine del percorso: 1 corrisponde alla scala 1:1; valori maggiori coprono un campo sorgente più ampio per frame.",
            "Establece la relación entre píxeles de origen y de salida al final del recorrido: 1 equivale a 1:1; los valores mayores abarcan un campo de origen más amplio por fotograma.",
            "Définit le rapport pixels source/pixels de sortie à la fin du parcours : 1 correspond à 1:1 ; des valeurs plus élevées couvrent un champ source plus large par image.",
            "Legt das Verhältnis von Quell- zu Ausgabepixeln am Ende des Pfads fest: 1 entspricht 1:1; höhere Werte erfassen pro Frame ein größeres Quellfeld.",
        ],
    ), // tip018
    (
        "flythrough",
        "frames",
        [
            "Number of intermediate and final frames generated along the path; at least two are needed to define its start and end.",
            "Numero di frame intermedi e finali generati lungo il percorso; ne servono almeno due per definire inizio e fine.",
            "Número de fotogramas intermedios y finales generados a lo largo del recorrido; se necesitan al menos dos para definir el inicio y el final.",
            "Nombre d’images intermédiaires et finales générées le long du parcours ; il en faut au moins deux pour définir le début et la fin.",
            "Anzahl der Zwischen- und End-Frames entlang des Pfads; mindestens zwei sind nötig, um Anfang und Ende festzulegen.",
        ],
    ), // tip019
    (
        "flythrough",
        "prefix",
        [
            "Starting text for the names of the created FITS frames; files are numbered and collected into a sequence with the same prefix.",
            "Testo iniziale dei nomi dei frame FITS creati; i file vengono numerati e raccolti in una sequenza con lo stesso prefisso.",
            "Texto inicial de los nombres de los fotogramas FITS creados; los archivos se numeran y se agrupan en una secuencia con el mismo prefijo.",
            "Texte initial des noms des images FITS créées ; les fichiers sont numérotés et regroupés dans une séquence portant le même préfixe.",
            "Anfangstext für die Namen der erstellten FITS-Frames; die Dateien werden nummeriert und mit demselben Präfix zu einer Sequenz zusammengefasst.",
        ],
    ), // tip020
    (
        "flythrough",
        "out",
        [
            "Folder where the numbered FITS frames and the `.seq` file that lists them are saved.",
            "Cartella in cui salvare i frame FITS numerati e il file `.seq` che li raccoglie.",
            "Carpeta donde se guardan los fotogramas FITS numerados y el archivo `.seq` que los reúne.",
            "Dossier où sont enregistrées les images FITS numérotées et le fichier `.seq` qui les réunit.",
            "Ordner, in dem die nummerierten FITS-Frames und die zugehörige `.seq`-Datei gespeichert werden.",
        ],
    ), // tip021
    (
        "pedestal",
        "mode",
        [
            "Selects the level to subtract: the channel minimum, the percentile specified in Percentile, or the first non-zero value. After subtraction, values are limited to 0-1.",
            "Sceglie il livello da sottrarre: il minimo del canale, il percentile indicato in Percentile oppure il primo valore non nullo. Dopo la sottrazione i valori sono limitati all’intervallo 0-1.",
            "Elige el nivel que se va a restar: el mínimo del canal, el percentil indicado en Percentil o el primer valor distinto de cero. Tras la resta, los valores se limitan a 0-1.",
            "Choisit le niveau à soustraire : le minimum du canal, le percentile indiqué dans Percentile ou la première valeur non nulle. Après soustraction, les valeurs sont limitées à 0-1.",
            "Wählt den abzuziehenden Pegel: das Kanalminimum, das unter Percentile angegebene Perzentil oder den ersten Wert ungleich null. Nach der Subtraktion werden die Werte auf 0-1 begrenzt.",
        ],
    ), // tip022
    (
        "rotate",
        "clamp",
        [
            "Limits overshoot from resampling to reduce ringing artefacts, especially with Bicubic and Lanczos4; exact rotations do not resample pixels.",
            "Limita gli eccessi prodotti dal ricampionamento per ridurre gli aloni ad anello, soprattutto con Bicubica e Lanczos4; le rotazioni esatte non ricampionano i pixel.",
            "Limita los excesos producidos por el remuestreo para reducir los artefactos de ringing, sobre todo con Bicúbica y Lanczos4; las rotaciones exactas no remuestrean los píxeles.",
            "Limite les dépassements dus au rééchantillonnage pour réduire les artefacts de ringing, surtout avec Bicubique et Lanczos4 ; les rotations exactes ne rééchantillonnent pas les pixels.",
            "Begrenzt Überschwinger durch Resampling, um Ringing-Artefakte zu verringern, vor allem bei bikubischer Interpolation und Lanczos4; exakte Drehungen resampeln keine Pixel.",
        ],
    ), // tip023
    (
        "rotate",
        "crop",
        [
            "For a free-angle rotation, crops the canvas to the rotated area instead of keeping the full frame; with a selection, the result is always cropped.",
            "Per un angolo libero, ritaglia la tela all’area ruotata invece di conservarne l’intero riquadro; con una selezione il risultato è sempre ritagliato.",
            "Para un ángulo de rotación libre, recorta el lienzo al área girada en lugar de conservar todo el fotograma; con una selección, el resultado siempre se recorta.",
            "Pour une rotation d’angle libre, recadre la toile à la zone tournée au lieu de conserver toute l’image ; avec une sélection, le résultat est toujours recadré.",
            "Bei einem frei gewählten Drehwinkel wird die Arbeitsfläche auf den gedrehten Bereich zugeschnitten, statt den ganzen Rahmen beizubehalten; mit einer Auswahl ist das Ergebnis immer beschnitten.",
        ],
    ), // tip024
    (
        "rotate",
        "interp",
        [
            "Selects the resampling method for free-angle rotations: Nearest, Linear, Cubic, Area or Lanczos4. Exact rotations by 90°, 180° or 270° do not interpolate pixels.",
            "Sceglie il metodo di ricampionamento per gli angoli liberi: Più vicino, Lineare, Cubica, Area o Lanczos4. Le rotazioni esatte di 90°, 180° o 270° non interpolano i pixel.",
            "Elige el método de remuestreo para los ángulos libres: Más cercano, Lineal, Cúbica, Area o Lanczos4. Las rotaciones exactas de 90°, 180° o 270° no interpolan los píxeles.",
            "Choisit la méthode de rééchantillonnage pour les angles libres : Plus proche, Linéaire, Cubique, Area ou Lanczos4. Les rotations exactes de 90°, 180° ou 270° n’interpolent pas les pixels.",
            "Wählt das Resampling-Verfahren für freie Drehwinkel: Nächster Nachbar, Linear, Kubisch, Area oder Lanczos4. Exakte Drehungen um 90°, 180° oder 270° interpolieren keine Pixel.",
        ],
    ), // tip025
    (
        "seqclean",
        "mpp",
        [
            "Removes the `.mpp` sidecar file, if present, containing the sequence’s multipoint-registration data; it does not delete frames.",
            "Rimuove, se presente, il file sidecar `.mpp` con i dati di registrazione multipunto della sequenza; non elimina i frame.",
            "Elimina, si existe, el archivo sidecar `.mpp` con los datos de registro multipunto de la secuencia; no borra los fotogramas.",
            "Supprime, s’il existe, le fichier associé `.mpp` contenant les données d’alignement multipoint de la séquence ; les images ne sont pas supprimées.",
            "Entfernt, falls vorhanden, die `.mpp`-Begleitdatei mit den Multipoint-Registrierungsdaten der Sequenz; Frames werden nicht gelöscht.",
        ],
    ), // tip026
    (
        "seqclean",
        "reg",
        [
            "Resets the frames’ registration parameters and removes any stored external-reference path from the sequence; pixel data is unchanged.",
            "Azzera i parametri di registrazione dei frame e rimuove l’eventuale percorso del riferimento esterno memorizzato nella sequenza; i pixel non cambiano.",
            "Restablece los parámetros de registro de los fotogramas y elimina de la secuencia cualquier ruta guardada a una referencia externa; los píxeles no cambian.",
            "Réinitialise les paramètres d’alignement des images et supprime de la séquence tout chemin enregistré vers une référence externe ; les pixels ne changent pas.",
            "Setzt die Registrierungsparameter der Frames zurück und entfernt einen eventuell in der Sequenz gespeicherten Pfad zu einer externen Referenz; die Pixel bleiben unverändert.",
        ],
    ), // tip027
    (
        "seqclean",
        "stat",
        [
            "Clears the statistics stored for the sequence’s levels; it does not change pixels or recalculate measurements.",
            "Cancella le statistiche memorizzate per i livelli della sequenza; non modifica i pixel e non ricalcola le misure.",
            "Borra las estadísticas de niveles guardadas para la secuencia; no modifica los píxeles ni vuelve a calcular las medidas.",
            "Efface les statistiques de niveaux enregistrées pour la séquence ; les pixels ne sont pas modifiés et les mesures ne sont pas recalculées.",
            "Löscht die für die Sequenz gespeicherten Pegelstatistiken; Pixel werden weder verändert noch neu vermessen.",
        ],
    ), // tip028
    (
        "seqfind_cosme",
        "cfa",
        [
            "Enables CFA-aware detection and correction: comparisons use nearby samples of the same colour. Leave it off for already-debayered RGB frames.",
            "Attiva il rilevamento e la correzione adatti a un mosaico CFA: i confronti usano campioni vicini dello stesso colore. Lascialo disattivato per frame RGB già debayerizzati.",
            "Activa la detección y corrección adaptadas al CFA: las comparaciones usan muestras cercanas del mismo color. Déjalo desactivado para fotogramas RGB ya debayerizados.",
            "Active la détection et la correction adaptées au CFA : les comparaisons utilisent des échantillons voisins de même couleur. Désactivez-la pour des images RGB déjà dématricées.",
            "Aktiviert CFA-gerechte Erkennung und Korrektur: Vergleiche verwenden benachbarte Abtastwerte derselben Farbe. Bei bereits debayerten RGB-Frames deaktiviert lassen.",
        ],
    ), // tip029
    (
        "seqfind_cosme",
        "cold",
        [
            "Multiplier of the mean absolute deviation used to set the threshold for cold pixels below the median; a higher value requires a larger deviation.",
            "Moltiplicatore della deviazione assoluta media per fissare la soglia dei pixel freddi sotto la mediana; un valore più alto richiede uno scostamento più marcato.",
            "Multiplicador de la desviación absoluta media que fija el umbral de los píxeles fríos por debajo de la mediana; un valor mayor exige una desviación más grande.",
            "Multiplicateur de l’écart absolu moyen utilisé pour fixer le seuil des pixels froids sous la médiane ; une valeur plus élevée exige un écart plus important.",
            "Multiplikator der mittleren absoluten Abweichung für den Schwellenwert kalter Pixel unterhalb des Medians; ein höherer Wert verlangt eine stärkere Abweichung.",
        ],
    ), // tip030
    (
        "seqfind_cosme",
        "hot",
        [
            "Multiplier of the mean absolute deviation used to assess hot pixels above the median; a higher value requires a stronger excess relative to neighbouring pixels.",
            "Moltiplicatore della deviazione assoluta media per valutare i pixel caldi sopra la mediana; un valore più alto richiede un eccesso più marcato rispetto ai vicini.",
            "Multiplicador de la desviación absoluta media para evaluar los píxeles calientes por encima de la mediana; un valor mayor exige un exceso más marcado respecto a los vecinos.",
            "Multiplicateur de l’écart absolu moyen utilisé pour détecter les pixels chauds au-dessus de la médiane ; une valeur plus élevée exige un excès plus marqué par rapport aux voisins.",
            "Multiplikator der mittleren absoluten Abweichung zur Bewertung heißer Pixel oberhalb des Medians; ein höherer Wert verlangt einen stärkeren Überschuss gegenüber den Nachbarpixeln.",
        ],
    ), // tip031
    (
        "seqfind_cosme_cfa",
        "cfa",
        [
            "Enables CFA-specific processing: each anomalous pixel is compared with nearby samples from the same colour phase. Use it on undebayered frames.",
            "Attiva il trattamento specifico per il mosaico CFA: ogni pixel anomalo viene confrontato con campioni vicini della stessa fase colore. Usalo sui frame non debayerizzati.",
            "Activa el tratamiento específico para CFA: cada píxel anómalo se compara con muestras cercanas de la misma fase de color. Úsalo con fotogramas sin debayerizar.",
            "Active le traitement spécifique au CFA : chaque pixel anormal est comparé aux échantillons voisins de la même phase couleur. À utiliser sur des images non dématricées.",
            "Aktiviert die CFA-spezifische Verarbeitung: Jedes abweichende Pixel wird mit benachbarten Abtastwerten derselben Farbphase verglichen. Für nicht debayerte Frames verwenden.",
        ],
    ), // tip032
    (
        "seqfind_cosme_cfa",
        "cold",
        [
            "Multiplier of the mean absolute deviation that determines how far a CFA sample must fall below the median to be detected as cold; a higher value sets a stricter threshold.",
            "Moltiplicatore della deviazione assoluta media che determina quanto un campione deve scendere sotto la mediana per essere rilevato come freddo nel mosaico CFA; più alto significa soglia più severa.",
            "Multiplicador de la desviación absoluta media que determina cuánto debe caer una muestra CFA por debajo de la mediana para detectarla como fría; un valor mayor establece un umbral más estricto.",
            "Multiplicateur de l’écart absolu moyen qui détermine de combien un échantillon CFA doit être inférieur à la médiane pour être détecté comme froid ; une valeur plus élevée rend le seuil plus strict.",
            "Multiplikator der mittleren absoluten Abweichung, der festlegt, wie weit ein CFA-Abtastwert unter den Median fallen muss, um als kalt erkannt zu werden; höhere Werte setzen eine strengere Schwelle.",
        ],
    ), // tip033
    (
        "seqfind_cosme_cfa",
        "hot",
        [
            "Multiplier of the mean absolute deviation used to detect hot samples in the CFA mosaic; a higher value requires a more extreme positive deviation.",
            "Moltiplicatore della deviazione assoluta media per il rilevamento dei campioni caldi nel mosaico CFA; più alto richiede scostamenti positivi più estremi.",
            "Multiplicador de la desviación absoluta media para detectar muestras calientes en el mosaico CFA; un valor mayor exige una desviación positiva más extrema.",
            "Multiplicateur de l’écart absolu moyen pour détecter les échantillons chauds dans la mosaïque CFA ; une valeur plus élevée exige un écart positif plus extrême.",
            "Multiplikator der mittleren absoluten Abweichung zur Erkennung heißer Abtastwerte im CFA-Mosaik; ein höherer Wert verlangt eine extremere positive Abweichung.",
        ],
    ), // tip034
    (
        "seqfixbanding",
        "banding.amount",
        [
            "Adjusts the strength of banding correction: 0 applies no correction, while 4 is the maximum intensity available.",
            "Regola la forza della correzione delle bande: 0 non applica correzioni, mentre 4 corrisponde alla massima intensità prevista.",
            "Ajusta la intensidad de la corrección de bandas: 0 no aplica corrección y 4 corresponde a la intensidad máxima disponible.",
            "Règle la force de la correction des bandes : 0 n’applique aucune correction et 4 correspond à l’intensité maximale disponible.",
            "Regelt die Stärke der Banding-Korrektur: 0 korrigiert nicht, 4 entspricht der maximal verfügbaren Stärke.",
        ],
    ), // tip035
    (
        "seqfixbanding",
        "banding.sigma",
        [
            "Controls rejection of high values while estimating each row’s background; range 0-5. Increasing it lowers the rejection threshold, excluding more bright values.",
            "Regola il rifiuto dei valori alti mentre si stima il fondo di ogni riga; l’intervallo è 0-5. Aumentandolo, la soglia si abbassa e vengono esclusi più valori luminosi.",
            "Controla el rechazo de valores altos al estimar el fondo de cada fila; intervalo 0-5. Al aumentarlo, baja el umbral de rechazo y se excluyen más valores brillantes.",
            "Règle le rejet des valeurs élevées lors de l’estimation du fond de chaque ligne ; plage 0-5. Une valeur plus élevée abaisse le seuil de rejet et exclut davantage de valeurs lumineuses.",
            "Steuert das Verwerfen hoher Werte bei der Hintergrundschätzung jeder Zeile; Bereich 0-5. Mit höheren Werten sinkt die Ablehnungsschwelle, sodass mehr helle Werte ausgeschlossen werden.",
        ],
    ), // tip036
    (
        "seqfixbanding",
        "banding.vertical",
        [
            "Enables correction of vertical rather than horizontal banding: the image is rotated to analyse columns and then restored to its original orientation.",
            "Attiva la correzione delle bande verticali anziché orizzontali: l’immagine viene ruotata per analizzare le colonne e poi riportata all’orientamento iniziale.",
            "Activa la corrección de bandas verticales en lugar de horizontales: la imagen se gira para analizar las columnas y luego se devuelve a su orientación original.",
            "Active la correction des bandes verticales plutôt qu’horizontales : l’image est tournée pour analyser les colonnes, puis remise dans son orientation initiale.",
            "Aktiviert die Korrektur vertikaler statt horizontaler Bänder: Das Bild wird zur Spaltenanalyse gedreht und anschließend in die ursprüngliche Ausrichtung zurückgedreht.",
        ],
    ), // tip037
    (
        "seqght",
        "inner.b",
        [
            "Parameter B of the GHS curve: adjusts the local response around the symmetry point SP. It is used by normal and inverse GHS modes, not by ArcSinh.",
            "Parametro B della curva GHS: regola la risposta locale attorno al punto di simmetria SP. È usato dalle modalità GHS normale e inversa, non da ArcSinh.",
            "Parámetro B de la curva GHS: ajusta la respuesta local alrededor del punto de simetría SP. Se usa en los modos GHS normal e inverso, no en ArcSinh.",
            "Paramètre B de la courbe GHS : règle la réponse locale autour du point de symétrie SP. Il est utilisé par les modes GHS normal et inverse, pas par ArcSinh.",
            "Parameter B der GHS-Kurve: Regelt das lokale Verhalten um den Symmetriepunkt SP. Wird bei normalem und inversivem GHS verwendet, nicht bei ArcSinh.",
        ],
    ), // tip038
    (
        "seqght",
        "inner.bp",
        [
            "Black point used only by the linear transform: samples below BP are set to zero and the others are remapped. The selectable modes here are GHS and ArcSinh, so BP does not affect the result.",
            "Punto di nero usato solo dalla trasformazione lineare: i campioni sotto BP vengono portati a zero e gli altri rimappati. Le modalità selezionabili in questa finestra sono GHS e ArcSinh, quindi BP non modifica il risultato.",
            "Punto negro usado solo por la transformación lineal: las muestras por debajo de BP pasan a cero y las demás se remapean. Los modos disponibles aquí son GHS y ArcSinh, por lo que BP no afecta al resultado.",
            "Point noir utilisé uniquement par la transformation linéaire : les échantillons sous BP sont mis à zéro et les autres sont remappés. Les modes disponibles ici sont GHS et ArcSinh ; BP n’influe donc pas sur le résultat.",
            "Schwarzpunkt, der nur bei der linearen Transformation verwendet wird: Abtastwerte unter BP werden auf null gesetzt, die übrigen neu abgebildet. Hier sind GHS- und ArcSinh-Modi auswählbar; BP beeinflusst das Ergebnis daher nicht.",
        ],
    ), // tip039
    (
        "seqght",
        "inner.clip",
        [
            "Chooses how to handle out-of-range RGB values in luminance-based modes: clip, rescale, blend RGB or apply a global rescale.",
            "Sceglie come gestire i valori RGB fuori intervallo nelle modalità basate sulla luminanza: taglio, riscalatura, fusione RGB o riscalatura globale.",
            "Elige cómo tratar los valores RGB fuera de rango en los modos basados en luminancia: recortar, reescalar, mezclar RGB o aplicar un reescalado global.",
            "Choisit le traitement des valeurs RGB hors plage dans les modes fondés sur la luminance : écrêtage, remise à l’échelle, fusion RGB ou remise à l’échelle globale.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte in luminanzbasierten Modi behandelt werden: beschneiden, skalieren, RGB mischen oder global skalieren.",
        ],
    ), // tip040
    (
        "seqght",
        "inner.colour",
        [
            "Chooses whether to apply the curve separately to RGB channels, weighted luminance, equal-weight luminance or HSL saturation; Saturation requires an RGB image with all channels.",
            "Sceglie se applicare la curva separatamente ai canali RGB, alla luminanza ponderata, alla luminanza con pesi uguali o alla saturazione HSL; Saturazione richiede un’immagine RGB e tutti i canali.",
            "Elige si se aplica la curva por separado a los canales RGB, a la luminancia ponderada, a la luminancia con pesos iguales o a la saturación HSL; Saturación requiere una imagen RGB con todos los canales.",
            "Choisit d’appliquer la courbe séparément aux canaux RGB, à la luminance pondérée, à la luminance à poids égaux ou à la saturation HSL ; Saturation nécessite une image RGB avec tous les canaux.",
            "Legt fest, ob die Kurve getrennt auf RGB-Kanäle, gewichtete Luminanz, gleich gewichtete Luminanz oder HSL-Sättigung angewendet wird; Sättigung erfordert ein RGB-Bild mit allen Kanälen.",
        ],
    ), // tip041
    (
        "seqght",
        "inner.d",
        [
            "Adjusts the strength of the selected curve; in nonlinear modes, D=0 leaves the samples unchanged.",
            "Regola l’intensità della curva selezionata; nelle modalità non lineari D=0 lascia invariati i campioni.",
            "Ajusta la intensidad de la curva elegida; en los modos no lineales, D=0 deja las muestras sin cambios.",
            "Règle l’intensité de la courbe choisie ; dans les modes non linéaires, D=0 laisse les échantillons inchangés.",
            "Regelt die Stärke der gewählten Kurve; in nichtlinearen Modi lässt D=0 die Abtastwerte unverändert.",
        ],
    ), // tip042
    (
        "seqght",
        "inner.hp",
        [
            "Sets the highlight-protection threshold: above HP the curve becomes linear; HP must be at least SP.",
            "Imposta la soglia di protezione delle alte luci: sopra HP la curva torna lineare; HP deve essere almeno pari a SP.",
            "Establece el umbral de protección de altas luces: por encima de HP, la curva vuelve a ser lineal; HP debe ser igual o mayor que SP.",
            "Définit le seuil de protection des hautes lumières : au-dessus de HP, la courbe redevient linéaire ; HP doit être supérieur ou égal à SP.",
            "Legt die Schutzschwelle für Lichter fest: Oberhalb von HP verläuft die Kurve linear; HP muss mindestens SP entsprechen.",
        ],
    ), // tip043
    (
        "seqght",
        "inner.lp",
        [
            "Sets the shadow-protection threshold: below LP the curve is linear; LP must not exceed SP.",
            "Imposta la soglia di protezione delle ombre: sotto LP la curva è lineare; LP non può superare SP.",
            "Establece el umbral de protección de sombras: por debajo de LP, la curva es lineal; LP no puede superar SP.",
            "Définit le seuil de protection des ombres : sous LP, la courbe est linéaire ; LP ne peut pas dépasser SP.",
            "Legt die Schutzschwelle für Schatten fest: Unterhalb von LP verläuft die Kurve linear; LP darf SP nicht überschreiten.",
        ],
    ), // tip044
    (
        "seqght",
        "inner.sp",
        [
            "Sets the symmetry point, the level around which the curve is centred; it must lie between LP and HP.",
            "Indica il punto di simmetria, cioè il livello attorno a cui è centrata la curva; deve cadere tra LP e HP.",
            "Indica el punto de simetría, el nivel alrededor del cual se centra la curva; debe estar entre LP y HP.",
            "Indique le point de symétrie, le niveau autour duquel la courbe est centrée ; il doit se situer entre LP et HP.",
            "Legt den Symmetriepunkt fest, um den die Kurve zentriert ist; er muss zwischen LP und HP liegen.",
        ],
    ), // tip045
    (
        "seqght",
        "inner.stretch",
        [
            "Selects the curve family applied to each frame: normal GHS, inverse GHS, ArcSinh or inverse ArcSinh.",
            "Seleziona la famiglia della curva da applicare a ogni frame: GHS normale, GHS inversa, ArcSinh o ArcSinh inversa.",
            "Selecciona la familia de curvas aplicada a cada fotograma: GHS normal, GHS inversa, ArcSinh o ArcSinh inversa.",
            "Sélectionne la famille de courbes appliquée à chaque image : GHS normal, GHS inverse, ArcSinh ou ArcSinh inverse.",
            "Wählt die auf jeden Frame angewendete Kurvenfamilie: normales GHS, inverses GHS, ArcSinh oder inverses ArcSinh.",
        ],
    ), // tip046
    (
        "seqght",
        "prefix",
        [
            "Prefix for the transformed files; the initial value is `stretch_` and it is also used to name the output sequence.",
            "Prefisso dei file trasformati; il valore iniziale è `stretch_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos transformados; el valor inicial es `stretch_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers transformés ; la valeur initiale est `stretch_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die transformierten Dateien; der Anfangswert ist `stretch_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip047
    (
        "seqght",
        "seq",
        [
            "Sequence to process; included frames are transformed and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; vengono trasformati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; se transforman los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; les images incluses sont transformées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; eingeschlossene Frames werden transformiert und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip048
    (
        "seqinvght",
        "inner.b",
        [
            "Parameter B of the inverse GHS curve: adjusts the local response around the symmetry point SP. It is not used by ArcSinh modes.",
            "Parametro B della curva GHS inversa: regola la risposta locale attorno al punto di simmetria SP. Non viene usato dalle modalità ArcSinh.",
            "Parámetro B de la curva GHS inversa: ajusta la respuesta local alrededor del punto de simetría SP. No se usa en los modos ArcSinh.",
            "Paramètre B de la courbe GHS inverse : règle la réponse locale autour du point de symétrie SP. Il n’est pas utilisé par les modes ArcSinh.",
            "Parameter B der inversen GHS-Kurve: Regelt das lokale Verhalten um den Symmetriepunkt SP. Wird in ArcSinh-Modi nicht verwendet.",
        ],
    ), // tip049
    (
        "seqinvght",
        "inner.bp",
        [
            "Black point used only by the linear transform. The selectable modes here are GHS and ArcSinh, not linear, so changing BP has no effect.",
            "Punto di nero usato solo dalla trasformazione lineare. Le modalità selezionabili in questa finestra sono GHS e ArcSinh, non lineare: modificare BP non cambia il risultato.",
            "Punto negro usado solo por la transformación lineal. Los modos disponibles aquí son GHS y ArcSinh, no el lineal, así que cambiar BP no tiene efecto.",
            "Point noir utilisé uniquement par la transformation linéaire. Les modes disponibles ici sont GHS et ArcSinh, pas le mode linéaire ; modifier BP n’a donc aucun effet.",
            "Schwarzpunkt, der nur bei der linearen Transformation verwendet wird. Hier sind GHS- und ArcSinh-Modi, aber kein linearer Modus auswählbar; BP zu ändern hat daher keine Wirkung.",
        ],
    ), // tip050
    (
        "seqinvght",
        "inner.clip",
        [
            "Chooses how to handle out-of-range RGB values in luminance-based modes: clip, rescale, blend RGB or apply a global rescale.",
            "Sceglie come gestire i valori RGB fuori intervallo nelle modalità basate sulla luminanza: taglio, riscalatura, fusione RGB o riscalatura globale.",
            "Elige cómo tratar los valores RGB fuera de rango en los modos basados en luminancia: recortar, reescalar, mezclar RGB o aplicar un reescalado global.",
            "Choisit le traitement des valeurs RGB hors plage dans les modes fondés sur la luminance : écrêtage, remise à l’échelle, fusion RGB ou remise à l’échelle globale.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte in luminanzbasierten Modi behandelt werden: beschneiden, skalieren, RGB mischen oder global skalieren.",
        ],
    ), // tip040
    (
        "seqinvght",
        "inner.colour",
        [
            "Chooses whether to apply the curve separately to RGB channels, weighted luminance, equal-weight luminance or HSL saturation; Saturation requires an RGB image with all channels.",
            "Sceglie se applicare la curva separatamente ai canali RGB, alla luminanza ponderata, alla luminanza con pesi uguali o alla saturazione HSL; Saturazione richiede un’immagine RGB e tutti i canali.",
            "Elige si se aplica la curva por separado a los canales RGB, a la luminancia ponderada, a la luminancia con pesos iguales o a la saturación HSL; Saturación requiere una imagen RGB con todos los canales.",
            "Choisit d’appliquer la courbe séparément aux canaux RGB, à la luminance pondérée, à la luminance à poids égaux ou à la saturation HSL ; Saturation nécessite une image RGB avec tous les canaux.",
            "Legt fest, ob die Kurve getrennt auf RGB-Kanäle, gewichtete Luminanz, gleich gewichtete Luminanz oder HSL-Sättigung angewendet wird; Sättigung erfordert ein RGB-Bild mit allen Kanälen.",
        ],
    ), // tip041
    (
        "seqinvght",
        "inner.d",
        [
            "Adjusts the strength of the selected transform; in nonlinear modes, D=0 leaves the samples unchanged.",
            "Regola l’intensità della trasformazione selezionata; nelle modalità non lineari D=0 lascia invariati i campioni.",
            "Ajusta la intensidad de la transformación elegida; en los modos no lineales, D=0 deja las muestras sin cambios.",
            "Règle l’intensité de la transformation choisie ; dans les modes non linéaires, D=0 laisse les échantillons inchangés.",
            "Regelt die Stärke der gewählten Transformation; in nichtlinearen Modi lässt D=0 die Abtastwerte unverändert.",
        ],
    ), // tip051
    (
        "seqinvght",
        "inner.hp",
        [
            "Sets the highlight-protection threshold: above HP the curve becomes linear; HP must be at least SP.",
            "Imposta la soglia di protezione delle alte luci: sopra HP la curva torna lineare; HP deve essere almeno pari a SP.",
            "Establece el umbral de protección de altas luces: por encima de HP, la curva vuelve a ser lineal; HP debe ser igual o mayor que SP.",
            "Définit le seuil de protection des hautes lumières : au-dessus de HP, la courbe redevient linéaire ; HP doit être supérieur ou égal à SP.",
            "Legt die Schutzschwelle für Lichter fest: Oberhalb von HP verläuft die Kurve linear; HP muss mindestens SP entsprechen.",
        ],
    ), // tip043
    (
        "seqinvght",
        "inner.lp",
        [
            "Sets the shadow-protection threshold: below LP the curve is linear; LP must not exceed SP.",
            "Imposta la soglia di protezione delle ombre: sotto LP la curva è lineare; LP non può superare SP.",
            "Establece el umbral de protección de sombras: por debajo de LP, la curva es lineal; LP no puede superar SP.",
            "Définit le seuil de protection des ombres : sous LP, la courbe est linéaire ; LP ne peut pas dépasser SP.",
            "Legt die Schutzschwelle für Schatten fest: Unterhalb von LP verläuft die Kurve linear; LP darf SP nicht überschreiten.",
        ],
    ), // tip044
    (
        "seqinvght",
        "inner.sp",
        [
            "Sets the curve’s symmetry point, the level around which shadows and highlights are treated; it must lie between LP and HP.",
            "Indica il punto di simmetria della curva, cioè il livello intorno a cui cambia il trattamento di ombre e luci; deve cadere tra LP e HP.",
            "Indica el punto de simetría de la curva, el nivel alrededor del cual se tratan sombras y luces; debe estar entre LP y HP.",
            "Indique le point de symétrie de la courbe, le niveau autour duquel ombres et hautes lumières sont traitées ; il doit se situer entre LP et HP.",
            "Legt den Symmetriepunkt der Kurve fest, um den Schatten und Lichter behandelt werden; er muss zwischen LP und HP liegen.",
        ],
    ), // tip052
    (
        "seqinvght",
        "inner.stretch",
        [
            "Selects the curve applied to each frame: normal or inverse GHS, ArcSinh or inverse ArcSinh. This command defaults to inverse GHS.",
            "Sceglie la curva applicata a ogni frame: GHS normale o inversa, ArcSinh o ArcSinh inversa. Il valore iniziale di questo comando è GHS inversa.",
            "Elige la curva aplicada a cada fotograma: GHS normal o inversa, ArcSinh o ArcSinh inversa. El valor inicial de este comando es GHS inversa.",
            "Choisit la courbe appliquée à chaque image : GHS normal ou inverse, ArcSinh ou ArcSinh inverse. La valeur initiale de cette commande est GHS inverse.",
            "Wählt die auf jeden Frame angewendete Kurve: normales oder inverses GHS, ArcSinh oder inverses ArcSinh. Der Anfangswert dieses Befehls ist inverses GHS.",
        ],
    ), // tip053
    (
        "seqinvght",
        "prefix",
        [
            "Prefix for the transformed files; the initial value is `stretch_` and it is also used to name the output sequence.",
            "Prefisso dei file trasformati; il valore iniziale è `stretch_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos transformados; el valor inicial es `stretch_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers transformés ; la valeur initiale est `stretch_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die transformierten Dateien; der Anfangswert ist `stretch_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip047
    (
        "seqinvght",
        "seq",
        [
            "Sequence to process; included frames are transformed and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; vengono trasformati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; se transforman los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; les images incluses sont transformées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; eingeschlossene Frames werden transformiert und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip048
    (
        "seqinvmodasinh",
        "inner.b",
        [
            "Parameter B is available for normal and inverse GHS curves; it has no effect in ArcSinh or inverse ArcSinh modes.",
            "Parametro B disponibile per le curve GHS normale e inversa; non influisce sulle modalità ArcSinh o ArcSinh inversa.",
            "El parámetro B está disponible para las curvas GHS normal e inversa; no afecta a los modos ArcSinh ni ArcSinh inversa.",
            "Le paramètre B est disponible pour les courbes GHS normale et inverse ; il n’a aucun effet dans les modes ArcSinh ou ArcSinh inverse.",
            "Parameter B steht für normale und inverse GHS-Kurven zur Verfügung; in ArcSinh- und inversen ArcSinh-Modi hat er keine Wirkung.",
        ],
    ), // tip054
    (
        "seqinvmodasinh",
        "inner.bp",
        [
            "Black point used only by the linear transform; the modes listed here are nonlinear, so this field does not change the image.",
            "Punto di nero usato solo dalla trasformazione lineare; le modalità elencate in questa finestra non sono lineari, quindi questo campo non cambia l’immagine.",
            "Punto negro usado solo por la transformación lineal; los modos indicados aquí son no lineales, así que este campo no cambia la imagen.",
            "Point noir utilisé uniquement par la transformation linéaire ; les modes proposés ici sont non linéaires, ce champ ne modifie donc pas l’image.",
            "Schwarzpunkt, der nur bei der linearen Transformation verwendet wird; die hier aufgeführten Modi sind nichtlinear, daher verändert dieses Feld das Bild nicht.",
        ],
    ), // tip055
    (
        "seqinvmodasinh",
        "inner.clip",
        [
            "Chooses how to handle out-of-range RGB values in luminance-based modes: clip, rescale, blend RGB or apply a global rescale.",
            "Sceglie come gestire i valori RGB fuori intervallo nelle modalità basate sulla luminanza: taglio, riscalatura, fusione RGB o riscalatura globale.",
            "Elige cómo tratar los valores RGB fuera de rango en los modos basados en luminancia: recortar, reescalar, mezclar RGB o aplicar un reescalado global.",
            "Choisit le traitement des valeurs RGB hors plage dans les modes fondés sur la luminance : écrêtage, remise à l’échelle, fusion RGB ou remise à l’échelle globale.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte in luminanzbasierten Modi behandelt werden: beschneiden, skalieren, RGB mischen oder global skalieren.",
        ],
    ), // tip040
    (
        "seqinvmodasinh",
        "inner.colour",
        [
            "Chooses whether to apply the curve separately to RGB channels, weighted luminance, equal-weight luminance or HSL saturation; Saturation requires an RGB image with all channels.",
            "Sceglie se applicare la curva separatamente ai canali RGB, alla luminanza ponderata, alla luminanza con pesi uguali o alla saturazione HSL; Saturazione richiede un’immagine RGB e tutti i canali.",
            "Elige si se aplica la curva por separado a los canales RGB, a la luminancia ponderada, a la luminancia con pesos iguales o a la saturación HSL; Saturación requiere una imagen RGB con todos los canales.",
            "Choisit d’appliquer la courbe séparément aux canaux RGB, à la luminance pondérée, à la luminance à poids égaux ou à la saturation HSL ; Saturation nécessite une image RGB avec tous les canaux.",
            "Legt fest, ob die Kurve getrennt auf RGB-Kanäle, gewichtete Luminanz, gleich gewichtete Luminanz oder HSL-Sättigung angewendet wird; Sättigung erfordert ein RGB-Bild mit allen Kanälen.",
        ],
    ), // tip041
    (
        "seqinvmodasinh",
        "inner.d",
        [
            "Adjusts the strength of the selected curve; for nonlinear modes, 0 corresponds to a neutral transform.",
            "Regola la forza della curva selezionata; per le modalità non lineari il valore 0 corrisponde a una trasformazione neutra.",
            "Ajusta la intensidad de la curva elegida; en los modos no lineales, 0 corresponde a una transformación neutra.",
            "Règle l’intensité de la courbe choisie ; pour les modes non linéaires, 0 correspond à une transformation neutre.",
            "Regelt die Stärke der gewählten Kurve; bei nichtlinearen Modi entspricht 0 einer neutralen Transformation.",
        ],
    ), // tip056
    (
        "seqinvmodasinh",
        "inner.hp",
        [
            "Sets the upper protection limit: above HP the curve is linear; the value must be at least SP.",
            "Imposta il limite superiore di protezione: sopra HP la curva è lineare; il valore deve essere almeno pari a SP.",
            "Establece el límite superior de protección: por encima de HP, la curva es lineal; el valor debe ser igual o mayor que SP.",
            "Définit la limite supérieure de protection : au-dessus de HP, la courbe est linéaire ; la valeur doit être supérieure ou égale à SP.",
            "Legt die obere Schutzgrenze fest: Oberhalb von HP verläuft die Kurve linear; der Wert muss mindestens SP entsprechen.",
        ],
    ), // tip057
    (
        "seqinvmodasinh",
        "inner.lp",
        [
            "Sets the lower protection limit: below LP the curve is linear; the value must not exceed SP.",
            "Imposta il limite inferiore di protezione: sotto LP la curva è lineare; il valore non può superare SP.",
            "Establece el límite inferior de protección: por debajo de LP, la curva es lineal; el valor no puede superar SP.",
            "Définit la limite inférieure de protection : sous LP, la courbe est linéaire ; la valeur ne peut pas dépasser SP.",
            "Legt die untere Schutzgrenze fest: Unterhalb von LP verläuft die Kurve linear; der Wert darf SP nicht überschreiten.",
        ],
    ), // tip058
    (
        "seqinvmodasinh",
        "inner.sp",
        [
            "Curve symmetry point, the central level of the transform; it must remain between LP and HP.",
            "Punto di simmetria della curva, cioè il livello centrale del trattamento; deve restare tra LP e HP.",
            "Punto de simetría de la curva, nivel central de la transformación; debe mantenerse entre LP y HP.",
            "Point de symétrie de la courbe, niveau central de la transformation ; il doit rester entre LP et HP.",
            "Symmetriepunkt der Kurve, der zentrale Pegel der Transformation; er muss zwischen LP und HP bleiben.",
        ],
    ), // tip059
    (
        "seqinvmodasinh",
        "inner.stretch",
        [
            "Selects the transform for each frame: normal or inverse GHS, ArcSinh or inverse ArcSinh. The initial value is inverse ArcSinh.",
            "Sceglie la trasformazione per ogni frame: GHS normale o inversa, ArcSinh o ArcSinh inversa. Il valore iniziale è ArcSinh inversa.",
            "Elige la transformación para cada fotograma: GHS normal o inversa, ArcSinh o ArcSinh inversa. El valor inicial es ArcSinh inversa.",
            "Choisit la transformation pour chaque image : GHS normal ou inverse, ArcSinh ou ArcSinh inverse. La valeur initiale est ArcSinh inverse.",
            "Wählt die Transformation für jeden Frame: normales oder inverses GHS, ArcSinh oder inverses ArcSinh. Der Anfangswert ist inverses ArcSinh.",
        ],
    ), // tip060
    (
        "seqinvmodasinh",
        "prefix",
        [
            "Prefix for the transformed files; the initial value is `stretch_` and it is also used to name the output sequence.",
            "Prefisso dei file trasformati; il valore iniziale è `stretch_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos transformados; el valor inicial es `stretch_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers transformés ; la valeur initiale est `stretch_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die transformierten Dateien; der Anfangswert ist `stretch_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip047
    (
        "seqinvmodasinh",
        "seq",
        [
            "Sequence to process; included frames are transformed and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; vengono trasformati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; se transforman los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; les images incluses sont transformées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; eingeschlossene Frames werden transformiert und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip048
    (
        "seqlinstretch",
        "inner.b",
        [
            "Parameter B for normal and inverse GHS curves; the linear transform does not use it, and changing the curve to ArcSinh also makes B irrelevant.",
            "Parametro B delle curve GHS normale e inversa; la trasformazione lineare non lo usa. Se la curva viene cambiata, B non agisce sulle modalità ArcSinh.",
            "Parámetro B de las curvas GHS normal e inversa; la transformación lineal no lo usa y, si se cambia la curva a ArcSinh, B deja de ser relevante.",
            "Paramètre B des courbes GHS normale et inverse ; la transformation linéaire ne l’utilise pas et, si la courbe passe à ArcSinh, B devient sans effet.",
            "Parameter B für normale und inverse GHS-Kurven; die lineare Transformation verwendet ihn nicht, und bei ArcSinh ist B ebenfalls ohne Wirkung.",
        ],
    ), // tip061
    (
        "seqlinstretch",
        "inner.bp",
        [
            "Black point of the linear curve: values below BP become zero and values above it are remapped across the remaining range. Nonlinear curves do not use BP.",
            "Punto di nero della curva lineare: i valori sotto BP diventano zero e quelli sopra vengono rimappati sull’intervallo restante. Le curve non lineari non usano BP.",
            "Punto negro de la curva lineal: los valores por debajo de BP pasan a cero y los superiores se remapean en el intervalo restante. Las curvas no lineales no usan BP.",
            "Point noir de la courbe linéaire : les valeurs sous BP passent à zéro et les valeurs au-dessus sont remappées sur la plage restante. Les courbes non linéaires n’utilisent pas BP.",
            "Schwarzpunkt der linearen Kurve: Werte unter BP werden null, darüberliegende Werte auf den verbleibenden Bereich abgebildet. Nichtlineare Kurven verwenden BP nicht.",
        ],
    ), // tip062
    (
        "seqlinstretch",
        "inner.clip",
        [
            "Chooses how to handle out-of-range RGB values in luminance-based modes; the per-channel linear curve does not use these clipping options.",
            "Sceglie come gestire i valori RGB fuori intervallo nelle modalità basate sulla luminanza; la curva lineare per canale non applica queste opzioni di clipping.",
            "Elige cómo tratar los valores RGB fuera de rango en los modos basados en luminancia; la curva lineal por canal no usa estas opciones de recorte.",
            "Choisit le traitement des valeurs RGB hors plage dans les modes fondés sur la luminance ; la courbe linéaire par canal n’utilise pas ces options d’écrêtage.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte in luminanzbasierten Modi behandelt werden; die lineare Kurve pro Kanal verwendet diese Beschneidungsoptionen nicht.",
        ],
    ), // tip063
    (
        "seqlinstretch",
        "inner.colour",
        [
            "Selects the colour treatment: independent RGB channels, weighted or equal-weight luminance, or HSL saturation. Luminance modes apply to nonlinear curves; Saturation requires RGB.",
            "Sceglie il trattamento del colore: canali RGB indipendenti, luminanza ponderata o a pesi uguali, oppure saturazione HSL. Le modalità di luminanza si applicano alle curve non lineari; Saturazione richiede RGB.",
            "Elige el tratamiento del color: canales RGB independientes, luminancia ponderada o con pesos iguales, o saturación HSL. Los modos de luminancia se aplican a las curvas no lineales; Saturación requiere RGB.",
            "Choisit le traitement des couleurs : canaux RGB indépendants, luminance pondérée ou à poids égaux, ou saturation HSL. Les modes de luminance s’appliquent aux courbes non linéaires ; Saturation nécessite le RGB.",
            "Wählt die Farbbehandlung: unabhängige RGB-Kanäle, gewichtete oder gleich gewichtete Luminanz oder HSL-Sättigung. Luminanzmodi gelten für nichtlineare Kurven; Sättigung erfordert RGB.",
        ],
    ), // tip064
    (
        "seqlinstretch",
        "inner.d",
        [
            "Intensity parameter for nonlinear curves; it has no effect when the linear transform is selected.",
            "Parametro di intensità delle curve non lineari; non ha effetto quando è selezionata la trasformazione lineare.",
            "Parámetro de intensidad de las curvas no lineales; no tiene efecto si se selecciona la transformación lineal.",
            "Paramètre d’intensité des courbes non linéaires ; il est sans effet lorsque la transformation linéaire est sélectionnée.",
            "Intensitätsparameter für nichtlineare Kurven; bei ausgewählter linearer Transformation hat er keine Wirkung.",
        ],
    ), // tip065
    (
        "seqlinstretch",
        "inner.hp",
        [
            "Upper protection limit for GHS/ArcSinh curves: above HP the transform is linear. The linear curve ignores this parameter.",
            "Limite superiore di protezione delle curve GHS/ArcSinh: sopra HP la trasformazione è lineare. La curva lineare ignora questo parametro.",
            "Límite superior de protección para las curvas GHS/ArcSinh: por encima de HP, la transformación es lineal. La curva lineal ignora este parámetro.",
            "Limite supérieure de protection des courbes GHS/ArcSinh : au-dessus de HP, la transformation est linéaire. La courbe linéaire ignore ce paramètre.",
            "Obere Schutzgrenze für GHS-/ArcSinh-Kurven: Oberhalb von HP ist die Transformation linear. Die lineare Kurve ignoriert diesen Parameter.",
        ],
    ), // tip066
    (
        "seqlinstretch",
        "inner.lp",
        [
            "Lower protection limit for GHS/ArcSinh curves: below LP the transform is linear. The linear curve ignores this parameter.",
            "Limite inferiore di protezione delle curve GHS/ArcSinh: sotto LP la trasformazione è lineare. La curva lineare ignora questo parametro.",
            "Límite inferior de protección para las curvas GHS/ArcSinh: por debajo de LP, la transformación es lineal. La curva lineal ignora este parámetro.",
            "Limite inférieure de protection des courbes GHS/ArcSinh : sous LP, la transformation est linéaire. La courbe linéaire ignore ce paramètre.",
            "Untere Schutzgrenze für GHS-/ArcSinh-Kurven: Unterhalb von LP ist die Transformation linear. Die lineare Kurve ignoriert diesen Parameter.",
        ],
    ), // tip067
    (
        "seqlinstretch",
        "inner.sp",
        [
            "Symmetry point used by GHS/ArcSinh curves; it must lie between LP and HP. The linear transform does not use it.",
            "Punto di simmetria usato dalle curve GHS/ArcSinh; deve collocarsi tra LP e HP. La trasformazione lineare non lo usa.",
            "Punto de simetría usado por las curvas GHS/ArcSinh; debe situarse entre LP y HP. La transformación lineal no lo usa.",
            "Point de symétrie utilisé par les courbes GHS/ArcSinh ; il doit se situer entre LP et HP. La transformation linéaire ne l’utilise pas.",
            "Symmetriepunkt der GHS-/ArcSinh-Kurven; er muss zwischen LP und HP liegen. Die lineare Transformation verwendet ihn nicht.",
        ],
    ), // tip068
    (
        "seqlinstretch",
        "inner.stretch",
        [
            "Selects the curve for each frame. The declared initial value is Linear with BP as the black point, but the shared menu list shows GHS and ArcSinh curves and does not list Linear.",
            "Sceglie la curva per i frame: il valore iniziale dichiarato è Lineare, con BP come punto di nero. L’elenco condiviso del menu mostra le curve GHS e ArcSinh ma non riporta Lineare.",
            "Elige la curva para cada fotograma. El valor inicial declarado es Lineal, con BP como punto negro, pero el menú compartido muestra las curvas GHS y ArcSinh y no incluye Lineal.",
            "Choisit la courbe appliquée à chaque image. La valeur initiale déclarée est Linéaire, avec BP comme point noir, mais la liste de choix partagée propose GHS et ArcSinh sans inclure Linéaire.",
            "Wählt die Kurve für jeden Frame. Als Anfangswert ist Linear mit BP als Schwarzpunkt angegeben, doch die gemeinsame Menüliste zeigt GHS- und ArcSinh-Kurven und führt Linear nicht auf.",
        ],
    ), // tip069
    (
        "seqlinstretch",
        "prefix",
        [
            "Prefix for the transformed files; the initial value is `stretch_` and it is also used to name the output sequence.",
            "Prefisso dei file trasformati; il valore iniziale è `stretch_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos transformados; el valor inicial es `stretch_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers transformés ; la valeur initiale est `stretch_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die transformierten Dateien; der Anfangswert ist `stretch_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip047
    (
        "seqlinstretch",
        "seq",
        [
            "Sequence to process; included frames are transformed and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; vengono trasformati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; se transforman los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; les images incluses sont transformées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; eingeschlossene Frames werden transformiert und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip048
    (
        "seqmerge_cfa",
        "pattern",
        [
            "Defines the Bayer layout of the reconstructed mosaic (RGGB, BGGR, GBRG or GRBG), that is, the colour assigned to each position in the 2×2 block.",
            "Definisce la disposizione Bayer del mosaico ricostruito (RGGB, BGGR, GBRG o GRBG), cioè il colore associato a ogni posizione nel blocco 2×2.",
            "Define la disposición Bayer del mosaico reconstruido (RGGB, BGGR, GBRG o GRBG), es decir, el color asignado a cada posición del bloque 2×2.",
            "Définit la disposition Bayer de la mosaïque reconstruite (RGGB, BGGR, GBRG ou GRBG), c’est-à-dire la couleur associée à chaque position du bloc 2×2.",
            "Legt das Bayer-Muster des rekonstruierten Mosaiks fest (RGGB, BGGR, GBRG oder GRBG), also die Farbe für jede Position im 2×2-Block.",
        ],
    ), // tip070
    (
        "seqmerge_cfa",
        "prefix",
        [
            "Prefix for the reconstructed CFA files; the initial value is `mCFA_` and it is also used for the output sequence.",
            "Prefisso dei file CFA ricostruiti; il valore iniziale è `mCFA_` e viene usato anche per la sequenza di uscita.",
            "Prefijo de los archivos CFA reconstruidos; el valor inicial es `mCFA_` y también se usa para la secuencia de salida.",
            "Préfixe des fichiers CFA reconstruits ; la valeur initiale est `mCFA_` et sert aussi pour la séquence de sortie.",
            "Präfix für die rekonstruierten CFA-Dateien; der Anfangswert ist `mCFA_` und wird auch für die Ausgabesequenz verwendet.",
        ],
    ), // tip071
    (
        "seqmerge_cfa",
        "seqs",
        [
            "Specifies four corresponding sequences in top-left, top-right, bottom-left and bottom-right order within the 2×2 block. They must have the same frame count, dimensions and sample depth.",
            "Indica quattro sequenze corrispondenti nell’ordine alto-sinistra, alto-destra, basso-sinistra e basso-destra del blocco 2×2. Devono avere lo stesso numero di frame, dimensioni e profondità dei campioni.",
            "Indica cuatro secuencias correspondientes en el orden superior izquierda, superior derecha, inferior izquierda e inferior derecha del bloque 2×2. Deben tener el mismo número de fotogramas, dimensiones y profundidad de muestra.",
            "Indique quatre séquences correspondantes dans l’ordre haut gauche, haut droit, bas gauche et bas droit du bloc 2×2. Elles doivent avoir le même nombre d’images, les mêmes dimensions et la même profondeur d’échantillonnage.",
            "Gibt vier zugehörige Sequenzen in der Reihenfolge oben links, oben rechts, unten links und unten rechts des 2×2-Blocks an. Sie müssen dieselbe Frameanzahl, Abmessungen und Abtasttiefe haben.",
        ],
    ), // tip072
    (
        "seqmodasinh",
        "inner.b",
        [
            "Parameter B is available for normal and inverse GHS curves; it has no effect in ArcSinh or inverse ArcSinh modes.",
            "Parametro B disponibile per le curve GHS normale e inversa; non influisce sulle modalità ArcSinh o ArcSinh inversa.",
            "El parámetro B está disponible para las curvas GHS normal e inversa; no afecta a los modos ArcSinh ni ArcSinh inversa.",
            "Le paramètre B est disponible pour les courbes GHS normale et inverse ; il n’a aucun effet dans les modes ArcSinh ou ArcSinh inverse.",
            "Parameter B steht für normale und inverse GHS-Kurven zur Verfügung; in ArcSinh- und inversen ArcSinh-Modi hat er keine Wirkung.",
        ],
    ), // tip054
    (
        "seqmodasinh",
        "inner.bp",
        [
            "Black point used only by the linear transform; the modes listed here are nonlinear, so this field does not change the image.",
            "Punto di nero usato solo dalla trasformazione lineare; le modalità elencate in questa finestra non sono lineari, quindi questo campo non cambia l’immagine.",
            "Punto negro usado solo por la transformación lineal; los modos indicados aquí son no lineales, así que este campo no cambia la imagen.",
            "Point noir utilisé uniquement par la transformation linéaire ; les modes proposés ici sont non linéaires, ce champ ne modifie donc pas l’image.",
            "Schwarzpunkt, der nur bei der linearen Transformation verwendet wird; die hier aufgeführten Modi sind nichtlinear, daher verändert dieses Feld das Bild nicht.",
        ],
    ), // tip055
    (
        "seqmodasinh",
        "inner.clip",
        [
            "Chooses how to handle out-of-range RGB values in luminance-based modes: clip, rescale, blend RGB or apply a global rescale.",
            "Sceglie come gestire i valori RGB fuori intervallo nelle modalità basate sulla luminanza: taglio, riscalatura, fusione RGB o riscalatura globale.",
            "Elige cómo tratar los valores RGB fuera de rango en los modos basados en luminancia: recortar, reescalar, mezclar RGB o aplicar un reescalado global.",
            "Choisit le traitement des valeurs RGB hors plage dans les modes fondés sur la luminance : écrêtage, remise à l’échelle, fusion RGB ou remise à l’échelle globale.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte in luminanzbasierten Modi behandelt werden: beschneiden, skalieren, RGB mischen oder global skalieren.",
        ],
    ), // tip040
    (
        "seqmodasinh",
        "inner.colour",
        [
            "Chooses whether to apply the curve separately to RGB channels, weighted luminance, equal-weight luminance or HSL saturation; Saturation requires an RGB image with all channels.",
            "Sceglie se applicare la curva separatamente ai canali RGB, alla luminanza ponderata, alla luminanza con pesi uguali o alla saturazione HSL; Saturazione richiede un’immagine RGB e tutti i canali.",
            "Elige si se aplica la curva por separado a los canales RGB, a la luminancia ponderada, a la luminancia con pesos iguales o a la saturación HSL; Saturación requiere una imagen RGB con todos los canales.",
            "Choisit d’appliquer la courbe séparément aux canaux RGB, à la luminance pondérée, à la luminance à poids égaux ou à la saturation HSL ; Saturation nécessite une image RGB avec tous les canaux.",
            "Legt fest, ob die Kurve getrennt auf RGB-Kanäle, gewichtete Luminanz, gleich gewichtete Luminanz oder HSL-Sättigung angewendet wird; Sättigung erfordert ein RGB-Bild mit allen Kanälen.",
        ],
    ), // tip041
    (
        "seqmodasinh",
        "inner.d",
        [
            "Adjusts the strength of the selected curve; for nonlinear modes, 0 corresponds to a neutral transform.",
            "Regola la forza della curva selezionata; per le modalità non lineari il valore 0 corrisponde a una trasformazione neutra.",
            "Ajusta la intensidad de la curva elegida; en los modos no lineales, 0 corresponde a una transformación neutra.",
            "Règle l’intensité de la courbe choisie ; pour les modes non linéaires, 0 correspond à une transformation neutre.",
            "Regelt die Stärke der gewählten Kurve; bei nichtlinearen Modi entspricht 0 einer neutralen Transformation.",
        ],
    ), // tip056
    (
        "seqmodasinh",
        "inner.hp",
        [
            "Sets the upper protection limit: above HP the curve is linear; the value must be at least SP.",
            "Imposta il limite superiore di protezione: sopra HP la curva è lineare; il valore deve essere almeno pari a SP.",
            "Establece el límite superior de protección: por encima de HP, la curva es lineal; el valor debe ser igual o mayor que SP.",
            "Définit la limite supérieure de protection : au-dessus de HP, la courbe est linéaire ; la valeur doit être supérieure ou égale à SP.",
            "Legt die obere Schutzgrenze fest: Oberhalb von HP verläuft die Kurve linear; der Wert muss mindestens SP entsprechen.",
        ],
    ), // tip057
    (
        "seqmodasinh",
        "inner.lp",
        [
            "Sets the lower protection limit: below LP the curve is linear; the value must not exceed SP.",
            "Imposta il limite inferiore di protezione: sotto LP la curva è lineare; il valore non può superare SP.",
            "Establece el límite inferior de protección: por debajo de LP, la curva es lineal; el valor no puede superar SP.",
            "Définit la limite inférieure de protection : sous LP, la courbe est linéaire ; la valeur ne peut pas dépasser SP.",
            "Legt die untere Schutzgrenze fest: Unterhalb von LP verläuft die Kurve linear; der Wert darf SP nicht überschreiten.",
        ],
    ), // tip058
    (
        "seqmodasinh",
        "inner.sp",
        [
            "Curve symmetry point, the central level of the transform; it must remain between LP and HP.",
            "Punto di simmetria della curva, cioè il livello centrale del trattamento; deve restare tra LP e HP.",
            "Punto de simetría de la curva, nivel central de la transformación; debe mantenerse entre LP y HP.",
            "Point de symétrie de la courbe, niveau central de la transformation ; il doit rester entre LP et HP.",
            "Symmetriepunkt der Kurve, der zentrale Pegel der Transformation; er muss zwischen LP und HP bleiben.",
        ],
    ), // tip059
    (
        "seqmodasinh",
        "inner.stretch",
        [
            "Selects the transform applied to each frame: normal or inverse GHS, ArcSinh or inverse ArcSinh. The initial value is ArcSinh.",
            "Sceglie la trasformazione applicata a ogni frame: GHS normale o inversa, ArcSinh o ArcSinh inversa. Il valore iniziale è ArcSinh.",
            "Elige la transformación aplicada a cada fotograma: GHS normal o inversa, ArcSinh o ArcSinh inversa. El valor inicial es ArcSinh.",
            "Choisit la transformation appliquée à chaque image : GHS normal ou inverse, ArcSinh ou ArcSinh inverse. La valeur initiale est ArcSinh.",
            "Wählt die auf jeden Frame angewendete Transformation: normales oder inverses GHS, ArcSinh oder inverses ArcSinh. Der Anfangswert ist ArcSinh.",
        ],
    ), // tip073
    (
        "seqmodasinh",
        "prefix",
        [
            "Prefix for the transformed files; the initial value is `stretch_` and it is also used to name the output sequence.",
            "Prefisso dei file trasformati; il valore iniziale è `stretch_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos transformados; el valor inicial es `stretch_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers transformés ; la valeur initiale est `stretch_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die transformierten Dateien; der Anfangswert ist `stretch_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip047
    (
        "seqmodasinh",
        "seq",
        [
            "Sequence to process; included frames are transformed and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; vengono trasformati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; se transforman los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; les images incluses sont transformées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; eingeschlossene Frames werden transformiert und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip048
    (
        "seqmtf",
        "inner.highlights",
        [
            "White point of the MTF curve: values at or above this level are mapped to white; it must be higher than the Shadows point.",
            "Punto di bianco della curva MTF: i valori a questo livello o oltre vengono portati al bianco; deve essere maggiore del punto Ombre.",
            "Punto blanco de la curva MTF: los valores en este nivel o por encima se llevan a blanco; debe ser mayor que el punto Sombras.",
            "Point blanc de la courbe MTF : les valeurs à ce niveau ou au-dessus sont ramenées au blanc ; il doit être supérieur au point Ombres.",
            "Weißpunkt der MTF-Kurve: Werte auf oder über diesem Pegel werden auf Weiß gesetzt; er muss über dem Schattenpunkt liegen.",
        ],
    ), // tip074
    (
        "seqmtf",
        "inner.midtones",
        [
            "Adjusts the midpoint of the MTF curve: 0.5 is neutral; lower values brighten the midtones and higher values darken them.",
            "Regola il punto medio della curva MTF: 0,5 è neutro; valori più bassi schiariscono i mezzitoni e valori più alti li scuriscono.",
            "Ajusta el punto medio de la curva MTF: 0,5 es neutro; los valores más bajos aclaran los medios tonos y los más altos los oscurecen.",
            "Règle le point médian de la courbe MTF : 0,5 est neutre ; les valeurs plus basses éclaircissent les tons moyens et les plus élevées les assombrissent.",
            "Regelt den Mittelpunkt der MTF-Kurve: 0,5 ist neutral; niedrigere Werte hellen die Mitteltöne auf, höhere dunkeln sie ab.",
        ],
    ), // tip075
    (
        "seqmtf",
        "inner.shadows",
        [
            "Black point of the MTF curve: values at or below this level are mapped to zero; it must be lower than the Highlights point.",
            "Punto di nero della curva MTF: i valori a questo livello o sotto vengono portati a zero; deve essere inferiore al punto Luci.",
            "Punto negro de la curva MTF: los valores en este nivel o por debajo se llevan a cero; debe ser menor que el punto Luces.",
            "Point noir de la courbe MTF : les valeurs à ce niveau ou en dessous sont ramenées à zéro ; il doit être inférieur au point Lumières.",
            "Schwarzpunkt der MTF-Kurve: Werte auf oder unter diesem Pegel werden auf null gesetzt; er muss unter dem Lichtpunkt liegen.",
        ],
    ), // tip076
    (
        "seqmtf",
        "prefix",
        [
            "Prefix for the processed files; the initial value is `mtf_` and it is also used to name the output sequence.",
            "Prefisso dei file elaborati; il valore iniziale è `mtf_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos procesados; el valor inicial es `mtf_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers traités ; la valeur initiale est `mtf_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die verarbeiteten Dateien; der Anfangswert ist `mtf_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip077
    (
        "seqmtf",
        "seq",
        [
            "Sequence to process; the MTF curve is applied only to included frames and the results are saved with the specified Prefix.",
            "Sequenza da elaborare; la curva MTF viene applicata ai soli frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a procesar; la curva MTF se aplica solo a los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à traiter ; la courbe MTF est appliquée uniquement aux images incluses et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu verarbeitende Sequenz; die MTF-Kurve wird nur auf eingeschlossene Frames angewendet und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip078
    (
        "seqresample",
        "clamp",
        [
            "Enables anti-ringing for Bicubic and Lanczos4 interpolation by using an Area-resampled guide to limit overshoot and halos; it has no effect on Nearest, Linear or Area.",
            "Attiva l’anti-ringing per le interpolazioni Bicubica e Lanczos4, sostituendo alcuni aloni con una guida ridimensionata con Area; non influisce su Più vicino, Lineare o Area.",
            "Activa la reducción de ringing en las interpolaciones Bicúbica y Lanczos4: usa una referencia redimensionada con Area para limitar los excesos y los halos. No afecta a Más cercano, Lineal ni Area.",
            "Active la réduction du ringing pour les interpolations Bicubique et Lanczos4 à l’aide d’une image de référence rééchantillonnée avec Area, afin de limiter les dépassements et les halos ; sans effet sur Plus proche, Linéaire ou Area.",
            "Aktiviert Anti-Ringing für bikubische und Lanczos4-Interpolation. Eine mit Area resampelte Referenz begrenzt Überschwinger und Halos; bei Nächster Nachbar, Linear und Area hat die Option keine Wirkung.",
        ],
    ), // tip079
    (
        "seqresample",
        "interp",
        [
            "Selects the resampling method for each frame: Nearest, Linear, Bicubic, Area or Lanczos4. Area is suited to downscaling; Lanczos4 preserves detail but can produce ringing. The CLI parser defaults to Area, while the field metadata specifies Nearest.",
            "Sceglie il metodo di ricampionamento per ridimensionare ogni frame: Più vicino, Lineare, Bicubica, Area o Lanczos4. Area è adatto alla riduzione; Lanczos4 conserva dettaglio ma può produrre ringing. Il parser CLI usa Area come valore predefinito, mentre i metadati del campo indicano Più vicino.",
            "Elige el método de remuestreo para cada fotograma: Más cercano, Lineal, Bicúbica, Area o Lanczos4. Area es adecuado para reducir; Lanczos4 conserva el detalle, pero puede producir ringing. En la línea de comandos, el método predeterminado es Area; los metadatos del campo indican Más cercano.",
            "Choisit la méthode de rééchantillonnage pour chaque image : Plus proche, Linéaire, Bicubique, Area ou Lanczos4. Area convient à la réduction ; Lanczos4 préserve les détails mais peut produire du ringing. Le parseur CLI utilise Area par défaut, tandis que les métadonnées du champ indiquent Plus proche.",
            "Wählt das Resampling-Verfahren für jeden Frame: Nächster Nachbar, Linear, Bikubisch, Area oder Lanczos4. Area eignet sich zum Verkleinern; Lanczos4 erhält Details, kann aber Ringing erzeugen. Der CLI-Parser verwendet standardmäßig Area, während die Feldmetadaten Nächster angeben.",
        ],
    ), // tip080
    (
        "seqresample",
        "prefix",
        [
            "Prefix for the resized files; the initial value is `scaled_` and it is also used to name the output sequence.",
            "Prefisso dei file ridimensionati; il valore iniziale è `scaled_` e identifica anche la sequenza di uscita.",
            "Prefijo de los archivos redimensionados; el valor inicial es `scaled_` y también se usa para nombrar la secuencia de salida.",
            "Préfixe des fichiers redimensionnés ; la valeur initiale est `scaled_` et sert aussi à nommer la séquence de sortie.",
            "Präfix für die skalierten Dateien; der Anfangswert ist `scaled_` und wird auch für den Namen der Ausgabesequenz verwendet.",
        ],
    ), // tip081
    (
        "seqresample",
        "seq",
        [
            "Sequence to resize; included frames are processed and the results are saved with the specified Prefix.",
            "Sequenza da ridimensionare; vengono elaborati i frame inclusi e i risultati sono salvati con il Prefisso indicato.",
            "Secuencia que se va a redimensionar; se procesan los fotogramas incluidos y los resultados se guardan con el Prefijo indicado.",
            "Séquence à redimensionner ; les images incluses sont traitées et les résultats sont enregistrés avec le préfixe indiqué.",
            "Zu skalierende Sequenz; eingeschlossene Frames werden verarbeitet und die Ergebnisse mit dem angegebenen Präfix gespeichert.",
        ],
    ), // tip082
    (
        "seqresample",
        "size.scale",
        [
            "Uniform scale applied to each frame’s width and height: 1 keeps the original dimensions, values below 1 reduce them, and values above 1 enlarge them.",
            "Fattore uniforme applicato a larghezza e altezza di ogni frame: 1 mantiene le dimensioni, meno di 1 riduce e più di 1 ingrandisce.",
            "Escala uniforme aplicada a la anchura y altura de cada fotograma: 1 conserva las dimensiones originales, los valores inferiores a 1 reducen y los superiores a 1 amplían.",
            "Facteur d’échelle uniforme appliqué à la largeur et à la hauteur de chaque image : 1 conserve les dimensions, une valeur inférieure à 1 réduit l’image et une valeur supérieure à 1 l’agrandit.",
            "Einheitlicher Skalierungsfaktor für Breite und Höhe jedes Frames: 1 erhält die Originalgröße, Werte unter 1 verkleinern und Werte über 1 vergrößern.",
        ],
    ), // tip083
    (
        "soft_proof",
        "black",
        [
            "Sets the simulated black level for soft proofing; together with White Point it defines the tonal range of the paper and must remain below the white level.",
            "Imposta il livello di nero simulato per la prova di stampa; insieme al Punto di bianco definisce la gamma tonale del supporto e deve restare inferiore al livello di bianco.",
            "Establece el nivel de negro simulado para la prueba de impresión; junto con Punto blanco define el rango tonal del papel y debe ser inferior al nivel de blanco.",
            "Définit le niveau de noir simulé pour l’épreuvage ; avec le Point blanc, il détermine la plage tonale du papier et doit rester inférieur au niveau de blanc.",
            "Legt den simulierten Schwarzpegel für den Softproof fest; zusammen mit dem Weißpunkt bestimmt er den Tonwertbereich des Papiers und muss unter dem Weißpegel liegen.",
        ],
    ), // tip084
    (
        "soft_proof",
        "white",
        [
            "Sets the simulated white level for soft proofing; it must be higher than the black level.",
            "Imposta il livello di bianco simulato per la prova di stampa; deve essere maggiore del livello di nero.",
            "Establece el nivel de blanco simulado para la prueba de impresión; debe ser superior al nivel de negro.",
            "Définit le niveau de blanc simulé pour l’épreuvage ; il doit être supérieur au niveau de noir.",
            "Legt den simulierten Weißpegel für den Softproof fest; er muss über dem Schwarzpegel liegen.",
        ],
    ), // tip085
    (
        "star_recomposition",
        "file",
        [
            "Choose the view or file containing the stars-only layer to recompose; it must have the same dimensions as the active starless image.",
            "Scegli la vista o il file che contiene il solo livello stelle da ricomporre; deve avere le stesse dimensioni dell’immagine senza stelle attiva.",
            "Elige la vista o el archivo que contiene solo la capa de estrellas que se va a recomponer; debe tener las mismas dimensiones que la imagen sin estrellas activa.",
            "Choisissez la vue ou le fichier contenant uniquement le calque d’étoiles à recomposer ; ses dimensions doivent correspondre à celles de l’image sans étoiles active.",
            "Wählt die Ansicht oder Datei mit der reinen Sterne-Ebene für die Rekombination; sie muss dieselben Abmessungen wie das aktive sternlose Bild haben.",
        ],
    ), // tip086
    (
        "star_recomposition",
        "mode",
        [
            "Selects the curve applied to the star layer: normal or inverse GHS, Linear, ArcSinh or inverse ArcSinh.",
            "Sceglie la curva applicata al livello stelle: GHS normale o inversa, Lineare, ArcSinh o ArcSinh inversa.",
            "Elige la curva aplicada a la capa de estrellas: GHS normal o inversa, Lineal, ArcSinh o ArcSinh inversa.",
            "Choisit la courbe appliquée au calque d’étoiles : GHS normal ou inverse, Linéaire, ArcSinh ou ArcSinh inverse.",
            "Wählt die Kurve für die Sterne-Ebene: normales oder inverses GHS, Linear, ArcSinh oder inverses ArcSinh.",
        ],
    ), // tip087
    (
        "star_recomposition",
        "color",
        [
            "Chooses whether to transform RGB channels independently, weighted luminance, equal-weight luminance or HSL saturation.",
            "Sceglie se trasformare separatamente i canali RGB, la luminanza ponderata, quella con pesi uguali o la saturazione HSL.",
            "Elige si se transforman por separado los canales RGB, la luminancia ponderada, la luminancia con pesos iguales o la saturación HSL.",
            "Choisit de transformer séparément les canaux RGB, la luminance pondérée, la luminance à poids égaux ou la saturation HSL.",
            "Legt fest, ob RGB-Kanäle einzeln, gewichtete Luminanz, gleich gewichtete Luminanz oder HSL-Sättigung transformiert werden.",
        ],
    ), // tip088
    (
        "star_recomposition",
        "clip",
        [
            "Chooses how to handle out-of-range RGB values during the stretch: clip, rescale per pixel, blend RGB or apply a global rescale.",
            "Sceglie come gestire i valori RGB fuori intervallo durante lo stretch: taglio, riscalatura per pixel, fusione RGB o riscalatura globale.",
            "Elige cómo tratar los valores RGB fuera de rango durante el stretch: recortar, reescalar por píxel, mezclar RGB o aplicar un reescalado global.",
            "Choisit le traitement des valeurs RGB hors plage pendant le stretch : écrêtage, remise à l’échelle par pixel, fusion RGB ou remise à l’échelle globale.",
            "Legt fest, wie außerhalb des Bereichs liegende RGB-Werte beim Stretch behandelt werden: beschneiden, pro Pixel skalieren, RGB mischen oder global skalieren.",
        ],
    ), // tip089
    (
        "star_recomposition",
        "stretch",
        [
            "Adjusts the D strength of the stretch applied to the stars; in nonlinear modes, D=0 leaves the curve unchanged.",
            "Regola la forza D dello stretch applicato alle stelle; nelle modalità non lineari D=0 lascia invariata la curva.",
            "Ajusta la intensidad D del stretch aplicado a las estrellas; en los modos no lineales, D=0 deja la curva sin cambios.",
            "Règle la force D du stretch appliqué aux étoiles ; dans les modes non linéaires, D=0 laisse la courbe inchangée.",
            "Regelt die D-Stärke des auf die Sterne angewendeten Stretchs; in nichtlinearen Modi lässt D=0 die Kurve unverändert.",
        ],
    ), // tip090
    (
        "star_recomposition",
        "b",
        [
            "Adjusts the local B parameter of the normal or inverse GHS curve around the symmetry point; it is not used by ArcSinh or Linear modes.",
            "Regola il parametro locale B della curva GHS normale o inversa attorno al punto di simmetria; non viene usato dalle modalità ArcSinh o Lineare.",
            "Ajusta el parámetro local B de la curva GHS normal o inversa alrededor del punto de simetría; no se usa en los modos ArcSinh ni Lineal.",
            "Règle le paramètre local B de la courbe GHS normale ou inverse autour du point de symétrie ; il n’est pas utilisé en mode ArcSinh ni en mode Linéaire.",
            "Regelt den lokalen B-Parameter der normalen oder inversen GHS-Kurve um den Symmetriepunkt; in ArcSinh- und Linear-Modi wird er nicht verwendet.",
        ],
    ), // tip091
    (
        "star_stretch",
        "amount",
        [
            "Adjusts the strength of the rational curve applied to star values: 0 applies no stretch; higher values compress highlights more and bring out faint stars.",
            "Regola la forza della curva razionale applicata ai valori delle stelle: 0 non li stira, valori maggiori comprimono di più le alte luci e fanno emergere le stelle deboli.",
            "Ajusta la intensidad de la curva racional aplicada a los valores de las estrellas: 0 no aplica stretch; los valores mayores comprimen más las altas luces y hacen visibles las estrellas débiles.",
            "Règle la force de la courbe rationnelle appliquée aux valeurs des étoiles : 0 n’applique aucun stretch ; les valeurs plus élevées compriment davantage les hautes lumières et font ressortir les étoiles faibles.",
            "Regelt die Stärke der rationalen Kurve für Sternwerte: 0 streckt nicht; höhere Werte komprimieren die Lichter stärker und lassen schwache Sterne hervortreten.",
        ],
    ), // tip092
    (
        "star_stretch",
        "boost",
        [
            "Adjusts saturation relative to the RGB average: 1 leaves colour unchanged, higher values increase it and lower values reduce it.",
            "Regola la saturazione rispetto alla media RGB: 1 lascia invariato il colore, valori maggiori lo aumentano e valori inferiori lo attenuano.",
            "Ajusta la saturación respecto a la media RGB: 1 mantiene el color, los valores mayores la aumentan y los menores la reducen.",
            "Règle la saturation par rapport à la moyenne RGB : 1 conserve la couleur, les valeurs supérieures l’augmentent et les valeurs inférieures la réduisent.",
            "Regelt die Sättigung relativ zum RGB-Mittelwert: 1 erhält die Farbe, höhere Werte verstärken und niedrigere Werte verringern sie.",
        ],
    ), // tip093
    (
        "star_stretch",
        "scnr",
        [
            "Applies SCNR after the stretch, limiting green to the mean of the red and blue channels to reduce a green cast.",
            "Applica SCNR dopo lo stretch, limitando il verde alla media dei canali rosso e blu per ridurre una dominante verde.",
            "Aplica SCNR después del stretch y limita el verde a la media de los canales rojo y azul para reducir una dominante verde.",
            "Applique SCNR après le stretch et limite le vert à la moyenne des canaux rouge et bleu afin de réduire une dominante verte.",
            "Wendet SCNR nach dem Stretch an und begrenzt Grün auf den Mittelwert der roten und blauen Kanäle, um einen Grünstich zu verringern.",
        ],
    ), // tip094
    (
        "stat_stretch",
        "linked",
        [
            "Uses one shared statistical curve for all RGB channels; turn it off to estimate and apply a separate curve to each channel.",
            "Usa una sola curva statistica condivisa per tutti i canali RGB; disattivala per stimare e applicare una curva distinta a ciascun canale.",
            "Usa una única curva estadística compartida para todos los canales RGB; desactívala para calcular y aplicar una curva distinta a cada canal.",
            "Utilise une seule courbe statistique commune aux canaux RGB ; désactivez cette option pour calculer et appliquer une courbe distincte à chaque canal.",
            "Verwendet eine gemeinsame statistische Kurve für alle RGB-Kanäle; deaktivieren, um für jeden Kanal eine eigene Kurve zu berechnen und anzuwenden.",
        ],
    ), // tip095
    (
        "stat_stretch",
        "no_black_clip",
        [
            "Avoids clipping at the noise-estimated black point: uses the minimum sample as black so the darkest values are not excluded by the curve.",
            "Evita il taglio al punto di nero stimato dal rumore: usa come nero il campione minimo, così i valori più scuri presenti non vengono esclusi dalla curva.",
            "Evita el recorte en el punto negro estimado a partir del ruido: usa la muestra mínima como negro para que la curva no excluya los valores más oscuros.",
            "Évite l’écrêtage au point noir estimé à partir du bruit : utilise l’échantillon minimal comme noir afin que la courbe n’écarte pas les valeurs les plus sombres.",
            "Vermeidet das Abschneiden am rauschbasiert geschätzten Schwarzpunkt: Der kleinste Abtastwert dient als Schwarz, sodass die dunkelsten Werte nicht durch die Kurve ausgeschlossen werden.",
        ],
    ), // tip096
    (
        "stat_stretch",
        "normalize",
        [
            "After the stretch, rescales all samples so the maximum reaches 1, making fuller use of the available range.",
            "Dopo lo stretch, riscalare tutti i campioni affinché il valore massimo raggiunga 1; amplia l’uso della gamma disponibile.",
            "Después del stretch, reescala todas las muestras para que el máximo llegue a 1 y se aproveche mejor el rango disponible.",
            "Après le stretch, remet tous les échantillons à l’échelle pour que le maximum atteigne 1 et utilise davantage la plage disponible.",
            "Skaliert nach dem Stretch alle Abtastwerte so, dass das Maximum 1 erreicht und der verfügbare Wertebereich besser genutzt wird.",
        ],
    ), // tip097
    (
        "stat_stretch",
        "apply_curves",
        [
            "Enables an additional S-curve after the statistical stretch to increase tonal contrast.",
            "Attiva una curva a S aggiuntiva dopo lo stretch statistico per aumentare il contrasto tonale.",
            "Activa una curva en S adicional después del stretch estadístico para aumentar el contraste tonal.",
            "Active une courbe en S supplémentaire après le stretch statistique afin d’augmenter le contraste tonal.",
            "Aktiviert nach dem statistischen Stretch eine zusätzliche S-Kurve, um den Tonwertkontrast zu erhöhen.",
        ],
    ), // tip098
    (
        "stat_stretch",
        "curves_boost",
        [
            "Adjusts the strength of the additional S-curve; 0 adds no boost. It only takes effect when the S-curve boost option is enabled.",
            "Regola l’intensità della curva a S aggiuntiva; 0 non applica un incremento. Ha effetto solo se Applica Boost Curva a S è attiva.",
            "Ajusta la intensidad de la curva en S adicional; 0 no añade realce. Solo tiene efecto si está activada la opción de realce de curva en S.",
            "Règle l’intensité de la courbe en S supplémentaire ; 0 n’ajoute aucun renforcement. Cette option n’agit que si le renforcement de la courbe en S est activé.",
            "Regelt die Stärke der zusätzlichen S-Kurve; 0 bewirkt keine Verstärkung. Wirksam nur, wenn die Option zur S-Kurven-Verstärkung aktiviert ist.",
        ],
    ), // tip099
    (
        "stat_stretch",
        "hdr_compress",
        [
            "Enables compression of bright values above the knee point to contain highlights without cutting them off abruptly.",
            "Attiva la compressione dei valori luminosi oltre il punto di ginocchio, per contenere le alte luci senza tagliarle bruscamente.",
            "Activa la compresión de los valores luminosos por encima del punto de rodilla para contener las altas luces sin recortarlas bruscamente.",
            "Active la compression des valeurs lumineuses au-dessus du point de coude afin de contenir les hautes lumières sans les écrêter brutalement.",
            "Aktiviert die Kompression heller Werte oberhalb des Knickpunkts, um Lichter einzudämmen, ohne sie abrupt abzuschneiden.",
        ],
    ), // tip100
    (
        "stat_stretch",
        "hdr_amount",
        [
            "Adjusts HDR compression strength: 0 disables it; 1 applies the maximum available strength.",
            "Regola la forza della compressione HDR: 0 la disattiva, 1 applica l’intensità massima prevista.",
            "Ajusta la intensidad de la compresión HDR: 0 la desactiva; 1 aplica la intensidad máxima disponible.",
            "Règle la force de compression HDR : 0 la désactive ; 1 applique l’intensité maximale disponible.",
            "Regelt die Stärke der HDR-Kompression: 0 deaktiviert sie, 1 wendet die maximale verfügbare Stärke an.",
        ],
    ), // tip101
    (
        "stat_stretch",
        "hdr_knee",
        [
            "Sets the level above which HDR highlight compression begins.",
            "Definisce il livello oltre il quale inizia la compressione HDR delle alte luci.",
            "Define el nivel por encima del cual empieza la compresión HDR de las altas luces.",
            "Définit le niveau à partir duquel commence la compression HDR des hautes lumières.",
            "Legt den Pegel fest, ab dem die HDR-Lichterkompression beginnt.",
        ],
    ), // tip102
    (
        "stat_stretch",
        "luma_only",
        [
            "Applies the curve to RGB-image luminance and maps the result back to the channels, helping preserve colour ratios; monochrome images follow the same processing path as before.",
            "Applica la curva alla luminanza dell’immagine RGB e riporta il risultato sui canali, mantenendo più stabili i rapporti cromatici; non cambia il percorso delle immagini monocromatiche.",
            "Aplica la curva a la luminancia de la imagen RGB y devuelve el resultado a los canales para mantener más estables las proporciones de color; no cambia el flujo de las imágenes monocromas.",
            "Applique la courbe à la luminance de l’image RGB puis reporte le résultat sur les canaux, afin de mieux préserver les rapports de couleur ; le traitement des images monochromes reste inchangé.",
            "Wendet die Kurve auf die Luminanz des RGB-Bildes an und überträgt das Ergebnis zurück auf die Kanäle, damit die Farbverhältnisse stabiler bleiben; der Ablauf für monochrome Bilder ändert sich nicht.",
        ],
    ), // tip103
    (
        "stat_stretch",
        "luma_mode",
        [
            "Selects the RGB weights used to calculate luminance: Rec.709 (sRGB), Rec.601 (SD) or Rec.2020 (HDR). The choice also affects colour HDR compression.",
            "Sceglie i pesi RGB per calcolare la luminanza: Rec.709 (sRGB), Rec.601 (SD) o Rec.2020 (HDR). Il metodo incide anche sulla compressione HDR a colori.",
            "Elige los pesos RGB para calcular la luminancia: Rec.709 (sRGB), Rec.601 (SD) o Rec.2020 (HDR). La elección también afecta a la compresión HDR en color.",
            "Choisit les pondérations RGB utilisées pour calculer la luminance : Rec.709 (sRGB), Rec.601 (SD) ou Rec.2020 (HDR). Ce choix influe aussi sur la compression HDR couleur.",
            "Wählt die RGB-Gewichtung zur Berechnung der Luminanz: Rec.709 (sRGB), Rec.601 (SD) oder Rec.2020 (HDR). Die Auswahl beeinflusst auch die HDR-Kompression von Farbbildern.",
        ],
    ), // tip104
    (
        "stat_stretch",
        "high_range",
        [
            "Enables an additional range remapping: estimates the background and uses the soft and hard ceiling percentiles to distribute values and contain highlights.",
            "Attiva un’ulteriore rimappatura della gamma: stima il fondo e usa i percentili di soft e hard ceiling per distribuire i valori e contenere le alte luci.",
            "Activa un remapeo adicional del rango: estima el fondo y usa los percentiles de los límites suave y duro para distribuir los valores y contener las altas luces.",
            "Active un remappage supplémentaire de la plage : estime le fond et utilise les percentiles des limites souple et dure pour répartir les valeurs et contenir les hautes lumières.",
            "Aktiviert eine zusätzliche Bereichsneuzuordnung: Schätzt den Hintergrund und nutzt die Perzentile für weiche und harte Obergrenzen, um Werte zu verteilen und Lichter einzudämmen.",
        ],
    ), // tip105
    (
        "stat_stretch",
        "hr_pedestal",
        [
            "Sets the base level added to samples during High-Range remapping; higher values lift the background.",
            "Imposta il livello di base aggiunto ai campioni durante la rimappatura High-Range; valori maggiori sollevano il fondo.",
            "Establece el nivel base añadido a las muestras durante el remapeo de alta gama; los valores mayores elevan el fondo.",
            "Définit le niveau de base ajouté aux échantillons lors du remappage haute plage ; des valeurs plus élevées relèvent le fond.",
            "Legt den Basispegel fest, der bei der High-Range-Neuzuordnung zu den Abtastwerten addiert wird; höhere Werte heben den Hintergrund an.",
        ],
    ), // tip106
    (
        "stat_stretch",
        "hr_soft_ceil_pct",
        [
            "Percentile that identifies the soft ceiling in the High-Range remapping; it helps compress bright values gradually.",
            "Percentile che individua il limite morbido della rimappatura High-Range; contribuisce a comprimere gradualmente i valori luminosi.",
            "Percentil que identifica el límite suave en el remapeo de alta gama; ayuda a comprimir gradualmente los valores luminosos.",
            "Percentile qui repère la limite souple du remappage haute plage ; il contribue à comprimer progressivement les valeurs lumineuses.",
            "Perzentil, das die weiche Obergrenze der High-Range-Neuzuordnung festlegt; es hilft, helle Werte schrittweise zu komprimieren.",
        ],
    ), // tip107
    (
        "stat_stretch",
        "hr_hard_ceil_pct",
        [
            "Percentile that defines the upper limit of the High-Range remapping and helps bring the brightest samples toward the maximum.",
            "Percentile che definisce il limite alto della rimappatura High-Range e contribuisce a portare i campioni più luminosi verso il massimo.",
            "Percentil que define el límite superior del remapeo de alta gama y ayuda a llevar las muestras más luminosas hacia el máximo.",
            "Percentile qui définit la limite haute du remappage haute plage et aide à rapprocher les échantillons les plus lumineux du maximum.",
            "Perzentil, das die Obergrenze der High-Range-Neuzuordnung festlegt und die hellsten Abtastwerte an das Maximum heranführt.",
        ],
    ), // tip108
    (
        "stat_stretch",
        "hr_softclip_threshold",
        [
            "Sets the level at which final soft clipping of highlights begins in the High-Range remapping.",
            "Imposta il livello da cui inizia lo soft-clip finale delle alte luci nella rimappatura High-Range.",
            "Establece el nivel a partir del cual empieza el recorte suave final de las altas luces en el remapeo de alta gama.",
            "Définit le niveau à partir duquel commence l’écrêtage progressif final des hautes lumières dans le remappage haute plage.",
            "Legt den Pegel fest, ab dem bei der High-Range-Neuzuordnung das abschließende Soft-Clipping der Lichter beginnt.",
        ],
    ), // tip109
    (
        "temperature_tint",
        "temperature",
        [
            "Shifts white balance along the blue-orange axis: positive values make the result warmer, negative values cooler; slider range is −100 to 100.",
            "Sposta il bilanciamento del bianco sull’asse blu-arancio: valori positivi rendono il risultato più caldo, valori negativi più freddo; l’intervallo del cursore è −100…100.",
            "Desplaza el balance de blancos en el eje azul-naranja: los valores positivos calientan el resultado y los negativos lo enfrían; el control va de −100 a 100.",
            "Déplace la balance des blancs sur l’axe bleu-orange : les valeurs positives réchauffent le résultat, les négatives le refroidissent ; plage du curseur : −100 à 100.",
            "Verschiebt den Weißabgleich auf der Blau-Orange-Achse: Positive Werte machen das Ergebnis wärmer, negative kühler; der Regler reicht von −100 bis 100.",
        ],
    ), // tip110
    (
        "temperature_tint",
        "tint",
        [
            "Shifts white balance along the green-magenta axis: positive values add magenta, negative values move toward green; range is −100 to 100.",
            "Sposta il bilanciamento sull’asse verde-magenta: valori positivi aggiungono magenta, valori negativi spostano verso il verde; l’intervallo è −100…100.",
            "Desplaza el balance de blancos en el eje verde-magenta: los valores positivos añaden magenta y los negativos desplazan hacia el verde; el intervalo es de −100 a 100.",
            "Déplace la balance des blancs sur l’axe vert-magenta : les valeurs positives ajoutent du magenta, les négatives déplacent vers le vert ; plage de −100 à 100.",
            "Verschiebt den Weißabgleich auf der Grün-Magenta-Achse: Positive Werte fügen Magenta hinzu, negative verschieben in Richtung Grün; Bereich −100 bis 100.",
        ],
    ), // tip111
    (
        "wavelets",
        "type",
        [
            "Selects the wavelet transform filter: Linear or B-Spline.",
            "Sceglie il filtro della trasformazione wavelet: Lineare oppure B-Spline.",
            "Elige el filtro de la transformación wavelet: Lineal o B-Spline.",
            "Choisit le filtre de la transformée en ondelettes : Linéaire ou B-Spline.",
            "Wählt den Filter der Wavelet-Transformation: Linear oder B-Spline.",
        ],
    ), // tip112
    (
        "wavelets",
        "w1",
        [
            "Sets the contribution of detail plane 1 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 1 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 1 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 1 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 1 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip113
    (
        "wavelets",
        "w2",
        [
            "Sets the contribution of detail plane 2 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 2 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 2 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 2 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 2 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip114
    (
        "wavelets",
        "w3",
        [
            "Sets the contribution of detail plane 3 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 3 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 3 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 3 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 3 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip115
    (
        "wavelets",
        "w4",
        [
            "Sets the contribution of detail plane 4 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 4 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 4 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 4 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 4 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip116
    (
        "wavelets",
        "w5",
        [
            "Sets the contribution of detail plane 5 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 5 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 5 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 5 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 5 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip117
    (
        "wavelets",
        "w6",
        [
            "Sets the contribution of detail plane 6 to the reconstruction: 1 keeps it, 0 removes it, and values above 1 amplify it.",
            "Regola il contributo del piano di dettaglio 6 nella ricostruzione: 1 lo mantiene, 0 lo esclude e valori maggiori lo amplificano.",
            "Ajusta la contribución del plano de detalle 6 en la reconstrucción: 1 lo conserva, 0 lo excluye y los valores mayores lo amplifican.",
            "Règle la contribution du plan de détail 6 à la reconstruction : 1 le conserve, 0 l’exclut et les valeurs supérieures l’amplifient.",
            "Legt den Beitrag der Detailebene 6 zur Rekonstruktion fest: 1 erhält sie, 0 lässt sie aus und Werte über 1 verstärken sie.",
        ],
    ), // tip118
    (
        "copy_astrometry",
        "from_view",
        [
            "An open image with the astrometric solution, used instead of the file above",
            "Un’immagine aperta con la soluzione astrometrica, usata al posto del file qui sopra",
            "Una imagen abierta con la solución astrométrica, usada en lugar del archivo de arriba",
            "Une image ouverte portant la solution astrométrique, utilisée à la place du fichier ci-dessus",
            "Ein geöffnetes Bild mit der astrometrischen Lösung, das anstelle der obigen Datei verwendet wird",
        ],
    ), // tip119
    (
        "isophote",
        "open_views",
        [
            "Open the fitted model and residual frames as new workspace views.",
            "Apre i fotogrammi del modello adattato e del residuo come nuove viste dell’area di lavoro.",
            "Abre los fotogramas del modelo ajustado y del residuo como nuevas vistas del área de trabajo.",
            "Ouvre les images du modèle ajusté et du résidu comme nouvelles vues de l’espace de travail.",
            "Öffnet die angepassten Modell- und Residualbilder als neue Ansichten im Arbeitsbereich.",
        ],
    ), // tip120
    (
        "fits_bundle",
        "view",
        [
            "An open image appended to the bundled frames",
            "Un’immagine aperta aggiunta ai fotogrammi del bundle",
            "Una imagen abierta añadida a los fotogramas del paquete",
            "Une image ouverte ajoutée aux images du paquet",
            "Ein geöffnetes Bild, das an die Frames des Bundles angehängt wird",
        ],
    ), // tip121
];

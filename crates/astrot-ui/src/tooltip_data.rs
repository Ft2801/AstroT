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
pub(crate) const TOOLTIP_COUNT: usize = 913;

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
            "The frames are an undebayered colour mosaic: the cosmetic correction compares each pixel with its neighbours of the same colour",
            "I fotogrammi sono un mosaico a colori non debayerizzato: la correzione cosmetica confronta ogni pixel con i vicini dello stesso colore",
            "Los fotogramas son un mosaico de color sin debayerizar: la corrección cosmética compara cada píxel con sus vecinos del mismo color",
            "Les images sont une mosaïque couleur non dématricée : la correction cosmétique compare chaque pixel à ses voisins de même couleur",
            "Die Bilder sind ein nicht debayertes Farbmosaik: die kosmetische Korrektur vergleicht jedes Pixel mit Nachbarn derselben Farbe",
        ],
    ), // tip003
    (
        "calibrate",
        "equalize_cfa",
        [
            "Equalise the levels of the colour channels of the CFA flat before using it (only with a flat)",
            "Equalizza i livelli dei canali di colore del flat CFA prima di usarlo (solo con un flat)",
            "Iguala los niveles de los canales de color del flat CFA antes de usarlo (solo con un flat)",
            "Égalise les niveaux des canaux couleur du flat CFA avant de l'utiliser (seulement avec un flat)",
            "Gleicht die Pegel der Farbkanäle des CFA-Flats vor der Verwendung an (nur mit Flat)",
        ],
    ), // tip004
    (
        "calibrate",
        "fix_xtrans",
        [
            "Correct the autofocus pixels of Fujifilm X-Trans sensors in the bias and the dark",
            "Corregge i pixel dell'autofocus dei sensori Fujifilm X-Trans nel bias e nel dark",
            "Corrige los píxeles del autoenfoque de los sensores Fujifilm X-Trans en el bias y el dark",
            "Corrige les pixels d'autofocus des capteurs Fujifilm X-Trans dans le bias et le dark",
            "Korrigiert die Autofokuspixel von Fujifilm-X-Trans-Sensoren im Bias und im Dark",
        ],
    ), // tip005
    (
        "calibrate",
        "opt",
        [
            "Scale the master dark to the lights: noise minimises the noise, exp uses the ratio of the exposure times, none leaves it as it is (needs a dark)",
            "Scala il master dark sulle luci: noise minimizza il rumore, exp usa il rapporto dei tempi di posa, none lo lascia com'è (richiede un dark)",
            "Escala el master dark a las tomas: noise minimiza el ruido, exp usa la relación de los tiempos de exposición, none lo deja como está (requiere un dark)",
            "Met le master dark à l'échelle des lights : noise minimise le bruit, exp utilise le rapport des temps de pose, none le laisse tel quel (nécessite un dark)",
            "Skaliert das Master-Dark auf die Lights: noise minimiert das Rauschen, exp nutzt das Verhältnis der Belichtungszeiten, none lässt es unverändert (benötigt ein Dark)",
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
        "pedestal",
        "mode",
        [
            "Selects the level to subtract: the channel minimum, the percentile specified in Percentile, or the first non-zero value. After subtraction, values are limited to 0-1.",
            "Sceglie il livello da sottrarre: il minimo del canale, il percentile indicato in Percentile oppure il primo valore non nullo. Dopo la sottrazione i valori sono limitati all’intervallo 0-1.",
            "Elige el nivel que se va a restar: el mínimo del canal, el percentil indicado en Percentil o el primer valor distinto de cero. Tras la resta, los valores se limitan a 0-1.",
            "Choisit le niveau à soustraire : le minimum du canal, le percentile indiqué dans Percentile ou la première valeur non nulle. Après soustraction, les valeurs sont limitées à 0-1.",
            "Wählt den abzuziehenden Pegel: das Kanalminimum, das unter Percentile angegebene Perzentil oder den ersten Wert ungleich null. Nach der Subtraktion werden die Werte auf 0-1 begrenzt.",
        ],
    ), // tip014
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
    ), // tip015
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
    ), // tip016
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
    ), // tip017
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
    ), // tip018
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
    ), // tip019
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
    ), // tip020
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
    ), // tip021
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
    ), // tip022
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
    ), // tip023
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
    ), // tip024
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
    ), // tip025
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
    ), // tip026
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
    ), // tip027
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
    ), // tip028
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
    ), // tip029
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
    ), // tip030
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
    ), // tip031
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
    ), // tip032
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
    ), // tip033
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
    ), // tip034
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
    ), // tip035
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
    ), // tip036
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
    ), // tip037
    (
        "seqght",
        "inner.stretch",
        [
            "Curve applied to each frame: Linear uses only BP as the black point; the GHS and ArcSinh curves use D, B, LP, SP and HP.",
            "Curva applicata a ogni fotogramma: Lineare usa solo BP come punto di nero; le curve GHS e ArcSinh usano D, B, LP, SP e HP.",
            "Curva aplicada a cada fotograma: Lineal usa solo BP como punto negro; las curvas GHS y ArcSinh usan D, B, LP, SP y HP.",
            "Courbe appliquée à chaque image : Linéaire n'utilise que BP comme point noir ; les courbes GHS et ArcSinh utilisent D, B, LP, SP et HP.",
            "Kurve für jedes Bild: Linear verwendet nur BP als Schwarzpunkt; die GHS- und ArcSinh-Kurven verwenden D, B, LP, SP und HP.",
        ],
    ), // tip038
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
    ), // tip039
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
    ), // tip040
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
    ), // tip041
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
    ), // tip042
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
    ), // tip043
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
    ), // tip044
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
    ), // tip045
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
    ), // tip046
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
    ), // tip047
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
    ), // tip048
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
    ), // tip049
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
    ), // tip050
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
    ), // tip051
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
    ), // tip052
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
    ), // tip053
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
    ), // tip054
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
    ), // tip055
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
    ), // tip061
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
    ), // tip062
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
    ), // tip063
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
    ), // tip064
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
    ), // tip065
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
    ), // tip066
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
    ), // tip067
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
    ), // tip068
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
    ), // tip069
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
    ), // tip070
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
    ), // tip071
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
    ), // tip072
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
    ), // tip073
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
    ), // tip074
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
    ), // tip075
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
    ), // tip076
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
    ), // tip077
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
    ), // tip078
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
    ), // tip079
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
    ), // tip080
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
    ), // tip081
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
    ), // tip082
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
    ), // tip083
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
    ), // tip084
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
    ), // tip085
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
    ), // tip086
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
    ), // tip087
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
    ), // tip088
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
    ), // tip089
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
    ), // tip090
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
    ), // tip091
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
    ), // tip092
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
    ), // tip093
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
    ), // tip094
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
    ), // tip095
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
    ), // tip096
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
    ), // tip097
    (
        "star_recomposition",
        "file",
        [
            "The image with only the stars. It must be the same size as this starless image.",
            "L'immagine con le sole stelle. Deve avere le stesse dimensioni di questa immagine senza stelle.",
            "La imagen con solo las estrellas. Debe tener el mismo tamaño que esta imagen sin estrellas.",
            "L'image ne contenant que les étoiles. Elle doit avoir la même taille que cette image sans étoiles.",
            "Das Bild nur mit den Sternen. Es muss gleich groß sein wie dieses sternlose Bild.",
        ],
    ), // tip098
    (
        "star_recomposition",
        "mode",
        [
            "The curve used to brighten the stars before putting them back.",
            "La curva usata per schiarire le stelle prima di rimetterle.",
            "La curva usada para aclarar las estrellas antes de volver a ponerlas.",
            "La courbe utilisée pour éclaircir les étoiles avant de les remettre.",
            "Die Kurve, mit der die Sterne vor dem Einsetzen aufgehellt werden.",
        ],
    ), // tip099
    (
        "star_recomposition",
        "color",
        [
            "How star colours are treated while brightening. The luminance options keep the colours as they are.",
            "Come vengono trattati i colori delle stelle durante lo schiarimento. Le opzioni di luminanza mantengono i colori come sono.",
            "Cómo se tratan los colores de las estrellas al aclarar. Las opciones de luminancia mantienen los colores.",
            "Traitement des couleurs des étoiles pendant l'éclaircissement. Les options de luminance gardent les couleurs.",
            "Wie Sternfarben beim Aufhellen behandelt werden. Die Luminanz-Optionen erhalten die Farben.",
        ],
    ), // tip100
    (
        "star_recomposition",
        "clip",
        [
            "What happens to star colours that go past white. Clip cuts them; the other options keep the colour.",
            "Cosa succede ai colori delle stelle che superano il bianco. Taglia li tronca; le altre opzioni mantengono il colore.",
            "Qué pasa con los colores de las estrellas que superan el blanco. Recortar los corta; las otras opciones conservan el color.",
            "Que faire des couleurs d'étoiles qui dépassent le blanc. Couper les tronque ; les autres options gardent la couleur.",
            "Was mit Sternfarben über Weiß passiert. Abschneiden kappt sie; die anderen Optionen erhalten die Farbe.",
        ],
    ), // tip101
    (
        "star_recomposition",
        "stretch",
        [
            "How much the stars are brightened. 0 leaves them as they are.",
            "Quanto vengono schiarite le stelle. 0 le lascia come sono.",
            "Cuánto se aclaran las estrellas. 0 las deja igual.",
            "Éclaircissement des étoiles. 0 les laisse telles quelles.",
            "Wie stark die Sterne aufgehellt werden. 0 lässt sie unverändert.",
        ],
    ), // tip102
    (
        "star_recomposition",
        "b",
        [
            "How focused the brightening is: higher values affect a narrower range of star brightness.",
            "Quanto è concentrato lo schiarimento: valori più alti toccano un intervallo più ristretto di luminosità delle stelle.",
            "Qué tan concentrado está el aclarado: valores más altos afectan a un rango más estrecho de brillo.",
            "Concentration de l'éclaircissement : plus haut touche une plage plus étroite de luminosités.",
            "Wie gezielt aufgehellt wird: höhere Werte betreffen einen engeren Helligkeitsbereich.",
        ],
    ), // tip103
    (
        "star_stretch",
        "amount",
        [
            "How much the stars are brightened. 0 does nothing; higher values bring out faint stars.",
            "Quanto vengono schiarite le stelle. 0 non fa nulla; valori più alti fanno emergere le stelle deboli.",
            "Cuánto se aclaran las estrellas. 0 no hace nada; valores más altos sacan las estrellas débiles.",
            "Force de l'éclaircissement des étoiles. 0 ne fait rien ; plus haut fait ressortir les étoiles faibles.",
            "Wie stark die Sterne aufgehellt werden. 0 bewirkt nichts; höhere Werte holen schwache Sterne hervor.",
        ],
    ), // tip104
    (
        "star_stretch",
        "boost",
        [
            "Star colour strength. 1 leaves it as is, higher makes the colours stronger, lower makes them paler.",
            "Intensità del colore delle stelle. 1 lo lascia com'è, più alto rende i colori più vivi, più basso più pallidi.",
            "Intensidad del color de las estrellas. 1 lo deja igual, más alto da colores más vivos, más bajo más pálidos.",
            "Intensité de la couleur des étoiles. 1 la laisse telle quelle, plus haut la renforce, plus bas l'atténue.",
            "Farbstärke der Sterne. 1 lässt sie unverändert, höher macht die Farben kräftiger, niedriger blasser.",
        ],
    ), // tip105
    (
        "star_stretch",
        "scnr",
        [
            "Removes a green tint from the stars after brightening.",
            "Toglie la tinta verde dalle stelle dopo lo schiarimento.",
            "Quita el tono verde de las estrellas después de aclarar.",
            "Retire la teinte verte des étoiles après l'éclaircissement.",
            "Entfernt nach dem Aufhellen einen Grünstich aus den Sternen.",
        ],
    ), // tip106
    (
        "stat_stretch",
        "linked",
        [
            "On: red, green and blue are brightened the same way, so the colours stay as they are. Off: each colour is brightened on its own, which can also fix a colour cast.",
            "Attivo: rosso, verde e blu vengono schiariti allo stesso modo e i colori restano com'erano. Spento: ogni colore viene schiarito per conto suo, il che può anche correggere una dominante.",
            "Activado: rojo, verde y azul se aclaran igual y los colores se mantienen. Desactivado: cada color se aclara por separado, lo que también puede corregir una dominante.",
            "Activé : rouge, vert et bleu sont éclaircis de la même façon et les couleurs restent identiques. Désactivé : chaque couleur est éclaircie séparément, ce qui peut aussi corriger une dominante.",
            "An: Rot, Grün und Blau werden gleich aufgehellt, die Farben bleiben erhalten. Aus: jede Farbe wird einzeln aufgehellt, was auch einen Farbstich beheben kann.",
        ],
    ), // tip107
    (
        "stat_stretch",
        "no_black_clip",
        [
            "Keeps the darkest pixels instead of turning them pure black. Use it if the background looks too black or blotchy.",
            "Conserva i pixel più scuri invece di renderli nero puro. Usalo se lo sfondo sembra troppo nero o a chiazze.",
            "Conserva los píxeles más oscuros en lugar de volverlos negro puro. Úsalo si el fondo se ve demasiado negro o con manchas.",
            "Garde les pixels les plus sombres au lieu de les rendre noir pur. À utiliser si le fond paraît trop noir ou taché.",
            "Behält die dunkelsten Pixel, statt sie rein schwarz zu machen. Nützlich, wenn der Hintergrund zu schwarz oder fleckig wirkt.",
        ],
    ), // tip108
    (
        "stat_stretch",
        "normalize",
        [
            "After brightening, makes the brightest point pure white, so the image uses the full range from black to white.",
            "Dopo lo schiarimento rende bianco puro il punto più luminoso, così l'immagine usa tutta la scala dal nero al bianco.",
            "Tras aclarar, vuelve blanco puro el punto más brillante, para que la imagen use toda la escala de negro a blanco.",
            "Après l'éclaircissement, rend blanc pur le point le plus lumineux : l'image utilise toute l'échelle du noir au blanc.",
            "Macht nach dem Aufhellen den hellsten Punkt rein weiß, damit das Bild den ganzen Bereich von Schwarz bis Weiß nutzt.",
        ],
    ), // tip109
    (
        "stat_stretch",
        "apply_curves",
        [
            "Adds extra contrast: darks a bit darker, brights a bit brighter.",
            "Aggiunge contrasto: gli scuri un po' più scuri, i chiari un po' più chiari.",
            "Añade contraste: los oscuros algo más oscuros, los claros algo más claros.",
            "Ajoute du contraste : les sombres un peu plus sombres, les clairs un peu plus clairs.",
            "Fügt Kontrast hinzu: Dunkles etwas dunkler, Helles etwas heller.",
        ],
    ), // tip110
    (
        "stat_stretch",
        "curves_boost",
        [
            "How much extra contrast to add. 0 adds none. Works only when the contrast option above is on.",
            "Quanto contrasto aggiungere. 0 non ne aggiunge. Funziona solo se l'opzione del contrasto qui sopra è attiva.",
            "Cuánto contraste añadir. 0 no añade nada. Solo funciona si la opción de contraste de arriba está activada.",
            "Quantité de contraste ajoutée. 0 n'ajoute rien. Ne fonctionne que si l'option de contraste ci-dessus est activée.",
            "Wie viel Kontrast hinzukommt. 0 fügt keinen hinzu. Wirkt nur, wenn die Kontrastoption oben aktiv ist.",
        ],
    ), // tip111
    (
        "stat_stretch",
        "hdr_compress",
        [
            "Tames very bright areas (star cores, galaxy centres) so they do not turn into flat white blobs.",
            "Attenua le zone molto luminose (nuclei di stelle e galassie) perché non diventino macchie bianche piatte.",
            "Suaviza las zonas muy brillantes (núcleos de estrellas y galaxias) para que no se vuelvan manchas blancas planas.",
            "Atténue les zones très lumineuses (cœurs d'étoiles et de galaxies) pour qu'elles ne deviennent pas des taches blanches.",
            "Dämpft sehr helle Bereiche (Sternkerne, Galaxienzentren), damit sie nicht zu flachen weißen Flecken werden.",
        ],
    ), // tip112
    (
        "stat_stretch",
        "hdr_amount",
        [
            "How strongly bright areas are tamed. 0 does nothing, 1 is the strongest.",
            "Quanto vengono attenuate le zone luminose. 0 non fa nulla, 1 è il massimo.",
            "Cuánto se suavizan las zonas brillantes. 0 no hace nada, 1 es el máximo.",
            "Force de l'atténuation des zones lumineuses. 0 ne fait rien, 1 est le maximum.",
            "Wie stark helle Bereiche gedämpft werden. 0 bewirkt nichts, 1 ist das Maximum.",
        ],
    ), // tip113
    (
        "stat_stretch",
        "hdr_knee",
        [
            "From which brightness the taming starts. Lower values also affect less bright areas.",
            "Da quale luminosità inizia l'attenuazione. Valori più bassi toccano anche le zone meno luminose.",
            "A partir de qué brillo empieza la suavización. Valores más bajos afectan también a zonas menos brillantes.",
            "Luminosité à partir de laquelle l'atténuation commence. Plus bas, elle touche aussi les zones moins lumineuses.",
            "Ab welcher Helligkeit die Dämpfung beginnt. Niedrigere Werte betreffen auch weniger helle Bereiche.",
        ],
    ), // tip114
    (
        "stat_stretch",
        "luma_only",
        [
            "Brightens only the light, not the colours, so star and nebula colours do not wash out.",
            "Schiarisce solo la luminosità e non i colori, così i colori di stelle e nebulose non si sbiadiscono.",
            "Aclara solo la luminosidad y no los colores, para que los colores de estrellas y nebulosas no se apaguen.",
            "N'éclaircit que la luminosité, pas les couleurs : celles des étoiles et nébuleuses ne se délavent pas.",
            "Hellt nur die Helligkeit auf, nicht die Farben, damit Stern- und Nebelfarben nicht verblassen.",
        ],
    ), // tip115
    (
        "stat_stretch",
        "luma_mode",
        [
            "How brightness is computed from the colours. The default suits most images; change it only if you know you need to.",
            "Come si calcola la luminosità dai colori. Il valore predefinito va bene per quasi tutte le immagini; cambialo solo se serve davvero.",
            "Cómo se calcula el brillo a partir de los colores. El valor predeterminado sirve para casi todas las imágenes; cámbialo solo si lo necesitas.",
            "Façon de calculer la luminosité à partir des couleurs. La valeur par défaut convient presque toujours ; ne la changez que si nécessaire.",
            "Wie die Helligkeit aus den Farben berechnet wird. Der Standard passt für fast alle Bilder; nur ändern, wenn nötig.",
        ],
    ), // tip116
    (
        "stat_stretch",
        "high_range",
        [
            "An extra step that keeps very bright parts from burning out while the background stays dark. Try it on bright targets like the Orion Nebula.",
            "Un passaggio in più che evita di bruciare le parti molto luminose mentre lo sfondo resta scuro. Provalo su soggetti luminosi come la Nebulosa di Orione.",
            "Un paso extra que evita quemar las partes muy brillantes mientras el fondo sigue oscuro. Pruébalo en objetos brillantes como la Nebulosa de Orión.",
            "Une étape en plus qui évite de brûler les parties très lumineuses tout en gardant le fond sombre. À essayer sur des cibles brillantes comme la nébuleuse d'Orion.",
            "Ein zusätzlicher Schritt, der sehr helle Teile vor dem Ausbrennen schützt, während der Hintergrund dunkel bleibt. Gut für helle Objekte wie den Orionnebel.",
        ],
    ), // tip117
    (
        "stat_stretch",
        "hr_pedestal",
        [
            "Lifts the background a little. Higher values make the sky lighter grey.",
            "Solleva un po' lo sfondo. Valori più alti rendono il cielo grigio più chiaro.",
            "Levanta un poco el fondo. Valores más altos dejan el cielo gris más claro.",
            "Relève un peu le fond. Plus haut, le ciel devient gris plus clair.",
            "Hebt den Hintergrund etwas an. Höhere Werte machen den Himmel heller grau.",
        ],
    ), // tip118
    (
        "stat_stretch",
        "hr_soft_ceil_pct",
        [
            "Where bright areas start to be gently compressed. Lower values compress more of the image.",
            "Dove le zone luminose iniziano a essere compresse dolcemente. Valori più bassi comprimono una parte più ampia dell'immagine.",
            "Dónde empiezan a comprimirse suavemente las zonas brillantes. Valores más bajos comprimen más parte de la imagen.",
            "Où les zones lumineuses commencent à être compressées en douceur. Plus bas, une plus grande partie de l'image est compressée.",
            "Wo helle Bereiche sanft komprimiert werden. Niedrigere Werte komprimieren einen größeren Teil des Bildes.",
        ],
    ), // tip119
    (
        "stat_stretch",
        "hr_hard_ceil_pct",
        [
            "Which part of the brightest pixels becomes full white. Lower values make more of the image white.",
            "Quale parte dei pixel più luminosi diventa bianco pieno. Valori più bassi rendono bianca una parte maggiore dell'immagine.",
            "Qué parte de los píxeles más brillantes pasa a blanco total. Valores más bajos vuelven blanca más parte de la imagen.",
            "Part des pixels les plus lumineux qui devient blanc pur. Plus bas, une plus grande partie de l'image devient blanche.",
            "Welcher Teil der hellsten Pixel ganz weiß wird. Niedrigere Werte machen mehr vom Bild weiß.",
        ],
    ), // tip120
    (
        "stat_stretch",
        "hr_softclip_threshold",
        [
            "From which brightness the last gentle rounding of the brights starts, so they do not end in a hard edge.",
            "Da quale luminosità inizia l'ultimo arrotondamento dolce dei chiari, così non finiscono con un taglio netto.",
            "A partir de qué brillo empieza el último redondeo suave de los claros, para que no terminen en un corte brusco.",
            "Luminosité à partir de laquelle les clairs sont arrondis en douceur, pour éviter une coupure nette.",
            "Ab welcher Helligkeit die hellen Werte sanft abgerundet werden, damit sie nicht hart abbrechen.",
        ],
    ), // tip121
    (
        "temperature_tint",
        "temperature",
        [
            "Warmer (more orange) to the right, cooler (more blue) to the left.",
            "Più caldo (più arancione) a destra, più freddo (più blu) a sinistra.",
            "Más cálido (más naranja) a la derecha, más frío (más azul) a la izquierda.",
            "Plus chaud (plus orange) à droite, plus froid (plus bleu) à gauche.",
            "Rechts wärmer (mehr Orange), links kühler (mehr Blau).",
        ],
    ), // tip122
    (
        "temperature_tint",
        "tint",
        [
            "More magenta to the right, more green to the left.",
            "Più magenta a destra, più verde a sinistra.",
            "Más magenta a la derecha, más verde a la izquierda.",
            "Plus de magenta à droite, plus de vert à gauche.",
            "Rechts mehr Magenta, links mehr Grün.",
        ],
    ), // tip123
    (
        "wavelets",
        "type",
        [
            "How the image is split into detail sizes. B-Spline is smoother and the usual choice.",
            "Come l'immagine viene divisa per dimensione dei dettagli. B-Spline è più morbido e la scelta abituale.",
            "Cómo se divide la imagen por tamaño de detalle. B-Spline es más suave y lo habitual.",
            "Façon de découper l'image par taille de détails. B-Spline est plus doux et le choix habituel.",
            "Wie das Bild nach Detailgröße zerlegt wird. B-Spline ist weicher und üblich.",
        ],
    ), // tip124
    (
        "wavelets",
        "w1",
        [
            "Finest details (often noise). 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli più fini (spesso rumore). 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles más finos (a menudo ruido). 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Détails les plus fins (souvent du bruit). 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Feinste Details (oft Rauschen). 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip125
    (
        "wavelets",
        "w2",
        [
            "Small details. 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli piccoli. 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles pequeños. 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Petits détails. 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Kleine Details. 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip126
    (
        "wavelets",
        "w3",
        [
            "Medium-small details. 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli medio-piccoli. 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles medianos-pequeños. 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Détails moyens-petits. 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Mittelkleine Details. 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip127
    (
        "wavelets",
        "w4",
        [
            "Medium details. 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli medi. 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles medianos. 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Détails moyens. 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Mittlere Details. 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip128
    (
        "wavelets",
        "w5",
        [
            "Large details. 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli grandi. 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles grandes. 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Grands détails. 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Große Details. 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip129
    (
        "wavelets",
        "w6",
        [
            "Largest details. 1 keeps them, 0 removes them, above 1 makes them stronger.",
            "Dettagli più grandi. 1 li mantiene, 0 li toglie, sopra 1 li rinforza.",
            "Detalles más grandes. 1 los mantiene, 0 los quita, más de 1 los refuerza.",
            "Détails les plus grands. 1 les garde, 0 les retire, au-dessus de 1 les renforce.",
            "Größte Details. 1 behält sie, 0 entfernt sie, über 1 verstärkt sie.",
        ],
    ), // tip130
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
    ), // tip131
    (
        "isophote",
        "open_views",
        [
            "Also opens the model and the residual as new images.",
            "Apre anche il modello e il residuo come nuove immagini.",
            "Abre también el modelo y el residuo como imágenes nuevas.",
            "Ouvre aussi le modèle et le résidu dans de nouvelles images.",
            "Öffnet Modell und Restbild zusätzlich als neue Bilder.",
        ],
    ), // tip132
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
    ), // tip133
    (
        "stat_stretch",
        "target_median",
        [
            "How bright the background becomes. Higher makes the whole image brighter; 0.25 suits most photos.",
            "Quanto diventa luminoso lo sfondo. Più alto rende tutta l'immagine più chiara; 0,25 va bene per la maggior parte delle foto.",
            "Qué tan brillante queda el fondo. Más alto aclara toda la imagen; 0,25 sirve para la mayoría de las fotos.",
            "Luminosité du fond après l'étirement. Plus haut éclaircit toute l'image ; 0,25 convient à la plupart des photos.",
            "Wie hell der Hintergrund wird. Höher macht das ganze Bild heller; 0,25 passt für die meisten Fotos.",
        ],
    ), // tip134
    (
        "stat_stretch",
        "blackpoint_sigma",
        [
            "How dark the background becomes. Higher makes the sky darker but can hide faint details.",
            "Quanto diventa scuro lo sfondo. Più alto scurisce il cielo ma può nascondere i dettagli deboli.",
            "Qué tan oscuro queda el fondo. Más alto oscurece el cielo pero puede ocultar detalles débiles.",
            "Noirceur du fond. Plus haut assombrit le ciel mais peut masquer les détails faibles.",
            "Wie dunkel der Hintergrund wird. Höher macht den Himmel dunkler, kann aber schwache Details verdecken.",
        ],
    ), // tip135
    (
        "asinh",
        "beta",
        [
            "How much to brighten. Higher values reveal more faint detail but also more noise.",
            "Quanto schiarire. Valori più alti mostrano più dettagli deboli ma anche più rumore.",
            "Cuánto aclarar. Valores más altos muestran más detalle débil pero también más ruido.",
            "Force de l'éclaircissement. Plus haut révèle plus de détails faibles, mais aussi plus de bruit.",
            "Wie stark aufgehellt wird. Höhere Werte zeigen mehr schwache Details, aber auch mehr Rauschen.",
        ],
    ), // tip136
    (
        "asinh",
        "offset",
        [
            "Makes the background darker before brightening. Raise it slowly: too much turns faint parts black.",
            "Scurisce lo sfondo prima dello schiarimento. Alzalo piano: troppo rende nere le parti deboli.",
            "Oscurece el fondo antes de aclarar. Súbelo poco a poco: demasiado vuelve negras las partes débiles.",
            "Assombrit le fond avant l'éclaircissement. Augmentez doucement : trop rend noires les parties faibles.",
            "Macht den Hintergrund vor dem Aufhellen dunkler. Langsam erhöhen: zu viel macht schwache Teile schwarz.",
        ],
    ), // tip137
    (
        "asinh",
        "human_luminance",
        [
            "Measures brightness the way the eye sees it (green counts most). Usually gives more natural colours.",
            "Misura la luminosità come la vede l'occhio (il verde conta di più). Di solito dà colori più naturali.",
            "Mide el brillo como lo ve el ojo (el verde cuenta más). Suele dar colores más naturales.",
            "Mesure la luminosité comme l'œil la perçoit (le vert compte le plus). Donne en général des couleurs plus naturelles.",
            "Misst die Helligkeit so, wie das Auge sie sieht (Grün zählt am meisten). Ergibt meist natürlichere Farben.",
        ],
    ), // tip138
    (
        "asinh",
        "clip_mode",
        [
            "What happens to values that go past white. Clip cuts them; the other modes shrink them back so nothing is lost.",
            "Cosa succede ai valori che superano il bianco. Taglia li tronca; le altre modalità li riportano dentro senza perdere nulla.",
            "Qué pasa con los valores que superan el blanco. Recortar los corta; los otros modos los devuelven al rango sin perder nada.",
            "Que faire des valeurs qui dépassent le blanc. Couper les tronque ; les autres modes les ramènent sans rien perdre.",
            "Was mit Werten über Weiß passiert. Abschneiden kappt sie; die anderen Modi holen sie zurück, ohne etwas zu verlieren.",
        ],
    ), // tip139
    (
        "curves",
        "points",
        [
            "The points of the curve. Left is dark, right is bright; moving a point up brightens those tones, down darkens them.",
            "I punti della curva. A sinistra gli scuri, a destra i chiari; alzare un punto schiarisce quei toni, abbassarlo li scurisce.",
            "Los puntos de la curva. A la izquierda los oscuros, a la derecha los claros; subir un punto aclara esos tonos, bajarlo los oscurece.",
            "Les points de la courbe. À gauche les sombres, à droite les clairs ; monter un point éclaircit ces tons, le descendre les assombrit.",
            "Die Punkte der Kurve. Links dunkel, rechts hell; einen Punkt anheben hellt diese Töne auf, absenken dunkelt sie ab.",
        ],
    ), // tip140
    (
        "curves",
        "channels",
        [
            "Which colours the curve changes. L changes only brightness, C only colour strength.",
            "Quali colori modifica la curva. L cambia solo la luminosità, C solo l'intensità del colore.",
            "Qué colores cambia la curva. L cambia solo el brillo, C solo la intensidad del color.",
            "Couleurs modifiées par la courbe. L ne change que la luminosité, C que l'intensité des couleurs.",
            "Welche Farben die Kurve ändert. L ändert nur die Helligkeit, C nur die Farbstärke.",
        ],
    ), // tip141
    (
        "curves",
        "interp",
        [
            "How the line between the points is drawn: smooth curve or straight segments.",
            "Come viene tracciata la linea tra i punti: curva morbida o tratti dritti.",
            "Cómo se traza la línea entre los puntos: curva suave o tramos rectos.",
            "Tracé de la ligne entre les points : courbe douce ou segments droits.",
            "Wie die Linie zwischen den Punkten verläuft: weiche Kurve oder gerade Stücke.",
        ],
    ), // tip142
    (
        "mtf",
        "shadows",
        [
            "Everything darker than this becomes black. Raise it a little to darken the sky; too much hides faint details.",
            "Tutto ciò che è più scuro di questo diventa nero. Alzalo poco per scurire il cielo; troppo nasconde i dettagli deboli.",
            "Todo lo más oscuro que esto pasa a negro. Súbelo poco para oscurecer el cielo; demasiado oculta detalles débiles.",
            "Tout ce qui est plus sombre devient noir. Augmentez un peu pour assombrir le ciel ; trop masque les détails faibles.",
            "Alles Dunklere wird schwarz. Etwas erhöhen, um den Himmel abzudunkeln; zu viel verdeckt schwache Details.",
        ],
    ), // tip143
    (
        "mtf",
        "midtones",
        [
            "Brightens or darkens the middle tones. Lower values brighten the image, higher values darken it.",
            "Schiarisce o scurisce i toni medi. Valori più bassi schiariscono l'immagine, più alti la scuriscono.",
            "Aclara u oscurece los tonos medios. Valores más bajos aclaran la imagen, más altos la oscurecen.",
            "Éclaircit ou assombrit les tons moyens. Plus bas éclaircit l'image, plus haut l'assombrit.",
            "Hellt die Mitteltöne auf oder ab. Niedrigere Werte hellen das Bild auf, höhere dunkeln es ab.",
        ],
    ), // tip144
    (
        "mtf",
        "highlights",
        [
            "Everything brighter than this becomes white. Lower it to brighten the image; too low burns out stars and bright areas.",
            "Tutto ciò che è più luminoso di questo diventa bianco. Abbassalo per schiarire; troppo basso brucia stelle e zone luminose.",
            "Todo lo más brillante que esto pasa a blanco. Bájalo para aclarar; demasiado bajo quema estrellas y zonas brillantes.",
            "Tout ce qui est plus lumineux devient blanc. Baissez pour éclaircir ; trop bas brûle les étoiles et zones lumineuses.",
            "Alles Hellere wird weiß. Senken hellt auf; zu niedrig brennt Sterne und helle Bereiche aus.",
        ],
    ), // tip145
    (
        "ghs",
        "stretch",
        [
            "The kind of curve. The default brightens the faint parts most; the others are variants for special cases.",
            "Il tipo di curva. Quella predefinita schiarisce soprattutto le parti deboli; le altre sono varianti per casi particolari.",
            "El tipo de curva. La predeterminada aclara sobre todo las partes débiles; las otras son variantes para casos especiales.",
            "Type de courbe. Celle par défaut éclaircit surtout les parties faibles ; les autres sont des variantes pour des cas particuliers.",
            "Die Art der Kurve. Die Standardkurve hellt vor allem schwache Teile auf; die anderen sind Varianten für Sonderfälle.",
        ],
    ), // tip146
    (
        "ghs",
        "colour",
        [
            "How colours are treated. Some options brighten only the light and keep the colours as they are.",
            "Come vengono trattati i colori. Alcune opzioni schiariscono solo la luminosità e lasciano i colori come sono.",
            "Cómo se tratan los colores. Algunas opciones aclaran solo el brillo y dejan los colores igual.",
            "Traitement des couleurs. Certaines options n'éclaircissent que la luminosité et gardent les couleurs.",
            "Wie Farben behandelt werden. Manche Optionen hellen nur die Helligkeit auf und lassen die Farben unverändert.",
        ],
    ), // tip147
    (
        "ghs",
        "d",
        [
            "How much to brighten. 0 changes nothing; raise it step by step.",
            "Quanto schiarire. 0 non cambia nulla; alzalo un poco alla volta.",
            "Cuánto aclarar. 0 no cambia nada; súbelo poco a poco.",
            "Force de l'éclaircissement. 0 ne change rien ; augmentez progressivement.",
            "Wie stark aufgehellt wird. 0 ändert nichts; schrittweise erhöhen.",
        ],
    ), // tip148
    (
        "ghs",
        "b",
        [
            "How focused the brightening is. Higher values brighten a narrow range of tones around the chosen point; lower values spread it over the whole image.",
            "Quanto è concentrato lo schiarimento. Valori alti schiariscono pochi toni attorno al punto scelto; valori bassi lo distribuiscono su tutta l'immagine.",
            "Qué tan concentrado está el aclarado. Valores altos aclaran pocos tonos alrededor del punto elegido; bajos lo reparten por toda la imagen.",
            "Concentration de l'éclaircissement. Plus haut, il porte sur peu de tons autour du point choisi ; plus bas, sur toute l'image.",
            "Wie gezielt aufgehellt wird. Hohe Werte hellen wenige Töne um den gewählten Punkt auf, niedrige verteilen es aufs ganze Bild.",
        ],
    ), // tip149
    (
        "ghs",
        "sp",
        [
            "The brightness that gets the most boost. Click the background or a faint area of the image to pick it.",
            "La luminosità che viene schiarita di più. Clicca sullo sfondo o su una zona debole dell'immagine per sceglierla.",
            "El brillo que más se aclara. Haz clic en el fondo o en una zona débil de la imagen para elegirlo.",
            "Luminosité qui est le plus éclaircie. Cliquez sur le fond ou une zone faible de l'image pour la choisir.",
            "Die Helligkeit, die am stärksten angehoben wird. Auf den Hintergrund oder einen schwachen Bereich klicken, um sie zu wählen.",
        ],
    ), // tip150
    (
        "ghs",
        "lp",
        [
            "Protects the darkest parts: below this level the sky is brightened less, so its noise stays hidden.",
            "Protegge le parti più scure: sotto questo livello il cielo viene schiarito meno, così il suo rumore resta nascosto.",
            "Protege las partes más oscuras: por debajo de este nivel el cielo se aclara menos y su ruido sigue oculto.",
            "Protège les parties les plus sombres : sous ce niveau, le ciel est moins éclairci et son bruit reste caché.",
            "Schützt die dunkelsten Teile: unter diesem Wert wird der Himmel weniger aufgehellt, sein Rauschen bleibt verborgen.",
        ],
    ), // tip151
    (
        "ghs",
        "hp",
        [
            "Protects the brightest parts: above this level stars and bright cores are brightened less, so they do not burn out.",
            "Protegge le parti più luminose: sopra questo livello stelle e nuclei luminosi vengono schiariti meno e non si bruciano.",
            "Protege las partes más brillantes: por encima de este nivel las estrellas y núcleos se aclaran menos y no se queman.",
            "Protège les parties les plus lumineuses : au-dessus de ce niveau, étoiles et cœurs brillants sont moins éclaircis et ne brûlent pas.",
            "Schützt die hellsten Teile: über diesem Wert werden Sterne und helle Kerne weniger aufgehellt und brennen nicht aus.",
        ],
    ), // tip152
    (
        "ghs",
        "bp",
        [
            "Everything darker than this becomes black before brightening. Raise it a little to darken the sky.",
            "Tutto ciò che è più scuro di questo diventa nero prima dello schiarimento. Alzalo poco per scurire il cielo.",
            "Todo lo más oscuro que esto pasa a negro antes de aclarar. Súbelo poco para oscurecer el cielo.",
            "Tout ce qui est plus sombre devient noir avant l'éclaircissement. Augmentez un peu pour assombrir le ciel.",
            "Alles Dunklere wird vor dem Aufhellen schwarz. Etwas erhöhen, um den Himmel abzudunkeln.",
        ],
    ), // tip153
    (
        "ghs",
        "clip",
        [
            "What happens to values that go past white. Clip cuts them; the other modes shrink them back so nothing is lost.",
            "Cosa succede ai valori che superano il bianco. Taglia li tronca; le altre modalità li riportano dentro senza perdere nulla.",
            "Qué pasa con los valores que superan el blanco. Recortar los corta; los otros modos los devuelven al rango sin perder nada.",
            "Que faire des valeurs qui dépassent le blanc. Couper les tronque ; les autres modes les ramènent sans rien perdre.",
            "Was mit Werten über Weiß passiert. Abschneiden kappt sie; die anderen Modi holen sie zurück, ohne etwas zu verlieren.",
        ],
    ), // tip154
    (
        "ghs",
        "channel_red",
        [
            "Apply the stretch to the red channel.",
            "Applica lo stretch al canale rosso.",
            "Aplica el estiramiento al canal rojo.",
            "Applique l'étirement au canal rouge.",
            "Wendet die Streckung auf den Rotkanal an.",
        ],
    ), // tip155
    (
        "ghs",
        "channel_green",
        [
            "Apply the stretch to the green channel.",
            "Applica lo stretch al canale verde.",
            "Aplica el estiramiento al canal verde.",
            "Applique l'étirement au canal vert.",
            "Wendet die Streckung auf den Grünkanal an.",
        ],
    ), // tip156
    (
        "ghs",
        "channel_blue",
        [
            "Apply the stretch to the blue channel.",
            "Applica lo stretch al canale blu.",
            "Aplica el estiramiento al canal azul.",
            "Applique l'étirement au canal bleu.",
            "Wendet die Streckung auf den Blaukanal an.",
        ],
    ), // tip157
    (
        "thresh",
        "mode",
        [
            "Which pixels are changed: those below the low level, those above the high level, or both.",
            "Quali pixel vengono cambiati: quelli sotto il livello basso, quelli sopra il livello alto, o entrambi.",
            "Qué píxeles se cambian: los que están por debajo del nivel bajo, por encima del alto, o ambos.",
            "Pixels modifiés : ceux sous le niveau bas, ceux au-dessus du niveau haut, ou les deux.",
            "Welche Pixel geändert werden: unter dem unteren Wert, über dem oberen Wert oder beide.",
        ],
    ), // tip158
    (
        "thresh",
        "hi",
        [
            "Pixels brighter than this level are changed (0 is black, 65535 is white).",
            "I pixel più luminosi di questo livello vengono cambiati (0 è nero, 65535 è bianco).",
            "Los píxeles más brillantes que este nivel se cambian (0 es negro, 65535 es blanco).",
            "Les pixels plus lumineux que ce niveau sont modifiés (0 est noir, 65535 est blanc).",
            "Pixel heller als dieser Wert werden geändert (0 ist Schwarz, 65535 ist Weiß).",
        ],
    ), // tip159
    (
        "thresh",
        "lo",
        [
            "Pixels darker than this level are changed (0 is black, 65535 is white).",
            "I pixel più scuri di questo livello vengono cambiati (0 è nero, 65535 è bianco).",
            "Los píxeles más oscuros que este nivel se cambian (0 es negro, 65535 es blanco).",
            "Les pixels plus sombres que ce niveau sont modifiés (0 est noir, 65535 est blanc).",
            "Pixel dunkler als dieser Wert werden geändert (0 ist Schwarz, 65535 ist Weiß).",
        ],
    ), // tip160
    (
        "abe",
        "degree",
        [
            "How complex the sky gradient can be. 1 removes a simple tilt; 2 to 4 follow curved gradients. Higher values can also remove real nebula.",
            "Quanto può essere complesso il gradiente del cielo. 1 toglie una semplice pendenza; da 2 a 4 segue gradienti curvi. Valori alti possono togliere anche nebulosa vera.",
            "Qué tan complejo puede ser el gradiente del cielo. 1 quita una simple inclinación; de 2 a 4 sigue gradientes curvos. Valores altos pueden quitar también nebulosa real.",
            "Complexité du gradient du ciel. 1 retire une simple pente ; de 2 à 4 suit des gradients courbes. Des valeurs élevées peuvent aussi retirer de la vraie nébuleuse.",
            "Wie komplex der Himmelsverlauf sein darf. 1 entfernt eine einfache Neigung; 2 bis 4 folgen gekrümmten Verläufen. Hohe Werte können auch echten Nebel entfernen.",
        ],
    ), // tip161
    (
        "abe",
        "samples",
        [
            "How many sky points are measured across the image. More points follow the gradient more closely.",
            "Quanti punti di cielo vengono misurati sull'immagine. Più punti seguono meglio il gradiente.",
            "Cuántos puntos de cielo se miden en la imagen. Más puntos siguen mejor el gradiente.",
            "Nombre de points de ciel mesurés sur l'image. Plus de points suivent mieux le gradient.",
            "Wie viele Himmelspunkte im Bild gemessen werden. Mehr Punkte folgen dem Verlauf genauer.",
        ],
    ), // tip162
    (
        "abe",
        "down",
        [
            "Works on a smaller copy of the image to go faster. Higher is faster; the result is applied to the full image.",
            "Lavora su una copia più piccola dell'immagine per andare più veloce. Più alto è più rapido; il risultato si applica all'immagine intera.",
            "Trabaja sobre una copia más pequeña de la imagen para ir más rápido. Más alto es más rápido; el resultado se aplica a la imagen completa.",
            "Travaille sur une copie réduite de l'image pour aller plus vite. Plus haut est plus rapide ; le résultat s'applique à l'image entière.",
            "Arbeitet zur Beschleunigung mit einer verkleinerten Kopie. Höher ist schneller; das Ergebnis gilt für das ganze Bild.",
        ],
    ), // tip163
    (
        "abe",
        "patch",
        [
            "Size of each sky sample. Bigger samples ignore small stars better.",
            "Dimensione di ogni campione di cielo. Campioni più grandi ignorano meglio le stelline.",
            "Tamaño de cada muestra de cielo. Muestras más grandes ignoran mejor las estrellas pequeñas.",
            "Taille de chaque échantillon de ciel. Des échantillons plus grands ignorent mieux les petites étoiles.",
            "Größe jeder Himmelsprobe. Größere Proben ignorieren kleine Sterne besser.",
        ],
    ), // tip164
    (
        "abe",
        "rbf",
        [
            "A second, more flexible pass for gradients the first step misses.",
            "Un secondo passaggio, più flessibile, per i gradienti che il primo non toglie.",
            "Una segunda pasada, más flexible, para los gradientes que la primera no quita.",
            "Un second passage, plus souple, pour les gradients que le premier ne retire pas.",
            "Ein zweiter, flexiblerer Durchgang für Verläufe, die der erste nicht erfasst.",
        ],
    ), // tip165
    (
        "abe",
        "smooth",
        [
            "How smooth the second pass is. Higher values are smoother and less likely to remove real detail.",
            "Quanto è morbido il secondo passaggio. Valori più alti sono più morbidi e tolgono meno dettagli veri.",
            "Qué tan suave es la segunda pasada. Valores más altos son más suaves y quitan menos detalle real.",
            "Douceur du second passage. Plus haut est plus doux et retire moins de vrais détails.",
            "Wie glatt der zweite Durchgang ist. Höhere Werte sind glatter und entfernen weniger echte Details.",
        ],
    ), // tip166
    (
        "abe",
        "normalize",
        [
            "Makes the sky of red, green and blue the same level, which removes colour casts. Turn it off if you already did a colour calibration (PCC or SPCC).",
            "Porta il cielo di rosso, verde e blu allo stesso livello e toglie le dominanti. Spegnilo se hai già fatto una calibrazione colore (PCC o SPCC).",
            "Iguala el nivel del cielo en rojo, verde y azul y quita las dominantes. Desactívalo si ya hiciste una calibración de color (PCC o SPCC).",
            "Met le ciel du rouge, du vert et du bleu au même niveau et retire les dominantes. Désactivez-le si vous avez déjà calibré les couleurs (PCC ou SPCC).",
            "Gleicht den Himmel in Rot, Grün und Blau an und entfernt Farbstiche. Ausschalten, wenn bereits eine Farbkalibrierung (PCC oder SPCC) gemacht wurde.",
        ],
    ), // tip167
    (
        "abe",
        "show_bg",
        [
            "Shows the gradient that would be removed instead of the corrected image. Useful to check it does not contain nebula.",
            "Mostra il gradiente che verrebbe tolto al posto dell'immagine corretta. Utile per controllare che non contenga nebulosa.",
            "Muestra el gradiente que se quitaría en lugar de la imagen corregida. Útil para comprobar que no contiene nebulosa.",
            "Affiche le gradient qui serait retiré au lieu de l'image corrigée. Utile pour vérifier qu'il ne contient pas de nébuleuse.",
            "Zeigt statt des korrigierten Bildes den Verlauf, der entfernt würde. Gut, um zu prüfen, dass er keinen Nebel enthält.",
        ],
    ), // tip168
    (
        "cbe",
        "reference",
        [
            "A sky survey image of the same area, already aligned. Leave empty and it is downloaded for you.",
            "Un'immagine di survey dello stesso campo, già allineata. Lasciala vuota e verrà scaricata per te.",
            "Una imagen de survey de la misma zona, ya alineada. Déjala vacía y se descargará por ti.",
            "Une image de relevé du même champ, déjà alignée. Laissez vide pour la télécharger automatiquement.",
            "Ein bereits ausgerichtetes Survey-Bild desselben Feldes. Leer lassen, dann wird es heruntergeladen.",
        ],
    ), // tip169
    (
        "cbe",
        "smoothing",
        [
            "How large the gradients removed are. Higher values remove only broad gradients and keep more nebula.",
            "Quanto sono ampi i gradienti tolti. Valori più alti tolgono solo gradienti larghi e conservano più nebulosa.",
            "Qué tan amplios son los gradientes que se quitan. Valores más altos quitan solo gradientes amplios y conservan más nebulosa.",
            "Taille des gradients retirés. Plus haut ne retire que les gradients larges et garde plus de nébuleuse.",
            "Wie großflächig die entfernten Verläufe sind. Höhere Werte entfernen nur breite Verläufe und erhalten mehr Nebel.",
        ],
    ), // tip170
    (
        "cbe",
        "survey",
        [
            "The sky survey used as a clean reference of your field. It is downloaded and aligned to your image.",
            "La survey del cielo usata come riferimento pulito del tuo campo. Viene scaricata e allineata alla tua immagine.",
            "El survey del cielo usado como referencia limpia de tu campo. Se descarga y se alinea con tu imagen.",
            "Le relevé du ciel utilisé comme référence propre de votre champ. Il est téléchargé et aligné sur votre image.",
            "Das Himmels-Survey, das als saubere Referenz des Feldes dient. Es wird heruntergeladen und am Bild ausgerichtet.",
        ],
    ), // tip171
    (
        "cbe",
        "protect_stars",
        [
            "Leaves a little room around bright stars so they do not leave dark halos.",
            "Lascia un po' di margine attorno alle stelle luminose così non lasciano aloni scuri.",
            "Deja algo de margen alrededor de las estrellas brillantes para que no dejen halos oscuros.",
            "Garde une marge autour des étoiles brillantes pour éviter des halos sombres.",
            "Lässt etwas Abstand um helle Sterne, damit keine dunklen Höfe entstehen.",
        ],
    ), // tip172
    (
        "cbe",
        "gradient",
        [
            "Shows the gradient found instead of the corrected image.",
            "Mostra il gradiente trovato al posto dell'immagine corretta.",
            "Muestra el gradiente encontrado en lugar de la imagen corregida.",
            "Affiche le gradient trouvé au lieu de l'image corrigée.",
            "Zeigt den gefundenen Verlauf statt des korrigierten Bildes.",
        ],
    ), // tip173
    (
        "pcc",
        "catalog",
        [
            "The star catalogue used to know the real colours of the stars in your image.",
            "Il catalogo di stelle usato per conoscere i colori veri delle stelle della tua immagine.",
            "El catálogo de estrellas usado para conocer los colores reales de las estrellas de tu imagen.",
            "Le catalogue d'étoiles qui donne les vraies couleurs des étoiles de votre image.",
            "Der Sternkatalog, aus dem die echten Farben der Sterne im Bild stammen.",
        ],
    ), // tip174
    (
        "pcc",
        "catfile",
        [
            "Your own star list as a CSV file, if you do not want to download a catalogue.",
            "Un tuo elenco di stelle in un file CSV, se non vuoi scaricare un catalogo.",
            "Tu propia lista de estrellas en un archivo CSV, si no quieres descargar un catálogo.",
            "Votre propre liste d'étoiles en CSV, si vous ne voulez pas télécharger de catalogue.",
            "Eine eigene Sternliste als CSV-Datei, falls kein Katalog heruntergeladen werden soll.",
        ],
    ), // tip175
    (
        "pcc",
        "neutralize",
        [
            "Also makes the sky background neutral grey.",
            "Rende anche lo sfondo del cielo grigio neutro.",
            "También deja el fondo del cielo gris neutro.",
            "Rend aussi le fond du ciel gris neutre.",
            "Macht auch den Himmelshintergrund neutral grau.",
        ],
    ), // tip176
    (
        "pcc",
        "limitmag",
        [
            "How faint the catalogue stars used can be. Higher values use more, fainter stars.",
            "Quanto possono essere deboli le stelle del catalogo usate. Valori più alti usano più stelle, anche deboli.",
            "Qué tan débiles pueden ser las estrellas del catálogo usadas. Valores más altos usan más estrellas, también débiles.",
            "Faiblesse maximale des étoiles du catalogue utilisées. Plus haut utilise plus d'étoiles, y compris faibles.",
            "Wie schwach die verwendeten Katalogsterne sein dürfen. Höhere Werte nutzen mehr, auch schwächere Sterne.",
        ],
    ), // tip177
    (
        "pcc",
        "radius",
        [
            "How much sky around the centre is searched in the catalogue. It should cover your whole image.",
            "Quanto cielo attorno al centro viene cercato nel catalogo. Deve coprire tutta l'immagine.",
            "Cuánto cielo alrededor del centro se busca en el catálogo. Debe cubrir toda la imagen.",
            "Étendue de ciel recherchée autour du centre dans le catalogue. Elle doit couvrir toute l'image.",
            "Wie viel Himmel um die Mitte im Katalog gesucht wird. Es sollte das ganze Bild abdecken.",
        ],
    ), // tip178
    (
        "spcc",
        "catalog",
        [
            "The star catalogue that provides the light spectrum of each star.",
            "Il catalogo di stelle che fornisce lo spettro della luce di ogni stella.",
            "El catálogo de estrellas que da el espectro de luz de cada estrella.",
            "Le catalogue d'étoiles qui fournit le spectre lumineux de chaque étoile.",
            "Der Sternkatalog, der das Lichtspektrum jedes Sterns liefert.",
        ],
    ), // tip179
    (
        "spcc",
        "white_ref",
        [
            "Which kind of star should look white. G2V is a Sun-like star, the usual choice. Leave empty for the default.",
            "Quale tipo di stella deve apparire bianca. G2V è una stella simile al Sole, la scelta abituale. Lascia vuoto per il valore predefinito.",
            "Qué tipo de estrella debe verse blanca. G2V es una estrella como el Sol, la opción habitual. Déjalo vacío para el valor predeterminado.",
            "Type d'étoile qui doit paraître blanche. G2V est une étoile comme le Soleil, le choix habituel. Laissez vide pour la valeur par défaut.",
            "Welcher Sterntyp weiß aussehen soll. G2V ist ein sonnenähnlicher Stern, die übliche Wahl. Leer lassen für den Standard.",
        ],
    ), // tip180
    (
        "spcc",
        "mono_sensor",
        [
            "The model of your black-and-white camera sensor, so its colour sensitivity is taken into account.",
            "Il modello del sensore della tua camera monocromatica, per tenere conto della sua sensibilità ai colori.",
            "El modelo del sensor de tu cámara monocromática, para tener en cuenta su sensibilidad a los colores.",
            "Le modèle du capteur de votre caméra monochrome, pour tenir compte de sa sensibilité aux couleurs.",
            "Das Sensormodell der Monochromkamera, damit seine Farbempfindlichkeit berücksichtigt wird.",
        ],
    ), // tip181
    (
        "spcc",
        "osc_sensor",
        [
            "The model of your colour camera sensor, so its colour sensitivity is taken into account.",
            "Il modello del sensore della tua camera a colori, per tenere conto della sua sensibilità ai colori.",
            "El modelo del sensor de tu cámara en color, para tener en cuenta su sensibilidad a los colores.",
            "Le modèle du capteur de votre caméra couleur, pour tenir compte de sa sensibilité aux couleurs.",
            "Das Sensormodell der Farbkamera, damit seine Farbempfindlichkeit berücksichtigt wird.",
        ],
    ), // tip182
    (
        "spcc",
        "r_filter",
        [
            "The red filter you used.",
            "Il filtro rosso che hai usato.",
            "El filtro rojo que usaste.",
            "Le filtre rouge utilisé.",
            "Der verwendete Rotfilter.",
        ],
    ), // tip183
    (
        "spcc",
        "g_filter",
        [
            "The green filter you used.",
            "Il filtro verde che hai usato.",
            "El filtro verde que usaste.",
            "Le filtre vert utilisé.",
            "Der verwendete Grünfilter.",
        ],
    ), // tip184
    (
        "spcc",
        "b_filter",
        [
            "The blue filter you used.",
            "Il filtro blu che hai usato.",
            "El filtro azul que usaste.",
            "Le filtre bleu utilisé.",
            "Der verwendete Blaufilter.",
        ],
    ), // tip185
    (
        "spcc",
        "osc_filter",
        [
            "The filter in front of your colour camera, for example a light-pollution filter. None if you used no filter.",
            "Il filtro davanti alla camera a colori, per esempio un filtro anti-inquinamento luminoso. Nessuno se non ne hai usati.",
            "El filtro delante de tu cámara en color, por ejemplo uno contra la contaminación lumínica. Ninguno si no usaste filtro.",
            "Le filtre devant votre caméra couleur, par exemple anti-pollution lumineuse. Aucun si vous n'en avez pas utilisé.",
            "Der Filter vor der Farbkamera, zum Beispiel ein Lichtverschmutzungsfilter. Keiner, wenn kein Filter benutzt wurde.",
        ],
    ), // tip186
    (
        "spcc",
        "osc_lpf",
        [
            "A second filter used together with the first one, if any.",
            "Un secondo filtro usato insieme al primo, se c'è.",
            "Un segundo filtro usado junto con el primero, si lo hay.",
            "Un second filtre utilisé avec le premier, le cas échéant.",
            "Ein zweiter Filter zusammen mit dem ersten, falls vorhanden.",
        ],
    ), // tip187
    (
        "spcc",
        "narrowband",
        [
            "Turn on if you shot with narrowband filters (for example Ha, OIII, SII) instead of normal colour filters.",
            "Attivalo se hai fotografato con filtri a banda stretta (per esempio Ha, OIII, SII) invece dei normali filtri colore.",
            "Actívalo si fotografiaste con filtros de banda estrecha (por ejemplo Ha, OIII, SII) en lugar de filtros de color normales.",
            "Activez-le si vous avez photographié avec des filtres à bande étroite (par exemple Ha, OIII, SII) au lieu de filtres couleur classiques.",
            "Einschalten, wenn mit Schmalbandfiltern (zum Beispiel Ha, OIII, SII) statt normalen Farbfiltern fotografiert wurde.",
        ],
    ), // tip188
    (
        "spcc",
        "rwl",
        [
            "The wavelength of the narrowband filter in the red channel, from its data sheet (for example 656 for Ha).",
            "La lunghezza d'onda del filtro a banda stretta nel canale rosso, dalla sua scheda (per esempio 656 per Ha).",
            "La longitud de onda del filtro de banda estrecha del canal rojo, según su ficha (por ejemplo 656 para Ha).",
            "La longueur d'onde du filtre à bande étroite du canal rouge, d'après sa fiche (par exemple 656 pour Ha).",
            "Die Wellenlänge des Schmalbandfilters im Rotkanal laut Datenblatt (zum Beispiel 656 für Ha).",
        ],
    ), // tip189
    (
        "spcc",
        "gwl",
        [
            "The wavelength of the narrowband filter in the green channel (for example 501 for OIII).",
            "La lunghezza d'onda del filtro a banda stretta nel canale verde (per esempio 501 per OIII).",
            "La longitud de onda del filtro de banda estrecha del canal verde (por ejemplo 501 para OIII).",
            "La longueur d'onde du filtre à bande étroite du canal vert (par exemple 501 pour OIII).",
            "Die Wellenlänge des Schmalbandfilters im Grünkanal (zum Beispiel 501 für OIII).",
        ],
    ), // tip190
    (
        "spcc",
        "bwl",
        [
            "The wavelength of the narrowband filter in the blue channel.",
            "La lunghezza d'onda del filtro a banda stretta nel canale blu.",
            "La longitud de onda del filtro de banda estrecha del canal azul.",
            "La longueur d'onde du filtre à bande étroite du canal bleu.",
            "Die Wellenlänge des Schmalbandfilters im Blaukanal.",
        ],
    ), // tip191
    (
        "spcc",
        "bgtol_lo",
        [
            "Stars sitting on a background darker than this are skipped. Leave the default unless few stars are found.",
            "Le stelle su uno sfondo più scuro di così vengono scartate. Lascia il valore predefinito, a meno che si trovino poche stelle.",
            "Se descartan las estrellas sobre un fondo más oscuro que esto. Deja el valor predeterminado salvo que se encuentren pocas estrellas.",
            "Les étoiles sur un fond plus sombre sont ignorées. Gardez la valeur par défaut sauf si peu d'étoiles sont trouvées.",
            "Sterne auf dunklerem Hintergrund werden übersprungen. Standard lassen, außer es werden zu wenige Sterne gefunden.",
        ],
    ), // tip192
    (
        "spcc",
        "bgtol_hi",
        [
            "Stars sitting on a background brighter than this (inside nebulae) are skipped.",
            "Le stelle su uno sfondo più luminoso di così (dentro le nebulose) vengono scartate.",
            "Se descartan las estrellas sobre un fondo más brillante que esto (dentro de nebulosas).",
            "Les étoiles sur un fond plus lumineux (dans les nébuleuses) sont ignorées.",
            "Sterne auf hellerem Hintergrund (in Nebeln) werden übersprungen.",
        ],
    ), // tip193
    (
        "spcc",
        "atmos",
        [
            "Corrects the reddening caused by the atmosphere, stronger when the target was low in the sky.",
            "Corregge l'arrossamento causato dall'atmosfera, più forte quando il soggetto era basso sull'orizzonte.",
            "Corrige el enrojecimiento que causa la atmósfera, mayor cuando el objeto estaba bajo en el cielo.",
            "Corrige le rougissement dû à l'atmosphère, plus fort quand la cible était basse.",
            "Korrigiert die Rötung durch die Atmosphäre, die stärker ist, wenn das Objekt tief stand.",
        ],
    ), // tip194
    (
        "spcc",
        "obs_height",
        [
            "Your altitude above sea level, in metres.",
            "La tua altitudine sul livello del mare, in metri.",
            "Tu altitud sobre el nivel del mar, en metros.",
            "Votre altitude, en mètres.",
            "Ihre Höhe über dem Meer, in Metern.",
        ],
    ), // tip195
    (
        "spcc",
        "pressure_hpa",
        [
            "Air pressure during the session. 0 uses a normal value.",
            "La pressione dell'aria durante la sessione. 0 usa un valore normale.",
            "La presión del aire durante la sesión. 0 usa un valor normal.",
            "Pression de l'air pendant la séance. 0 utilise une valeur normale.",
            "Luftdruck während der Aufnahme. 0 verwendet einen Normalwert.",
        ],
    ), // tip196
    (
        "spcc",
        "pressure_is_slp",
        [
            "Tick it if the pressure you entered is the sea-level value from a weather report.",
            "Spuntalo se la pressione inserita è quella al livello del mare di un bollettino meteo.",
            "Márcalo si la presión que pusiste es la del nivel del mar de un parte meteorológico.",
            "Cochez si la pression saisie est la valeur au niveau de la mer d'un bulletin météo.",
            "Ankreuzen, wenn der eingegebene Druck der Meeresspiegelwert eines Wetterberichts ist.",
        ],
    ), // tip197
    (
        "spcc",
        "bg_method",
        [
            "How the sky background is measured and removed before the stars are measured. The default is fine for most images.",
            "Come si misura e si toglie lo sfondo del cielo prima di misurare le stelle. Il valore predefinito va bene per quasi tutte le immagini.",
            "Cómo se mide y se quita el fondo del cielo antes de medir las estrellas. El valor predeterminado sirve para casi todas las imágenes.",
            "Façon de mesurer et retirer le fond du ciel avant de mesurer les étoiles. La valeur par défaut convient presque toujours.",
            "Wie der Himmelshintergrund vor der Sternmessung gemessen und entfernt wird. Der Standard passt für die meisten Bilder.",
        ],
    ), // tip198
    (
        "spcc",
        "matrix",
        [
            "A finer colour correction that can also mix the channels. Try it if colours still look off.",
            "Una correzione del colore più fine che può anche mescolare i canali. Provala se i colori sembrano ancora sbagliati.",
            "Una corrección de color más fina que también puede mezclar los canales. Pruébala si los colores siguen viéndose mal.",
            "Une correction des couleurs plus fine qui peut aussi mélanger les canaux. À essayer si les couleurs restent fausses.",
            "Eine feinere Farbkorrektur, die auch Kanäle mischen kann. Ausprobieren, wenn die Farben noch nicht stimmen.",
        ],
    ), // tip199
    (
        "spcc",
        "gradient",
        [
            "After calibration, also removes colour gradients across the image. Higher values follow more complex gradients.",
            "Dopo la calibrazione toglie anche i gradienti di colore nell'immagine. Valori più alti seguono gradienti più complessi.",
            "Tras la calibración, también quita gradientes de color en la imagen. Valores más altos siguen gradientes más complejos.",
            "Après la calibration, retire aussi les gradients de couleur. Plus haut suit des gradients plus complexes.",
            "Entfernt nach der Kalibrierung auch Farbverläufe im Bild. Höhere Werte folgen komplexeren Verläufen.",
        ],
    ), // tip200
    (
        "background_neutralization",
        "left",
        [
            "Left edge of an empty sky area used as reference (draw it on the image).",
            "Bordo sinistro di una zona di cielo vuoto usata come riferimento (disegnala sull'immagine).",
            "Borde izquierdo de una zona de cielo vacío usada como referencia (dibújala en la imagen).",
            "Bord gauche d'une zone de ciel vide servant de référence (tracez-la sur l'image).",
            "Linker Rand eines leeren Himmelsbereichs als Referenz (im Bild aufziehen).",
        ],
    ), // tip201
    (
        "background_neutralization",
        "top",
        [
            "Top edge of the empty sky area.",
            "Bordo superiore della zona di cielo vuoto.",
            "Borde superior de la zona de cielo vacío.",
            "Bord supérieur de la zone de ciel vide.",
            "Oberer Rand des leeren Himmelsbereichs.",
        ],
    ), // tip202
    (
        "background_neutralization",
        "width",
        [
            "Width of the empty sky area. 0 uses the whole image.",
            "Larghezza della zona di cielo vuoto. 0 usa tutta l'immagine.",
            "Ancho de la zona de cielo vacío. 0 usa toda la imagen.",
            "Largeur de la zone de ciel vide. 0 utilise toute l'image.",
            "Breite des leeren Himmelsbereichs. 0 nimmt das ganze Bild.",
        ],
    ), // tip203
    (
        "background_neutralization",
        "height",
        [
            "Height of the empty sky area. 0 uses the whole image.",
            "Altezza della zona di cielo vuoto. 0 usa tutta l'immagine.",
            "Alto de la zona de cielo vacío. 0 usa toda la imagen.",
            "Hauteur de la zone de ciel vide. 0 utilise toute l'image.",
            "Höhe des leeren Himmelsbereichs. 0 nimmt das ganze Bild.",
        ],
    ), // tip204
    (
        "scnr",
        "method",
        [
            "How strongly the green is removed. Average Neutral is gentle and suits most images; the Maximum options remove more.",
            "Quanto forte viene tolto il verde. Average Neutral è delicato e va bene quasi sempre; le opzioni Maximum ne tolgono di più.",
            "Con qué fuerza se quita el verde. Average Neutral es suave y sirve casi siempre; las opciones Maximum quitan más.",
            "Force du retrait du vert. Average Neutral est doux et convient presque toujours ; les options Maximum en retirent plus.",
            "Wie stark Grün entfernt wird. Average Neutral ist sanft und passt fast immer; die Maximum-Optionen entfernen mehr.",
        ],
    ), // tip205
    (
        "scnr",
        "amount",
        [
            "How much of the green cast to remove. 1 removes all of it.",
            "Quanta dominante verde togliere. 1 la toglie tutta.",
            "Cuánta dominante verde quitar. 1 la quita toda.",
            "Part de la dominante verte à retirer. 1 la retire entièrement.",
            "Wie viel vom Grünstich entfernt wird. 1 entfernt ihn ganz.",
        ],
    ), // tip206
    (
        "scnr",
        "channel",
        [
            "The colour to remove. Green is the usual choice for astrophotos.",
            "Il colore da togliere. Il verde è la scelta abituale per le foto astronomiche.",
            "El color que se quita. El verde es lo habitual en astrofotografía.",
            "La couleur à retirer. Le vert est le choix habituel en astrophoto.",
            "Die zu entfernende Farbe. Grün ist bei Astrofotos üblich.",
        ],
    ), // tip207
    (
        "scnr",
        "preserve",
        [
            "Keeps the brightness of each pixel the same, so only the colour changes.",
            "Mantiene la stessa luminosità di ogni pixel, così cambia solo il colore.",
            "Mantiene el mismo brillo de cada píxel, así solo cambia el color.",
            "Garde la même luminosité pour chaque pixel : seule la couleur change.",
            "Behält die Helligkeit jedes Pixels bei, sodass sich nur die Farbe ändert.",
        ],
    ), // tip208
    (
        "magenta_correction",
        "amount",
        [
            "How much the magenta tint is reduced. 0 does nothing, 1 is the strongest.",
            "Quanto viene ridotta la tinta magenta. 0 non fa nulla, 1 è il massimo.",
            "Cuánto se reduce el tono magenta. 0 no hace nada, 1 es el máximo.",
            "Réduction de la teinte magenta. 0 ne fait rien, 1 est le maximum.",
            "Wie stark der Magentastich verringert wird. 0 bewirkt nichts, 1 ist das Maximum.",
        ],
    ), // tip209
    (
        "magenta_correction",
        "threshold",
        [
            "Only pixels brighter than this are corrected, so the dark sky is left alone.",
            "Vengono corretti solo i pixel più luminosi di così, il cielo scuro resta com'è.",
            "Solo se corrigen los píxeles más brillantes que esto; el cielo oscuro queda igual.",
            "Seuls les pixels plus lumineux sont corrigés ; le ciel sombre reste intact.",
            "Nur Pixel heller als dieser Wert werden korrigiert, der dunkle Himmel bleibt unverändert.",
        ],
    ), // tip210
    (
        "magenta_correction",
        "starmask",
        [
            "Corrects only the stars (where magenta halos usually appear).",
            "Corregge solo le stelle (dove di solito compaiono gli aloni magenta).",
            "Corrige solo las estrellas (donde suelen aparecer los halos magenta).",
            "Ne corrige que les étoiles (où apparaissent souvent les halos magenta).",
            "Korrigiert nur die Sterne (wo Magentahöfe meist auftreten).",
        ],
    ), // tip211
    (
        "pcc_distribution",
        "dist",
        [
            "The file with the star measurements saved by a colour calibration.",
            "Il file con le misure delle stelle salvato da una calibrazione colore.",
            "El archivo con las medidas de las estrellas guardado por una calibración de color.",
            "Le fichier des mesures d'étoiles enregistré par une calibration des couleurs.",
            "Die Datei mit den Sternmessungen einer Farbkalibrierung.",
        ],
    ), // tip212
    (
        "pcc_distribution",
        "out",
        [
            "Where to save the chart as an SVG picture.",
            "Dove salvare il grafico come immagine SVG.",
            "Dónde guardar el gráfico como imagen SVG.",
            "Où enregistrer le graphique en image SVG.",
            "Wo das Diagramm als SVG-Bild gespeichert wird.",
        ],
    ), // tip213
    (
        "saturation",
        "mode",
        [
            "How colours are chosen: a range of hues, or a curve that sets a different strength for each hue.",
            "Come vengono scelti i colori: un intervallo di tinte, o una curva che dà un'intensità diversa a ogni tinta.",
            "Cómo se eligen los colores: un rango de tonos, o una curva que da una intensidad distinta a cada tono.",
            "Choix des couleurs : une plage de teintes, ou une courbe qui donne une force différente à chaque teinte.",
            "Wie Farben gewählt werden: ein Farbtonbereich oder eine Kurve mit eigener Stärke für jeden Farbton.",
        ],
    ), // tip214
    (
        "saturation",
        "amount",
        [
            "How much stronger the colours become. 1 leaves them as they are; 0 makes the image grey.",
            "Quanto diventano più vivi i colori. 1 li lascia come sono; 0 rende l'immagine grigia.",
            "Cuánto más vivos quedan los colores. 1 los deja igual; 0 deja la imagen gris.",
            "Renforcement des couleurs. 1 les laisse telles quelles ; 0 rend l'image grise.",
            "Wie viel kräftiger die Farben werden. 1 lässt sie unverändert; 0 macht das Bild grau.",
        ],
    ), // tip215
    (
        "saturation",
        "bgfactor",
        [
            "How much the dark background is affected. Keep it low so the sky does not get coloured noise.",
            "Quanto viene toccato lo sfondo scuro. Tienilo basso così il cielo non si riempie di rumore colorato.",
            "Cuánto se afecta el fondo oscuro. Mantenlo bajo para que el cielo no tenga ruido de color.",
            "Effet sur le fond sombre. Gardez-le bas pour éviter du bruit coloré dans le ciel.",
            "Wie stark der dunkle Hintergrund betroffen ist. Niedrig halten, damit der Himmel kein Farbrauschen bekommt.",
        ],
    ), // tip216
    (
        "saturation",
        "huecenter",
        [
            "The colour to boost, as a position on the colour wheel (0 red, 120 green, 240 blue).",
            "Il colore da rinforzare, come posizione sulla ruota dei colori (0 rosso, 120 verde, 240 blu).",
            "El color que se refuerza, como posición en la rueda de color (0 rojo, 120 verde, 240 azul).",
            "La couleur à renforcer, en position sur le cercle chromatique (0 rouge, 120 vert, 240 bleu).",
            "Die zu verstärkende Farbe als Position im Farbkreis (0 Rot, 120 Grün, 240 Blau).",
        ],
    ), // tip217
    (
        "saturation",
        "huewidth",
        [
            "How many neighbouring colours are boosted too. Wider affects more colours.",
            "Quanti colori vicini vengono rinforzati. Più ampio tocca più colori.",
            "Cuántos colores cercanos se refuerzan también. Más ancho afecta a más colores.",
            "Nombre de couleurs voisines aussi renforcées. Plus large en touche plus.",
            "Wie viele benachbarte Farben mitverstärkt werden. Breiter betrifft mehr Farben.",
        ],
    ), // tip218
    (
        "saturation",
        "huesmooth",
        [
            "How softly the effect fades at the edges of the chosen colours.",
            "Quanto dolcemente l'effetto sfuma ai bordi dei colori scelti.",
            "Con qué suavidad se desvanece el efecto en los bordes de los colores elegidos.",
            "Douceur de la transition aux bords des couleurs choisies.",
            "Wie weich der Effekt an den Rändern der gewählten Farben ausläuft.",
        ],
    ), // tip219
    (
        "saturation",
        "huerange",
        [
            "Which colours are changed: 0 to 6 go round the wheel (red, yellow, green, cyan, blue, magenta). The whole range means all colours.",
            "Quali colori vengono cambiati: da 0 a 6 si fa il giro della ruota (rosso, giallo, verde, ciano, blu, magenta). Tutto l'intervallo significa tutti i colori.",
            "Qué colores se cambian: de 0 a 6 se recorre la rueda (rojo, amarillo, verde, cian, azul, magenta). Todo el rango son todos los colores.",
            "Couleurs modifiées : de 0 à 6 on fait le tour du cercle (rouge, jaune, vert, cyan, bleu, magenta). Toute la plage signifie toutes les couleurs.",
            "Welche Farben geändert werden: 0 bis 6 laufen um den Farbkreis (Rot, Gelb, Grün, Cyan, Blau, Magenta). Der ganze Bereich heißt alle Farben.",
        ],
    ), // tip220
    (
        "saturation",
        "strength",
        [
            "How strongly the colour curve is applied.",
            "Quanto forte viene applicata la curva dei colori.",
            "Con qué fuerza se aplica la curva de color.",
            "Force d'application de la courbe des couleurs.",
            "Wie stark die Farbkurve angewendet wird.",
        ],
    ), // tip221
    (
        "saturation",
        "chromamode",
        [
            "Two ways of measuring colour strength. 1 usually keeps the brightness more natural.",
            "Due modi di misurare l'intensità del colore. 1 di solito mantiene la luminosità più naturale.",
            "Dos formas de medir la intensidad del color. 1 suele mantener el brillo más natural.",
            "Deux façons de mesurer l'intensité des couleurs. 1 garde en général une luminosité plus naturelle.",
            "Zwei Arten, die Farbstärke zu messen. 1 erhält meist eine natürlichere Helligkeit.",
        ],
    ), // tip222
    (
        "saturation",
        "curve",
        [
            "The points of the colour curve: each point says how much to boost one colour.",
            "I punti della curva dei colori: ogni punto dice quanto rinforzare un colore.",
            "Los puntos de la curva de color: cada punto indica cuánto reforzar un color.",
            "Les points de la courbe des couleurs : chacun indique combien renforcer une couleur.",
            "Die Punkte der Farbkurve: jeder Punkt sagt, wie stark eine Farbe verstärkt wird.",
        ],
    ), // tip223
    (
        "selective_color",
        "huestart",
        [
            "Start of the colours to change, on the colour wheel in degrees.",
            "Inizio dei colori da modificare, sulla ruota dei colori in gradi.",
            "Inicio de los colores que se cambian, en la rueda de color en grados.",
            "Début des couleurs à modifier, sur le cercle chromatique en degrés.",
            "Beginn der zu ändernden Farben im Farbkreis, in Grad.",
        ],
    ), // tip224
    (
        "selective_color",
        "hueend",
        [
            "End of the colours to change, on the colour wheel in degrees.",
            "Fine dei colori da modificare, sulla ruota dei colori in gradi.",
            "Fin de los colores que se cambian, en la rueda de color en grados.",
            "Fin des couleurs à modifier, sur le cercle chromatique en degrés.",
            "Ende der zu ändernden Farben im Farbkreis, in Grad.",
        ],
    ), // tip225
    (
        "selective_color",
        "smoothness",
        [
            "How softly the change fades into the neighbouring colours.",
            "Quanto dolcemente la modifica sfuma nei colori vicini.",
            "Con qué suavidad el cambio se funde con los colores vecinos.",
            "Douceur de la transition vers les couleurs voisines.",
            "Wie weich die Änderung in benachbarte Farben übergeht.",
        ],
    ), // tip226
    (
        "selective_color",
        "minchroma",
        [
            "Ignores pixels that are almost grey, so the sky and white stars are left alone.",
            "Ignora i pixel quasi grigi, così il cielo e le stelle bianche restano come sono.",
            "Ignora los píxeles casi grises, así el cielo y las estrellas blancas quedan igual.",
            "Ignore les pixels presque gris : le ciel et les étoiles blanches restent intacts.",
            "Ignoriert fast graue Pixel, damit Himmel und weiße Sterne unverändert bleiben.",
        ],
    ), // tip227
    (
        "selective_color",
        "intensity",
        [
            "How strongly the changes are applied. 1 is full strength.",
            "Quanto forte vengono applicate le modifiche. 1 è la forza piena.",
            "Con qué fuerza se aplican los cambios. 1 es la fuerza total.",
            "Force d'application des modifications. 1 est la force maximale.",
            "Wie stark die Änderungen wirken. 1 ist volle Stärke.",
        ],
    ), // tip228
    (
        "selective_color",
        "invert",
        [
            "Changes all the other colours instead of the chosen ones.",
            "Modifica tutti gli altri colori invece di quelli scelti.",
            "Cambia todos los demás colores en lugar de los elegidos.",
            "Modifie toutes les autres couleurs au lieu de celles choisies.",
            "Ändert alle anderen Farben statt der gewählten.",
        ],
    ), // tip229
    (
        "selective_color",
        "show_mask",
        [
            "Shows in white which parts of the image will be changed.",
            "Mostra in bianco quali parti dell'immagine verranno modificate.",
            "Muestra en blanco qué partes de la imagen se cambiarán.",
            "Montre en blanc les parties de l'image qui seront modifiées.",
            "Zeigt weiß, welche Bildteile geändert werden.",
        ],
    ), // tip230
    (
        "selective_color",
        "cyan",
        [
            "Left adds cyan, right adds red.",
            "A sinistra aggiunge ciano, a destra rosso.",
            "A la izquierda añade cian, a la derecha rojo.",
            "À gauche ajoute du cyan, à droite du rouge.",
            "Links mehr Cyan, rechts mehr Rot.",
        ],
    ), // tip231
    (
        "selective_color",
        "magenta",
        [
            "Left adds magenta, right adds green.",
            "A sinistra aggiunge magenta, a destra verde.",
            "A la izquierda añade magenta, a la derecha verde.",
            "À gauche ajoute du magenta, à droite du vert.",
            "Links mehr Magenta, rechts mehr Grün.",
        ],
    ), // tip232
    (
        "selective_color",
        "yellow",
        [
            "Left adds yellow, right adds blue.",
            "A sinistra aggiunge giallo, a destra blu.",
            "A la izquierda añade amarillo, a la derecha azul.",
            "À gauche ajoute du jaune, à droite du bleu.",
            "Links mehr Gelb, rechts mehr Blau.",
        ],
    ), // tip233
    (
        "selective_color",
        "red",
        [
            "Adds or removes red in the chosen colours.",
            "Aggiunge o toglie rosso nei colori scelti.",
            "Añade o quita rojo en los colores elegidos.",
            "Ajoute ou retire du rouge dans les couleurs choisies.",
            "Fügt den gewählten Farben Rot hinzu oder nimmt es weg.",
        ],
    ), // tip234
    (
        "selective_color",
        "green",
        [
            "Adds or removes green in the chosen colours.",
            "Aggiunge o toglie verde nei colori scelti.",
            "Añade o quita verde en los colores elegidos.",
            "Ajoute ou retire du vert dans les couleurs choisies.",
            "Fügt den gewählten Farben Grün hinzu oder nimmt es weg.",
        ],
    ), // tip235
    (
        "selective_color",
        "blue",
        [
            "Adds or removes blue in the chosen colours.",
            "Aggiunge o toglie blu nei colori scelti.",
            "Añade o quita azul en los colores elegidos.",
            "Ajoute ou retire du bleu dans les couleurs choisies.",
            "Fügt den gewählten Farben Blau hinzu oder nimmt es weg.",
        ],
    ), // tip236
    (
        "selective_color",
        "luminance",
        [
            "Brightens or darkens the chosen colours.",
            "Schiarisce o scurisce i colori scelti.",
            "Aclara u oscurece los colores elegidos.",
            "Éclaircit ou assombrit les couleurs choisies.",
            "Hellt die gewählten Farben auf oder ab.",
        ],
    ), // tip237
    (
        "selective_color",
        "saturation",
        [
            "Makes the chosen colours stronger or paler.",
            "Rende i colori scelti più vivi o più pallidi.",
            "Hace los colores elegidos más vivos o más pálidos.",
            "Rend les couleurs choisies plus vives ou plus pâles.",
            "Macht die gewählten Farben kräftiger oder blasser.",
        ],
    ), // tip238
    (
        "selective_color",
        "contrast",
        [
            "More or less contrast in the chosen colours.",
            "Più o meno contrasto nei colori scelti.",
            "Más o menos contraste en los colores elegidos.",
            "Plus ou moins de contraste dans les couleurs choisies.",
            "Mehr oder weniger Kontrast in den gewählten Farben.",
        ],
    ), // tip239
    (
        "selective_lum",
        "mode",
        [
            "How the colour changes are applied to the selected brightness range.",
            "Come vengono applicate le modifiche di colore all'intervallo di luminosità scelto.",
            "Cómo se aplican los cambios de color al rango de brillo elegido.",
            "Façon d'appliquer les changements de couleur à la plage de luminosité choisie.",
            "Wie die Farbänderungen auf den gewählten Helligkeitsbereich angewendet werden.",
        ],
    ), // tip240
    (
        "selective_lum",
        "lo",
        [
            "The darkest brightness that is changed. Darker parts are left alone.",
            "La luminosità più scura che viene modificata. Le parti più scure restano come sono.",
            "El brillo más oscuro que se cambia. Las partes más oscuras quedan igual.",
            "Luminosité la plus sombre modifiée. Les parties plus sombres restent intactes.",
            "Die dunkelste Helligkeit, die geändert wird. Dunklere Teile bleiben unverändert.",
        ],
    ), // tip241
    (
        "selective_lum",
        "hi",
        [
            "The brightest brightness that is changed. Brighter parts are left alone.",
            "La luminosità più chiara che viene modificata. Le parti più chiare restano come sono.",
            "El brillo más claro que se cambia. Las partes más claras quedan igual.",
            "Luminosité la plus claire modifiée. Les parties plus claires restent intactes.",
            "Die hellste Helligkeit, die geändert wird. Hellere Teile bleiben unverändert.",
        ],
    ), // tip242
    (
        "selective_lum",
        "smooth",
        [
            "How softly the change fades at the edges of the range.",
            "Quanto dolcemente la modifica sfuma ai bordi dell'intervallo.",
            "Con qué suavidad se desvanece el cambio en los bordes del rango.",
            "Douceur de la transition aux bords de la plage.",
            "Wie weich die Änderung an den Bereichsgrenzen ausläuft.",
        ],
    ), // tip243
    (
        "selective_lum",
        "blur",
        [
            "Softens the selection so there are no hard edges. 0 leaves it sharp.",
            "Ammorbidisce la selezione per evitare bordi netti. 0 la lascia nitida.",
            "Suaviza la selección para evitar bordes duros. 0 la deja nítida.",
            "Adoucit la sélection pour éviter les bords nets. 0 la laisse nette.",
            "Weicht die Auswahl auf, damit es keine harten Kanten gibt. 0 lässt sie scharf.",
        ],
    ), // tip244
    (
        "selective_lum",
        "soft",
        [
            "Fades the selection gradually instead of cutting it at the limits.",
            "Sfuma la selezione gradualmente invece di tagliarla ai limiti.",
            "Difumina la selección poco a poco en lugar de cortarla en los límites.",
            "Estompe la sélection progressivement au lieu de la couper aux limites.",
            "Lässt die Auswahl allmählich auslaufen, statt sie an den Grenzen abzuschneiden.",
        ],
    ), // tip245
    (
        "selective_lum",
        "invert",
        [
            "Changes everything outside the brightness range instead of inside.",
            "Modifica tutto ciò che è fuori dall'intervallo di luminosità invece di ciò che è dentro.",
            "Cambia todo lo que está fuera del rango de brillo en lugar de dentro.",
            "Modifie tout ce qui est hors de la plage de luminosité au lieu de l'intérieur.",
            "Ändert alles außerhalb des Helligkeitsbereichs statt innerhalb.",
        ],
    ), // tip246
    (
        "selective_lum",
        "intensity",
        [
            "How strongly the changes are applied. 1 is full strength.",
            "Quanto forte vengono applicate le modifiche. 1 è la forza piena.",
            "Con qué fuerza se aplican los cambios. 1 es la fuerza total.",
            "Force d'application des modifications. 1 est la force maximale.",
            "Wie stark die Änderungen wirken. 1 ist volle Stärke.",
        ],
    ), // tip247
    (
        "selective_lum",
        "cyan",
        [
            "Adds cyan (takes away red).",
            "Aggiunge ciano (toglie rosso).",
            "Añade cian (quita rojo).",
            "Ajoute du cyan (retire du rouge).",
            "Fügt Cyan hinzu (nimmt Rot weg).",
        ],
    ), // tip248
    (
        "selective_lum",
        "magenta",
        [
            "Adds magenta (takes away green).",
            "Aggiunge magenta (toglie verde).",
            "Añade magenta (quita verde).",
            "Ajoute du magenta (retire du vert).",
            "Fügt Magenta hinzu (nimmt Grün weg).",
        ],
    ), // tip249
    (
        "selective_lum",
        "yellow",
        [
            "Adds yellow (takes away blue).",
            "Aggiunge giallo (toglie blu).",
            "Añade amarillo (quita azul).",
            "Ajoute du jaune (retire du bleu).",
            "Fügt Gelb hinzu (nimmt Blau weg).",
        ],
    ), // tip250
    ("selective_lum", "red", ["Adds red.", "Aggiunge rosso.", "Añade rojo.", "Ajoute du rouge.", "Fügt Rot hinzu."]), // tip251
    ("selective_lum", "green", ["Adds green.", "Aggiunge verde.", "Añade verde.", "Ajoute du vert.", "Fügt Grün hinzu."]), // tip252
    ("selective_lum", "blue", ["Adds blue.", "Aggiunge blu.", "Añade azul.", "Ajoute du bleu.", "Fügt Blau hinzu."]), // tip253
    (
        "selective_lum",
        "luminance",
        [
            "Brightens or darkens the selected range.",
            "Schiarisce o scurisce l'intervallo scelto.",
            "Aclara u oscurece el rango elegido.",
            "Éclaircit ou assombrit la plage choisie.",
            "Hellt den gewählten Bereich auf oder ab.",
        ],
    ), // tip254
    (
        "selective_lum",
        "chroma",
        [
            "Makes colours stronger or weaker without changing brightness.",
            "Rende i colori più forti o più deboli senza cambiare la luminosità.",
            "Hace los colores más fuertes o más débiles sin cambiar el brillo.",
            "Renforce ou atténue les couleurs sans changer la luminosité.",
            "Macht Farben kräftiger oder schwächer, ohne die Helligkeit zu ändern.",
        ],
    ), // tip255
    (
        "selective_lum",
        "saturation",
        [
            "Makes colours more vivid or paler.",
            "Rende i colori più vivi o più pallidi.",
            "Hace los colores más vivos o más pálidos.",
            "Rend les couleurs plus vives ou plus pâles.",
            "Macht Farben lebhafter oder blasser.",
        ],
    ), // tip256
    (
        "selective_lum",
        "contrast",
        [
            "More or less contrast in the selected range.",
            "Più o meno contrasto nell'intervallo scelto.",
            "Más o menos contraste en el rango elegido.",
            "Plus ou moins de contraste dans la plage choisie.",
            "Mehr oder weniger Kontrast im gewählten Bereich.",
        ],
    ), // tip257
    (
        "temperature_tint",
        "protect",
        [
            "Leaves the darkest and brightest pixels unchanged, so the sky stays neutral and stars do not get tinted.",
            "Lascia invariati i pixel più scuri e più luminosi, così il cielo resta neutro e le stelle non si colorano.",
            "Deja sin cambios los píxeles más oscuros y más brillantes, así el cielo sigue neutro y las estrellas no se tiñen.",
            "Laisse intacts les pixels les plus sombres et les plus lumineux : le ciel reste neutre et les étoiles ne se teintent pas.",
            "Lässt die dunkelsten und hellsten Pixel unverändert, damit der Himmel neutral bleibt und Sterne nicht verfärbt werden.",
        ],
    ), // tip258
    (
        "whitebalance",
        "mode",
        [
            "Star-Based makes the average star white (best for most astrophotos). Manual uses the values below. Auto makes the whole image average grey.",
            "Basato sulle stelle rende bianca la stella media (il migliore per quasi tutte le foto). Manuale usa i valori qui sotto. Auto rende grigia la media di tutta l'immagine.",
            "Basado en estrellas vuelve blanca la estrella media (lo mejor para casi todas las fotos). Manual usa los valores de abajo. Auto deja gris la media de toda la imagen.",
            "Basé sur les étoiles rend blanche l'étoile moyenne (le mieux pour la plupart des photos). Manuel utilise les valeurs ci-dessous. Auto rend gris la moyenne de toute l'image.",
            "Sternbasiert macht den durchschnittlichen Stern weiß (am besten für die meisten Fotos). Manuell nutzt die Werte unten. Auto macht den Bilddurchschnitt grau.",
        ],
    ), // tip259
    (
        "whitebalance",
        "r",
        [
            "How much red to keep (Manual mode). 1 leaves it as is.",
            "Quanto rosso tenere (modalità Manuale). 1 lo lascia com'è.",
            "Cuánto rojo mantener (modo Manual). 1 lo deja igual.",
            "Quantité de rouge (mode Manuel). 1 la laisse telle quelle.",
            "Wie viel Rot (Modus Manuell). 1 lässt es unverändert.",
        ],
    ), // tip260
    (
        "whitebalance",
        "g",
        [
            "How much green to keep (Manual mode). 1 leaves it as is.",
            "Quanto verde tenere (modalità Manuale). 1 lo lascia com'è.",
            "Cuánto verde mantener (modo Manual). 1 lo deja igual.",
            "Quantité de vert (mode Manuel). 1 la laisse telle quelle.",
            "Wie viel Grün (Modus Manuell). 1 lässt es unverändert.",
        ],
    ), // tip261
    (
        "whitebalance",
        "b",
        [
            "How much blue to keep (Manual mode). 1 leaves it as is.",
            "Quanto blu tenere (modalità Manuale). 1 lo lascia com'è.",
            "Cuánto azul mantener (modo Manual). 1 lo deja igual.",
            "Quantité de bleu (mode Manuel). 1 la laisse telle quelle.",
            "Wie viel Blau (Modus Manuell). 1 lässt es unverändert.",
        ],
    ), // tip262
    (
        "whitebalance",
        "threshold",
        [
            "How bright a star must be to be used. Lower finds more stars, including faint ones.",
            "Quanto deve essere luminosa una stella per essere usata. Più basso trova più stelle, anche deboli.",
            "Qué tan brillante debe ser una estrella para usarse. Más bajo encuentra más estrellas, también débiles.",
            "Luminosité minimale d'une étoile utilisée. Plus bas en trouve davantage, même faibles.",
            "Wie hell ein Stern sein muss, um verwendet zu werden. Niedriger findet mehr, auch schwache Sterne.",
        ],
    ), // tip263
    (
        "whitebalance",
        "auto_sigma",
        [
            "Finds a good number of stars by itself, so you do not need to set the threshold.",
            "Trova da solo un buon numero di stelle, così non serve impostare la soglia.",
            "Encuentra por sí solo un buen número de estrellas, así no hace falta ajustar el umbral.",
            "Trouve seul un bon nombre d'étoiles : inutile de régler le seuil.",
            "Findet selbst eine gute Anzahl Sterne, der Schwellwert muss nicht eingestellt werden.",
        ],
    ), // tip264
    (
        "whitebalance",
        "color_matrix",
        [
            "A finer correction that brings each star's colour closer to its natural colour. Try it if stars still look off.",
            "Una correzione più fine che avvicina il colore di ogni stella a quello naturale. Provala se le stelle sembrano ancora sbagliate.",
            "Una corrección más fina que acerca el color de cada estrella a su color natural. Pruébala si las estrellas siguen viéndose mal.",
            "Une correction plus fine qui rapproche la couleur de chaque étoile de sa couleur naturelle. À essayer si les étoiles restent fausses.",
            "Eine feinere Korrektur, die jede Sternfarbe ihrer natürlichen Farbe annähert. Ausprobieren, wenn die Sterne noch falsch wirken.",
        ],
    ), // tip265
    (
        "whitebalance",
        "strength",
        [
            "How strongly the finer correction is applied.",
            "Quanto forte viene applicata la correzione più fine.",
            "Con qué fuerza se aplica la corrección más fina.",
            "Force de la correction plus fine.",
            "Wie stark die feinere Korrektur wirkt.",
        ],
    ), // tip266
    (
        "ddp",
        "level",
        [
            "The brightness above which bright areas are compressed. Lower values tame more of the image.",
            "La luminosità sopra la quale le zone luminose vengono compresse. Valori più bassi attenuano una parte maggiore.",
            "El brillo a partir del cual se comprimen las zonas brillantes. Valores más bajos suavizan más parte de la imagen.",
            "Luminosité au-dessus de laquelle les zones claires sont compressées. Plus bas en atténue davantage.",
            "Ab welcher Helligkeit helle Bereiche komprimiert werden. Niedrigere Werte dämpfen mehr vom Bild.",
        ],
    ), // tip267
    (
        "ddp",
        "coeff",
        [
            "Overall brightness of the result.",
            "Luminosità complessiva del risultato.",
            "Brillo general del resultado.",
            "Luminosité globale du résultat.",
            "Gesamthelligkeit des Ergebnisses.",
        ],
    ), // tip268
    (
        "ddp",
        "sigma",
        [
            "How large the details kept are. Higher values keep finer detail in bright areas.",
            "Quanto sono grandi i dettagli conservati. Valori più alti conservano dettagli più fini nelle zone luminose.",
            "Qué tan grandes son los detalles que se conservan. Valores más altos conservan detalles más finos en zonas brillantes.",
            "Taille des détails conservés. Plus haut garde des détails plus fins dans les zones claires.",
            "Wie groß die erhaltenen Details sind. Höhere Werte erhalten feinere Details in hellen Bereichen.",
        ],
    ), // tip269
    (
        "linear_match",
        "reference",
        [
            "The open image whose brightness and colours this image will be matched to.",
            "L'immagine aperta a cui verranno adattati luminosità e colori di questa.",
            "La imagen abierta a la que se igualarán el brillo y los colores de esta.",
            "L'image ouverte sur laquelle la luminosité et les couleurs de celle-ci seront alignées.",
            "Das geöffnete Bild, an dessen Helligkeit und Farben dieses Bild angeglichen wird.",
        ],
    ), // tip270
    (
        "linear_match",
        "low",
        [
            "Pixels darker than this are ignored when comparing the two images.",
            "I pixel più scuri di così vengono ignorati nel confronto tra le due immagini.",
            "Los píxeles más oscuros que esto se ignoran al comparar las dos imágenes.",
            "Les pixels plus sombres sont ignorés lors de la comparaison des deux images.",
            "Pixel dunkler als dieser Wert werden beim Vergleich ignoriert.",
        ],
    ), // tip271
    (
        "linear_match",
        "high",
        [
            "Pixels brighter than this (bright stars) are ignored when comparing the two images.",
            "I pixel più luminosi di così (stelle luminose) vengono ignorati nel confronto.",
            "Los píxeles más brillantes que esto (estrellas brillantes) se ignoran al comparar.",
            "Les pixels plus lumineux (étoiles brillantes) sont ignorés lors de la comparaison.",
            "Pixel heller als dieser Wert (helle Sterne) werden beim Vergleich ignoriert.",
        ],
    ), // tip272
    (
        "hips_fetch",
        "hips",
        [
            "The sky survey to download for your field.",
            "La survey del cielo da scaricare per il tuo campo.",
            "El survey del cielo que se descarga para tu campo.",
            "Le relevé du ciel à télécharger pour votre champ.",
            "Das Himmels-Survey, das für das Feld heruntergeladen wird.",
        ],
    ), // tip273
    (
        "hips_fetch",
        "out",
        [
            "Where to save the downloaded image.",
            "Dove salvare l'immagine scaricata.",
            "Dónde guardar la imagen descargada.",
            "Où enregistrer l'image téléchargée.",
            "Wo das heruntergeladene Bild gespeichert wird.",
        ],
    ), // tip274
    (
        "icctool",
        "action",
        [
            "Assign only labels the image with a colour profile. Convert also changes the pixels so the colours look the same in the new profile.",
            "Assegna etichetta soltanto l'immagine con un profilo colore. Converti cambia anche i pixel perché i colori appaiano uguali nel nuovo profilo.",
            "Asignar solo etiqueta la imagen con un perfil de color. Convertir también cambia los píxeles para que los colores se vean igual en el nuevo perfil.",
            "Attribuer ne fait qu'étiqueter l'image avec un profil couleur. Convertir modifie aussi les pixels pour que les couleurs restent identiques dans le nouveau profil.",
            "Zuweisen kennzeichnet das Bild nur mit einem Farbprofil. Konvertieren ändert auch die Pixel, damit die Farben im neuen Profil gleich aussehen.",
        ],
    ), // tip275
    (
        "icctool",
        "profile",
        [
            "The colour profile to use. sRGB is right for screens and the web.",
            "Il profilo colore da usare. sRGB va bene per schermi e web.",
            "El perfil de color que se usa. sRGB es el adecuado para pantallas y web.",
            "Le profil couleur à utiliser. sRGB convient aux écrans et au web.",
            "Das zu verwendende Farbprofil. sRGB passt für Bildschirme und das Web.",
        ],
    ), // tip276
    (
        "icctool",
        "file",
        [
            "Your own colour profile file (.icc or .icm).",
            "Un tuo file di profilo colore (.icc o .icm).",
            "Tu propio archivo de perfil de color (.icc o .icm).",
            "Votre propre fichier de profil couleur (.icc ou .icm).",
            "Eine eigene Farbprofildatei (.icc oder .icm).",
        ],
    ), // tip277
    (
        "icctool",
        "intent",
        [
            "How colours that do not fit the new profile are handled. Perceptual is the safe choice for photos.",
            "Come vengono gestiti i colori che non rientrano nel nuovo profilo. Percettivo è la scelta sicura per le foto.",
            "Cómo se tratan los colores que no caben en el nuevo perfil. Perceptual es la opción segura para fotos.",
            "Traitement des couleurs qui ne tiennent pas dans le nouveau profil. Perceptif est le choix sûr pour les photos.",
            "Wie Farben behandelt werden, die nicht ins neue Profil passen. Perzeptiv ist die sichere Wahl für Fotos.",
        ],
    ), // tip278
    (
        "soft_proof",
        "working",
        [
            "The colour profile your image is in now.",
            "Il profilo colore in cui si trova ora la tua immagine.",
            "El perfil de color en que está ahora tu imagen.",
            "Le profil couleur actuel de votre image.",
            "Das Farbprofil, in dem das Bild jetzt vorliegt.",
        ],
    ), // tip279
    (
        "soft_proof",
        "display",
        [
            "The profile of your monitor. sRGB fits most monitors; Display P3 fits many wide-colour screens.",
            "Il profilo del tuo monitor. sRGB va bene per la maggior parte dei monitor; Display P3 per molti schermi a gamma ampia.",
            "El perfil de tu monitor. sRGB sirve para la mayoría; Display P3 para muchas pantallas de gama amplia.",
            "Le profil de votre écran. sRGB convient à la plupart ; Display P3 à beaucoup d'écrans à gamut large.",
            "Das Profil des Monitors. sRGB passt für die meisten; Display P3 für viele Bildschirme mit großem Farbraum.",
        ],
    ), // tip280
    (
        "soft_proof",
        "profile",
        [
            "The printer, paper or device you want to preview the image on.",
            "La stampante, carta o dispositivo su cui vuoi vedere in anteprima l'immagine.",
            "La impresora, papel o dispositivo en que quieres previsualizar la imagen.",
            "L'imprimante, le papier ou l'appareil sur lequel prévisualiser l'image.",
            "Drucker, Papier oder Gerät, auf dem das Bild vorab simuliert werden soll.",
        ],
    ), // tip281
    (
        "soft_proof",
        "intent",
        [
            "How colours that the device cannot show are handled. Perceptual squeezes all colours slightly; relative keeps the others exact and clips the rest.",
            "Come vengono gestiti i colori che il dispositivo non sa mostrare. Percettivo comprime un po' tutti i colori; relativo mantiene esatti gli altri e taglia i restanti.",
            "Cómo se tratan los colores que el dispositivo no puede mostrar. Perceptual comprime un poco todos; relativo mantiene exactos los demás y recorta el resto.",
            "Traitement des couleurs que l'appareil ne peut pas montrer. Perceptif comprime légèrement toutes les couleurs ; relatif garde les autres exactes et coupe le reste.",
            "Wie Farben behandelt werden, die das Gerät nicht zeigen kann. Perzeptiv staucht alle Farben leicht; relativ hält die anderen exakt und kappt den Rest.",
        ],
    ), // tip282
    (
        "soft_proof",
        "bpc",
        [
            "Matches the deepest black of your image to the deepest black of the paper or device, so shadows keep their detail.",
            "Fa corrispondere il nero più profondo dell'immagine a quello della carta o del dispositivo, così le ombre mantengono i dettagli.",
            "Hace coincidir el negro más profundo de la imagen con el del papel o dispositivo, así las sombras conservan el detalle.",
            "Fait correspondre le noir le plus profond de l'image à celui du papier ou de l'appareil : les ombres gardent leurs détails.",
            "Passt das tiefste Schwarz des Bildes an das von Papier oder Gerät an, damit Schatten ihre Details behalten.",
        ],
    ), // tip283
    (
        "soft_proof",
        "softproof",
        [
            "Shows the image as it would look on the chosen device.",
            "Mostra l'immagine come apparirebbe sul dispositivo scelto.",
            "Muestra la imagen como se vería en el dispositivo elegido.",
            "Montre l'image telle qu'elle apparaîtrait sur l'appareil choisi.",
            "Zeigt das Bild so, wie es auf dem gewählten Gerät aussähe.",
        ],
    ), // tip284
    (
        "soft_proof",
        "display_gamut",
        [
            "Marks in red the colours your monitor cannot show.",
            "Segna in rosso i colori che il tuo monitor non può mostrare.",
            "Marca en rojo los colores que tu monitor no puede mostrar.",
            "Marque en rouge les couleurs que votre écran ne peut pas afficher.",
            "Markiert rot die Farben, die der Monitor nicht zeigen kann.",
        ],
    ), // tip285
    (
        "soft_proof",
        "proof_gamut",
        [
            "Marks in blue the colours the chosen device cannot reproduce.",
            "Segna in blu i colori che il dispositivo scelto non può riprodurre.",
            "Marca en azul los colores que el dispositivo elegido no puede reproducir.",
            "Marque en bleu les couleurs que l'appareil choisi ne peut pas reproduire.",
            "Markiert blau die Farben, die das gewählte Gerät nicht wiedergeben kann.",
        ],
    ), // tip286
    (
        "cosmic_clarity",
        "mode",
        [
            "What the AI does: sharpen the details, reduce the noise, or both.",
            "Cosa fa l'AI: rende più nitidi i dettagli, riduce il rumore, o entrambe le cose.",
            "Qué hace la IA: enfoca los detalles, reduce el ruido, o ambas cosas.",
            "Ce que fait l'IA : accentue les détails, réduit le bruit, ou les deux.",
            "Was die KI macht: Details schärfen, Rauschen verringern oder beides.",
        ],
    ), // tip287
    (
        "cosmic_clarity",
        "sharpenmode",
        [
            "What gets sharpened: only the stars, only nebulae and galaxies, or both.",
            "Cosa viene reso nitido: solo le stelle, solo nebulose e galassie, o entrambe.",
            "Qué se enfoca: solo las estrellas, solo nebulosas y galaxias, o ambas.",
            "Ce qui est accentué : seulement les étoiles, seulement nébuleuses et galaxies, ou les deux.",
            "Was geschärft wird: nur Sterne, nur Nebel und Galaxien oder beides.",
        ],
    ), // tip288
    (
        "cosmic_clarity",
        "autopsf",
        [
            "Measures by itself how blurry the image is. Leave it on unless the image has no stars.",
            "Misura da solo quanto è sfocata l'immagine. Lascialo attivo, a meno che l'immagine non abbia stelle.",
            "Mide por sí solo cuánto está desenfocada la imagen. Déjalo activado salvo que la imagen no tenga estrellas.",
            "Mesure seul le flou de l'image. Laissez-le activé sauf si l'image n'a pas d'étoiles.",
            "Misst selbst, wie unscharf das Bild ist. Eingeschaltet lassen, außer das Bild hat keine Sterne.",
        ],
    ), // tip289
    (
        "cosmic_clarity",
        "psf",
        [
            "How blurry nebulae and galaxies are, in pixels, when the automatic measure is off. Use roughly the size of a small star.",
            "Quanto sono sfocate nebulose e galassie, in pixel, quando la misura automatica è spenta. Usa più o meno la dimensione di una stellina.",
            "Cuánto están desenfocadas nebulosas y galaxias, en píxeles, cuando la medida automática está desactivada. Usa más o menos el tamaño de una estrella pequeña.",
            "Flou des nébuleuses et galaxies, en pixels, quand la mesure automatique est désactivée. Utilisez à peu près la taille d'une petite étoile.",
            "Unschärfe von Nebeln und Galaxien in Pixeln, wenn die automatische Messung aus ist. Etwa die Größe eines kleinen Sterns verwenden.",
        ],
    ), // tip290
    (
        "cosmic_clarity",
        "stellar",
        [
            "How much the stars are sharpened. 0 leaves them as they are.",
            "Quanto vengono rese nitide le stelle. 0 le lascia come sono.",
            "Cuánto se enfocan las estrellas. 0 las deja igual.",
            "Accentuation des étoiles. 0 les laisse telles quelles.",
            "Wie stark die Sterne geschärft werden. 0 lässt sie unverändert.",
        ],
    ), // tip291
    (
        "cosmic_clarity",
        "nonstellar",
        [
            "How much nebulae and galaxies are sharpened. 0 leaves them as they are.",
            "Quanto vengono rese nitide nebulose e galassie. 0 le lascia come sono.",
            "Cuánto se enfocan nebulosas y galaxias. 0 las deja igual.",
            "Accentuation des nébuleuses et galaxies. 0 les laisse telles quelles.",
            "Wie stark Nebel und Galaxien geschärft werden. 0 lässt sie unverändert.",
        ],
    ), // tip292
    (
        "cosmic_clarity",
        "separate_sharpen",
        [
            "Sharpens red, green and blue one at a time. Can help when the colours are not perfectly aligned.",
            "Rende nitidi rosso, verde e blu uno alla volta. Può aiutare quando i colori non sono perfettamente allineati.",
            "Enfoca rojo, verde y azul por separado. Puede ayudar cuando los colores no están bien alineados.",
            "Accentue rouge, vert et bleu séparément. Utile quand les couleurs ne sont pas parfaitement alignées.",
            "Schärft Rot, Grün und Blau einzeln. Kann helfen, wenn die Farben nicht genau übereinanderliegen.",
        ],
    ), // tip293
    (
        "cosmic_clarity",
        "stellarcorrect",
        [
            "Fixes stretched or misshapen stars (for example in the corners) before sharpening, or only fixes them without sharpening.",
            "Corregge le stelle allungate o deformate (per esempio negli angoli) prima di renderle nitide, oppure solo le corregge senza renderle nitide.",
            "Corrige estrellas alargadas o deformadas (por ejemplo en las esquinas) antes de enfocar, o solo las corrige sin enfocar.",
            "Corrige les étoiles allongées ou déformées (par exemple dans les coins) avant l'accentuation, ou seulement les corrige sans accentuer.",
            "Korrigiert verzogene oder verformte Sterne (zum Beispiel in den Ecken) vor dem Schärfen oder nur ohne Schärfen.",
        ],
    ), // tip294
    (
        "cosmic_clarity",
        "luma",
        [
            "How much grainy noise is removed. 0 removes none.",
            "Quanto rumore granuloso viene tolto. 0 non ne toglie.",
            "Cuánto ruido granulado se quita. 0 no quita nada.",
            "Quantité de bruit granuleux retirée. 0 n'en retire pas.",
            "Wie viel körniges Rauschen entfernt wird. 0 entfernt keines.",
        ],
    ), // tip295
    (
        "cosmic_clarity",
        "color",
        [
            "How much coloured speckle noise is removed. 0 removes none.",
            "Quanto rumore a puntini colorati viene tolto. 0 non ne toglie.",
            "Cuánto ruido de puntos de color se quita. 0 no quita nada.",
            "Quantité de bruit coloré en points retirée. 0 n'en retire pas.",
            "Wie viel buntes Punktrauschen entfernt wird. 0 entfernt keines.",
        ],
    ), // tip296
    (
        "cosmic_clarity",
        "denoisemode",
        [
            "Full cleans both grain and colour speckles; Luminance only cleans the grain and leaves colours untouched.",
            "Completo pulisce sia la grana sia i puntini colorati; Solo luminanza pulisce la grana e non tocca i colori.",
            "Completo limpia el grano y los puntos de color; Solo luminancia limpia el grano y no toca los colores.",
            "Complet nettoie le grain et les points colorés ; Luminance seule nettoie le grain sans toucher aux couleurs.",
            "Vollständig entfernt Körnung und Farbpunkte; Nur Luminanz entfernt die Körnung und lässt die Farben unverändert.",
        ],
    ), // tip297
    (
        "cosmic_clarity",
        "separate_denoise",
        [
            "Cleans red, green and blue one at a time.",
            "Pulisce rosso, verde e blu uno alla volta.",
            "Limpia rojo, verde y azul por separado.",
            "Nettoie rouge, vert et bleu séparément.",
            "Bereinigt Rot, Grün und Blau einzeln.",
        ],
    ), // tip298
    (
        "cosmic_clarity",
        "tempstretch",
        [
            "Turn on if your image is still dark (not yet stretched). It is brightened for the AI and then returned to dark.",
            "Attivalo se l'immagine è ancora scura (non ancora stirata). Viene schiarita per l'AI e poi riportata scura.",
            "Actívalo si la imagen aún está oscura (sin estirar). Se aclara para la IA y luego vuelve a quedar oscura.",
            "Activez-le si l'image est encore sombre (pas encore étirée). Elle est éclaircie pour l'IA puis rendue sombre à nouveau.",
            "Einschalten, wenn das Bild noch dunkel (ungestreckt) ist. Es wird für die KI aufgehellt und danach wieder dunkel.",
        ],
    ), // tip299
    (
        "cosmic_clarity",
        "scale",
        [
            "How many times bigger the image becomes.",
            "Di quante volte viene ingrandita l'immagine.",
            "Cuántas veces más grande queda la imagen.",
            "Nombre de fois que l'image est agrandie.",
            "Um wie viel das Bild vergrößert wird.",
        ],
    ), // tip300
    (
        "cosmic_clarity",
        "satmode",
        [
            "Removes satellite trails from the colour image or from its brightness only.",
            "Toglie le scie dei satelliti dall'immagine a colori o solo dalla sua luminosità.",
            "Quita los rastros de satélites de la imagen en color o solo de su brillo.",
            "Retire les traînées de satellites de l'image couleur ou seulement de sa luminosité.",
            "Entfernt Satellitenspuren aus dem Farbbild oder nur aus seiner Helligkeit.",
        ],
    ), // tip301
    (
        "cosmic_clarity",
        "sat_clip",
        [
            "Turns the trail black, so stacking will throw it away. Use it on single frames before stacking.",
            "Rende nera la scia, così l'integrazione la scarterà. Usalo sui singoli scatti prima dell'integrazione.",
            "Vuelve negro el rastro, así el apilado lo descartará. Úsalo en tomas sueltas antes de apilar.",
            "Rend la traînée noire pour que l'empilement l'écarte. À utiliser sur les poses avant l'empilement.",
            "Macht die Spur schwarz, damit das Stacking sie verwirft. Auf Einzelbildern vor dem Stacking verwenden.",
        ],
    ), // tip302
    (
        "cosmic_clarity",
        "sat_sensitivity",
        [
            "How much of the trail is turned black. Lower values remove more of it.",
            "Quanta parte della scia diventa nera. Valori più bassi ne tolgono di più.",
            "Cuánta parte del rastro pasa a negro. Valores más bajos quitan más.",
            "Part de la traînée rendue noire. Plus bas en retire davantage.",
            "Wie viel von der Spur schwarz wird. Niedrigere Werte entfernen mehr.",
        ],
    ), // tip303
    (
        "cosmic_clarity",
        "starmode",
        [
            "How stars are separated. Use Unscreen on bright (stretched) images and Additive on dark (not stretched) ones.",
            "Come vengono separate le stelle. Usa Unscreen sulle immagini schiarite (stirate) e Additivo su quelle ancora scure.",
            "Cómo se separan las estrellas. Usa Unscreen en imágenes aclaradas (estiradas) y Aditivo en las aún oscuras.",
            "Façon de séparer les étoiles. Unscreen pour les images éclaircies (étirées), Additif pour celles encore sombres.",
            "Wie Sterne getrennt werden. Unscreen für aufgehellte (gestreckte) Bilder, Additiv für noch dunkle.",
        ],
    ), // tip304
    (
        "cosmic_clarity",
        "processing",
        [
            "How a colour image is fed to the AI. The default works well for most images.",
            "Come un'immagine a colori viene passata all'AI. Il valore predefinito va bene per quasi tutte le immagini.",
            "Cómo se pasa una imagen en color a la IA. El valor predeterminado sirve para casi todas.",
            "Façon de transmettre une image couleur à l'IA. La valeur par défaut convient presque toujours.",
            "Wie ein Farbbild an die KI übergeben wird. Der Standard passt für die meisten Bilder.",
        ],
    ), // tip305
    (
        "cosmic_clarity",
        "gpu",
        [
            "Uses the graphics card, which is much faster. Turn it off if you get errors.",
            "Usa la scheda video, molto più veloce. Spegnilo se ricevi errori.",
            "Usa la tarjeta gráfica, que es mucho más rápida. Desactívalo si aparecen errores.",
            "Utilise la carte graphique, beaucoup plus rapide. Désactivez-le en cas d'erreurs.",
            "Nutzt die Grafikkarte, viel schneller. Bei Fehlern ausschalten.",
        ],
    ), // tip306
    (
        "graxpert",
        "denoise",
        [
            "Reduces noise instead of removing the sky gradient.",
            "Riduce il rumore invece di togliere il gradiente del cielo.",
            "Reduce el ruido en lugar de quitar el gradiente del cielo.",
            "Réduit le bruit au lieu de retirer le gradient du ciel.",
            "Verringert das Rauschen, statt den Himmelsverlauf zu entfernen.",
        ],
    ), // tip307
    (
        "graxpert",
        "smoothing",
        [
            "How smooth the removed gradient is. Higher values remove only broad gradients and keep more nebula.",
            "Quanto è morbido il gradiente tolto. Valori più alti tolgono solo gradienti larghi e conservano più nebulosa.",
            "Qué tan suave es el gradiente que se quita. Valores más altos quitan solo gradientes amplios y conservan más nebulosa.",
            "Douceur du gradient retiré. Plus haut ne retire que les gradients larges et garde plus de nébuleuse.",
            "Wie glatt der entfernte Verlauf ist. Höhere Werte entfernen nur breite Verläufe und erhalten mehr Nebel.",
        ],
    ), // tip308
    (
        "graxpert",
        "strength",
        [
            "How much noise is removed. Too much can make the image look plastic.",
            "Quanto rumore viene tolto. Troppo può dare un aspetto plastico.",
            "Cuánto ruido se quita. Demasiado puede dar un aspecto de plástico.",
            "Quantité de bruit retirée. Trop peut donner un aspect plastique.",
            "Wie viel Rauschen entfernt wird. Zu viel lässt das Bild künstlich wirken.",
        ],
    ), // tip309
    (
        "graxpert",
        "ai_version",
        [
            "Which AI model to use. The latest is usually the best.",
            "Quale modello AI usare. Il più recente di solito è il migliore.",
            "Qué modelo de IA usar. El más reciente suele ser el mejor.",
            "Modèle d'IA à utiliser. Le plus récent est en général le meilleur.",
            "Welches KI-Modell verwendet wird. Das neueste ist meist das beste.",
        ],
    ), // tip310
    (
        "graxpert",
        "gpu",
        [
            "Uses the graphics card, which is much faster. If it fails, the processor is used instead.",
            "Usa la scheda video, molto più veloce. Se non funziona viene usato il processore.",
            "Usa la tarjeta gráfica, que es mucho más rápida. Si falla, se usa el procesador.",
            "Utilise la carte graphique, beaucoup plus rapide. En cas d'échec, le processeur est utilisé.",
            "Nutzt die Grafikkarte, viel schneller. Bei einem Fehler wird der Prozessor verwendet.",
        ],
    ), // tip311
    (
        "starnet",
        "linear",
        [
            "Turn on if your image is still dark (not yet stretched). It is brightened for StarNet and then returned to dark.",
            "Attivalo se l'immagine è ancora scura (non ancora stirata). Viene schiarita per StarNet e poi riportata scura.",
            "Actívalo si la imagen aún está oscura (sin estirar). Se aclara para StarNet y luego vuelve a quedar oscura.",
            "Activez-le si l'image est encore sombre (pas encore étirée). Elle est éclaircie pour StarNet puis rendue sombre à nouveau.",
            "Einschalten, wenn das Bild noch dunkel (ungestreckt) ist. Es wird für StarNet aufgehellt und danach wieder dunkel.",
        ],
    ), // tip312
    (
        "starnet",
        "mask",
        [
            "Also opens the removed stars as a separate image, so you can put them back later.",
            "Apre anche le stelle tolte come immagine separata, per poterle rimettere dopo.",
            "Abre también las estrellas quitadas como imagen aparte, para poder volver a añadirlas después.",
            "Ouvre aussi les étoiles retirées dans une image à part, pour les remettre plus tard.",
            "Öffnet die entfernten Sterne zusätzlich als eigenes Bild, um sie später wieder einzufügen.",
        ],
    ), // tip313
    (
        "starnet",
        "gpu",
        [
            "Uses the graphics card, which is much faster, if you have a compatible one.",
            "Usa la scheda video, molto più veloce, se ne hai una compatibile.",
            "Usa la tarjeta gráfica, mucho más rápida, si tienes una compatible.",
            "Utilise la carte graphique, beaucoup plus rapide, si elle est compatible.",
            "Nutzt die Grafikkarte, viel schneller, falls eine kompatible vorhanden ist.",
        ],
    ), // tip314
    (
        "starnet",
        "stride",
        [
            "The image is processed in pieces of this size. The default is fine; smaller can be slower.",
            "L'immagine viene elaborata a pezzi di questa dimensione. Il valore predefinito va bene; più piccolo può essere più lento.",
            "La imagen se procesa en trozos de este tamaño. El valor predeterminado sirve; más pequeño puede ser más lento.",
            "L'image est traitée par morceaux de cette taille. La valeur par défaut convient ; plus petit peut être plus lent.",
            "Das Bild wird in Stücken dieser Größe verarbeitet. Der Standard passt; kleiner kann langsamer sein.",
        ],
    ), // tip315
    (
        "rar",
        "model",
        [
            "The AI model file. It is downloaded the first time.",
            "Il file del modello AI. Viene scaricato la prima volta.",
            "El archivo del modelo de IA. Se descarga la primera vez.",
            "Le fichier du modèle d'IA. Il est téléchargé la première fois.",
            "Die KI-Modelldatei. Sie wird beim ersten Mal heruntergeladen.",
        ],
    ), // tip316
    (
        "rar",
        "patch",
        [
            "The image is processed in pieces of this size. The default is fine.",
            "L'immagine viene elaborata a pezzi di questa dimensione. Il valore predefinito va bene.",
            "La imagen se procesa en trozos de este tamaño. El valor predeterminado sirve.",
            "L'image est traitée par morceaux de cette taille. La valeur par défaut convient.",
            "Das Bild wird in Stücken dieser Größe verarbeitet. Der Standard passt.",
        ],
    ), // tip317
    (
        "rar",
        "overlap",
        [
            "How much the pieces overlap. More overlap hides the joins but takes longer.",
            "Quanto si sovrappongono i pezzi. Più sovrapposizione nasconde le giunture ma richiede più tempo.",
            "Cuánto se solapan los trozos. Más solapamiento oculta las uniones pero tarda más.",
            "Chevauchement des morceaux. Plus de chevauchement cache les raccords mais prend plus de temps.",
            "Wie stark sich die Stücke überlappen. Mehr Überlappung verbirgt Nahtstellen, dauert aber länger.",
        ],
    ), // tip318
    (
        "rar",
        "provider",
        [
            "Where the AI runs: the graphics card is faster, the processor always works.",
            "Dove gira l'AI: la scheda video è più veloce, il processore funziona sempre.",
            "Dónde se ejecuta la IA: la tarjeta gráfica es más rápida, el procesador siempre funciona.",
            "Où tourne l'IA : la carte graphique est plus rapide, le processeur fonctionne toujours.",
            "Wo die KI läuft: die Grafikkarte ist schneller, der Prozessor funktioniert immer.",
        ],
    ), // tip319
    (
        "rcastro",
        "auto_nsr",
        [
            "Measures by itself how blurry the image is, using its stars. Turn it off only for images without stars and set the size below.",
            "Misura da solo quanto è sfocata l'immagine usando le sue stelle. Spegnilo solo per immagini senza stelle e imposta la dimensione qui sotto.",
            "Mide por sí solo cuánto está desenfocada la imagen usando sus estrellas. Desactívalo solo en imágenes sin estrellas y ajusta el tamaño de abajo.",
            "Mesure seul le flou de l'image à partir de ses étoiles. Désactivez-le seulement pour les images sans étoiles et réglez la taille ci-dessous.",
            "Misst die Unschärfe selbst anhand der Sterne. Nur bei Bildern ohne Sterne ausschalten und die Größe unten einstellen.",
        ],
    ), // tip320
    (
        "rcastro",
        "nonstellar_psf",
        [
            "How blurry the image is, in pixels, when the automatic measure is off. Use roughly the size of a small star.",
            "Quanto è sfocata l'immagine, in pixel, quando la misura automatica è spenta. Usa più o meno la dimensione di una stellina.",
            "Cuánto está desenfocada la imagen, en píxeles, cuando la medida automática está desactivada. Usa más o menos el tamaño de una estrella pequeña.",
            "Flou de l'image en pixels quand la mesure automatique est désactivée. Utilisez à peu près la taille d'une petite étoile.",
            "Unschärfe des Bildes in Pixeln, wenn die automatische Messung aus ist. Etwa die Größe eines kleinen Sterns verwenden.",
        ],
    ), // tip321
    (
        "rcastro",
        "unscreen",
        [
            "How the stars image is made. On: to put the stars back with Screen blending (usual for stretched images). Off: to add them back simply.",
            "Come viene creata l'immagine delle stelle. Attivo: per rimetterle con la fusione Screen (abituale per immagini stirate). Spento: per sommarle semplicemente.",
            "Cómo se crea la imagen de las estrellas. Activado: para volver a ponerlas con fusión Screen (habitual en imágenes estiradas). Desactivado: para sumarlas simplemente.",
            "Façon de créer l'image des étoiles. Activé : pour les remettre en fusion Screen (habituel pour les images étirées). Désactivé : pour les ajouter simplement.",
            "Wie das Sternbild erstellt wird. An: zum Zurücksetzen mit Screen-Überblendung (üblich bei gestreckten Bildern). Aus: zum einfachen Addieren.",
        ],
    ), // tip322
    (
        "rcastro",
        "overlap",
        [
            "How much the pieces the image is split into overlap. More hides the joins but takes longer.",
            "Quanto si sovrappongono i pezzi in cui viene divisa l'immagine. Di più nasconde le giunture ma richiede più tempo.",
            "Cuánto se solapan los trozos en que se divide la imagen. Más oculta las uniones pero tarda más.",
            "Chevauchement des morceaux de l'image. Plus cache les raccords mais prend plus de temps.",
            "Wie stark sich die Bildstücke überlappen. Mehr verbirgt Nahtstellen, dauert aber länger.",
        ],
    ), // tip323
    (
        "rcastro",
        "mode",
        [
            "Simple: one slider for all the noise. The other modes give separate sliders for grain and colour noise, or for fine and blotchy noise.",
            "Semplice: un solo cursore per tutto il rumore. Le altre modalità danno cursori separati per grana e rumore colorato, o per rumore fine e a chiazze.",
            "Simple: un solo control para todo el ruido. Los otros modos dan controles separados para grano y ruido de color, o para ruido fino y en manchas.",
            "Simple : un seul curseur pour tout le bruit. Les autres modes donnent des curseurs séparés pour le grain et le bruit coloré, ou pour le bruit fin et en taches.",
            "Einfach: ein Regler für das ganze Rauschen. Die anderen Modi bieten getrennte Regler für Körnung und Farbrauschen oder für feines und fleckiges Rauschen.",
        ],
    ), // tip324
    (
        "rcastro",
        "frequency_scale",
        [
            "The size, in pixels, that separates fine noise from blotchy noise.",
            "La dimensione, in pixel, che separa il rumore fine da quello a chiazze.",
            "El tamaño, en píxeles, que separa el ruido fino del ruido en manchas.",
            "La taille en pixels qui sépare le bruit fin du bruit en taches.",
            "Die Größe in Pixeln, die feines von fleckigem Rauschen trennt.",
        ],
    ), // tip325
    (
        "rgbcomp",
        "red",
        [
            "The black-and-white image shot with the red filter.",
            "L'immagine in bianco e nero ripresa con il filtro rosso.",
            "La imagen en blanco y negro tomada con el filtro rojo.",
            "L'image en noir et blanc prise avec le filtre rouge.",
            "Das Schwarzweißbild, aufgenommen mit dem Rotfilter.",
        ],
    ), // tip326
    (
        "rgbcomp",
        "green",
        [
            "The black-and-white image shot with the green filter.",
            "L'immagine in bianco e nero ripresa con il filtro verde.",
            "La imagen en blanco y negro tomada con el filtro verde.",
            "L'image en noir et blanc prise avec le filtre vert.",
            "Das Schwarzweißbild, aufgenommen mit dem Grünfilter.",
        ],
    ), // tip327
    (
        "rgbcomp",
        "blue",
        [
            "The black-and-white image shot with the blue filter.",
            "L'immagine in bianco e nero ripresa con il filtro blu.",
            "La imagen en blanco y negro tomada con el filtro azul.",
            "L'image en noir et blanc prise avec le filtre bleu.",
            "Das Schwarzweißbild, aufgenommen mit dem Blaufilter.",
        ],
    ), // tip328
    (
        "rgbcomp",
        "out",
        [
            "Name of the colour image to create. Leave empty for composed_rgb.",
            "Nome dell'immagine a colori da creare. Lascia vuoto per composed_rgb.",
            "Nombre de la imagen en color que se crea. Déjalo vacío para composed_rgb.",
            "Nom de l'image couleur à créer. Laissez vide pour composed_rgb.",
            "Name des zu erstellenden Farbbildes. Leer lassen für composed_rgb.",
        ],
    ), // tip329
    (
        "align_views",
        "file",
        [
            "The image the others are lined up to.",
            "L'immagine su cui vengono allineate le altre.",
            "La imagen con la que se alinean las demás.",
            "L'image sur laquelle les autres sont alignées.",
            "Das Bild, an dem die anderen ausgerichtet werden.",
        ],
    ), // tip330
    (
        "align_views",
        "rotation",
        [
            "Allows turning the image to line it up. Leave it on unless the images are only shifted.",
            "Permette di ruotare l'immagine per allinearla. Lascialo attivo, a meno che le immagini siano solo spostate.",
            "Permite girar la imagen para alinearla. Déjalo activado salvo que las imágenes solo estén desplazadas.",
            "Autorise la rotation pour aligner l'image. Laissez-le activé sauf si les images sont seulement décalées.",
            "Erlaubt das Drehen zum Ausrichten. Eingeschaltet lassen, außer die Bilder sind nur verschoben.",
        ],
    ), // tip331
    (
        "align_views",
        "scale",
        [
            "Allows resizing the image to line it up, when the two were shot with different equipment.",
            "Permette di ridimensionare l'immagine per allinearla, quando le due sono state riprese con strumenti diversi.",
            "Permite cambiar el tamaño de la imagen para alinearla, cuando se tomaron con equipos distintos.",
            "Autorise le redimensionnement pour aligner l'image, si les deux ont été prises avec un matériel différent.",
            "Erlaubt das Skalieren zum Ausrichten, wenn die Bilder mit unterschiedlicher Ausrüstung entstanden.",
        ],
    ), // tip332
    (
        "align_views",
        "sigma",
        [
            "How bright a star must be to be used for lining up. Lower finds more stars.",
            "Quanto deve essere luminosa una stella per essere usata nell'allineamento. Più basso trova più stelle.",
            "Qué tan brillante debe ser una estrella para usarla al alinear. Más bajo encuentra más estrellas.",
            "Luminosité minimale d'une étoile pour l'alignement. Plus bas en trouve davantage.",
            "Wie hell ein Stern für die Ausrichtung sein muss. Niedriger findet mehr Sterne.",
        ],
    ), // tip333
    (
        "linear_fit",
        "channel",
        [
            "The colour the other two are matched to.",
            "Il colore a cui vengono adattati gli altri due.",
            "El color al que se igualan los otros dos.",
            "La couleur sur laquelle les deux autres sont alignées.",
            "Die Farbe, an die die anderen beiden angeglichen werden.",
        ],
    ), // tip334
    (
        "linear_fit",
        "rescale",
        [
            "After matching, brings the result back into the normal range.",
            "Dopo l'adattamento riporta il risultato nell'intervallo normale.",
            "Tras igualar, devuelve el resultado al rango normal.",
            "Après l'alignement, ramène le résultat dans la plage normale.",
            "Bringt das Ergebnis nach dem Angleichen in den normalen Bereich zurück.",
        ],
    ), // tip335
    (
        "linear_fit",
        "ref",
        [
            "An image file to match to. Leave empty to use one of the colours of this image.",
            "Un file immagine a cui adattarsi. Lascia vuoto per usare uno dei colori di questa immagine.",
            "Un archivo de imagen al que igualar. Déjalo vacío para usar uno de los colores de esta imagen.",
            "Un fichier image de référence. Laissez vide pour utiliser une des couleurs de cette image.",
            "Eine Bilddatei als Vorlage. Leer lassen, um eine Farbe dieses Bildes zu nehmen.",
        ],
    ), // tip336
    (
        "extract_luminance",
        "method",
        [
            "How the brightness is computed from the colours. The default suits most images.",
            "Come si calcola la luminosità dai colori. Il valore predefinito va bene quasi sempre.",
            "Cómo se calcula el brillo a partir de los colores. El valor predeterminado sirve casi siempre.",
            "Façon de calculer la luminosité à partir des couleurs. La valeur par défaut convient presque toujours.",
            "Wie die Helligkeit aus den Farben berechnet wird. Der Standard passt fast immer.",
        ],
    ), // tip337
    (
        "recombine_luminance",
        "file",
        [
            "The detailed black-and-white image (luminance) to put into the colour image.",
            "L'immagine in bianco e nero dettagliata (luminanza) da inserire nell'immagine a colori.",
            "La imagen en blanco y negro detallada (luminancia) que se pone en la imagen en color.",
            "L'image noir et blanc détaillée (luminance) à intégrer dans l'image couleur.",
            "Das detaillierte Schwarzweißbild (Luminanz), das ins Farbbild eingesetzt wird.",
        ],
    ), // tip338
    (
        "recombine_luminance",
        "colorspace",
        [
            "How brightness and colour are separated. CIE L*a*b* usually keeps the colours most natural.",
            "Come vengono separate luminosità e colore. CIE L*a*b* di solito mantiene i colori più naturali.",
            "Cómo se separan brillo y color. CIE L*a*b* suele mantener los colores más naturales.",
            "Façon de séparer luminosité et couleur. CIE L*a*b* garde en général les couleurs les plus naturelles.",
            "Wie Helligkeit und Farbe getrennt werden. CIE L*a*b* erhält die Farben meist am natürlichsten.",
        ],
    ), // tip339
    (
        "recombine_luminance",
        "blend",
        [
            "How much of the new brightness is used. 1 uses all of it.",
            "Quanta parte della nuova luminosità viene usata. 1 la usa tutta.",
            "Cuánto del nuevo brillo se usa. 1 lo usa todo.",
            "Part de la nouvelle luminosité utilisée. 1 l'utilise entièrement.",
            "Wie viel von der neuen Helligkeit verwendet wird. 1 nimmt alles.",
        ],
    ), // tip340
    (
        "star_recomposition",
        "sp",
        [
            "The star brightness that gets the most boost.",
            "La luminosità delle stelle che viene schiarita di più.",
            "El brillo de estrella que más se aclara.",
            "La luminosité d'étoile la plus éclaircie.",
            "Die Sternhelligkeit, die am stärksten angehoben wird.",
        ],
    ), // tip341
    (
        "star_recomposition",
        "blend",
        [
            "Screen puts the stars back without burning out the bright ones; Add simply adds their light.",
            "Screen rimette le stelle senza bruciare quelle luminose; Aggiungi somma semplicemente la loro luce.",
            "Screen vuelve a poner las estrellas sin quemar las brillantes; Sumar añade simplemente su luz.",
            "Screen remet les étoiles sans brûler les plus brillantes ; Ajouter additionne simplement leur lumière.",
            "Screen setzt die Sterne ein, ohne helle auszubrennen; Addieren fügt ihr Licht einfach hinzu.",
        ],
    ), // tip342
    (
        "star_recomposition",
        "ratio",
        [
            "How strong the stars are when put back. 1 is full strength.",
            "Quanto sono forti le stelle rimesse. 1 è la forza piena.",
            "Qué tan fuertes quedan las estrellas. 1 es la fuerza total.",
            "Intensité des étoiles remises. 1 est la force maximale.",
            "Wie stark die eingesetzten Sterne sind. 1 ist volle Stärke.",
        ],
    ), // tip343
    (
        "blend",
        "file",
        [
            "The image placed on top of this one.",
            "L'immagine messa sopra a questa.",
            "La imagen que se coloca encima de esta.",
            "L'image placée par-dessus celle-ci.",
            "Das Bild, das über dieses gelegt wird.",
        ],
    ), // tip344
    (
        "blend",
        "mode",
        [
            "How the two images are combined (like the layer modes of photo editors).",
            "Come vengono combinate le due immagini (come le modalità dei livelli nei programmi di fotoritocco).",
            "Cómo se combinan las dos imágenes (como los modos de capa de los editores de fotos).",
            "Façon de combiner les deux images (comme les modes de calque des logiciels photo).",
            "Wie die beiden Bilder kombiniert werden (wie Ebenenmodi in Bildbearbeitungen).",
        ],
    ), // tip345
    (
        "blend",
        "opacity",
        [
            "How visible the top image is. 1 is fully visible.",
            "Quanto è visibile l'immagine sopra. 1 è del tutto visibile.",
            "Qué tan visible es la imagen de arriba. 1 es totalmente visible.",
            "Visibilité de l'image du dessus. 1 est entièrement visible.",
            "Wie sichtbar das obere Bild ist. 1 ist voll sichtbar.",
        ],
    ), // tip346
    (
        "blend",
        "low",
        [
            "Only parts brighter than this are blended.",
            "Vengono fusi solo i punti più luminosi di così.",
            "Solo se fusionan las partes más brillantes que esto.",
            "Seules les parties plus lumineuses sont fusionnées.",
            "Nur Bereiche heller als dieser Wert werden überblendet.",
        ],
    ), // tip347
    (
        "blend",
        "high",
        [
            "Only parts darker than this are blended.",
            "Vengono fusi solo i punti più scuri di così.",
            "Solo se fusionan las partes más oscuras que esto.",
            "Seules les parties plus sombres sont fusionnées.",
            "Nur Bereiche dunkler als dieser Wert werden überblendet.",
        ],
    ), // tip348
    (
        "blend",
        "feather",
        [
            "How softly the blend fades at the brightness limits.",
            "Quanto dolcemente la fusione sfuma ai limiti di luminosità.",
            "Con qué suavidad se desvanece la fusión en los límites de brillo.",
            "Douceur de la transition aux limites de luminosité.",
            "Wie weich die Überblendung an den Helligkeitsgrenzen ausläuft.",
        ],
    ), // tip349
    (
        "blend",
        "channel",
        [
            "Limits the blend to one colour only.",
            "Limita la fusione a un solo colore.",
            "Limita la fusión a un solo color.",
            "Limite la fusion à une seule couleur.",
            "Beschränkt die Überblendung auf eine Farbe.",
        ],
    ), // tip350
    (
        "perfectpalette",
        "ha",
        [
            "The black-and-white image shot with the Ha (hydrogen) filter.",
            "L'immagine in bianco e nero ripresa con il filtro Ha (idrogeno).",
            "La imagen en blanco y negro tomada con el filtro Ha (hidrógeno).",
            "L'image noir et blanc prise avec le filtre Ha (hydrogène).",
            "Das Schwarzweißbild mit dem Ha-Filter (Wasserstoff).",
        ],
    ), // tip351
    (
        "perfectpalette",
        "oiii",
        [
            "The black-and-white image shot with the OIII (oxygen) filter.",
            "L'immagine in bianco e nero ripresa con il filtro OIII (ossigeno).",
            "La imagen en blanco y negro tomada con el filtro OIII (oxígeno).",
            "L'image noir et blanc prise avec le filtre OIII (oxygène).",
            "Das Schwarzweißbild mit dem OIII-Filter (Sauerstoff).",
        ],
    ), // tip352
    (
        "perfectpalette",
        "sii",
        [
            "The black-and-white image shot with the SII (sulphur) filter.",
            "L'immagine in bianco e nero ripresa con il filtro SII (zolfo).",
            "La imagen en blanco y negro tomada con el filtro SII (azufre).",
            "L'image noir et blanc prise avec le filtre SII (soufre).",
            "Das Schwarzweißbild mit dem SII-Filter (Schwefel).",
        ],
    ), // tip353
    (
        "perfectpalette",
        "osc1",
        [
            "A colour camera image shot with a dual-band filter, where red holds the Ha light.",
            "Un'immagine della camera a colori ripresa con un filtro dual-band, dove il rosso contiene la luce Ha.",
            "Una imagen de cámara en color tomada con un filtro de doble banda, donde el rojo contiene la luz Ha.",
            "Une image de caméra couleur prise avec un filtre bi-bande, où le rouge contient la lumière Ha.",
            "Ein Farbkamerabild mit Dualbandfilter, bei dem Rot das Ha-Licht enthält.",
        ],
    ), // tip354
    (
        "perfectpalette",
        "osc2",
        [
            "A second colour camera image, where red holds the SII light.",
            "Una seconda immagine della camera a colori, dove il rosso contiene la luce SII.",
            "Una segunda imagen de cámara en color, donde el rojo contiene la luz SII.",
            "Une seconde image de caméra couleur, où le rouge contient la lumière SII.",
            "Ein zweites Farbkamerabild, bei dem Rot das SII-Licht enthält.",
        ],
    ), // tip355
    (
        "perfectpalette",
        "palette",
        [
            "Which colour each filter becomes. Click the previews to compare.",
            "Quale colore diventa ogni filtro. Clicca le anteprime per confrontarle.",
            "Qué color toma cada filtro. Haz clic en las vistas previas para compararlas.",
            "Couleur attribuée à chaque filtre. Cliquez sur les aperçus pour comparer.",
            "Welche Farbe jeder Filter erhält. Zum Vergleichen auf die Vorschauen klicken.",
        ],
    ), // tip356
    (
        "perfectpalette",
        "hafactor",
        [
            "How strong the Ha light is in the result.",
            "Quanto è forte la luce Ha nel risultato.",
            "Qué tan fuerte es la luz Ha en el resultado.",
            "Force de la lumière Ha dans le résultat.",
            "Wie stark das Ha-Licht im Ergebnis ist.",
        ],
    ), // tip357
    (
        "perfectpalette",
        "oiiifactor",
        [
            "How strong the OIII light is in the result.",
            "Quanto è forte la luce OIII nel risultato.",
            "Qué tan fuerte es la luz OIII en el resultado.",
            "Force de la lumière OIII dans le résultat.",
            "Wie stark das OIII-Licht im Ergebnis ist.",
        ],
    ), // tip358
    (
        "perfectpalette",
        "siifactor",
        [
            "How strong the SII light is in the result.",
            "Quanto è forte la luce SII nel risultato.",
            "Qué tan fuerte es la luz SII en el resultado.",
            "Force de la lumière SII dans le résultat.",
            "Wie stark das SII-Licht im Ergebnis ist.",
        ],
    ), // tip359
    (
        "perfectpalette",
        "stretch",
        [
            "Brightens each filter image to the same level first, so no colour dominates.",
            "Prima schiarisce ogni immagine dei filtri allo stesso livello, così nessun colore domina.",
            "Primero aclara cada imagen de filtro al mismo nivel, para que ningún color domine.",
            "Éclaircit d'abord chaque image de filtre au même niveau, pour qu'aucune couleur ne domine.",
            "Hellt zuerst jedes Filterbild auf das gleiche Niveau auf, damit keine Farbe dominiert.",
        ],
    ), // tip360
    (
        "perfectpalette",
        "target",
        [
            "How bright each filter image becomes before combining.",
            "Quanto diventa luminosa ogni immagine dei filtri prima di combinarle.",
            "Qué tan brillante queda cada imagen de filtro antes de combinarlas.",
            "Luminosité de chaque image de filtre avant la combinaison.",
            "Wie hell jedes Filterbild vor dem Kombinieren wird.",
        ],
    ), // tip361
    (
        "debayer",
        "pattern",
        [
            "The colour layout of your camera sensor. Leave it on the detected one unless colours come out wrong.",
            "La disposizione dei colori del sensore della camera. Lascia quella rilevata, a meno che i colori escano sbagliati.",
            "La disposición de colores del sensor de la cámara. Deja la detectada salvo que los colores salgan mal.",
            "La disposition des couleurs du capteur. Gardez celle détectée sauf si les couleurs sont fausses.",
            "Die Farbanordnung des Kamerasensors. Die erkannte lassen, außer die Farben stimmen nicht.",
        ],
    ), // tip362
    (
        "debayer",
        "detected",
        [
            "The colour layout read from the image file.",
            "La disposizione dei colori letta dal file dell'immagine.",
            "La disposición de colores leída del archivo de la imagen.",
            "La disposition des couleurs lue dans le fichier.",
            "Die aus der Bilddatei gelesene Farbanordnung.",
        ],
    ), // tip363
    (
        "debayer",
        "method",
        [
            "How the full-colour image is rebuilt. The first options keep fine detail sharper; bilinear is faster and softer.",
            "Come viene ricostruita l'immagine a colori. Le prime opzioni mantengono i dettagli più nitidi; bilineare è più veloce e morbido.",
            "Cómo se reconstruye la imagen en color. Las primeras opciones mantienen el detalle más nítido; bilineal es más rápido y suave.",
            "Façon de reconstruire l'image couleur. Les premières options gardent les détails plus nets ; bilinéaire est plus rapide et plus doux.",
            "Wie das Farbbild rekonstruiert wird. Die ersten Optionen halten Details schärfer; bilinear ist schneller und weicher.",
        ],
    ), // tip364
    (
        "continuum_subtract",
        "file",
        [
            "An image of the same field without the nebula light (for example a broadband or red image), used to remove the stars and the background.",
            "Un'immagine dello stesso campo senza la luce della nebulosa (per esempio a banda larga o rossa), usata per togliere stelle e sfondo.",
            "Una imagen del mismo campo sin la luz de la nebulosa (por ejemplo de banda ancha o roja), usada para quitar estrellas y fondo.",
            "Une image du même champ sans la lumière de la nébuleuse (par exemple large bande ou rouge), pour retirer étoiles et fond.",
            "Ein Bild desselben Feldes ohne Nebellicht (zum Beispiel Breitband oder Rot), um Sterne und Hintergrund zu entfernen.",
        ],
    ), // tip365
    (
        "continuum_subtract",
        "factors",
        [
            "How much of that image is subtracted, for red, green and blue. One value applies to all three.",
            "Quanto di quell'immagine viene sottratto, per rosso, verde e blu. Un solo valore vale per tutti e tre.",
            "Cuánto de esa imagen se resta, para rojo, verde y azul. Un solo valor vale para los tres.",
            "Part de cette image soustraite, pour rouge, vert et bleu. Une seule valeur vaut pour les trois.",
            "Wie viel von diesem Bild abgezogen wird, für Rot, Grün und Blau. Ein Wert gilt für alle drei.",
        ],
    ), // tip366
    (
        "nb_normalization",
        "ha",
        [
            "The black-and-white Ha (hydrogen) image.",
            "L'immagine in bianco e nero Ha (idrogeno).",
            "La imagen en blanco y negro Ha (hidrógeno).",
            "L'image noir et blanc Ha (hydrogène).",
            "Das Schwarzweißbild Ha (Wasserstoff).",
        ],
    ), // tip367
    (
        "nb_normalization",
        "oiii",
        [
            "The black-and-white OIII (oxygen) image.",
            "L'immagine in bianco e nero OIII (ossigeno).",
            "La imagen en blanco y negro OIII (oxígeno).",
            "L'image noir et blanc OIII (oxygène).",
            "Das Schwarzweißbild OIII (Sauerstoff).",
        ],
    ), // tip368
    (
        "nb_normalization",
        "sii",
        [
            "The black-and-white SII (sulphur) image. Not needed for HOO.",
            "L'immagine in bianco e nero SII (zolfo). Non serve per HOO.",
            "La imagen en blanco y negro SII (azufre). No hace falta para HOO.",
            "L'image noir et blanc SII (soufre). Inutile pour HOO.",
            "Das Schwarzweißbild SII (Schwefel). Für HOO nicht nötig.",
        ],
    ), // tip369
    (
        "nb_normalization",
        "scenario",
        [
            "Which colour each filter becomes. SHO is the classic Hubble palette; HOO uses only Ha and OIII.",
            "Quale colore diventa ogni filtro. SHO è la classica palette Hubble; HOO usa solo Ha e OIII.",
            "Qué color toma cada filtro. SHO es la paleta Hubble clásica; HOO usa solo Ha y OIII.",
            "Couleur de chaque filtre. SHO est la palette Hubble classique ; HOO n'utilise que Ha et OIII.",
            "Welche Farbe jeder Filter erhält. SHO ist die klassische Hubble-Palette; HOO nutzt nur Ha und OIII.",
        ],
    ), // tip370
    (
        "nb_normalization",
        "mode",
        [
            "Non-linear for images already brightened; Linear for images still dark.",
            "Non lineare per immagini già schiarite; Lineare per immagini ancora scure.",
            "No lineal para imágenes ya aclaradas; Lineal para imágenes aún oscuras.",
            "Non linéaire pour les images déjà éclaircies ; Linéaire pour celles encore sombres.",
            "Nichtlinear für bereits aufgehellte Bilder; Linear für noch dunkle.",
        ],
    ), // tip371
    (
        "nb_normalization",
        "lightness",
        [
            "Which image sets the brightness of the result. Off keeps the brightness of the combined colours.",
            "Quale immagine stabilisce la luminosità del risultato. Spento mantiene la luminosità dei colori combinati.",
            "Qué imagen fija el brillo del resultado. Desactivado conserva el brillo de los colores combinados.",
            "Image qui fixe la luminosité du résultat. Désactivé garde la luminosité des couleurs combinées.",
            "Welches Bild die Helligkeit des Ergebnisses bestimmt. Aus behält die Helligkeit der kombinierten Farben.",
        ],
    ), // tip372
    (
        "nb_normalization",
        "blackpoint",
        [
            "How dark the background becomes. Higher values give a darker sky.",
            "Quanto diventa scuro lo sfondo. Valori più alti danno un cielo più scuro.",
            "Qué tan oscuro queda el fondo. Valores más altos dan un cielo más oscuro.",
            "Noirceur du fond. Plus haut donne un ciel plus sombre.",
            "Wie dunkel der Hintergrund wird. Höhere Werte ergeben einen dunkleren Himmel.",
        ],
    ), // tip373
    (
        "nb_normalization",
        "hlrecover",
        [
            "Brings back detail in the brightest areas.",
            "Recupera i dettagli nelle zone più luminose.",
            "Recupera detalle en las zonas más brillantes.",
            "Récupère des détails dans les zones les plus lumineuses.",
            "Holt Details in den hellsten Bereichen zurück.",
        ],
    ), // tip374
    (
        "nb_normalization",
        "hlreduct",
        [
            "Tones down the brightest areas.",
            "Attenua le zone più luminose.",
            "Atenúa las zonas más brillantes.",
            "Atténue les zones les plus lumineuses.",
            "Dämpft die hellsten Bereiche.",
        ],
    ), // tip375
    (
        "nb_normalization",
        "brightness",
        [
            "Overall brightness of the result.",
            "Luminosità complessiva del risultato.",
            "Brillo general del resultado.",
            "Luminosité globale du résultat.",
            "Gesamthelligkeit des Ergebnisses.",
        ],
    ), // tip376
    (
        "nb_normalization",
        "blendmode",
        [
            "How the filter images are mixed together. Screen is gentle and avoids burning out.",
            "Come vengono mescolate le immagini dei filtri. Screen è delicato ed evita di bruciare.",
            "Cómo se mezclan las imágenes de filtro. Screen es suave y evita quemar.",
            "Façon de mélanger les images de filtres. Screen est doux et évite de brûler.",
            "Wie die Filterbilder gemischt werden. Screen ist sanft und vermeidet Ausbrennen.",
        ],
    ), // tip377
    (
        "nb_normalization",
        "hablend",
        [
            "How much of the Ha image goes into the result.",
            "Quanto dell'immagine Ha entra nel risultato.",
            "Cuánto de la imagen Ha entra en el resultado.",
            "Part de l'image Ha dans le résultat.",
            "Wie viel vom Ha-Bild ins Ergebnis eingeht.",
        ],
    ), // tip378
    (
        "nb_normalization",
        "oiiiboost",
        [
            "Makes the OIII (oxygen) light stronger, for the SHO, HSO and HOS palettes.",
            "Rende più forte la luce OIII (ossigeno), per le palette SHO, HSO e HOS.",
            "Refuerza la luz OIII (oxígeno), para las paletas SHO, HSO y HOS.",
            "Renforce la lumière OIII (oxygène), pour les palettes SHO, HSO et HOS.",
            "Verstärkt das OIII-Licht (Sauerstoff) für die Paletten SHO, HSO und HOS.",
        ],
    ), // tip379
    (
        "nb_normalization",
        "siiboost",
        [
            "Makes the SII (sulphur) light stronger.",
            "Rende più forte la luce SII (zolfo).",
            "Refuerza la luz SII (azufre).",
            "Renforce la lumière SII (soufre).",
            "Verstärkt das SII-Licht (Schwefel).",
        ],
    ), // tip380
    (
        "nb_normalization",
        "oiiiboost2",
        [
            "Makes the OIII (oxygen) light stronger, for the HOO palette.",
            "Rende più forte la luce OIII (ossigeno), per la palette HOO.",
            "Refuerza la luz OIII (oxígeno), para la paleta HOO.",
            "Renforce la lumière OIII (oxygène), pour la palette HOO.",
            "Verstärkt das OIII-Licht (Sauerstoff) für die Palette HOO.",
        ],
    ), // tip381
    (
        "nb_normalization",
        "scnr",
        [
            "Removes the green tint that palettes like SHO often produce.",
            "Toglie la tinta verde che palette come SHO producono spesso.",
            "Quita el tono verde que suelen producir paletas como SHO.",
            "Retire la teinte verte que produisent souvent des palettes comme SHO.",
            "Entfernt den Grünstich, den Paletten wie SHO oft erzeugen.",
        ],
    ), // tip382
    (
        "nbextract",
        "preset",
        [
            "Your dual-band filter: the two kinds of light it lets through.",
            "Il tuo filtro dual-band: i due tipi di luce che lascia passare.",
            "Tu filtro de doble banda: los dos tipos de luz que deja pasar.",
            "Votre filtre bi-bande : les deux types de lumière qu'il laisse passer.",
            "Ihr Dualbandfilter: die beiden Lichtarten, die er durchlässt.",
        ],
    ), // tip383
    (
        "nbextract",
        "line1",
        [
            "Name of the first light (only for a custom filter).",
            "Nome della prima luce (solo per un filtro personalizzato).",
            "Nombre de la primera luz (solo para un filtro personalizado).",
            "Nom de la première lumière (filtre personnalisé seulement).",
            "Name des ersten Lichts (nur für einen eigenen Filter).",
        ],
    ), // tip384
    (
        "nbextract",
        "line2",
        [
            "Name of the second light (only for a custom filter).",
            "Nome della seconda luce (solo per un filtro personalizzato).",
            "Nombre de la segunda luz (solo para un filtro personalizado).",
            "Nom de la seconde lumière (filtre personnalisé seulement).",
            "Name des zweiten Lichts (nur für einen eigenen Filter).",
        ],
    ), // tip385
    (
        "nbextract",
        "center1",
        [
            "The colour (wavelength in nm) of the first light, from the filter data sheet.",
            "Il colore (lunghezza d'onda in nm) della prima luce, dalla scheda del filtro.",
            "El color (longitud de onda en nm) de la primera luz, según la ficha del filtro.",
            "La couleur (longueur d'onde en nm) de la première lumière, d'après la fiche du filtre.",
            "Die Farbe (Wellenlänge in nm) des ersten Lichts laut Filterdatenblatt.",
        ],
    ), // tip386
    (
        "nbextract",
        "bw1",
        [
            "How wide the filter band is for the first light, in nm, from the data sheet.",
            "Quanto è larga la banda del filtro per la prima luce, in nm, dalla scheda.",
            "Qué tan ancha es la banda del filtro para la primera luz, en nm, según la ficha.",
            "Largeur de la bande du filtre pour la première lumière, en nm, d'après la fiche.",
            "Wie breit das Filterband für das erste Licht ist, in nm, laut Datenblatt.",
        ],
    ), // tip387
    (
        "nbextract",
        "center2",
        [
            "The colour (wavelength in nm) of the second light, from the filter data sheet.",
            "Il colore (lunghezza d'onda in nm) della seconda luce, dalla scheda del filtro.",
            "El color (longitud de onda en nm) de la segunda luz, según la ficha del filtro.",
            "La couleur (longueur d'onde en nm) de la seconde lumière, d'après la fiche du filtre.",
            "Die Farbe (Wellenlänge in nm) des zweiten Lichts laut Filterdatenblatt.",
        ],
    ), // tip388
    (
        "nbextract",
        "bw2",
        [
            "How wide the filter band is for the second light, in nm, from the data sheet.",
            "Quanto è larga la banda del filtro per la seconda luce, in nm, dalla scheda.",
            "Qué tan ancha es la banda del filtro para la segunda luz, en nm, según la ficha.",
            "Largeur de la bande du filtre pour la seconde lumière, en nm, d'après la fiche.",
            "Wie breit das Filterband für das zweite Licht ist, in nm, laut Datenblatt.",
        ],
    ), // tip389
    (
        "nbextract",
        "maxstars",
        [
            "How many bright stars are used to work out the separation.",
            "Quante stelle luminose vengono usate per calcolare la separazione.",
            "Cuántas estrellas brillantes se usan para calcular la separación.",
            "Nombre d'étoiles brillantes utilisées pour calculer la séparation.",
            "Wie viele helle Sterne zur Berechnung der Trennung verwendet werden.",
        ],
    ), // tip390
    (
        "nbextract",
        "sigma",
        [
            "How bright a star must be to be used. Lower finds more stars.",
            "Quanto deve essere luminosa una stella per essere usata. Più basso trova più stelle.",
            "Qué tan brillante debe ser una estrella para usarse. Más bajo encuentra más estrellas.",
            "Luminosité minimale d'une étoile utilisée. Plus bas en trouve davantage.",
            "Wie hell ein Stern sein muss, um verwendet zu werden. Niedriger findet mehr Sterne.",
        ],
    ), // tip391
    (
        "nbextract",
        "matrix",
        [
            "The numbers that say how much of each light every colour channel holds. Step 2 fills them in for you.",
            "I numeri che dicono quanta parte di ogni luce contiene ogni canale di colore. Il passo 2 li compila per te.",
            "Los números que indican cuánto de cada luz contiene cada canal de color. El paso 2 los rellena por ti.",
            "Les nombres qui indiquent la part de chaque lumière dans chaque canal. L'étape 2 les remplit pour vous.",
            "Die Zahlen, die angeben, wie viel von jedem Licht jeder Farbkanal enthält. Schritt 2 füllt sie aus.",
        ],
    ), // tip392
    (
        "nbextract",
        "q1",
        [
            "How cleanly the first light is separated. 1 fully separated, 0 just the raw colour channel.",
            "Quanto nettamente viene separata la prima luce. 1 del tutto separata, 0 solo il canale colore grezzo.",
            "Qué tan limpia es la separación de la primera luz. 1 totalmente separada, 0 solo el canal de color en bruto.",
            "Netteté de la séparation de la première lumière. 1 entièrement séparée, 0 simple canal couleur brut.",
            "Wie sauber das erste Licht getrennt wird. 1 ganz getrennt, 0 nur der rohe Farbkanal.",
        ],
    ), // tip393
    (
        "nbextract",
        "q2",
        [
            "How cleanly the second light is separated. 1 fully separated, 0 just the raw colour channel.",
            "Quanto nettamente viene separata la seconda luce. 1 del tutto separata, 0 solo il canale colore grezzo.",
            "Qué tan limpia es la separación de la segunda luz. 1 totalmente separada, 0 solo el canal de color en bruto.",
            "Netteté de la séparation de la seconde lumière. 1 entièrement séparée, 0 simple canal couleur brut.",
            "Wie sauber das zweite Licht getrennt wird. 1 ganz getrennt, 0 nur der rohe Farbkanal.",
        ],
    ), // tip394
    (
        "nbextract",
        "match",
        [
            "Keeps each extracted image about as bright as the original colour channel.",
            "Mantiene ogni immagine estratta luminosa più o meno quanto il canale colore originale.",
            "Mantiene cada imagen extraída con un brillo parecido al del canal de color original.",
            "Garde chaque image extraite à peu près aussi lumineuse que le canal couleur d'origine.",
            "Hält jedes extrahierte Bild etwa so hell wie den ursprünglichen Farbkanal.",
        ],
    ), // tip395
    (
        "nbextract",
        "fallback",
        [
            "If there are too few stars to work out the separation, uses a simpler method instead of stopping.",
            "Se ci sono troppe poche stelle per calcolare la separazione, usa un metodo più semplice invece di fermarsi.",
            "Si hay muy pocas estrellas para calcular la separación, usa un método más simple en lugar de detenerse.",
            "S'il y a trop peu d'étoiles pour calculer la séparation, utilise une méthode plus simple au lieu de s'arrêter.",
            "Wenn zu wenige Sterne für die Trennung da sind, wird eine einfachere Methode genutzt, statt abzubrechen.",
        ],
    ), // tip396
    (
        "nb_integration",
        "ha",
        [
            "The black-and-white Ha (hydrogen) image.",
            "L'immagine in bianco e nero Ha (idrogeno).",
            "La imagen en blanco y negro Ha (hidrógeno).",
            "L'image noir et blanc Ha (hydrogène).",
            "Das Schwarzweißbild Ha (Wasserstoff).",
        ],
    ), // tip397
    (
        "nb_integration",
        "sii",
        [
            "The black-and-white SII (sulphur) image.",
            "L'immagine in bianco e nero SII (zolfo).",
            "La imagen en blanco y negro SII (azufre).",
            "L'image noir et blanc SII (soufre).",
            "Das Schwarzweißbild SII (Schwefel).",
        ],
    ), // tip398
    (
        "nb_integration",
        "oiii",
        [
            "The black-and-white OIII (oxygen) image.",
            "L'immagine in bianco e nero OIII (ossigeno).",
            "La imagen en blanco y negro OIII (oxígeno).",
            "L'image noir et blanc OIII (oxygène).",
            "Das Schwarzweißbild OIII (Sauerstoff).",
        ],
    ), // tip399
    (
        "nb_integration",
        "ha_hue",
        [
            "The colour given to the Ha light (0 red, 120 green, 240 blue).",
            "Il colore dato alla luce Ha (0 rosso, 120 verde, 240 blu).",
            "El color que se da a la luz Ha (0 rojo, 120 verde, 240 azul).",
            "La couleur donnée à la lumière Ha (0 rouge, 120 vert, 240 bleu).",
            "Die Farbe für das Ha-Licht (0 Rot, 120 Grün, 240 Blau).",
        ],
    ), // tip400
    (
        "nb_integration",
        "sii_hue",
        [
            "The colour given to the SII light (0 red, 120 green, 240 blue).",
            "Il colore dato alla luce SII (0 rosso, 120 verde, 240 blu).",
            "El color que se da a la luz SII (0 rojo, 120 verde, 240 azul).",
            "La couleur donnée à la lumière SII (0 rouge, 120 vert, 240 bleu).",
            "Die Farbe für das SII-Licht (0 Rot, 120 Grün, 240 Blau).",
        ],
    ), // tip401
    (
        "nb_integration",
        "oiii_hue",
        [
            "The colour given to the OIII light (0 red, 120 green, 240 blue).",
            "Il colore dato alla luce OIII (0 rosso, 120 verde, 240 blu).",
            "El color que se da a la luz OIII (0 rojo, 120 verde, 240 azul).",
            "La couleur donnée à la lumière OIII (0 rouge, 120 vert, 240 bleu).",
            "Die Farbe für das OIII-Licht (0 Rot, 120 Grün, 240 Blau).",
        ],
    ), // tip402
    (
        "nb_integration",
        "ha_amount",
        [
            "How strong the Ha light is in the result.",
            "Quanto è forte la luce Ha nel risultato.",
            "Qué tan fuerte es la luz Ha en el resultado.",
            "Force de la lumière Ha dans le résultat.",
            "Wie stark das Ha-Licht im Ergebnis ist.",
        ],
    ), // tip403
    (
        "nb_integration",
        "sii_amount",
        [
            "How strong the SII light is in the result.",
            "Quanto è forte la luce SII nel risultato.",
            "Qué tan fuerte es la luz SII en el resultado.",
            "Force de la lumière SII dans le résultat.",
            "Wie stark das SII-Licht im Ergebnis ist.",
        ],
    ), // tip404
    (
        "nb_integration",
        "oiii_amount",
        [
            "How strong the OIII light is in the result.",
            "Quanto è forte la luce OIII nel risultato.",
            "Qué tan fuerte es la luz OIII en el resultado.",
            "Force de la lumière OIII dans le résultat.",
            "Wie stark das OIII-Licht im Ergebnis ist.",
        ],
    ), // tip405
    (
        "nb_integration",
        "ha_sat",
        [
            "How colourful the Ha light is. 1 full colour, 0 grey.",
            "Quanto è colorata la luce Ha. 1 colore pieno, 0 grigio.",
            "Qué tan colorida es la luz Ha. 1 color pleno, 0 gris.",
            "Intensité de couleur de la lumière Ha. 1 couleur pleine, 0 gris.",
            "Wie farbig das Ha-Licht ist. 1 volle Farbe, 0 grau.",
        ],
    ), // tip406
    (
        "nb_integration",
        "sii_sat",
        [
            "How colourful the SII light is. 1 full colour, 0 grey.",
            "Quanto è colorata la luce SII. 1 colore pieno, 0 grigio.",
            "Qué tan colorida es la luz SII. 1 color pleno, 0 gris.",
            "Intensité de couleur de la lumière SII. 1 couleur pleine, 0 gris.",
            "Wie farbig das SII-Licht ist. 1 volle Farbe, 0 grau.",
        ],
    ), // tip407
    (
        "nb_integration",
        "oiii_sat",
        [
            "How colourful the OIII light is. 1 full colour, 0 grey.",
            "Quanto è colorata la luce OIII. 1 colore pieno, 0 grigio.",
            "Qué tan colorida es la luz OIII. 1 color pleno, 0 gris.",
            "Intensité de couleur de la lumière OIII. 1 couleur pleine, 0 gris.",
            "Wie farbig das OIII-Licht ist. 1 volle Farbe, 0 grau.",
        ],
    ), // tip408
    (
        "nb_integration",
        "ha_levels",
        [
            "Dark, middle and bright points of the Ha image, to adjust its brightness.",
            "Punti scuro, medio e chiaro dell'immagine Ha, per regolarne la luminosità.",
            "Puntos oscuro, medio y claro de la imagen Ha, para ajustar su brillo.",
            "Points sombre, moyen et clair de l'image Ha, pour régler sa luminosité.",
            "Dunkel-, Mittel- und Hellpunkt des Ha-Bildes zum Einstellen der Helligkeit.",
        ],
    ), // tip409
    (
        "nb_integration",
        "sii_levels",
        [
            "Dark, middle and bright points of the SII image, to adjust its brightness.",
            "Punti scuro, medio e chiaro dell'immagine SII, per regolarne la luminosità.",
            "Puntos oscuro, medio y claro de la imagen SII, para ajustar su brillo.",
            "Points sombre, moyen et clair de l'image SII, pour régler sa luminosité.",
            "Dunkel-, Mittel- und Hellpunkt des SII-Bildes zum Einstellen der Helligkeit.",
        ],
    ), // tip410
    (
        "nb_integration",
        "oiii_levels",
        [
            "Dark, middle and bright points of the OIII image, to adjust its brightness.",
            "Punti scuro, medio e chiaro dell'immagine OIII, per regolarne la luminosità.",
            "Puntos oscuro, medio y claro de la imagen OIII, para ajustar su brillo.",
            "Points sombre, moyen et clair de l'image OIII, pour régler sa luminosité.",
            "Dunkel-, Mittel- und Hellpunkt des OIII-Bildes zum Einstellen der Helligkeit.",
        ],
    ), // tip411
    (
        "nb_rgb_stars",
        "ha",
        [
            "The Ha (hydrogen) star image.",
            "L'immagine delle stelle in Ha (idrogeno).",
            "La imagen de estrellas en Ha (hidrógeno).",
            "L'image des étoiles en Ha (hydrogène).",
            "Das Sternbild in Ha (Wasserstoff).",
        ],
    ), // tip412
    (
        "nb_rgb_stars",
        "oiii",
        [
            "The OIII (oxygen) star image.",
            "L'immagine delle stelle in OIII (ossigeno).",
            "La imagen de estrellas en OIII (oxígeno).",
            "L'image des étoiles en OIII (oxygène).",
            "Das Sternbild in OIII (Sauerstoff).",
        ],
    ), // tip413
    (
        "nb_rgb_stars",
        "sii",
        [
            "The SII (sulphur) star image, if you have one.",
            "L'immagine delle stelle in SII (zolfo), se ce l'hai.",
            "La imagen de estrellas en SII (azufre), si la tienes.",
            "L'image des étoiles en SII (soufre), si vous l'avez.",
            "Das Sternbild in SII (Schwefel), falls vorhanden.",
        ],
    ), // tip414
    (
        "nb_rgb_stars",
        "osc",
        [
            "A colour camera star image, if you have one: it gives the most natural star colours.",
            "Un'immagine delle stelle della camera a colori, se ce l'hai: dà i colori più naturali.",
            "Una imagen de estrellas de cámara en color, si la tienes: da los colores más naturales.",
            "Une image d'étoiles de caméra couleur, si vous l'avez : elle donne les couleurs les plus naturelles.",
            "Ein Sternbild einer Farbkamera, falls vorhanden: es ergibt die natürlichsten Sternfarben.",
        ],
    ), // tip415
    (
        "nb_rgb_stars",
        "ratio",
        [
            "How Ha and OIII are mixed to make natural-looking star colours.",
            "Come vengono mescolati Ha e OIII per ottenere colori delle stelle naturali.",
            "Cómo se mezclan Ha y OIII para obtener colores de estrellas naturales.",
            "Mélange de Ha et OIII pour obtenir des couleurs d'étoiles naturelles.",
            "Wie Ha und OIII für natürlich wirkende Sternfarben gemischt werden.",
        ],
    ), // tip416
    (
        "nb_rgb_stars",
        "stretch",
        [
            "Also brightens the stars.",
            "Schiarisce anche le stelle.",
            "También aclara las estrellas.",
            "Éclaircit aussi les étoiles.",
            "Hellt die Sterne zusätzlich auf.",
        ],
    ), // tip417
    (
        "nb_rgb_stars",
        "factor",
        [
            "How much the stars are brightened.",
            "Quanto vengono schiarite le stelle.",
            "Cuánto se aclaran las estrellas.",
            "Éclaircissement des étoiles.",
            "Wie stark die Sterne aufgehellt werden.",
        ],
    ), // tip418
    (
        "nb_rgb_stars",
        "saturation",
        [
            "Star colour strength. 1 leaves it as is.",
            "Intensità del colore delle stelle. 1 la lascia com'è.",
            "Intensidad del color de las estrellas. 1 la deja igual.",
            "Intensité de la couleur des étoiles. 1 la laisse telle quelle.",
            "Farbstärke der Sterne. 1 lässt sie unverändert.",
        ],
    ), // tip419
    (
        "deconv",
        "method",
        [
            "The method used to undo the blur. Richardson-Lucy is the usual choice for astrophotos.",
            "Il metodo usato per togliere la sfocatura. Richardson-Lucy è la scelta abituale per le foto astronomiche.",
            "El método usado para quitar el desenfoque. Richardson-Lucy es lo habitual en astrofotografía.",
            "La méthode utilisée pour retirer le flou. Richardson-Lucy est le choix habituel en astrophoto.",
            "Die Methode zum Entfernen der Unschärfe. Richardson-Lucy ist bei Astrofotos üblich.",
        ],
    ), // tip420
    (
        "deconv",
        "psf_source",
        [
            "Where the shape of a blurred star comes from: the settings below, or a shape measured with the PSF tool or loaded from a file.",
            "Da dove viene la forma di una stella sfocata: le impostazioni qui sotto, o una forma misurata con lo strumento PSF o caricata da file.",
            "De dónde sale la forma de una estrella desenfocada: los ajustes de abajo, o una forma medida con la herramienta PSF o cargada de un archivo.",
            "Origine de la forme d'une étoile floue : les réglages ci-dessous, ou une forme mesurée avec l'outil PSF ou chargée depuis un fichier.",
            "Woher die Form eines unscharfen Sterns kommt: die Einstellungen unten oder eine mit dem PSF-Werkzeug gemessene bzw. geladene Form.",
        ],
    ), // tip421
    (
        "deconv",
        "psf_radius",
        [
            "How big a blurred star is, in pixels. Use about half the size of a small star.",
            "Quanto è grande una stella sfocata, in pixel. Usa circa metà della dimensione di una stellina.",
            "Qué tan grande es una estrella desenfocada, en píxeles. Usa más o menos la mitad del tamaño de una estrella pequeña.",
            "Taille d'une étoile floue en pixels. Utilisez environ la moitié de la taille d'une petite étoile.",
            "Wie groß ein unscharfer Stern ist, in Pixeln. Etwa die halbe Größe eines kleinen Sterns verwenden.",
        ],
    ), // tip422
    (
        "deconv",
        "psf_kurtosis",
        [
            "The shape of a star's edge: low values give a sharp core, high values a soft wide glow. 2 is a normal star.",
            "La forma del bordo di una stella: valori bassi danno un nucleo netto, valori alti un alone morbido e largo. 2 è una stella normale.",
            "La forma del borde de una estrella: valores bajos dan un núcleo nítido, altos un halo suave y amplio. 2 es una estrella normal.",
            "Forme du bord d'une étoile : bas donne un cœur net, haut une lueur large et douce. 2 est une étoile normale.",
            "Die Randform eines Sterns: niedrige Werte ergeben einen scharfen Kern, hohe einen weichen breiten Schein. 2 ist ein normaler Stern.",
        ],
    ), // tip423
    (
        "deconv",
        "psf_aspect",
        [
            "How round the stars are. 1 is perfectly round; lower values are oval.",
            "Quanto sono rotonde le stelle. 1 è perfettamente rotonda; valori più bassi sono ovali.",
            "Qué tan redondas son las estrellas. 1 es perfectamente redonda; valores más bajos son ovaladas.",
            "Rondeur des étoiles. 1 est parfaitement rond ; plus bas est ovale.",
            "Wie rund die Sterne sind. 1 ist ganz rund; niedrigere Werte sind oval.",
        ],
    ), // tip424
    (
        "deconv",
        "psf_rotation",
        [
            "The direction of oval stars, in degrees.",
            "La direzione delle stelle ovali, in gradi.",
            "La dirección de las estrellas ovaladas, en grados.",
            "L'orientation des étoiles ovales, en degrés.",
            "Die Richtung ovaler Sterne, in Grad.",
        ],
    ), // tip425
    (
        "deconv",
        "iters",
        [
            "How many times the sharpening is repeated. More is sharper but can create dark rings around stars.",
            "Quante volte viene ripetuta la nitidezza. Di più è più nitido ma può creare anelli scuri attorno alle stelle.",
            "Cuántas veces se repite el enfoque. Más es más nítido pero puede crear anillos oscuros alrededor de las estrellas.",
            "Nombre de répétitions de l'accentuation. Plus est plus net mais peut créer des anneaux sombres autour des étoiles.",
            "Wie oft das Schärfen wiederholt wird. Mehr ist schärfer, kann aber dunkle Ringe um Sterne erzeugen.",
        ],
    ), // tip426
    (
        "deconv",
        "sigma",
        [
            "How big a blurred star is, in pixels.",
            "Quanto è grande una stella sfocata, in pixel.",
            "Qué tan grande es una estrella desenfocada, en píxeles.",
            "Taille d'une étoile floue en pixels.",
            "Wie groß ein unscharfer Stern ist, in Pixeln.",
        ],
    ), // tip427
    (
        "deconv",
        "alpha",
        [
            "Keeps noise from growing while sharpening. Higher values give a cleaner but softer result.",
            "Evita che il rumore cresca durante la nitidezza. Valori più alti danno un risultato più pulito ma più morbido.",
            "Evita que el ruido crezca al enfocar. Valores más altos dan un resultado más limpio pero más suave.",
            "Empêche le bruit d'augmenter pendant l'accentuation. Plus haut donne un résultat plus propre mais plus doux.",
            "Verhindert, dass das Rauschen beim Schärfen wächst. Höhere Werte ergeben ein saubereres, aber weicheres Ergebnis.",
        ],
    ), // tip428
    (
        "deconv",
        "reg",
        [
            "How noise is kept under control while sharpening.",
            "Come viene tenuto sotto controllo il rumore durante la nitidezza.",
            "Cómo se mantiene el ruido bajo control al enfocar.",
            "Façon de contenir le bruit pendant l'accentuation.",
            "Wie das Rauschen beim Schärfen in Schach gehalten wird.",
        ],
    ), // tip429
    (
        "deconv",
        "mul",
        [
            "A variant of the method that is usually more stable. Leave the default if unsure.",
            "Una variante del metodo di solito più stabile. Lascia il valore predefinito se non sei sicuro.",
            "Una variante del método que suele ser más estable. Deja el valor predeterminado si dudas.",
            "Une variante de la méthode, en général plus stable. Gardez la valeur par défaut en cas de doute.",
            "Eine meist stabilere Variante der Methode. Im Zweifel den Standard lassen.",
        ],
    ), // tip430
    (
        "deconv",
        "gdstep",
        [
            "How big each sharpening step is. Smaller is safer but slower.",
            "Quanto è grande ogni passo di nitidezza. Più piccolo è più sicuro ma più lento.",
            "Qué tan grande es cada paso de enfoque. Más pequeño es más seguro pero más lento.",
            "Taille de chaque pas d'accentuation. Plus petit est plus sûr mais plus lent.",
            "Wie groß jeder Schärfungsschritt ist. Kleiner ist sicherer, aber langsamer.",
        ],
    ), // tip431
    (
        "deconv",
        "sb_iters",
        [
            "How many times this method is repeated.",
            "Quante volte viene ripetuto questo metodo.",
            "Cuántas veces se repite este método.",
            "Nombre de répétitions de cette méthode.",
            "Wie oft diese Methode wiederholt wird.",
        ],
    ), // tip432
    (
        "deconv",
        "wiener_alpha",
        [
            "How noisy the image is. Raise it if the result gets grainy.",
            "Quanto è rumorosa l'immagine. Alzalo se il risultato diventa granuloso.",
            "Cuánto ruido tiene la imagen. Súbelo si el resultado se vuelve granulado.",
            "Niveau de bruit de l'image. Augmentez-le si le résultat devient granuleux.",
            "Wie verrauscht das Bild ist. Erhöhen, wenn das Ergebnis körnig wird.",
        ],
    ), // tip433
    (
        "deconv",
        "vc_iters",
        [
            "How many times this method is repeated.",
            "Quante volte viene ripetuto questo metodo.",
            "Cuántas veces se repite este método.",
            "Nombre de répétitions de cette méthode.",
            "Wie oft diese Methode wiederholt wird.",
        ],
    ), // tip434
    (
        "deconv",
        "relax",
        [
            "How strong each step is. Lower is gentler.",
            "Quanto è forte ogni passo. Più basso è più delicato.",
            "Qué tan fuerte es cada paso. Más bajo es más suave.",
            "Force de chaque pas. Plus bas est plus doux.",
            "Wie stark jeder Schritt ist. Niedriger ist sanfter.",
        ],
    ), // tip435
    (
        "deconv",
        "ls_radial",
        [
            "Shifts a copy of the image outwards from the centre, to reveal jets and shells around comets. 0 for none.",
            "Sposta una copia dell'immagine verso l'esterno dal centro, per mostrare getti e gusci attorno alle comete. 0 per nessuno.",
            "Desplaza una copia de la imagen hacia fuera desde el centro, para mostrar chorros y capas alrededor de cometas. 0 para ninguno.",
            "Décale une copie de l'image vers l'extérieur depuis le centre, pour révéler jets et coquilles autour des comètes. 0 pour aucun.",
            "Verschiebt eine Kopie des Bildes von der Mitte nach außen, um Jets und Schalen um Kometen zu zeigen. 0 für keine.",
        ],
    ), // tip436
    (
        "deconv",
        "ls_angular",
        [
            "Turns a copy of the image around the centre, to reveal jets around comets.",
            "Ruota una copia dell'immagine attorno al centro, per mostrare i getti attorno alle comete.",
            "Gira una copia de la imagen alrededor del centro, para mostrar chorros alrededor de cometas.",
            "Fait tourner une copie de l'image autour du centre, pour révéler les jets autour des comètes.",
            "Dreht eine Kopie des Bildes um die Mitte, um Jets um Kometen zu zeigen.",
        ],
    ), // tip437
    (
        "deconv",
        "ls_op",
        [
            "How the moved copy is compared with the image.",
            "Come la copia spostata viene confrontata con l'immagine.",
            "Cómo se compara la copia movida con la imagen.",
            "Façon de comparer la copie déplacée avec l'image.",
            "Wie die verschobene Kopie mit dem Bild verglichen wird.",
        ],
    ), // tip438
    (
        "deconv",
        "ls_blend",
        [
            "How the revealed structures are mixed into the image.",
            "Come le strutture rivelate vengono mescolate nell'immagine.",
            "Cómo se mezclan las estructuras reveladas con la imagen.",
            "Façon de mélanger les structures révélées à l'image.",
            "Wie die sichtbar gemachten Strukturen ins Bild gemischt werden.",
        ],
    ), // tip439
    (
        "deconv",
        "strength",
        [
            "How much of the result is used. 1 uses all of it, lower mixes the original back in.",
            "Quanta parte del risultato viene usata. 1 lo usa tutto, più basso rimescola l'originale.",
            "Cuánto del resultado se usa. 1 lo usa todo, más bajo mezcla de nuevo el original.",
            "Part du résultat utilisée. 1 l'utilise entièrement, plus bas remélange l'original.",
            "Wie viel vom Ergebnis verwendet wird. 1 alles, weniger mischt das Original zurück.",
        ],
    ), // tip440
    (
        "denoise",
        "modulation",
        [
            "How strong the noise reduction is. 1 is full strength, lower keeps some of the original.",
            "Quanto è forte la riduzione del rumore. 1 è la forza piena, più basso conserva parte dell'originale.",
            "Qué tan fuerte es la reducción de ruido. 1 es la fuerza total, más bajo conserva parte del original.",
            "Force de la réduction du bruit. 1 est la force maximale, plus bas garde une part de l'original.",
            "Wie stark die Rauschminderung ist. 1 volle Stärke, weniger behält etwas vom Original.",
        ],
    ), // tip441
    (
        "denoise",
        "sos",
        [
            "Extra passes that can improve the result. 1 turns them off.",
            "Passaggi aggiuntivi che possono migliorare il risultato. 1 li spegne.",
            "Pasadas extra que pueden mejorar el resultado. 1 las desactiva.",
            "Passages supplémentaires qui peuvent améliorer le résultat. 1 les désactive.",
            "Zusätzliche Durchgänge, die das Ergebnis verbessern können. 1 schaltet sie aus.",
        ],
    ), // tip442
    (
        "denoise",
        "rho",
        [
            "How strong each extra pass is. Leave the default if unsure.",
            "Quanto è forte ogni passaggio aggiuntivo. Lascia il valore predefinito se non sei sicuro.",
            "Qué tan fuerte es cada pasada extra. Deja el valor predeterminado si dudas.",
            "Force de chaque passage supplémentaire. Gardez la valeur par défaut en cas de doute.",
            "Wie stark jeder Zusatzdurchgang ist. Im Zweifel den Standard lassen.",
        ],
    ), // tip443
    (
        "denoise",
        "vst",
        [
            "Helps with very dark, noisy images (few photons). Try it on short or few exposures.",
            "Aiuta con immagini molto scure e rumorose (pochi fotoni). Provalo con esposizioni brevi o poche.",
            "Ayuda con imágenes muy oscuras y ruidosas (pocos fotones). Pruébalo con exposiciones cortas o escasas.",
            "Aide pour les images très sombres et bruitées (peu de photons). À essayer avec des poses courtes ou peu nombreuses.",
            "Hilft bei sehr dunklen, verrauschten Bildern (wenige Photonen). Bei kurzen oder wenigen Belichtungen ausprobieren.",
        ],
    ), // tip444
    (
        "denoise",
        "da3d",
        [
            "An extra finishing pass for a cleaner result. Slower.",
            "Un passaggio finale aggiuntivo per un risultato più pulito. Più lento.",
            "Una pasada final extra para un resultado más limpio. Más lento.",
            "Un passage de finition pour un résultat plus propre. Plus lent.",
            "Ein zusätzlicher Abschlussdurchgang für ein saubereres Ergebnis. Langsamer.",
        ],
    ), // tip445
    (
        "denoise",
        "indep",
        [
            "Cleans red, green and blue one at a time instead of together.",
            "Pulisce rosso, verde e blu uno alla volta invece che insieme.",
            "Limpia rojo, verde y azul por separado en lugar de juntos.",
            "Nettoie rouge, vert et bleu séparément plutôt qu'ensemble.",
            "Bereinigt Rot, Grün und Blau einzeln statt gemeinsam.",
        ],
    ), // tip446
    (
        "denoise",
        "nocosmetic",
        [
            "Skips the automatic fix of isolated bright and dark pixels done before the noise reduction.",
            "Salta la correzione automatica dei pixel isolati troppo chiari o scuri fatta prima della riduzione del rumore.",
            "Omite la corrección automática de píxeles aislados demasiado claros u oscuros que se hace antes de reducir el ruido.",
            "Ignore la correction automatique des pixels isolés trop clairs ou sombres faite avant la réduction du bruit.",
            "Überspringt die automatische Korrektur einzelner zu heller oder dunkler Pixel vor der Rauschminderung.",
        ],
    ), // tip447
    (
        "unsharp",
        "sigma",
        [
            "The size of the details that are sharpened, in pixels.",
            "La dimensione dei dettagli resi nitidi, in pixel.",
            "El tamaño de los detalles que se enfocan, en píxeles.",
            "Taille des détails accentués, en pixels.",
            "Die Größe der geschärften Details, in Pixeln.",
        ],
    ), // tip448
    (
        "unsharp",
        "amount",
        [
            "How strong the sharpening is. 0 blurs the image instead.",
            "Quanto è forte la nitidezza. 0 invece sfoca l'immagine.",
            "Qué tan fuerte es el enfoque. 0 en cambio desenfoca la imagen.",
            "Force de l'accentuation. 0 floute l'image à la place.",
            "Wie stark geschärft wird. 0 macht das Bild stattdessen unscharf.",
        ],
    ), // tip449
    (
        "wavelets",
        "layers",
        [
            "Into how many detail sizes the image is split, from the finest to the largest.",
            "In quante dimensioni di dettaglio viene divisa l'immagine, dalla più fine alla più grande.",
            "En cuántos tamaños de detalle se divide la imagen, del más fino al más grande.",
            "Nombre de tailles de détails, du plus fin au plus grand.",
            "In wie viele Detailgrößen das Bild zerlegt wird, von fein bis groß.",
        ],
    ), // tip450
    (
        "freqsep",
        "method",
        [
            "How the image is split into a soft base layer and a fine detail layer. Gaussian suits most images.",
            "Come l'immagine viene divisa in uno strato di base morbido e uno di dettagli fini. Gaussiano va bene quasi sempre.",
            "Cómo se divide la imagen en una capa base suave y una de detalles finos. Gaussiano sirve casi siempre.",
            "Façon de séparer l'image en une couche de base douce et une couche de détails fins. Gaussien convient presque toujours.",
            "Wie das Bild in eine weiche Grundebene und eine Feindetailebene geteilt wird. Gauß passt fast immer.",
        ],
    ), // tip451
    (
        "freqsep",
        "radius",
        [
            "Details smaller than this go to the detail layer; larger ones stay in the base layer.",
            "I dettagli più piccoli di così vanno nello strato dei dettagli; quelli più grandi restano nella base.",
            "Los detalles más pequeños que esto van a la capa de detalle; los más grandes quedan en la base.",
            "Les détails plus petits vont dans la couche de détails ; les plus grands restent dans la base.",
            "Details kleiner als dieser Wert kommen in die Detailebene, größere bleiben in der Grundebene.",
        ],
    ), // tip452
    (
        "freqsep",
        "tolerance",
        [
            "How strongly edges are kept sharp in the base layer (Bilateral method only).",
            "Quanto vengono mantenuti netti i bordi nello strato di base (solo metodo Bilaterale).",
            "Cuánto se mantienen nítidos los bordes en la capa base (solo método Bilateral).",
            "Préservation des bords dans la couche de base (méthode Bilatérale seulement).",
            "Wie stark Kanten in der Grundebene scharf bleiben (nur Methode Bilateral).",
        ],
    ), // tip453
    (
        "freqsep",
        "scale",
        [
            "Makes the fine details stronger by a simple factor.",
            "Rinforza i dettagli fini con un semplice fattore.",
            "Refuerza los detalles finos con un simple factor.",
            "Renforce les détails fins d'un simple facteur.",
            "Verstärkt die Feindetails um einen einfachen Faktor.",
        ],
    ), // tip454
    (
        "freqsep",
        "sharpen",
        [
            "How much stronger the fine details become. 1 leaves them as they are.",
            "Quanto più forti diventano i dettagli fini. 1 li lascia come sono.",
            "Cuánto más fuertes quedan los detalles finos. 1 los deja igual.",
            "Renforcement des détails fins. 1 les laisse tels quels.",
            "Wie viel stärker die Feindetails werden. 1 lässt sie unverändert.",
        ],
    ), // tip455
    (
        "freqsep",
        "wavelet",
        [
            "Strengthens details of several sizes, not just the finest.",
            "Rinforza dettagli di più dimensioni, non solo i più fini.",
            "Refuerza detalles de varios tamaños, no solo los más finos.",
            "Renforce des détails de plusieurs tailles, pas seulement les plus fins.",
            "Verstärkt Details mehrerer Größen, nicht nur die feinsten.",
        ],
    ), // tip456
    (
        "freqsep",
        "level",
        [
            "How large the strengthened details can be. Higher affects bigger structures.",
            "Quanto possono essere grandi i dettagli rinforzati. Più alto tocca strutture più grandi.",
            "Qué tan grandes pueden ser los detalles reforzados. Más alto afecta estructuras mayores.",
            "Taille maximale des détails renforcés. Plus haut touche de plus grandes structures.",
            "Wie groß die verstärkten Details sein dürfen. Höher betrifft größere Strukturen.",
        ],
    ), // tip457
    (
        "freqsep",
        "boost",
        [
            "How much stronger those details become.",
            "Quanto più forti diventano quei dettagli.",
            "Cuánto más fuertes quedan esos detalles.",
            "Renforcement de ces détails.",
            "Wie viel stärker diese Details werden.",
        ],
    ), // tip458
    (
        "freqsep",
        "denoise",
        [
            "Removes noise from the fine detail layer only, leaving the base layer untouched.",
            "Toglie il rumore solo dallo strato dei dettagli fini e non tocca la base.",
            "Quita el ruido solo de la capa de detalles finos y no toca la base.",
            "Retire le bruit de la seule couche de détails fins, sans toucher la base.",
            "Entfernt Rauschen nur aus der Feindetailebene, die Grundebene bleibt unberührt.",
        ],
    ), // tip459
    (
        "freqsep",
        "strength",
        [
            "How much noise is removed from the detail layer.",
            "Quanto rumore viene tolto dallo strato dei dettagli.",
            "Cuánto ruido se quita de la capa de detalle.",
            "Quantité de bruit retirée de la couche de détails.",
            "Wie viel Rauschen aus der Detailebene entfernt wird.",
        ],
    ), // tip460
    (
        "freqsep",
        "passes",
        [
            "How many times the detail changes are applied.",
            "Quante volte vengono applicate le modifiche ai dettagli.",
            "Cuántas veces se aplican los cambios de detalle.",
            "Nombre d'applications des modifications de détails.",
            "Wie oft die Detailänderungen angewendet werden.",
        ],
    ), // tip461
    (
        "freqsep",
        "lf",
        [
            "Uses another open image as the base layer.",
            "Usa un'altra immagine aperta come strato di base.",
            "Usa otra imagen abierta como capa base.",
            "Utilise une autre image ouverte comme couche de base.",
            "Verwendet ein anderes geöffnetes Bild als Grundebene.",
        ],
    ), // tip462
    (
        "freqsep",
        "hf",
        [
            "Uses another open image as the detail layer.",
            "Usa un'altra immagine aperta come strato dei dettagli.",
            "Usa otra imagen abierta como capa de detalle.",
            "Utilise une autre image ouverte comme couche de détails.",
            "Verwendet ein anderes geöffnetes Bild als Detailebene.",
        ],
    ), // tip463
    (
        "freqsep",
        "output",
        [
            "Which layer is shown: the base, the details, or the recombined result.",
            "Quale strato viene mostrato: la base, i dettagli o il risultato ricombinato.",
            "Qué capa se muestra: la base, los detalles o el resultado recombinado.",
            "Couche affichée : la base, les détails ou le résultat recombiné.",
            "Welche Ebene angezeigt wird: Grund, Details oder das kombinierte Ergebnis.",
        ],
    ), // tip464
    (
        "epf",
        "guided",
        [
            "Uses a different smoothing method that follows the edges of the image more closely.",
            "Usa un metodo di ammorbidimento diverso che segue meglio i bordi dell'immagine.",
            "Usa otro método de suavizado que sigue mejor los bordes de la imagen.",
            "Utilise une autre méthode de lissage qui suit mieux les bords de l'image.",
            "Nutzt eine andere Glättung, die den Kanten des Bildes genauer folgt.",
        ],
    ), // tip465
    (
        "epf",
        "d",
        [
            "Size of the area smoothed around each pixel. Larger is smoother.",
            "Dimensione della zona ammorbidita attorno a ogni pixel. Più grande è più morbido.",
            "Tamaño de la zona suavizada alrededor de cada píxel. Más grande es más suave.",
            "Taille de la zone lissée autour de chaque pixel. Plus grand est plus lisse.",
            "Größe des geglätteten Bereichs um jedes Pixel. Größer ist glatter.",
        ],
    ), // tip466
    (
        "epf",
        "sigma_col",
        [
            "How different two pixels can be and still be smoothed together. Higher smooths more, but softens edges.",
            "Quanto possono essere diversi due pixel per essere ancora ammorbiditi insieme. Più alto ammorbidisce di più ma rende i bordi più morbidi.",
            "Cuánto pueden diferir dos píxeles para suavizarse juntos. Más alto suaviza más, pero ablanda los bordes.",
            "Écart toléré entre deux pixels lissés ensemble. Plus haut lisse davantage mais adoucit les bords.",
            "Wie verschieden zwei Pixel sein dürfen, um noch gemeinsam geglättet zu werden. Höher glättet mehr, macht Kanten aber weicher.",
        ],
    ), // tip467
    (
        "epf",
        "sigma_space",
        [
            "How far away pixels still count in the smoothing.",
            "Quanto lontano i pixel contano ancora nell'ammorbidimento.",
            "Hasta qué distancia cuentan los píxeles en el suavizado.",
            "Distance jusqu'à laquelle les pixels comptent dans le lissage.",
            "Bis zu welcher Entfernung Pixel in die Glättung eingehen.",
        ],
    ), // tip468
    (
        "epf",
        "modulation",
        [
            "How strong the effect is. 1 is full, lower mixes the original back in.",
            "Quanto è forte l'effetto. 1 è pieno, più basso rimescola l'originale.",
            "Qué tan fuerte es el efecto. 1 es total, más bajo mezcla de nuevo el original.",
            "Force de l'effet. 1 est complet, plus bas remélange l'original.",
            "Wie stark der Effekt ist. 1 voll, weniger mischt das Original zurück.",
        ],
    ), // tip469
    (
        "banding_reduction",
        "amount",
        [
            "How much of the striping is removed. 1 removes all of it.",
            "Quanta parte delle strisce viene tolta. 1 le toglie tutte.",
            "Cuánto de las franjas se quita. 1 las quita todas.",
            "Part des bandes retirée. 1 les retire entièrement.",
            "Wie viel von den Streifen entfernt wird. 1 entfernt alles.",
        ],
    ), // tip470
    (
        "banding_reduction",
        "protect",
        [
            "Ignores stars and bright objects when measuring the stripes, so they do not create new ones.",
            "Ignora stelle e oggetti luminosi quando misura le strisce, così non ne creano di nuove.",
            "Ignora estrellas y objetos brillantes al medir las franjas, para que no creen otras nuevas.",
            "Ignore étoiles et objets brillants en mesurant les bandes, pour éviter d'en créer de nouvelles.",
            "Ignoriert Sterne und helle Objekte beim Messen der Streifen, damit keine neuen entstehen.",
        ],
    ), // tip471
    (
        "banding_reduction",
        "sigma",
        [
            "How bright a pixel must be to be ignored. Lower ignores more.",
            "Quanto deve essere luminoso un pixel per essere ignorato. Più basso ne ignora di più.",
            "Qué tan brillante debe ser un píxel para ignorarse. Más bajo ignora más.",
            "Luminosité à partir de laquelle un pixel est ignoré. Plus bas en ignore davantage.",
            "Wie hell ein Pixel sein muss, um ignoriert zu werden. Niedriger ignoriert mehr.",
        ],
    ), // tip472
    (
        "banding_reduction",
        "axis",
        [
            "Rows removes horizontal stripes, columns removes vertical ones.",
            "Righe toglie le strisce orizzontali, colonne quelle verticali.",
            "Filas quita las franjas horizontales, columnas las verticales.",
            "Lignes retire les bandes horizontales, colonnes les verticales.",
            "Zeilen entfernt waagrechte Streifen, Spalten senkrechte.",
        ],
    ), // tip473
    (
        "banding_reduction",
        "channels",
        [
            "Which colours to correct: 1 red, 2 green, 3 blue, separated by commas. Empty means all.",
            "Quali colori correggere: 1 rosso, 2 verde, 3 blu, separati da virgole. Vuoto significa tutti.",
            "Qué colores corregir: 1 rojo, 2 verde, 3 azul, separados por comas. Vacío significa todos.",
            "Couleurs à corriger : 1 rouge, 2 vert, 3 bleu, séparées par des virgules. Vide signifie toutes.",
            "Welche Farben korrigiert werden: 1 Rot, 2 Grün, 3 Blau, durch Kommas getrennt. Leer heißt alle.",
        ],
    ), // tip474
    (
        "linear_defect",
        "p0",
        [
            "Where the line to repair starts (click on the image).",
            "Dove inizia la linea da riparare (clicca sull'immagine).",
            "Dónde empieza la línea que se repara (haz clic en la imagen).",
            "Début de la ligne à réparer (cliquez sur l'image).",
            "Wo die zu reparierende Linie beginnt (ins Bild klicken).",
        ],
    ), // tip475
    (
        "linear_defect",
        "p1",
        [
            "Where the line to repair ends.",
            "Dove finisce la linea da riparare.",
            "Dónde termina la línea que se repara.",
            "Fin de la ligne à réparer.",
            "Wo die zu reparierende Linie endet.",
        ],
    ), // tip476
    (
        "linear_defect",
        "mid",
        [
            "A middle point to follow a curved line. Empty for a straight one.",
            "Un punto intermedio per seguire una linea curva. Vuoto per una dritta.",
            "Un punto medio para seguir una línea curva. Vacío para una recta.",
            "Un point intermédiaire pour suivre une ligne courbe. Vide pour une droite.",
            "Ein Mittelpunkt für eine gebogene Linie. Leer für eine gerade.",
        ],
    ), // tip477
    (
        "linear_defect",
        "thickness",
        [
            "How wide the repaired strip is.",
            "Quanto è larga la striscia riparata.",
            "Qué tan ancha es la franja reparada.",
            "Largeur de la bande réparée.",
            "Wie breit der reparierte Streifen ist.",
        ],
    ), // tip478
    (
        "linear_defect",
        "feather",
        [
            "How softly the repair blends into its surroundings.",
            "Quanto dolcemente la riparazione si fonde con ciò che la circonda.",
            "Con qué suavidad se funde la reparación con su entorno.",
            "Douceur du raccord de la réparation avec son entourage.",
            "Wie weich die Reparatur in die Umgebung übergeht.",
        ],
    ), // tip479
    (
        "linear_defect",
        "opacity",
        [
            "How much of the repair is applied. 1 is full.",
            "Quanta parte della riparazione viene applicata. 1 è piena.",
            "Cuánto de la reparación se aplica. 1 es total.",
            "Part de la réparation appliquée. 1 est complète.",
            "Wie viel von der Reparatur angewendet wird. 1 voll.",
        ],
    ), // tip480
    (
        "linear_defect",
        "full",
        [
            "Extends the repair along the line to the edges of the image.",
            "Estende la riparazione lungo la linea fino ai bordi dell'immagine.",
            "Extiende la reparación a lo largo de la línea hasta los bordes de la imagen.",
            "Prolonge la réparation le long de la ligne jusqu'aux bords de l'image.",
            "Verlängert die Reparatur entlang der Linie bis zum Bildrand.",
        ],
    ), // tip481
    (
        "linear_defect",
        "channels",
        [
            "Which colours to repair: 1 red, 2 green, 3 blue, separated by commas. Empty means all.",
            "Quali colori riparare: 1 rosso, 2 verde, 3 blu, separati da virgole. Vuoto significa tutti.",
            "Qué colores reparar: 1 rojo, 2 verde, 3 azul, separados por comas. Vacío significa todos.",
            "Couleurs à réparer : 1 rouge, 2 vert, 3 bleu, séparées par des virgules. Vide signifie toutes.",
            "Welche Farben repariert werden: 1 Rot, 2 Grün, 3 Blau, durch Kommas getrennt. Leer heißt alle.",
        ],
    ), // tip482
    (
        "cosme",
        "cfa",
        [
            "Tick it if the image is a raw colour camera image not yet converted to colour (it looks like a fine grey checkerboard).",
            "Spuntalo se l'immagine è un grezzo di camera a colori non ancora convertito a colori (sembra una fine scacchiera grigia).",
            "Márcalo si la imagen es un bruto de cámara en color aún sin convertir a color (parece un fino tablero gris).",
            "Cochez si l'image est un brut de caméra couleur pas encore converti en couleur (elle ressemble à un fin damier gris).",
            "Ankreuzen, wenn das Bild ein noch nicht in Farbe umgewandeltes Rohbild einer Farbkamera ist (es sieht wie ein feines graues Schachbrett aus).",
        ],
    ), // tip483
    (
        "cosme",
        "file",
        [
            "A list of known bad pixels. Leave empty to find bright and dark specks automatically.",
            "Un elenco di pixel difettosi noti. Lascia vuoto per trovare automaticamente i puntini chiari e scuri.",
            "Una lista de píxeles defectuosos conocidos. Déjalo vacío para encontrar automáticamente los puntos claros y oscuros.",
            "Une liste de pixels défectueux connus. Laissez vide pour trouver automatiquement les points clairs et sombres.",
            "Eine Liste bekannter Fehlpixel. Leer lassen, um helle und dunkle Punkte automatisch zu finden.",
        ],
    ), // tip484
    (
        "cosme",
        "hot",
        [
            "How strongly a bright speck must stand out to be fixed. Lower fixes more.",
            "Quanto deve risaltare un puntino chiaro per essere corretto. Più basso ne corregge di più.",
            "Cuánto debe destacar un punto claro para corregirse. Más bajo corrige más.",
            "À quel point un point clair doit ressortir pour être corrigé. Plus bas en corrige davantage.",
            "Wie stark ein heller Punkt hervorstechen muss, um korrigiert zu werden. Niedriger korrigiert mehr.",
        ],
    ), // tip485
    (
        "cosme",
        "cold",
        [
            "How strongly a dark speck must stand out to be fixed. Lower fixes more.",
            "Quanto deve risaltare un puntino scuro per essere corretto. Più basso ne corregge di più.",
            "Cuánto debe destacar un punto oscuro para corregirse. Más bajo corrige más.",
            "À quel point un point sombre doit ressortir pour être corrigé. Plus bas en corrige davantage.",
            "Wie stark ein dunkler Punkt hervorstechen muss, um korrigiert zu werden. Niedriger korrigiert mehr.",
        ],
    ), // tip486
    (
        "isophote",
        "cx",
        [
            "Horizontal position of the galaxy centre. 0 uses the middle of the image.",
            "Posizione orizzontale del centro della galassia. 0 usa il centro dell'immagine.",
            "Posición horizontal del centro de la galaxia. 0 usa el centro de la imagen.",
            "Position horizontale du centre de la galaxie. 0 utilise le milieu de l'image.",
            "Waagrechte Position der Galaxienmitte. 0 nimmt die Bildmitte.",
        ],
    ), // tip487
    (
        "isophote",
        "cy",
        [
            "Vertical position of the galaxy centre. 0 uses the middle of the image.",
            "Posizione verticale del centro della galassia. 0 usa il centro dell'immagine.",
            "Posición vertical del centro de la galaxia. 0 usa el centro de la imagen.",
            "Position verticale du centre de la galaxie. 0 utilise le milieu de l'image.",
            "Senkrechte Position der Galaxienmitte. 0 nimmt die Bildmitte.",
        ],
    ), // tip488
    (
        "isophote",
        "sma0",
        [
            "Size of the first ellipse, in pixels.",
            "Dimensione della prima ellisse, in pixel.",
            "Tamaño de la primera elipse, en píxeles.",
            "Taille de la première ellipse, en pixels.",
            "Größe der ersten Ellipse, in Pixeln.",
        ],
    ), // tip489
    (
        "isophote",
        "eps",
        [
            "How flattened the first ellipse is. 0 is a circle.",
            "Quanto è schiacciata la prima ellisse. 0 è un cerchio.",
            "Qué tan achatada es la primera elipse. 0 es un círculo.",
            "Aplatissement de la première ellipse. 0 est un cercle.",
            "Wie abgeflacht die erste Ellipse ist. 0 ist ein Kreis.",
        ],
    ), // tip490
    (
        "isophote",
        "pa",
        [
            "Direction of the long side of the galaxy, in degrees.",
            "Direzione del lato lungo della galassia, in gradi.",
            "Dirección del lado largo de la galaxia, en grados.",
            "Direction du grand axe de la galaxie, en degrés.",
            "Richtung der Längsachse der Galaxie, in Grad.",
        ],
    ), // tip491
    (
        "isophote",
        "minsma",
        [
            "Size of the smallest ellipse. 0 starts from the centre.",
            "Dimensione dell'ellisse più piccola. 0 parte dal centro.",
            "Tamaño de la elipse más pequeña. 0 empieza en el centro.",
            "Taille de la plus petite ellipse. 0 part du centre.",
            "Größe der kleinsten Ellipse. 0 beginnt in der Mitte.",
        ],
    ), // tip492
    (
        "isophote",
        "maxsma",
        [
            "Size of the largest ellipse. 0 goes to the edge of the image.",
            "Dimensione dell'ellisse più grande. 0 arriva al bordo dell'immagine.",
            "Tamaño de la elipse más grande. 0 llega al borde de la imagen.",
            "Taille de la plus grande ellipse. 0 va jusqu'au bord de l'image.",
            "Größe der größten Ellipse. 0 reicht bis zum Bildrand.",
        ],
    ), // tip493
    (
        "isophote",
        "step",
        [
            "How much each ellipse grows over the previous one. Smaller gives more ellipses.",
            "Quanto cresce ogni ellisse rispetto alla precedente. Più piccolo dà più ellissi.",
            "Cuánto crece cada elipse respecto a la anterior. Más pequeño da más elipses.",
            "Croissance de chaque ellipse par rapport à la précédente. Plus petit donne plus d'ellipses.",
            "Wie stark jede Ellipse gegenüber der vorigen wächst. Kleiner ergibt mehr Ellipsen.",
        ],
    ), // tip494
    (
        "isophote",
        "sclip",
        [
            "Ignores stars and odd pixels along each ellipse. Lower ignores more.",
            "Ignora stelle e pixel anomali lungo ogni ellisse. Più basso ne ignora di più.",
            "Ignora estrellas y píxeles anómalos a lo largo de cada elipse. Más bajo ignora más.",
            "Ignore étoiles et pixels anormaux le long de chaque ellipse. Plus bas en ignore davantage.",
            "Ignoriert Sterne und Ausreißer entlang jeder Ellipse. Niedriger ignoriert mehr.",
        ],
    ), // tip495
    (
        "isophote",
        "nclip",
        [
            "How many times stars and odd pixels are searched for and ignored.",
            "Quante volte vengono cercati e ignorati stelle e pixel anomali.",
            "Cuántas veces se buscan e ignoran estrellas y píxeles anómalos.",
            "Nombre de recherches des étoiles et pixels anormaux à ignorer.",
            "Wie oft Sterne und Ausreißer gesucht und ignoriert werden.",
        ],
    ), // tip496
    (
        "isophote",
        "downsample",
        [
            "Works on a smaller copy of the image to go faster.",
            "Lavora su una copia più piccola dell'immagine per andare più veloce.",
            "Trabaja sobre una copia más pequeña de la imagen para ir más rápido.",
            "Travaille sur une copie réduite de l'image pour aller plus vite.",
            "Arbeitet zur Beschleunigung mit einer verkleinerten Kopie.",
        ],
    ), // tip497
    (
        "isophote",
        "wedge",
        [
            "A slice to ignore, as angle and width in degrees (for example a nearby star or a dust lane). Empty for none.",
            "Uno spicchio da ignorare, come angolo e larghezza in gradi (per esempio una stella vicina o una banda di polvere). Vuoto per nessuno.",
            "Una porción a ignorar, como ángulo y anchura en grados (por ejemplo una estrella cercana o una banda de polvo). Vacío para ninguna.",
            "Une part à ignorer, en angle et largeur en degrés (par exemple une étoile proche ou une bande de poussière). Vide pour aucune.",
            "Ein zu ignorierender Sektor als Winkel und Breite in Grad (zum Beispiel ein naher Stern oder ein Staubband). Leer für keinen.",
        ],
    ), // tip498
    (
        "isophote",
        "fix_center",
        [
            "Keeps all ellipses on the same centre.",
            "Mantiene tutte le ellissi sullo stesso centro.",
            "Mantiene todas las elipses en el mismo centro.",
            "Garde toutes les ellipses sur le même centre.",
            "Hält alle Ellipsen auf derselben Mitte.",
        ],
    ), // tip499
    (
        "isophote",
        "fix_pa",
        [
            "Keeps all ellipses pointing the same way.",
            "Mantiene tutte le ellissi orientate allo stesso modo.",
            "Mantiene todas las elipses orientadas igual.",
            "Garde toutes les ellipses dans la même direction.",
            "Hält alle Ellipsen gleich ausgerichtet.",
        ],
    ), // tip500
    (
        "isophote",
        "fix_eps",
        [
            "Keeps all ellipses equally flattened.",
            "Mantiene tutte le ellissi ugualmente schiacciate.",
            "Mantiene todas las elipses igual de achatadas.",
            "Garde toutes les ellipses aussi aplaties.",
            "Hält alle Ellipsen gleich abgeflacht.",
        ],
    ), // tip501
    (
        "isophote",
        "high_harm",
        [
            "Lets the ellipses take slightly boxy or pointed shapes, for a more accurate model.",
            "Permette alle ellissi forme un po' squadrate o appuntite, per un modello più preciso.",
            "Permite a las elipses formas algo cuadradas o puntiagudas, para un modelo más preciso.",
            "Permet aux ellipses des formes un peu carrées ou pointues, pour un modèle plus précis.",
            "Erlaubt leicht kastenförmige oder spitze Ellipsen für ein genaueres Modell.",
        ],
    ), // tip502
    (
        "isophote",
        "model",
        [
            "Where to save the smooth galaxy model. Empty to not save it.",
            "Dove salvare il modello liscio della galassia. Vuoto per non salvarlo.",
            "Dónde guardar el modelo suave de la galaxia. Vacío para no guardarlo.",
            "Où enregistrer le modèle lisse de la galaxie. Vide pour ne pas l'enregistrer.",
            "Wo das glatte Galaxienmodell gespeichert wird. Leer, um es nicht zu speichern.",
        ],
    ), // tip503
    (
        "isophote",
        "residual",
        [
            "Where to save the image minus the model, which shows hidden structures. Empty to not save it.",
            "Dove salvare l'immagine meno il modello, che mostra le strutture nascoste. Vuoto per non salvarla.",
            "Dónde guardar la imagen menos el modelo, que muestra estructuras ocultas. Vacío para no guardarla.",
            "Où enregistrer l'image moins le modèle, qui révèle des structures cachées. Vide pour ne pas l'enregistrer.",
            "Wo das Bild minus Modell gespeichert wird, das verborgene Strukturen zeigt. Leer, um es nicht zu speichern.",
        ],
    ), // tip504
    (
        "isophote",
        "table",
        [
            "Where to save the table of the ellipses. Empty to not save it.",
            "Dove salvare la tabella delle ellissi. Vuoto per non salvarla.",
            "Dónde guardar la tabla de las elipses. Vacío para no guardarla.",
            "Où enregistrer le tableau des ellipses. Vide pour ne pas l'enregistrer.",
            "Wo die Tabelle der Ellipsen gespeichert wird. Leer, um sie nicht zu speichern.",
        ],
    ), // tip505
    (
        "neg",
        "mode",
        [
            "How the image is inverted. Negative (1 - x) is the normal photographic negative.",
            "Come viene invertita l'immagine. Negativo (1 - x) è il normale negativo fotografico.",
            "Cómo se invierte la imagen. Negativo (1 - x) es el negativo fotográfico normal.",
            "Façon d'inverser l'image. Négatif (1 - x) est le négatif photo classique.",
            "Wie das Bild invertiert wird. Negativ (1 - x) ist das normale Fotonegativ.",
        ],
    ), // tip506
    (
        "wavescale_hdr",
        "scales",
        [
            "How large the structures handled can be. Higher affects bigger areas.",
            "Quanto possono essere grandi le strutture trattate. Più alto tocca zone più grandi.",
            "Qué tan grandes pueden ser las estructuras tratadas. Más alto afecta zonas mayores.",
            "Taille des structures traitées. Plus haut touche de plus grandes zones.",
            "Wie groß die bearbeiteten Strukturen sein dürfen. Höher betrifft größere Bereiche.",
        ],
    ), // tip507
    (
        "wavescale_hdr",
        "compression",
        [
            "How much bright areas are tamed to show the detail inside them.",
            "Quanto vengono attenuate le zone luminose per mostrarne i dettagli interni.",
            "Cuánto se atenúan las zonas brillantes para mostrar su detalle interior.",
            "Atténuation des zones claires pour révéler leurs détails.",
            "Wie stark helle Bereiche gedämpft werden, um ihre Details zu zeigen.",
        ],
    ), // tip508
    (
        "wavescale_hdr",
        "mask_gamma",
        [
            "How much the effect is limited to the brightest areas. Higher keeps darker areas untouched.",
            "Quanto l'effetto è limitato alle zone più luminose. Più alto lascia intatte le zone scure.",
            "Cuánto se limita el efecto a las zonas más brillantes. Más alto deja intactas las zonas oscuras.",
            "Limitation de l'effet aux zones les plus claires. Plus haut laisse les zones sombres intactes.",
            "Wie stark der Effekt auf die hellsten Bereiche begrenzt wird. Höher lässt dunkle Bereiche unberührt.",
        ],
    ), // tip509
    (
        "wavescale_hdr",
        "dim_gamma",
        [
            "Darkens the result a little. 1 leaves it as it is.",
            "Scurisce un po' il risultato. 1 lo lascia com'è.",
            "Oscurece un poco el resultado. 1 lo deja igual.",
            "Assombrit un peu le résultat. 1 le laisse tel quel.",
            "Dunkelt das Ergebnis etwas ab. 1 lässt es unverändert.",
        ],
    ), // tip510
    (
        "wavescale_hdr",
        "opacity",
        [
            "How much of the result is used. 1 uses all of it.",
            "Quanta parte del risultato viene usata. 1 lo usa tutto.",
            "Cuánto del resultado se usa. 1 lo usa todo.",
            "Part du résultat utilisée. 1 l'utilise entièrement.",
            "Wie viel vom Ergebnis verwendet wird. 1 alles.",
        ],
    ), // tip511
    (
        "wavescale_dark_enhance",
        "scales",
        [
            "How large the dark structures enhanced can be.",
            "Quanto possono essere grandi le strutture scure rinforzate.",
            "Qué tan grandes pueden ser las estructuras oscuras reforzadas.",
            "Taille des structures sombres renforcées.",
            "Wie groß die verstärkten dunklen Strukturen sein dürfen.",
        ],
    ), // tip512
    (
        "wavescale_dark_enhance",
        "boost",
        [
            "How much dark lanes and dust are brought out.",
            "Quanto vengono messe in risalto le bande scure e le polveri.",
            "Cuánto se resaltan las bandas oscuras y el polvo.",
            "Mise en valeur des bandes sombres et des poussières.",
            "Wie stark dunkle Bänder und Staub hervorgehoben werden.",
        ],
    ), // tip513
    (
        "wavescale_dark_enhance",
        "mask_gamma",
        [
            "How much the effect is limited to the darkest areas.",
            "Quanto l'effetto è limitato alle zone più scure.",
            "Cuánto se limita el efecto a las zonas más oscuras.",
            "Limitation de l'effet aux zones les plus sombres.",
            "Wie stark der Effekt auf die dunkelsten Bereiche begrenzt wird.",
        ],
    ), // tip514
    (
        "wavescale_dark_enhance",
        "iterations",
        [
            "How many times the effect is repeated.",
            "Quante volte viene ripetuto l'effetto.",
            "Cuántas veces se repite el efecto.",
            "Nombre de répétitions de l'effet.",
            "Wie oft der Effekt wiederholt wird.",
        ],
    ), // tip515
    (
        "wavescale_dark_enhance",
        "mask",
        [
            "Your own black-and-white mask of the same size, to choose where the effect is applied.",
            "Una tua maschera in bianco e nero della stessa dimensione, per scegliere dove applicare l'effetto.",
            "Tu propia máscara en blanco y negro del mismo tamaño, para elegir dónde se aplica el efecto.",
            "Votre propre masque noir et blanc de même taille, pour choisir où appliquer l'effet.",
            "Eine eigene Schwarzweißmaske gleicher Größe, um festzulegen, wo der Effekt wirkt.",
        ],
    ), // tip516
    (
        "clahe",
        "clip",
        [
            "How much local contrast is added. Higher is stronger but can make noise visible.",
            "Quanto contrasto locale viene aggiunto. Più alto è più forte ma può rendere visibile il rumore.",
            "Cuánto contraste local se añade. Más alto es más fuerte pero puede hacer visible el ruido.",
            "Contraste local ajouté. Plus haut est plus fort mais peut faire ressortir le bruit.",
            "Wie viel lokaler Kontrast hinzukommt. Höher ist stärker, kann aber Rauschen sichtbar machen.",
        ],
    ), // tip517
    (
        "clahe",
        "size",
        [
            "Into how many areas the image is split. More areas give a more local effect.",
            "In quante zone viene divisa l'immagine. Più zone danno un effetto più locale.",
            "En cuántas zonas se divide la imagen. Más zonas dan un efecto más local.",
            "Nombre de zones de l'image. Plus de zones donnent un effet plus local.",
            "In wie viele Bereiche das Bild geteilt wird. Mehr Bereiche ergeben einen lokaleren Effekt.",
        ],
    ), // tip518
    (
        "clahe",
        "opacity",
        [
            "How much of the result is used. 100% uses all of it.",
            "Quanta parte del risultato viene usata. 100% lo usa tutto.",
            "Cuánto del resultado se usa. 100% lo usa todo.",
            "Part du résultat utilisée. 100 % l'utilise entièrement.",
            "Wie viel vom Ergebnis verwendet wird. 100 % alles.",
        ],
    ), // tip519
    (
        "star_halo_removal",
        "level",
        [
            "How much of the glow around bright stars is removed.",
            "Quanta parte del bagliore attorno alle stelle luminose viene tolta.",
            "Cuánto del resplandor alrededor de las estrellas brillantes se quita.",
            "Part de la lueur autour des étoiles brillantes retirée.",
            "Wie viel vom Schein um helle Sterne entfernt wird.",
        ],
    ), // tip520
    (
        "star_halo_removal",
        "linear",
        [
            "Tick it if the image is still dark (not yet stretched).",
            "Spuntalo se l'immagine è ancora scura (non ancora stirata).",
            "Márcalo si la imagen aún está oscura (sin estirar).",
            "Cochez si l'image est encore sombre (pas encore étirée).",
            "Ankreuzen, wenn das Bild noch dunkel (ungestreckt) ist.",
        ],
    ), // tip521
    (
        "morphology",
        "op",
        [
            "Erode shrinks bright areas (smaller stars), Dilate grows them; Open and Close combine the two.",
            "Erodi restringe le zone luminose (stelle più piccole), Dilata le allarga; Apertura e Chiusura combinano le due.",
            "Erosionar encoge las zonas brillantes (estrellas más pequeñas), Dilatar las agranda; Apertura y Cierre combinan ambas.",
            "Éroder rétrécit les zones claires (étoiles plus petites), Dilater les agrandit ; Ouverture et Fermeture combinent les deux.",
            "Erodieren verkleinert helle Bereiche (kleinere Sterne), Dilatieren vergrößert sie; Öffnen und Schließen kombinieren beides.",
        ],
    ), // tip522
    (
        "morphology",
        "size",
        [
            "How strong the effect is, as a size in pixels.",
            "Quanto è forte l'effetto, come dimensione in pixel.",
            "Qué tan fuerte es el efecto, como tamaño en píxeles.",
            "Force de l'effet, en taille de pixels.",
            "Wie stark der Effekt ist, als Größe in Pixeln.",
        ],
    ), // tip523
    (
        "morphology",
        "iterations",
        [
            "How many times the effect is repeated.",
            "Quante volte viene ripetuto l'effetto.",
            "Cuántas veces se repite el efecto.",
            "Nombre de répétitions de l'effet.",
            "Wie oft der Effekt wiederholt wird.",
        ],
    ), // tip524
    (
        "multiscale_decomp",
        "layers",
        [
            "Into how many detail sizes the image is split.",
            "In quante dimensioni di dettaglio viene divisa l'immagine.",
            "En cuántos tamaños de detalle se divide la imagen.",
            "Nombre de tailles de détails de l'image.",
            "In wie viele Detailgrößen das Bild zerlegt wird.",
        ],
    ), // tip525
    (
        "multiscale_decomp",
        "sigma",
        [
            "Size of the finest details, in pixels. The next layers are each twice as large.",
            "Dimensione dei dettagli più fini, in pixel. Gli strati successivi sono ognuno il doppio.",
            "Tamaño de los detalles más finos, en píxeles. Cada capa siguiente es el doble.",
            "Taille des détails les plus fins, en pixels. Chaque couche suivante est deux fois plus grande.",
            "Größe der feinsten Details in Pixeln. Jede weitere Ebene ist doppelt so groß.",
        ],
    ), // tip526
    (
        "multiscale_decomp",
        "mode",
        [
            "Soft Thresholding also cleans weak noise in each layer; Linear only scales the layers.",
            "Soglia morbida pulisce anche il rumore debole in ogni strato; Lineare scala soltanto gli strati.",
            "Umbral suave también limpia el ruido débil de cada capa; Lineal solo escala las capas.",
            "Seuillage doux nettoie aussi le bruit faible de chaque couche ; Linéaire ne fait que pondérer les couches.",
            "Weiche Schwelle entfernt auch schwaches Rauschen je Ebene; Linear skaliert nur die Ebenen.",
        ],
    ), // tip527
    (
        "multiscale_decomp",
        "residual",
        [
            "Keeps the large-scale base of the image. Turn it off to see only the details.",
            "Mantiene la base a grande scala dell'immagine. Spegnilo per vedere solo i dettagli.",
            "Mantiene la base a gran escala de la imagen. Desactívalo para ver solo los detalles.",
            "Garde la base à grande échelle de l'image. Désactivez-le pour ne voir que les détails.",
            "Behält die großflächige Grundlage des Bildes. Ausschalten, um nur die Details zu sehen.",
        ],
    ), // tip528
    (
        "star_analysis",
        "channel",
        [
            "Which colour the stars are measured in.",
            "In quale colore vengono misurate le stelle.",
            "En qué color se miden las estrellas.",
            "Couleur dans laquelle les étoiles sont mesurées.",
            "In welcher Farbe die Sterne gemessen werden.",
        ],
    ), // tip529
    (
        "star_analysis",
        "list",
        [
            "Also writes one line per star: position, brightness, size and colour.",
            "Scrive anche una riga per stella: posizione, luminosità, dimensione e colore.",
            "Escribe también una línea por estrella: posición, brillo, tamaño y color.",
            "Écrit aussi une ligne par étoile : position, luminosité, taille et couleur.",
            "Schreibt zusätzlich eine Zeile pro Stern: Position, Helligkeit, Größe und Farbe.",
        ],
    ), // tip530
    (
        "aberration_inspector",
        "grid",
        [
            "How many pieces per side are shown, taken from the corners, the edges and the centre, to compare star shapes.",
            "Quanti pezzi per lato vengono mostrati, presi da angoli, bordi e centro, per confrontare la forma delle stelle.",
            "Cuántos trozos por lado se muestran, tomados de esquinas, bordes y centro, para comparar la forma de las estrellas.",
            "Nombre de morceaux par côté affichés, pris aux coins, aux bords et au centre, pour comparer la forme des étoiles.",
            "Wie viele Ausschnitte pro Seite gezeigt werden (Ecken, Ränder, Mitte), um Sternformen zu vergleichen.",
        ],
    ), // tip531
    (
        "aberration_inspector",
        "crop",
        [
            "Size of each piece, in pixels.",
            "Dimensione di ogni pezzo, in pixel.",
            "Tamaño de cada trozo, en píxeles.",
            "Taille de chaque morceau, en pixels.",
            "Größe jedes Ausschnitts, in Pixeln.",
        ],
    ), // tip532
    (
        "psf_kernel",
        "radius",
        [
            "How big the star shape is, in pixels.",
            "Quanto è grande la forma della stella, in pixel.",
            "Qué tan grande es la forma de la estrella, en píxeles.",
            "Taille de la forme d'étoile, en pixels.",
            "Wie groß die Sternform ist, in Pixeln.",
        ],
    ), // tip533
    (
        "psf_kernel",
        "kurtosis",
        [
            "The shape of the star edge: below 1 it has a wider glow, above 1 it ends more sharply.",
            "La forma del bordo della stella: sotto 1 ha un alone più ampio, sopra 1 finisce più nettamente.",
            "La forma del borde de la estrella: por debajo de 1 tiene un halo más amplio, por encima termina más nítido.",
            "Forme du bord de l'étoile : en dessous de 1 la lueur est plus large, au-dessus elle s'arrête plus net.",
            "Die Randform des Sterns: unter 1 ein breiterer Schein, über 1 endet er schärfer.",
        ],
    ), // tip534
    (
        "psf_kernel",
        "aspect",
        [
            "How round the star is. 1 is perfectly round.",
            "Quanto è rotonda la stella. 1 è perfettamente rotonda.",
            "Qué tan redonda es la estrella. 1 es perfectamente redonda.",
            "Rondeur de l'étoile. 1 est parfaitement rond.",
            "Wie rund der Stern ist. 1 ist ganz rund.",
        ],
    ), // tip535
    (
        "psf_kernel",
        "rotation",
        [
            "Direction of an oval star, in degrees.",
            "Direzione di una stella ovale, in gradi.",
            "Dirección de una estrella ovalada, en grados.",
            "Orientation d'une étoile ovale, en degrés.",
            "Richtung eines ovalen Sterns, in Grad.",
        ],
    ), // tip536
    (
        "psf_kernel",
        "out",
        [
            "Where to save the star shape, to use it later in Deconvolution.",
            "Dove salvare la forma della stella, per usarla poi nella Deconvoluzione.",
            "Dónde guardar la forma de la estrella, para usarla luego en la Deconvolución.",
            "Où enregistrer la forme d'étoile, pour l'utiliser ensuite en Déconvolution.",
            "Wo die Sternform gespeichert wird, um sie später in der Dekonvolution zu nutzen.",
        ],
    ), // tip537
    (
        "psf_viewer",
        "auto",
        [
            "Lowers the threshold by itself until enough stars are found.",
            "Abbassa da solo la soglia finché trova abbastanza stelle.",
            "Baja el umbral por sí solo hasta encontrar suficientes estrellas.",
            "Abaisse seul le seuil jusqu'à trouver assez d'étoiles.",
            "Senkt die Schwelle selbst, bis genug Sterne gefunden sind.",
        ],
    ), // tip538
    (
        "psf_viewer",
        "thresh",
        [
            "How bright a star must be to be used. Lower finds more stars.",
            "Quanto deve essere luminosa una stella per essere usata. Più basso trova più stelle.",
            "Qué tan brillante debe ser una estrella para usarse. Más bajo encuentra más estrellas.",
            "Luminosité minimale d'une étoile utilisée. Plus bas en trouve davantage.",
            "Wie hell ein Stern sein muss, um verwendet zu werden. Niedriger findet mehr Sterne.",
        ],
    ), // tip539
    (
        "psf_viewer",
        "stars",
        [
            "How many stars to look for.",
            "Quante stelle cercare.",
            "Cuántas estrellas buscar.",
            "Nombre d'étoiles à rechercher.",
            "Wie viele Sterne gesucht werden.",
        ],
    ), // tip540
    (
        "psf_viewer",
        "out",
        [
            "Where to save the average star shape, to use it in Deconvolution. Empty to not save it.",
            "Dove salvare la forma media delle stelle, da usare nella Deconvoluzione. Vuoto per non salvarla.",
            "Dónde guardar la forma media de las estrellas, para usarla en la Deconvolución. Vacío para no guardarla.",
            "Où enregistrer la forme moyenne des étoiles, pour la Déconvolution. Vide pour ne pas l'enregistrer.",
            "Wo die mittlere Sternform für die Dekonvolution gespeichert wird. Leer, um sie nicht zu speichern.",
        ],
    ), // tip541
    (
        "dynpsf",
        "x",
        [
            "Horizontal position of the star. Empty uses the brightest point of the image.",
            "Posizione orizzontale della stella. Vuoto usa il punto più luminoso dell'immagine.",
            "Posición horizontal de la estrella. Vacío usa el punto más brillante de la imagen.",
            "Position horizontale de l'étoile. Vide utilise le point le plus lumineux.",
            "Waagrechte Position des Sterns. Leer nimmt den hellsten Bildpunkt.",
        ],
    ), // tip542
    (
        "dynpsf",
        "y",
        [
            "Vertical position of the star. Empty uses the brightest point of the image.",
            "Posizione verticale della stella. Vuoto usa il punto più luminoso dell'immagine.",
            "Posición vertical de la estrella. Vacío usa el punto más brillante de la imagen.",
            "Position verticale de l'étoile. Vide utilise le point le plus lumineux.",
            "Senkrechte Position des Sterns. Leer nimmt den hellsten Bildpunkt.",
        ],
    ), // tip543
    (
        "dynpsf",
        "radius",
        [
            "How large an area around the star is measured, in pixels.",
            "Quanto è grande la zona misurata attorno alla stella, in pixel.",
            "Qué tan grande es la zona medida alrededor de la estrella, en píxeles.",
            "Taille de la zone mesurée autour de l'étoile, en pixels.",
            "Wie groß der gemessene Bereich um den Stern ist, in Pixeln.",
        ],
    ), // tip544
    (
        "dither_analysis",
        "file",
        [
            "The aligned sequence (.seq) or an alignment file (.sasd) to check how much the frames moved.",
            "La sequenza allineata (.seq) o un file di allineamento (.sasd) per vedere quanto si sono spostati gli scatti.",
            "La secuencia alineada (.seq) o un archivo de alineación (.sasd) para ver cuánto se movieron las tomas.",
            "La séquence alignée (.seq) ou un fichier d'alignement (.sasd) pour voir de combien les poses ont bougé.",
            "Die ausgerichtete Sequenz (.seq) oder eine Ausrichtungsdatei (.sasd), um zu sehen, wie weit sich die Bilder bewegten.",
        ],
    ), // tip545
    (
        "focal_plane",
        "pixel",
        [
            "Size of a camera pixel in microns. 0 reads it from the image.",
            "Dimensione di un pixel della camera in micron. 0 la legge dall'immagine.",
            "Tamaño de un píxel de la cámara en micras. 0 lo lee de la imagen.",
            "Taille d'un pixel de la caméra en microns. 0 la lit dans l'image.",
            "Pixelgröße der Kamera in Mikrometern. 0 liest sie aus dem Bild.",
        ],
    ), // tip546
    (
        "focal_plane",
        "focal",
        [
            "Focal length of the telescope in mm. 0 reads it from the image.",
            "Lunghezza focale del telescopio in mm. 0 la legge dall'immagine.",
            "Distancia focal del telescopio en mm. 0 la lee de la imagen.",
            "Focale du télescope en mm. 0 la lit dans l'image.",
            "Brennweite des Teleskops in mm. 0 liest sie aus dem Bild.",
        ],
    ), // tip547
    (
        "focal_plane",
        "aperture",
        [
            "Diameter of the telescope in mm. 0 reads it from the image.",
            "Diametro del telescopio in mm. 0 lo legge dall'immagine.",
            "Diámetro del telescopio en mm. 0 lo lee de la imagen.",
            "Diamètre du télescope en mm. 0 le lit dans l'image.",
            "Durchmesser des Teleskops in mm. 0 liest ihn aus dem Bild.",
        ],
    ), // tip548
    (
        "focal_plane",
        "thresh",
        [
            "How bright a star must be to be measured. Lower finds more stars.",
            "Quanto deve essere luminosa una stella per essere misurata. Più basso trova più stelle.",
            "Qué tan brillante debe ser una estrella para medirse. Más bajo encuentra más estrellas.",
            "Luminosité minimale d'une étoile mesurée. Plus bas en trouve davantage.",
            "Wie hell ein Stern sein muss, um gemessen zu werden. Niedriger findet mehr Sterne.",
        ],
    ), // tip549
    (
        "focal_plane",
        "stars",
        [
            "How many stars to look for.",
            "Quante stelle cercare.",
            "Cuántas estrellas buscar.",
            "Nombre d'étoiles à rechercher.",
            "Wie viele Sterne gesucht werden.",
        ],
    ), // tip550
    (
        "focal_plane",
        "prefix",
        [
            "Name used for the saved maps. Empty to not save them.",
            "Nome usato per le mappe salvate. Vuoto per non salvarle.",
            "Nombre usado para los mapas guardados. Vacío para no guardarlos.",
            "Nom des cartes enregistrées. Vide pour ne pas les enregistrer.",
            "Name der gespeicherten Karten. Leer, um sie nicht zu speichern.",
        ],
    ), // tip551
    (
        "detect_streaks",
        "bright",
        [
            "Looks only for bright trails, such as satellites and planes.",
            "Cerca solo le scie luminose, come satelliti e aerei.",
            "Busca solo rastros brillantes, como satélites y aviones.",
            "Ne cherche que les traînées brillantes, comme satellites et avions.",
            "Sucht nur helle Spuren wie Satelliten und Flugzeuge.",
        ],
    ), // tip552
    (
        "detect_streaks",
        "length",
        [
            "Shortest trail to report, in pixels. 0 chooses by itself.",
            "Scia più corta da segnalare, in pixel. 0 sceglie da solo.",
            "Rastro más corto que se informa, en píxeles. 0 elige solo.",
            "Traînée la plus courte signalée, en pixels. 0 choisit seul.",
            "Kürzeste gemeldete Spur in Pixeln. 0 wählt selbst.",
        ],
    ), // tip553
    (
        "platesolve",
        "ra",
        [
            "Approximate position of the centre of your image in the sky. Leave both at 0 if you do not know it (slower).",
            "Posizione approssimativa del centro della tua immagine nel cielo. Lascia entrambi a 0 se non la conosci (più lento).",
            "Posición aproximada del centro de tu imagen en el cielo. Deja ambos en 0 si no la conoces (más lento).",
            "Position approximative du centre de l'image dans le ciel. Laissez les deux à 0 si vous ne la connaissez pas (plus lent).",
            "Ungefähre Himmelsposition der Bildmitte. Beide auf 0 lassen, wenn unbekannt (langsamer).",
        ],
    ), // tip554
    (
        "platesolve",
        "dec",
        [
            "Approximate position of the centre of your image in the sky. Leave both at 0 if you do not know it (slower).",
            "Posizione approssimativa del centro della tua immagine nel cielo. Lascia entrambi a 0 se non la conosci (più lento).",
            "Posición aproximada del centro de tu imagen en el cielo. Deja ambos en 0 si no la conoces (más lento).",
            "Position approximative du centre de l'image dans le ciel. Laissez les deux à 0 si vous ne la connaissez pas (plus lent).",
            "Ungefähre Himmelsposition der Bildmitte. Beide auf 0 lassen, wenn unbekannt (langsamer).",
        ],
    ), // tip555
    (
        "platesolve",
        "radius",
        [
            "How far around that position to search, in degrees.",
            "Quanto lontano cercare attorno a quella posizione, in gradi.",
            "Hasta qué distancia buscar alrededor de esa posición, en grados.",
            "Rayon de recherche autour de cette position, en degrés.",
            "Wie weit um diese Position gesucht wird, in Grad.",
        ],
    ), // tip556
    (
        "platesolve",
        "pixelscale",
        [
            "How much sky one pixel covers. It comes from pixel size and focal length (206.265 × pixel µm / focal mm). 0 if unknown.",
            "Quanto cielo copre un pixel. Si ricava da dimensione del pixel e focale (206,265 × pixel µm / focale mm). 0 se non lo sai.",
            "Cuánto cielo cubre un píxel. Sale del tamaño de píxel y la focal (206,265 × píxel µm / focal mm). 0 si no lo sabes.",
            "Portion de ciel couverte par un pixel. Elle vient de la taille du pixel et de la focale (206,265 × pixel µm / focale mm). 0 si inconnue.",
            "Wie viel Himmel ein Pixel abdeckt. Ergibt sich aus Pixelgröße und Brennweite (206,265 × Pixel µm / Brennweite mm). 0, wenn unbekannt.",
        ],
    ), // tip557
    (
        "annotate",
        "compass",
        [
            "Draws arrows showing north and east.",
            "Disegna frecce che indicano nord ed est.",
            "Dibuja flechas que indican el norte y el este.",
            "Dessine des flèches indiquant le nord et l'est.",
            "Zeichnet Pfeile für Norden und Osten.",
        ],
    ), // tip558
    (
        "annotate",
        "grid",
        [
            "Draws the sky coordinate grid.",
            "Disegna la griglia delle coordinate celesti.",
            "Dibuja la cuadrícula de coordenadas celestes.",
            "Dessine la grille des coordonnées célestes.",
            "Zeichnet das Himmelskoordinatengitter.",
        ],
    ), // tip559
    (
        "annotate",
        "scalebar",
        [
            "Draws a bar showing a known angle on the sky. Auto picks a length; or type one in arcseconds.",
            "Disegna una barra che mostra un angolo noto nel cielo. Auto sceglie una lunghezza; oppure scrivila in secondi d'arco.",
            "Dibuja una barra que muestra un ángulo conocido en el cielo. Auto elige una longitud; o escríbela en segundos de arco.",
            "Dessine une barre montrant un angle connu dans le ciel. Auto choisit une longueur ; ou saisissez-la en secondes d'arc.",
            "Zeichnet einen Balken für einen bekannten Himmelswinkel. Auto wählt eine Länge; oder in Bogensekunden eingeben.",
        ],
    ), // tip560
    (
        "annotate",
        "reticle",
        [
            "Draws the centre lines and the rule-of-thirds lines.",
            "Disegna le linee centrali e quelle della regola dei terzi.",
            "Dibuja las líneas centrales y las de la regla de los tercios.",
            "Dessine les lignes centrales et celles de la règle des tiers.",
            "Zeichnet Mittellinien und Drittel-Linien.",
        ],
    ), // tip561
    (
        "annotate",
        "font",
        [
            "Size of the labels compared with the image.",
            "Dimensione delle etichette rispetto all'immagine.",
            "Tamaño de las etiquetas respecto a la imagen.",
            "Taille des étiquettes par rapport à l'image.",
            "Größe der Beschriftungen im Verhältnis zum Bild.",
        ],
    ), // tip562
    (
        "copy_astrometry",
        "nosip",
        [
            "Copies only the basic position data, without the correction for lens distortion.",
            "Copia solo i dati di posizione di base, senza la correzione della distorsione ottica.",
            "Copia solo los datos básicos de posición, sin la corrección de distorsión óptica.",
            "Copie seulement les données de position de base, sans la correction de distorsion optique.",
            "Kopiert nur die Grundpositionsdaten, ohne Korrektur der optischen Verzeichnung.",
        ],
    ), // tip563
    (
        "astrometric_distortion",
        "amplify",
        [
            "How much the distortion is exaggerated in the drawing, to make it visible.",
            "Quanto viene esagerata la distorsione nel disegno, per renderla visibile.",
            "Cuánto se exagera la distorsión en el dibujo, para hacerla visible.",
            "Exagération de la distorsion dans le dessin, pour la rendre visible.",
            "Wie stark die Verzeichnung in der Zeichnung übertrieben wird, damit sie sichtbar ist.",
        ],
    ), // tip564
    (
        "unwarp",
        "order",
        [
            "How pixels are recalculated. Higher-quality options are sharper but slower.",
            "Come vengono ricalcolati i pixel. Le opzioni di qualità più alta sono più nitide ma più lente.",
            "Cómo se recalculan los píxeles. Las opciones de más calidad son más nítidas pero más lentas.",
            "Façon de recalculer les pixels. Les options de meilleure qualité sont plus nettes mais plus lentes.",
            "Wie Pixel neu berechnet werden. Hochwertigere Optionen sind schärfer, aber langsamer.",
        ],
    ), // tip565
    (
        "unwarp",
        "fill",
        [
            "What fills the empty areas left at the edges.",
            "Cosa riempie le zone vuote rimaste ai bordi.",
            "Qué rellena las zonas vacías que quedan en los bordes.",
            "Ce qui remplit les zones vides laissées aux bords.",
            "Womit leere Bereiche an den Rändern gefüllt werden.",
        ],
    ), // tip566
    (
        "eqcrop",
        "minsize",
        [
            "Smallest size the result may have, in pixels. 0 for no limit.",
            "Dimensione minima del risultato, in pixel. 0 per nessun limite.",
            "Tamaño mínimo del resultado, en píxeles. 0 sin límite.",
            "Taille minimale du résultat, en pixels. 0 sans limite.",
            "Kleinste Größe des Ergebnisses in Pixeln. 0 ohne Grenze.",
        ],
    ), // tip567
    (
        "field_rotation",
        "lat",
        [
            "Your latitude. North is positive.",
            "La tua latitudine. Nord è positivo.",
            "Tu latitud. Norte es positivo.",
            "Votre latitude. Nord est positif.",
            "Ihre Breite. Norden ist positiv.",
        ],
    ), // tip568
    (
        "field_rotation",
        "lon",
        [
            "Your longitude. East is positive.",
            "La tua longitudine. Est è positivo.",
            "Tu longitud. Este es positivo.",
            "Votre longitude. Est est positif.",
            "Ihre Länge. Osten ist positiv.",
        ],
    ), // tip569
    (
        "field_rotation",
        "az",
        [
            "Direction of the target, measured from north towards east. Empty uses the coordinates below.",
            "Direzione del soggetto, misurata da nord verso est. Vuoto usa le coordinate qui sotto.",
            "Dirección del objeto, medida desde el norte hacia el este. Vacío usa las coordenadas de abajo.",
            "Direction de la cible, mesurée du nord vers l'est. Vide utilise les coordonnées ci-dessous.",
            "Richtung des Objekts, von Nord über Ost gemessen. Leer nutzt die Koordinaten unten.",
        ],
    ), // tip570
    (
        "field_rotation",
        "alt",
        [
            "Height of the target above the horizon, in degrees.",
            "Altezza del soggetto sull'orizzonte, in gradi.",
            "Altura del objeto sobre el horizonte, en grados.",
            "Hauteur de la cible au-dessus de l'horizon, en degrés.",
            "Höhe des Objekts über dem Horizont, in Grad.",
        ],
    ), // tip571
    (
        "field_rotation",
        "ra",
        [
            "Sky coordinates of the target, used when the direction is empty.",
            "Coordinate celesti del soggetto, usate quando la direzione è vuota.",
            "Coordenadas celestes del objeto, usadas cuando la dirección está vacía.",
            "Coordonnées célestes de la cible, utilisées si la direction est vide.",
            "Himmelskoordinaten des Objekts, verwendet wenn die Richtung leer ist.",
        ],
    ), // tip572
    (
        "field_rotation",
        "dec",
        [
            "Sky coordinates of the target, used when the direction is empty.",
            "Coordinate celesti del soggetto, usate quando la direzione è vuota.",
            "Coordenadas celestes del objeto, usadas cuando la dirección está vacía.",
            "Coordonnées célestes de la cible, utilisées si la direction est vide.",
            "Himmelskoordinaten des Objekts, verwendet wenn die Richtung leer ist.",
        ],
    ), // tip573
    (
        "field_rotation",
        "date",
        [
            "Date and time in UTC (YYYY-MM-DDThh:mm:ss). Empty uses now.",
            "Data e ora in UTC (AAAA-MM-GGThh:mm:ss). Vuoto usa l'ora attuale.",
            "Fecha y hora en UTC (AAAA-MM-DDThh:mm:ss). Vacío usa la hora actual.",
            "Date et heure UTC (AAAA-MM-JJThh:mm:ss). Vide utilise l'heure actuelle.",
            "Datum und Uhrzeit in UTC (JJJJ-MM-TTThh:mm:ss). Leer nimmt jetzt.",
        ],
    ), // tip574
    (
        "field_rotation",
        "exposure",
        [
            "Length of one exposure, in seconds.",
            "Durata di una posa, in secondi.",
            "Duración de una exposición, en segundos.",
            "Durée d'une pose, en secondes.",
            "Dauer einer Belichtung, in Sekunden.",
        ],
    ), // tip575
    (
        "field_rotation",
        "sw",
        [
            "Width of the camera sensor, in mm.",
            "Larghezza del sensore della camera, in mm.",
            "Ancho del sensor de la cámara, en mm.",
            "Largeur du capteur, en mm.",
            "Breite des Kamerasensors, in mm.",
        ],
    ), // tip576
    (
        "field_rotation",
        "sh",
        [
            "Height of the camera sensor, in mm.",
            "Altezza del sensore della camera, in mm.",
            "Alto del sensor de la cámara, en mm.",
            "Hauteur du capteur, en mm.",
            "Höhe des Kamerasensors, in mm.",
        ],
    ), // tip577
    (
        "field_rotation",
        "pitch",
        [
            "Size of a camera pixel, in microns.",
            "Dimensione di un pixel della camera, in micron.",
            "Tamaño de un píxel de la cámara, en micras.",
            "Taille d'un pixel de la caméra, en microns.",
            "Pixelgröße der Kamera, in Mikrometern.",
        ],
    ), // tip578
    (
        "field_rotation",
        "maxpix",
        [
            "How many pixels a corner star may move during one exposure before it looks trailed.",
            "Di quanti pixel può muoversi una stella d'angolo durante una posa prima di apparire mossa.",
            "Cuántos píxeles puede moverse una estrella de esquina en una exposición antes de verse movida.",
            "De combien de pixels une étoile de coin peut bouger pendant une pose avant de paraître filée.",
            "Wie viele Pixel sich ein Eckstern während einer Belichtung bewegen darf, bevor er verzogen wirkt.",
        ],
    ), // tip579
    (
        "gaia_library",
        "xp",
        [
            "Also downloads the light spectrum of the stars, needed for the most accurate colour calibration (SPCC).",
            "Scarica anche lo spettro della luce delle stelle, necessario per la calibrazione colore più precisa (SPCC).",
            "Descarga también el espectro de luz de las estrellas, necesario para la calibración de color más precisa (SPCC).",
            "Télécharge aussi le spectre lumineux des étoiles, nécessaire pour la calibration couleur la plus précise (SPCC).",
            "Lädt auch das Lichtspektrum der Sterne, nötig für die genaueste Farbkalibrierung (SPCC).",
        ],
    ), // tip580
    (
        "gaia_library",
        "mag",
        [
            "Faintest stars to download. Higher numbers mean fainter stars and a bigger download.",
            "Stelle più deboli da scaricare. Numeri più alti significano stelle più deboli e un download più grande.",
            "Estrellas más débiles que se descargan. Números más altos son estrellas más débiles y una descarga mayor.",
            "Étoiles les plus faibles à télécharger. Plus le nombre est haut, plus elles sont faibles et le téléchargement lourd.",
            "Schwächste herunterzuladende Sterne. Höhere Zahlen heißen schwächere Sterne und größerer Download.",
        ],
    ), // tip581
    (
        "magnitude_measure",
        "band",
        [
            "The filter the image was shot with, so the right catalogue brightness is used.",
            "Il filtro con cui è stata ripresa l'immagine, per usare la luminosità di catalogo giusta.",
            "El filtro con el que se tomó la imagen, para usar el brillo de catálogo correcto.",
            "Le filtre utilisé pour l'image, afin d'utiliser la bonne luminosité de catalogue.",
            "Der Filter der Aufnahme, damit die passende Katalog-Helligkeit verwendet wird.",
        ],
    ), // tip582
    (
        "magnitude_measure",
        "sigma",
        [
            "How bright a star must be to be used. Lower finds more stars.",
            "Quanto deve essere luminosa una stella per essere usata. Più basso trova più stelle.",
            "Qué tan brillante debe ser una estrella para usarse. Más bajo encuentra más estrellas.",
            "Luminosité minimale d'une étoile utilisée. Plus bas en trouve davantage.",
            "Wie hell ein Stern sein muss, um verwendet zu werden. Niedriger findet mehr Sterne.",
        ],
    ), // tip583
    (
        "magnitude_measure",
        "clip",
        [
            "Ignores stars whose measure disagrees too much with the others. Lower ignores more.",
            "Ignora le stelle la cui misura si discosta troppo dalle altre. Più basso ne ignora di più.",
            "Ignora las estrellas cuya medida difiere demasiado de las demás. Más bajo ignora más.",
            "Ignore les étoiles dont la mesure s'écarte trop des autres. Plus bas en ignore davantage.",
            "Ignoriert Sterne, deren Messung zu stark abweicht. Niedriger ignoriert mehr.",
        ],
    ), // tip584
    (
        "magnitude_measure",
        "sys",
        [
            "An extra uncertainty added to the result for calibration errors.",
            "Un'incertezza aggiuntiva sommata al risultato per gli errori di calibrazione.",
            "Una incertidumbre extra añadida al resultado por errores de calibración.",
            "Une incertitude supplémentaire ajoutée au résultat pour les erreurs de calibration.",
            "Eine zusätzliche Unsicherheit für Kalibrierfehler.",
        ],
    ), // tip585
    (
        "magnitude_measure",
        "cat",
        [
            "Where the reference star brightness comes from. Auto is fine in most cases.",
            "Da dove viene la luminosità delle stelle di riferimento. Auto va bene quasi sempre.",
            "De dónde sale el brillo de las estrellas de referencia. Auto sirve casi siempre.",
            "Origine de la luminosité des étoiles de référence. Auto convient presque toujours.",
            "Woher die Referenzhelligkeit der Sterne kommt. Auto passt fast immer.",
        ],
    ), // tip586
    (
        "magnitude_measure",
        "bgbox",
        [
            "Size of the empty sky area looked for when none is drawn.",
            "Dimensione della zona di cielo vuoto cercata quando non ne disegni una.",
            "Tamaño de la zona de cielo vacío que se busca si no dibujas una.",
            "Taille de la zone de ciel vide recherchée si aucune n'est tracée.",
            "Größe des gesuchten leeren Himmelsbereichs, wenn keiner gezeichnet ist.",
        ],
    ), // tip587
    (
        "magnitude_measure",
        "quadrants",
        [
            "Also measures the object against a sky area in each quarter of the image, to check the result.",
            "Misura l'oggetto anche rispetto a una zona di cielo in ogni quarto dell'immagine, per controllare il risultato.",
            "Mide el objeto también frente a una zona de cielo en cada cuarto de la imagen, para comprobar el resultado.",
            "Mesure aussi l'objet par rapport à une zone de ciel dans chaque quart de l'image, pour vérifier.",
            "Misst das Objekt auch gegen einen Himmelsbereich in jedem Bildviertel, zur Kontrolle.",
        ],
    ), // tip588
    (
        "snr_tool",
        "bgbox",
        [
            "Size of the empty sky area looked for when none is drawn.",
            "Dimensione della zona di cielo vuoto cercata quando non ne disegni una.",
            "Tamaño de la zona de cielo vacío que se busca si no dibujas una.",
            "Taille de la zone de ciel vide recherchée si aucune n'est tracée.",
            "Größe des gesuchten leeren Himmelsbereichs, wenn keiner gezeichnet ist.",
        ],
    ), // tip589
    (
        "supernova_scan",
        "ref_image",
        [
            "An older image of the same field, without the new object, to compare against.",
            "Un'immagine più vecchia dello stesso campo, senza il nuovo oggetto, con cui confrontare.",
            "Una imagen más antigua del mismo campo, sin el nuevo objeto, para comparar.",
            "Une image plus ancienne du même champ, sans le nouvel objet, pour comparer.",
            "Ein älteres Bild desselben Feldes ohne das neue Objekt, zum Vergleich.",
        ],
    ), // tip590
    (
        "supernova_scan",
        "search",
        [
            "The new images to search, separated by commas. Empty uses the current image.",
            "Le nuove immagini in cui cercare, separate da virgole. Vuoto usa l'immagine attuale.",
            "Las nuevas imágenes donde buscar, separadas por comas. Vacío usa la imagen actual.",
            "Les nouvelles images à examiner, séparées par des virgules. Vide utilise l'image actuelle.",
            "Die neuen Bilder zum Durchsuchen, durch Kommas getrennt. Leer nimmt das aktuelle Bild.",
        ],
    ), // tip591
    (
        "supernova_scan",
        "adbe_degree",
        [
            "How complex the removed sky gradient can be.",
            "Quanto può essere complesso il gradiente del cielo tolto.",
            "Qué tan complejo puede ser el gradiente del cielo que se quita.",
            "Complexité du gradient de ciel retiré.",
            "Wie komplex der entfernte Himmelsverlauf sein darf.",
        ],
    ), // tip592
    (
        "supernova_scan",
        "adbe_rbf",
        [
            "A second, more flexible pass for the gradient.",
            "Un secondo passaggio, più flessibile, per il gradiente.",
            "Una segunda pasada, más flexible, para el gradiente.",
            "Un second passage, plus souple, pour le gradient.",
            "Ein zweiter, flexiblerer Durchgang für den Verlauf.",
        ],
    ), // tip593
    (
        "supernova_scan",
        "k_sigma",
        [
            "How much a spot must stand out to be reported. Lower finds more, including false alarms.",
            "Quanto deve risaltare un punto per essere segnalato. Più basso trova di più, anche falsi allarmi.",
            "Cuánto debe destacar un punto para informarse. Más bajo encuentra más, también falsas alarmas.",
            "À quel point un point doit ressortir pour être signalé. Plus bas en trouve davantage, fausses alertes comprises.",
            "Wie stark ein Fleck hervorstechen muss, um gemeldet zu werden. Niedriger findet mehr, auch Fehlalarme.",
        ],
    ), // tip594
    (
        "supernova_scan",
        "min_area",
        [
            "Smallest size of a spot to report, in pixels.",
            "Dimensione minima di un punto da segnalare, in pixel.",
            "Tamaño mínimo de un punto que se informa, en píxeles.",
            "Taille minimale d'un point signalé, en pixels.",
            "Kleinste gemeldete Fleckgröße in Pixeln.",
        ],
    ), // tip595
    (
        "supernova_scan",
        "max_dim",
        [
            "Largest size of a spot to report, in pixels.",
            "Dimensione massima di un punto da segnalare, in pixel.",
            "Tamaño máximo de un punto que se informa, en píxeles.",
            "Taille maximale d'un point signalé, en pixels.",
            "Größte gemeldete Fleckgröße in Pixeln.",
        ],
    ), // tip596
    (
        "supernova_scan",
        "border",
        [
            "Margin at the edges of the image where nothing is searched.",
            "Margine ai bordi dell'immagine in cui non si cerca nulla.",
            "Margen en los bordes de la imagen donde no se busca nada.",
            "Marge aux bords de l'image où rien n'est recherché.",
            "Rand des Bildes, in dem nichts gesucht wird.",
        ],
    ), // tip597
    (
        "supernova_scan",
        "bin",
        [
            "Makes the images smaller to go faster and reduce noise.",
            "Rimpicciolisce le immagini per andare più veloce e ridurre il rumore.",
            "Reduce las imágenes para ir más rápido y bajar el ruido.",
            "Réduit les images pour aller plus vite et diminuer le bruit.",
            "Verkleinert die Bilder für mehr Tempo und weniger Rauschen.",
        ],
    ), // tip598
    (
        "supernova_scan",
        "psf_sigma",
        [
            "Smooths the difference image to match star size and reduce false alarms. 0 for none.",
            "Ammorbidisce l'immagine differenza per adattarla alla dimensione delle stelle e ridurre i falsi allarmi. 0 per niente.",
            "Suaviza la imagen diferencia para ajustarla al tamaño de las estrellas y reducir falsas alarmas. 0 para nada.",
            "Lisse l'image de différence à la taille des étoiles pour réduire les fausses alertes. 0 pour aucun.",
            "Glättet das Differenzbild passend zur Sterngröße, um Fehlalarme zu verringern. 0 für keine.",
        ],
    ), // tip599
    (
        "supernova_scan",
        "star_grow",
        [
            "Extra margin around known stars where nothing is reported.",
            "Margine extra attorno alle stelle note in cui non viene segnalato nulla.",
            "Margen extra alrededor de las estrellas conocidas donde no se informa nada.",
            "Marge supplémentaire autour des étoiles connues où rien n'est signalé.",
            "Zusätzlicher Rand um bekannte Sterne, in dem nichts gemeldet wird.",
        ],
    ), // tip600
    (
        "jsonmetadata",
        "file",
        [
            "The image whose information is saved.",
            "L'immagine di cui salvare le informazioni.",
            "La imagen cuya información se guarda.",
            "L'image dont les informations sont enregistrées.",
            "Das Bild, dessen Informationen gespeichert werden.",
        ],
    ), // tip601
    (
        "jsonmetadata",
        "out",
        [
            "Name of the file to write. Empty uses the image name.",
            "Nome del file da scrivere. Vuoto usa il nome dell'immagine.",
            "Nombre del archivo que se escribe. Vacío usa el nombre de la imagen.",
            "Nom du fichier à écrire. Vide utilise le nom de l'image.",
            "Name der zu schreibenden Datei. Leer nimmt den Bildnamen.",
        ],
    ), // tip602
    (
        "jsonmetadata",
        "nostats",
        [
            "Saves only the image information, without brightness statistics.",
            "Salva solo le informazioni dell'immagine, senza le statistiche di luminosità.",
            "Guarda solo la información de la imagen, sin estadísticas de brillo.",
            "Enregistre seulement les informations de l'image, sans statistiques de luminosité.",
            "Speichert nur die Bildinformationen ohne Helligkeitsstatistik.",
        ],
    ), // tip603
    (
        "jsonmetadata",
        "stats_from_loaded",
        [
            "Uses the statistics of the image as it is now in the app, with your changes.",
            "Usa le statistiche dell'immagine com'è ora nell'app, con le tue modifiche.",
            "Usa las estadísticas de la imagen tal como está ahora en la app, con tus cambios.",
            "Utilise les statistiques de l'image telle qu'elle est dans l'application, avec vos modifications.",
            "Nutzt die Statistik des Bildes, wie es jetzt in der App ist, mit Ihren Änderungen.",
        ],
    ), // tip604
    (
        "fits_bundle",
        "separate",
        [
            "Saves each image as its own part of the file instead of one stack.",
            "Salva ogni immagine come parte a sé del file invece di un'unica pila.",
            "Guarda cada imagen como parte propia del archivo en lugar de una sola pila.",
            "Enregistre chaque image comme partie distincte du fichier plutôt qu'en une pile.",
            "Speichert jedes Bild als eigenen Teil der Datei statt als einen Stapel.",
        ],
    ), // tip605
    (
        "fits_bundle",
        "format",
        [
            "How precisely the values are stored. 32-bit float keeps everything; 16-bit makes smaller files.",
            "Con quale precisione vengono salvati i valori. 32 bit float conserva tutto; 16 bit fa file più piccoli.",
            "Con qué precisión se guardan los valores. 32 bits float conserva todo; 16 bits da archivos más pequeños.",
            "Précision de stockage des valeurs. 32 bits flottant garde tout ; 16 bits donne des fichiers plus petits.",
            "Wie genau die Werte gespeichert werden. 32-Bit-Float behält alles; 16 Bit ergibt kleinere Dateien.",
        ],
    ), // tip606
    (
        "slap",
        "palette",
        [
            "Colours given to the black-and-white image.",
            "Colori dati all'immagine in bianco e nero.",
            "Colores que se dan a la imagen en blanco y negro.",
            "Couleurs données à l'image noir et blanc.",
            "Farben für das Schwarzweißbild.",
        ],
    ), // tip607
    (
        "slap",
        "workflow",
        [
            "A ready-made sequence of steps, with a short note for each.",
            "Una sequenza di passi già pronta, con una breve nota per ciascuno.",
            "Una secuencia de pasos ya lista, con una breve nota para cada uno.",
            "Une suite d'étapes toute prête, avec une courte note pour chacune.",
            "Eine fertige Schrittfolge mit kurzer Notiz zu jedem Schritt.",
        ],
    ), // tip608
    (
        "slap",
        "tips",
        [
            "Suggested settings of each tool for this kind of image.",
            "Impostazioni consigliate di ogni strumento per questo tipo di immagine.",
            "Ajustes recomendados de cada herramienta para este tipo de imagen.",
            "Réglages conseillés de chaque outil pour ce type d'image.",
            "Empfohlene Einstellungen jedes Werkzeugs für diese Bildart.",
        ],
    ), // tip609
    (
        "derotate",
        "cx",
        [
            "Horizontal position of the planet centre, in pixels.",
            "Posizione orizzontale del centro del pianeta, in pixel.",
            "Posición horizontal del centro del planeta, en píxeles.",
            "Position horizontale du centre de la planète, en pixels.",
            "Waagrechte Position der Planetenmitte, in Pixeln.",
        ],
    ), // tip610
    (
        "derotate",
        "cy",
        [
            "Vertical position of the planet centre, in pixels.",
            "Posizione verticale del centro del pianeta, in pixel.",
            "Posición vertical del centro del planeta, en píxeles.",
            "Position verticale du centre de la planète, en pixels.",
            "Senkrechte Position der Planetenmitte, in Pixeln.",
        ],
    ), // tip611
    (
        "derotate",
        "r",
        [
            "Radius of the planet disc, in pixels.",
            "Raggio del disco del pianeta, in pixel.",
            "Radio del disco del planeta, en píxeles.",
            "Rayon du disque de la planète, en pixels.",
            "Radius der Planetenscheibe, in Pixeln.",
        ],
    ), // tip612
    (
        "derotate",
        "dlon",
        [
            "How much the planet turned between the two images, in degrees.",
            "Di quanto è ruotato il pianeta tra le due immagini, in gradi.",
            "Cuánto giró el planeta entre las dos imágenes, en grados.",
            "Rotation de la planète entre les deux images, en degrés.",
            "Wie weit sich der Planet zwischen den Bildern gedreht hat, in Grad.",
        ],
    ), // tip613
    (
        "derotate",
        "pole",
        [
            "Tilt of the planet axis in the image, in degrees.",
            "Inclinazione dell'asse del pianeta nell'immagine, in gradi.",
            "Inclinación del eje del planeta en la imagen, en grados.",
            "Inclinaison de l'axe de la planète dans l'image, en degrés.",
            "Neigung der Planetenachse im Bild, in Grad.",
        ],
    ), // tip614
    (
        "derotate",
        "sublat",
        [
            "How much the planet's north pole leans towards us, in degrees.",
            "Quanto il polo nord del pianeta è inclinato verso di noi, in gradi.",
            "Cuánto se inclina el polo norte del planeta hacia nosotros, en grados.",
            "Inclinaison du pôle nord de la planète vers nous, en degrés.",
            "Wie stark der Nordpol des Planeten zu uns geneigt ist, in Grad.",
        ],
    ), // tip615
    (
        "derotate",
        "border",
        [
            "What fills the areas outside the planet and the parts that turned out of view.",
            "Cosa riempie le zone fuori dal pianeta e le parti ruotate fuori vista.",
            "Qué rellena las zonas fuera del planeta y las partes que giraron fuera de la vista.",
            "Ce qui remplit les zones hors de la planète et les parties sorties de la vue.",
            "Womit Bereiche außerhalb des Planeten und weggedrehte Teile gefüllt werden.",
        ],
    ), // tip616
    (
        "planet_wavelets",
        "offset",
        [
            "Raises the dark level before the other changes.",
            "Alza il livello del nero prima delle altre modifiche.",
            "Sube el nivel de negro antes de los demás cambios.",
            "Relève le niveau de noir avant les autres réglages.",
            "Hebt den Schwarzwert vor den anderen Änderungen an.",
        ],
    ), // tip617
    (
        "planet_wavelets",
        "gain",
        ["Overall brightness.", "Luminosità complessiva.", "Brillo general.", "Luminosité globale.", "Gesamthelligkeit."],
    ), // tip618
    (
        "planet_wavelets",
        "gamma",
        [
            "Brightens (above 1) or darkens (below 1) the mid tones.",
            "Schiarisce (sopra 1) o scurisce (sotto 1) i toni medi.",
            "Aclara (más de 1) u oscurece (menos de 1) los tonos medios.",
            "Éclaircit (au-dessus de 1) ou assombrit (en dessous de 1) les tons moyens.",
            "Hellt die Mitteltöne auf (über 1) oder ab (unter 1).",
        ],
    ), // tip619
    (
        "planet_wavelets",
        "align_rgb",
        [
            "Lines up red and blue with green, removing the coloured edges caused by the atmosphere.",
            "Allinea rosso e blu al verde, togliendo i bordi colorati dovuti all'atmosfera.",
            "Alinea rojo y azul con el verde, quitando los bordes de color causados por la atmósfera.",
            "Aligne rouge et bleu sur le vert, retirant les bords colorés dus à l'atmosphère.",
            "Richtet Rot und Blau an Grün aus und entfernt die farbigen Ränder durch die Atmosphäre.",
        ],
    ), // tip620
    (
        "planet_wavelets",
        "prefilter",
        [
            "Smooths noise a little before sharpening. 0 is off.",
            "Ammorbidisce un po' il rumore prima della nitidezza. 0 spento.",
            "Suaviza un poco el ruido antes de enfocar. 0 desactivado.",
            "Lisse un peu le bruit avant l'accentuation. 0 désactivé.",
            "Glättet das Rauschen etwas vor dem Schärfen. 0 aus.",
        ],
    ), // tip621
    (
        "planet_wavelets",
        "wiener",
        [
            "An extra sharpening that undoes some blur. 0 is off.",
            "Una nitidezza aggiuntiva che toglie parte della sfocatura. 0 spento.",
            "Un enfoque extra que quita parte del desenfoque. 0 desactivado.",
            "Une accentuation supplémentaire qui retire une part du flou. 0 désactivé.",
            "Ein zusätzliches Schärfen, das Unschärfe teilweise aufhebt. 0 aus.",
        ],
    ), // tip622
    (
        "planet_wavelets",
        "psf",
        [
            "How blurry the image is, in pixels, for that extra sharpening.",
            "Quanto è sfocata l'immagine, in pixel, per quella nitidezza aggiuntiva.",
            "Cuánto está desenfocada la imagen, en píxeles, para ese enfoque extra.",
            "Flou de l'image en pixels, pour cette accentuation supplémentaire.",
            "Wie unscharf das Bild ist, in Pixeln, für dieses zusätzliche Schärfen.",
        ],
    ), // tip623
    (
        "planet_wavelets",
        "hf_size",
        [
            "Size of the fine details that are sharpened.",
            "Dimensione dei dettagli fini resi nitidi.",
            "Tamaño de los detalles finos que se enfocan.",
            "Taille des détails fins accentués.",
            "Größe der feinen Details, die geschärft werden.",
        ],
    ), // tip624
    (
        "planet_wavelets",
        "hf",
        [
            "How strongly fine details are sharpened. Around 10 is gentle; above 30 dark edges and rings appear.",
            "Quanto vengono resi nitidi i dettagli fini. Circa 10 è delicato; sopra 30 compaiono bordi scuri e anelli.",
            "Con qué fuerza se enfocan los detalles finos. Alrededor de 10 es suave; por encima de 30 aparecen bordes oscuros y anillos.",
            "Force d'accentuation des détails fins. Vers 10 c'est doux ; au-delà de 30 apparaissent bords sombres et anneaux.",
            "Wie stark feine Details geschärft werden. Etwa 10 ist sanft; über 30 entstehen dunkle Ränder und Ringe.",
        ],
    ), // tip625
    (
        "planet_wavelets",
        "lf_size",
        [
            "Size of the larger details that are sharpened.",
            "Dimensione dei dettagli più grandi resi nitidi.",
            "Tamaño de los detalles más grandes que se enfocan.",
            "Taille des grands détails accentués.",
            "Größe der größeren Details, die geschärft werden.",
        ],
    ), // tip626
    (
        "planet_wavelets",
        "lf",
        [
            "How strongly the larger details are sharpened.",
            "Quanto vengono resi nitidi i dettagli più grandi.",
            "Con qué fuerza se enfocan los detalles más grandes.",
            "Force d'accentuation des grands détails.",
            "Wie stark die größeren Details geschärft werden.",
        ],
    ), // tip627
    (
        "planet_wavelets",
        "noise_mode",
        [
            "Which noise is reduced after sharpening.",
            "Quale rumore viene ridotto dopo la nitidezza.",
            "Qué ruido se reduce tras enfocar.",
            "Bruit réduit après l'accentuation.",
            "Welches Rauschen nach dem Schärfen verringert wird.",
        ],
    ), // tip628
    (
        "planet_wavelets",
        "noise",
        [
            "How much noise is removed after sharpening. 0 is off.",
            "Quanto rumore viene tolto dopo la nitidezza. 0 spento.",
            "Cuánto ruido se quita tras enfocar. 0 desactivado.",
            "Quantité de bruit retirée après l'accentuation. 0 désactivé.",
            "Wie viel Rauschen nach dem Schärfen entfernt wird. 0 aus.",
        ],
    ), // tip629
    (
        "planet_wavelets",
        "r",
        [
            "How much red. 1 leaves it as is.",
            "Quanto rosso. 1 lo lascia com'è.",
            "Cuánto rojo. 1 lo deja igual.",
            "Quantité de rouge. 1 la laisse telle quelle.",
            "Wie viel Rot. 1 lässt es unverändert.",
        ],
    ), // tip630
    (
        "planet_wavelets",
        "g",
        [
            "How much green. 1 leaves it as is.",
            "Quanto verde. 1 lo lascia com'è.",
            "Cuánto verde. 1 lo deja igual.",
            "Quantité de vert. 1 la laisse telle quelle.",
            "Wie viel Grün. 1 lässt es unverändert.",
        ],
    ), // tip631
    (
        "planet_wavelets",
        "b",
        [
            "How much blue. 1 leaves it as is.",
            "Quanto blu. 1 lo lascia com'è.",
            "Cuánto azul. 1 lo deja igual.",
            "Quantité de bleu. 1 la laisse telle quelle.",
            "Wie viel Blau. 1 lässt es unverändert.",
        ],
    ), // tip632
    (
        "solar_process",
        "normalize",
        [
            "First stretches the image so its darkest and brightest points reach the levels below.",
            "Prima allarga l'immagine perché i punti più scuri e più chiari arrivino ai livelli qui sotto.",
            "Primero estira la imagen para que sus puntos más oscuros y más claros lleguen a los niveles de abajo.",
            "Étire d'abord l'image pour que ses points les plus sombres et les plus clairs atteignent les niveaux ci-dessous.",
            "Streckt das Bild zuerst, damit dunkelster und hellster Punkt die Werte unten erreichen.",
        ],
    ), // tip633
    (
        "solar_process",
        "norm_min",
        [
            "Level of the darkest point.",
            "Livello del punto più scuro.",
            "Nivel del punto más oscuro.",
            "Niveau du point le plus sombre.",
            "Wert des dunkelsten Punkts.",
        ],
    ), // tip634
    (
        "solar_process",
        "norm_max",
        [
            "Level of the brightest point.",
            "Livello del punto più chiaro.",
            "Nivel del punto más claro.",
            "Niveau du point le plus clair.",
            "Wert des hellsten Punkts.",
        ],
    ), // tip635
    (
        "solar_process",
        "lr_sigma",
        [
            "How blurry the image is, in pixels, for the sharpening.",
            "Quanto è sfocata l'immagine, in pixel, per la nitidezza.",
            "Cuánto está desenfocada la imagen, en píxeles, para el enfoque.",
            "Flou de l'image en pixels, pour l'accentuation.",
            "Wie unscharf das Bild ist, in Pixeln, für das Schärfen.",
        ],
    ), // tip636
    (
        "solar_process",
        "lr_iters",
        [
            "How many times the sharpening is repeated. 0 turns it off.",
            "Quante volte viene ripetuta la nitidezza. 0 la spegne.",
            "Cuántas veces se repite el enfoque. 0 lo desactiva.",
            "Nombre de répétitions de l'accentuation. 0 la désactive.",
            "Wie oft geschärft wird. 0 schaltet es aus.",
        ],
    ), // tip637
    (
        "solar_process",
        "deringing",
        [
            "Prevents dark rings around very bright areas when sharpening.",
            "Evita anelli scuri attorno alle zone molto luminose durante la nitidezza.",
            "Evita anillos oscuros alrededor de zonas muy brillantes al enfocar.",
            "Évite les anneaux sombres autour des zones très lumineuses lors de l'accentuation.",
            "Verhindert dunkle Ringe um sehr helle Bereiche beim Schärfen.",
        ],
    ), // tip638
    (
        "solar_process",
        "masks",
        [
            "Extra sharpening passes, one per group separated by ;. Use the editor to set them.",
            "Passaggi di nitidezza aggiuntivi, uno per gruppo separato da ;. Usa l'editor per impostarli.",
            "Pasadas de enfoque extra, una por grupo separado por ;. Usa el editor para ajustarlas.",
            "Passages d'accentuation supplémentaires, un par groupe séparé par ;. Utilisez l'éditeur pour les régler.",
            "Zusätzliche Schärfungsdurchgänge, je Gruppe durch ; getrennt. Mit dem Editor einstellen.",
        ],
    ), // tip639
    (
        "solar_process",
        "curve",
        [
            "Points of the brightness curve, as x,y separated by ;.",
            "Punti della curva di luminosità, come x,y separati da ;.",
            "Puntos de la curva de brillo, como x,y separados por ;.",
            "Points de la courbe de luminosité, en x,y séparés par ;.",
            "Punkte der Helligkeitskurve als x,y, durch ; getrennt.",
        ],
    ), // tip640
    (
        "solar_process",
        "smooth",
        [
            "Draws a smooth curve through the points instead of straight lines.",
            "Traccia una curva morbida tra i punti invece di linee dritte.",
            "Traza una curva suave entre los puntos en lugar de líneas rectas.",
            "Trace une courbe lisse entre les points au lieu de segments droits.",
            "Zieht eine glatte Kurve durch die Punkte statt gerader Linien.",
        ],
    ), // tip641
    (
        "solar_process",
        "gamma_mode",
        [
            "Uses a simple brightness curve between the first and the last point.",
            "Usa una semplice curva di luminosità tra il primo e l'ultimo punto.",
            "Usa una curva de brillo simple entre el primer y el último punto.",
            "Utilise une simple courbe de luminosité entre le premier et le dernier point.",
            "Nutzt eine einfache Helligkeitskurve zwischen erstem und letztem Punkt.",
        ],
    ), // tip642
    (
        "solar_process",
        "gamma",
        [
            "Brightens (above 1) or darkens (below 1) the mid tones.",
            "Schiarisce (sopra 1) o scurisce (sotto 1) i toni medi.",
            "Aclara (más de 1) u oscurece (menos de 1) los tonos medios.",
            "Éclaircit (au-dessus de 1) ou assombrit (en dessous de 1) les tons moyens.",
            "Hellt die Mitteltöne auf (über 1) oder ab (unter 1).",
        ],
    ), // tip643
    (
        "solar_process",
        "palette",
        [
            "Colours given to the final image. None keeps it black and white.",
            "Colori dati all'immagine finale. Nessuno la lascia in bianco e nero.",
            "Colores que se dan a la imagen final. Ninguno la deja en blanco y negro.",
            "Couleurs données à l'image finale. Aucune la garde en noir et blanc.",
            "Farben für das Endbild. Keine lässt es schwarzweiß.",
        ],
    ), // tip644
    (
        "solar_process",
        "stage",
        [
            "Shows the final result or the result of one step.",
            "Mostra il risultato finale o quello di un passo.",
            "Muestra el resultado final o el de un paso.",
            "Affiche le résultat final ou celui d'une étape.",
            "Zeigt das Endergebnis oder das eines Schritts.",
        ],
    ), // tip645
    (
        "planetproj",
        "mode",
        [
            "The kind of picture made: a 3D pair for the eyes, a rotating animation, or other views.",
            "Il tipo di immagine creata: una coppia 3D per gli occhi, un'animazione rotante o altre viste.",
            "El tipo de imagen creada: un par 3D para los ojos, una animación giratoria u otras vistas.",
            "Type d'image créée : une paire 3D pour les yeux, une animation tournante ou d'autres vues.",
            "Die Art des Bildes: ein 3D-Paar für die Augen, eine Drehanimation oder andere Ansichten.",
        ],
    ), // tip646
    (
        "planetproj",
        "kind",
        [
            "What the object is, so it is turned into the right 3D shape.",
            "Che cosa è l'oggetto, per trasformarlo nella forma 3D giusta.",
            "Qué es el objeto, para convertirlo en la forma 3D correcta.",
            "Nature de l'objet, pour lui donner la bonne forme 3D.",
            "Was das Objekt ist, damit die richtige 3D-Form entsteht.",
        ],
    ), // tip647
    (
        "planetproj",
        "theta",
        [
            "How much each eye's view is turned. More gives a stronger 3D effect.",
            "Di quanto viene ruotata la vista di ogni occhio. Di più dà un effetto 3D più forte.",
            "Cuánto se gira la vista de cada ojo. Más da un efecto 3D más fuerte.",
            "Rotation de la vue de chaque œil. Plus donne un effet 3D plus fort.",
            "Wie weit die Ansicht jedes Auges gedreht wird. Mehr ergibt einen stärkeren 3D-Effekt.",
        ],
    ), // tip648
    (
        "planetproj",
        "rings",
        [
            "Draws Saturn's rings in front of and behind the planet.",
            "Disegna gli anelli di Saturno davanti e dietro al pianeta.",
            "Dibuja los anillos de Saturno delante y detrás del planeta.",
            "Dessine les anneaux de Saturne devant et derrière la planète.",
            "Zeichnet Saturns Ringe vor und hinter dem Planeten.",
        ],
    ), // tip649
    (
        "planetproj",
        "ring_pa",
        [
            "Direction of the rings or of the galaxy disc, in degrees.",
            "Direzione degli anelli o del disco della galassia, in gradi.",
            "Dirección de los anillos o del disco de la galaxia, en grados.",
            "Direction des anneaux ou du disque de la galaxie, en degrés.",
            "Richtung der Ringe oder der Galaxienscheibe, in Grad.",
        ],
    ), // tip650
    (
        "planetproj",
        "ring_tilt",
        [
            "How open the rings or the galaxy disc look: 1 seen face-on, small values seen edge-on.",
            "Quanto appaiono aperti gli anelli o il disco: 1 visto di fronte, valori piccoli visto di taglio.",
            "Qué tan abiertos se ven los anillos o el disco: 1 de frente, valores pequeños de canto.",
            "Ouverture des anneaux ou du disque : 1 vu de face, petites valeurs vu par la tranche.",
            "Wie offen Ringe oder Scheibe wirken: 1 von vorn, kleine Werte von der Kante.",
        ],
    ), // tip651
    (
        "planetproj",
        "ring_outer",
        [
            "Outer edge of the rings, in planet radii.",
            "Bordo esterno degli anelli, in raggi del pianeta.",
            "Borde exterior de los anillos, en radios del planeta.",
            "Bord extérieur des anneaux, en rayons de la planète.",
            "Außenrand der Ringe in Planetenradien.",
        ],
    ), // tip652
    (
        "planetproj",
        "ring_inner",
        [
            "Inner edge of the rings, in planet radii.",
            "Bordo interno degli anelli, in raggi del pianeta.",
            "Borde interior de los anillos, en radios del planeta.",
            "Bord intérieur des anneaux, en rayons de la planète.",
            "Innenrand der Ringe in Planetenradien.",
        ],
    ), // tip653
    (
        "planetproj",
        "ps_gamma",
        [
            "How strongly brightness becomes height in the 3D surface.",
            "Quanto la luminosità diventa altezza nella superficie 3D.",
            "Cuánto el brillo se convierte en altura en la superficie 3D.",
            "Force de conversion de la luminosité en relief 3D.",
            "Wie stark Helligkeit zur Höhe der 3D-Oberfläche wird.",
        ],
    ), // tip654
    (
        "planetproj",
        "ps_blur",
        [
            "Smooths the 3D surface. Higher is smoother.",
            "Ammorbidisce la superficie 3D. Più alto è più liscio.",
            "Suaviza la superficie 3D. Más alto es más liso.",
            "Lisse la surface 3D. Plus haut est plus lisse.",
            "Glättet die 3D-Oberfläche. Höher ist glatter.",
        ],
    ), // tip655
    (
        "planetproj",
        "ps_invert",
        [
            "On: bright parts come forward. Off: dark parts come forward.",
            "Attivo: le parti chiare vengono in avanti. Spento: vengono in avanti quelle scure.",
            "Activado: las partes claras salen hacia delante. Desactivado: salen las oscuras.",
            "Activé : les parties claires avancent. Désactivé : les parties sombres avancent.",
            "An: helle Teile kommen nach vorn. Aus: dunkle Teile kommen nach vorn.",
        ],
    ), // tip656
    (
        "planetproj",
        "pad",
        [
            "How much space is left around the planet, in planet radii.",
            "Quanto spazio viene lasciato attorno al pianeta, in raggi del pianeta.",
            "Cuánto espacio se deja alrededor del planeta, en radios del planeta.",
            "Espace laissé autour de la planète, en rayons de la planète.",
            "Wie viel Platz um den Planeten bleibt, in Planetenradien.",
        ],
    ), // tip657
    (
        "planetproj",
        "min_size",
        [
            "Smallest size of the area around the planet, in pixels.",
            "Dimensione minima della zona attorno al pianeta, in pixel.",
            "Tamaño mínimo de la zona alrededor del planeta, en píxeles.",
            "Taille minimale de la zone autour de la planète, en pixels.",
            "Kleinste Größe des Bereichs um den Planeten, in Pixeln.",
        ],
    ), // tip658
    (
        "planetproj",
        "max_size",
        [
            "Largest size of the area around the planet, in pixels.",
            "Dimensione massima della zona attorno al pianeta, in pixel.",
            "Tamaño máximo de la zona alrededor del planeta, en píxeles.",
            "Taille maximale de la zone autour de la planète, en pixels.",
            "Größte Größe des Bereichs um den Planeten, in Pixeln.",
        ],
    ), // tip659
    (
        "planetproj",
        "starfield",
        [
            "Adds random stars behind the planet.",
            "Aggiunge stelle casuali dietro al pianeta.",
            "Añade estrellas aleatorias detrás del planeta.",
            "Ajoute des étoiles aléatoires derrière la planète.",
            "Fügt zufällige Sterne hinter dem Planeten hinzu.",
        ],
    ), // tip660
    (
        "planetproj",
        "density",
        [
            "How many background stars are added.",
            "Quante stelle di sfondo vengono aggiunte.",
            "Cuántas estrellas de fondo se añaden.",
            "Nombre d'étoiles de fond ajoutées.",
            "Wie viele Hintergrundsterne hinzukommen.",
        ],
    ), // tip661
    (
        "planetproj",
        "seed",
        [
            "Change it to get a different pattern of stars.",
            "Cambialo per ottenere una disposizione diversa delle stelle.",
            "Cámbialo para obtener otra disposición de estrellas.",
            "Modifiez-le pour obtenir une autre disposition d'étoiles.",
            "Ändern für eine andere Sternanordnung.",
        ],
    ), // tip662
    (
        "planetproj",
        "bg_depth",
        [
            "How far behind the planet the background appears in 3D.",
            "Quanto lontano dietro al pianeta appare lo sfondo in 3D.",
            "A qué distancia detrás del planeta aparece el fondo en 3D.",
            "Profondeur du fond derrière la planète en 3D.",
            "Wie weit hinter dem Planeten der Hintergrund in 3D erscheint.",
        ],
    ), // tip663
    (
        "convert",
        "start",
        [
            "Number given to the first image of the sequence.",
            "Numero dato alla prima immagine della sequenza.",
            "Número dado a la primera imagen de la secuencia.",
            "Numéro donné à la première image de la séquence.",
            "Nummer des ersten Bildes der Sequenz.",
        ],
    ), // tip664
    (
        "convert",
        "debayer",
        [
            "Converts raw colour camera images to full colour.",
            "Converte le immagini grezze della camera a colori in immagini a colori.",
            "Convierte las imágenes en bruto de cámara en color a color completo.",
            "Convertit les images brutes de caméra couleur en couleur.",
            "Wandelt Rohbilder von Farbkameras in Farbbilder um.",
        ],
    ), // tip665
    (
        "convert",
        "fitseq",
        [
            "Saves all images in one single file instead of one file each.",
            "Salva tutte le immagini in un unico file invece di un file ciascuna.",
            "Guarda todas las imágenes en un solo archivo en lugar de uno por imagen.",
            "Enregistre toutes les images dans un seul fichier au lieu d'un fichier chacune.",
            "Speichert alle Bilder in einer Datei statt je einer Datei.",
        ],
    ), // tip666
    (
        "convert",
        "ser",
        [
            "Saves all images in one SER video file instead of one file each.",
            "Salva tutte le immagini in un unico file video SER invece di un file ciascuna.",
            "Guarda todas las imágenes en un solo archivo de vídeo SER en lugar de uno por imagen.",
            "Enregistre toutes les images dans un seul fichier vidéo SER au lieu d'un fichier chacune.",
            "Speichert alle Bilder in einer SER-Videodatei statt je einer Datei.",
        ],
    ), // tip667
    (
        "convertraw",
        "start",
        [
            "Number given to the first image of the sequence.",
            "Numero dato alla prima immagine della sequenza.",
            "Número dado a la primera imagen de la secuencia.",
            "Numéro donné à la première image de la séquence.",
            "Nummer des ersten Bildes der Sequenz.",
        ],
    ), // tip668
    (
        "convertraw",
        "debayer",
        [
            "Converts the camera raw images to full colour.",
            "Converte i file raw della fotocamera in immagini a colori.",
            "Convierte los raw de la cámara a color completo.",
            "Convertit les fichiers raw de l'appareil en couleur.",
            "Wandelt die Kamera-Rohdateien in Farbbilder um.",
        ],
    ), // tip669
    (
        "convertraw",
        "wb",
        [
            "Applies the camera's white balance (needs the colour conversion).",
            "Applica il bilanciamento del bianco della fotocamera (serve la conversione a colori).",
            "Aplica el balance de blancos de la cámara (necesita la conversión a color).",
            "Applique la balance des blancs de l'appareil (nécessite la conversion en couleur).",
            "Wendet den Weißabgleich der Kamera an (braucht die Farbumwandlung).",
        ],
    ), // tip670
    (
        "convertraw",
        "black",
        [
            "Removes the camera's base dark level, or keeps the raw values.",
            "Toglie il livello di nero di base della fotocamera, o mantiene i valori grezzi.",
            "Quita el nivel de negro base de la cámara, o mantiene los valores en bruto.",
            "Retire le niveau de noir de base de l'appareil, ou garde les valeurs brutes.",
            "Entfernt den Grund-Schwarzwert der Kamera oder behält die Rohwerte.",
        ],
    ), // tip671
    (
        "convertraw",
        "fix_xtrans",
        [
            "Repairs the focus pixels of Fujifilm cameras that show as a faint pattern.",
            "Ripara i pixel di messa a fuoco delle fotocamere Fujifilm che appaiono come un debole motivo.",
            "Repara los píxeles de enfoque de las cámaras Fujifilm que aparecen como un patrón tenue.",
            "Répare les pixels d'autofocus des appareils Fujifilm qui forment un motif léger.",
            "Repariert die Fokuspixel von Fujifilm-Kameras, die als schwaches Muster erscheinen.",
        ],
    ), // tip672
    (
        "convertraw",
        "fitseq",
        [
            "Saves all images in one single file instead of one file each.",
            "Salva tutte le immagini in un unico file invece di un file ciascuna.",
            "Guarda todas las imágenes en un solo archivo en lugar de uno por imagen.",
            "Enregistre toutes les images dans un seul fichier au lieu d'un fichier chacune.",
            "Speichert alle Bilder in einer Datei statt je einer Datei.",
        ],
    ), // tip673
    (
        "convertraw",
        "ser",
        [
            "Saves all images in one SER video file instead of one file each.",
            "Salva tutte le immagini in un unico file video SER invece di un file ciascuna.",
            "Guarda todas las imágenes en un solo archivo de vídeo SER en lugar de uno por imagen.",
            "Enregistre toutes les images dans un seul fichier vidéo SER au lieu d'un fichier chacune.",
            "Speichert alle Bilder in einer SER-Videodatei statt je einer Datei.",
        ],
    ), // tip674
    (
        "create_mask",
        "lo",
        [
            "Parts darker than this are not selected.",
            "Le parti più scure di così non vengono selezionate.",
            "Las partes más oscuras que esto no se seleccionan.",
            "Les parties plus sombres ne sont pas sélectionnées.",
            "Teile dunkler als dieser Wert werden nicht ausgewählt.",
        ],
    ), // tip675
    (
        "create_mask",
        "hi",
        [
            "Parts brighter than this are not selected.",
            "Le parti più chiare di così non vengono selezionate.",
            "Las partes más claras que esto no se seleccionan.",
            "Les parties plus claires ne sont pas sélectionnées.",
            "Teile heller als dieser Wert werden nicht ausgewählt.",
        ],
    ), // tip676
    (
        "create_mask",
        "smooth",
        [
            "How softly the selection fades at its limits.",
            "Quanto dolcemente la selezione sfuma ai suoi limiti.",
            "Con qué suavidad se desvanece la selección en sus límites.",
            "Douceur de la transition aux limites de la sélection.",
            "Wie weich die Auswahl an ihren Grenzen ausläuft.",
        ],
    ), // tip677
    (
        "create_mask",
        "soft",
        [
            "Fades the selection gradually instead of cutting it sharply.",
            "Sfuma la selezione gradualmente invece di tagliarla di netto.",
            "Difumina la selección poco a poco en lugar de cortarla de golpe.",
            "Estompe la sélection progressivement au lieu de la couper net.",
            "Lässt die Auswahl allmählich auslaufen, statt sie hart abzuschneiden.",
        ],
    ), // tip678
    (
        "create_mask",
        "invert",
        [
            "Selects everything outside the range instead.",
            "Seleziona invece tutto ciò che è fuori dall'intervallo.",
            "Selecciona en cambio todo lo que está fuera del rango.",
            "Sélectionne plutôt tout ce qui est hors de la plage.",
            "Wählt stattdessen alles außerhalb des Bereichs aus.",
        ],
    ), // tip679
    (
        "apply_mask",
        "invert",
        [
            "Protects the white parts of the mask instead of the black ones.",
            "Protegge le parti bianche della maschera invece di quelle nere.",
            "Protege las partes blancas de la máscara en lugar de las negras.",
            "Protège les parties blanches du masque au lieu des noires.",
            "Schützt die weißen statt der schwarzen Teile der Maske.",
        ],
    ), // tip680
    (
        "pm",
        "rescale",
        [
            "Stretches the result so its darkest value becomes black and its brightest white.",
            "Allarga il risultato perché il valore più scuro diventi nero e il più chiaro bianco.",
            "Estira el resultado para que su valor más oscuro sea negro y el más claro blanco.",
            "Étire le résultat pour que sa valeur la plus sombre devienne noire et la plus claire blanche.",
            "Streckt das Ergebnis, sodass der dunkelste Wert schwarz und der hellste weiß wird.",
        ],
    ), // tip681
    (
        "binning",
        "factor",
        [
            "Joins this many pixels per side into one. The image gets smaller and less noisy.",
            "Unisce questo numero di pixel per lato in uno. L'immagine diventa più piccola e meno rumorosa.",
            "Une este número de píxeles por lado en uno. La imagen queda más pequeña y con menos ruido.",
            "Regroupe ce nombre de pixels par côté en un seul. L'image devient plus petite et moins bruitée.",
            "Fasst so viele Pixel pro Seite zu einem zusammen. Das Bild wird kleiner und rauschärmer.",
        ],
    ), // tip682
    (
        "resample",
        "width",
        [
            "New width in pixels; the height follows to keep the proportions. 0 uses the scale factor.",
            "Nuova larghezza in pixel; l'altezza segue per mantenere le proporzioni. 0 usa il fattore di scala.",
            "Nuevo ancho en píxeles; el alto se ajusta para mantener las proporciones. 0 usa el factor de escala.",
            "Nouvelle largeur en pixels ; la hauteur suit pour garder les proportions. 0 utilise le facteur d'échelle.",
            "Neue Breite in Pixeln; die Höhe folgt, um die Proportionen zu halten. 0 nutzt den Skalierungsfaktor.",
        ],
    ), // tip683
    (
        "resample",
        "height",
        [
            "New height in pixels; the width follows to keep the proportions. 0 uses the scale factor.",
            "Nuova altezza in pixel; la larghezza segue per mantenere le proporzioni. 0 usa il fattore di scala.",
            "Nuevo alto en píxeles; el ancho se ajusta para mantener las proporciones. 0 usa el factor de escala.",
            "Nouvelle hauteur en pixels ; la largeur suit pour garder les proportions. 0 utilise le facteur d'échelle.",
            "Neue Höhe in Pixeln; die Breite folgt, um die Proportionen zu halten. 0 nutzt den Skalierungsfaktor.",
        ],
    ), // tip684
    (
        "resample",
        "factor",
        [
            "Above 1 makes the image bigger, below 1 smaller.",
            "Sopra 1 ingrandisce l'immagine, sotto 1 la rimpicciolisce.",
            "Más de 1 agranda la imagen, menos de 1 la reduce.",
            "Au-dessus de 1 agrandit l'image, en dessous la réduit.",
            "Über 1 vergrößert das Bild, unter 1 verkleinert es.",
        ],
    ), // tip685
    (
        "resample",
        "interp",
        [
            "How the new pixels are calculated. The higher-quality options are sharper but slower.",
            "Come vengono calcolati i nuovi pixel. Le opzioni di qualità più alta sono più nitide ma più lente.",
            "Cómo se calculan los nuevos píxeles. Las opciones de más calidad son más nítidas pero más lentas.",
            "Façon de calculer les nouveaux pixels. Les options de meilleure qualité sont plus nettes mais plus lentes.",
            "Wie die neuen Pixel berechnet werden. Hochwertigere Optionen sind schärfer, aber langsamer.",
        ],
    ), // tip686
    (
        "resample",
        "clamp",
        [
            "Prevents dark or bright rings around stars when resizing.",
            "Evita anelli scuri o chiari attorno alle stelle durante il ridimensionamento.",
            "Evita anillos oscuros o claros alrededor de las estrellas al cambiar el tamaño.",
            "Évite les anneaux sombres ou clairs autour des étoiles lors du redimensionnement.",
            "Verhindert dunkle oder helle Ringe um Sterne beim Skalieren.",
        ],
    ), // tip687
    (
        "resizecanvas",
        "anchor",
        [
            "Which side stays in place: the canvas grows or is cut away from the other sides.",
            "Quale lato resta fermo: la tela si allarga o si taglia dagli altri lati.",
            "Qué lado queda fijo: el lienzo crece o se recorta por los otros lados.",
            "Côté qui reste en place : la toile s'agrandit ou se coupe par les autres côtés.",
            "Welche Seite fest bleibt: die Leinwand wächst oder wird an den anderen Seiten beschnitten.",
        ],
    ), // tip688
    (
        "resizecanvas",
        "fill",
        [
            "Brightness of the new empty area. 0 is black.",
            "Luminosità della nuova zona vuota. 0 è nero.",
            "Brillo de la nueva zona vacía. 0 es negro.",
            "Luminosité de la nouvelle zone vide. 0 est noir.",
            "Helligkeit des neuen leeren Bereichs. 0 ist schwarz.",
        ],
    ), // tip689
    (
        "hdr",
        "files",
        [
            "Two or more images of the same subject with different exposure times, one per line.",
            "Due o più immagini dello stesso soggetto con tempi di posa diversi, una per riga.",
            "Dos o más imágenes del mismo objeto con distintos tiempos de exposición, una por línea.",
            "Deux images ou plus du même sujet avec des temps de pose différents, une par ligne.",
            "Zwei oder mehr Bilder desselben Objekts mit unterschiedlicher Belichtung, eines pro Zeile.",
        ],
    ), // tip690
    (
        "hdr",
        "feather",
        [
            "How softly the images are joined where the short exposures replace the burnt-out areas.",
            "Quanto dolcemente vengono unite le immagini dove le pose brevi sostituiscono le zone bruciate.",
            "Con qué suavidad se unen las imágenes donde las exposiciones cortas sustituyen las zonas quemadas.",
            "Douceur du raccord là où les poses courtes remplacent les zones brûlées.",
            "Wie weich die Bilder verbunden werden, wo kurze Belichtungen ausgebrannte Bereiche ersetzen.",
        ],
    ), // tip691
    (
        "correction_brush",
        "method",
        [
            "How the brushed area is filled. The clone stamp copies from a source: Ctrl+click sets the source, then each click copies it.",
            "Come viene riempita la zona pennellata. Il timbro clone copia da una sorgente: Ctrl+clic imposta la sorgente, poi ogni clic la copia.",
            "Cómo se rellena la zona pintada. El tampón de clonar copia de un origen: Ctrl+clic fija el origen y cada clic lo copia.",
            "Façon de remplir la zone peinte. Le tampon de duplication copie depuis une source : Ctrl+clic la définit, puis chaque clic la copie.",
            "Wie der gepinselte Bereich gefüllt wird. Der Kopierstempel kopiert von einer Quelle: Strg+Klick setzt sie, jeder Klick kopiert.",
        ],
    ), // tip692
    (
        "correction_brush",
        "channels",
        [
            "Which colours the brush corrects.",
            "Quali colori corregge il pennello.",
            "Qué colores corrige el pincel.",
            "Couleurs corrigées par le pinceau.",
            "Welche Farben der Pinsel korrigiert.",
        ],
    ), // tip693
    (
        "header_batch",
        "key",
        [
            "Name of the information field in the image files (for example FILTER or EXPTIME).",
            "Nome del campo di informazione nei file immagine (per esempio FILTER o EXPTIME).",
            "Nombre del campo de información en los archivos de imagen (por ejemplo FILTER o EXPTIME).",
            "Nom du champ d'information dans les fichiers image (par exemple FILTER ou EXPTIME).",
            "Name des Informationsfelds in den Bilddateien (zum Beispiel FILTER oder EXPTIME).",
        ],
    ), // tip694
    (
        "header_batch",
        "value",
        [
            "The new value: a number, text, or T/F for yes/no.",
            "Il nuovo valore: un numero, un testo, o T/F per sì/no.",
            "El nuevo valor: un número, un texto, o T/F para sí/no.",
            "La nouvelle valeur : un nombre, du texte, ou T/F pour oui/non.",
            "Der neue Wert: eine Zahl, Text oder T/F für ja/nein.",
        ],
    ), // tip695
    (
        "header_batch",
        "comment",
        [
            "A short note saved next to the value. Empty keeps the existing one.",
            "Una breve nota salvata accanto al valore. Vuoto mantiene quella esistente.",
            "Una nota breve guardada junto al valor. Vacío conserva la existente.",
            "Une courte note enregistrée à côté de la valeur. Vide garde l'existante.",
            "Eine kurze Notiz neben dem Wert. Leer behält die vorhandene.",
        ],
    ), // tip696
    (
        "header_batch",
        "delete",
        [
            "Removes the field instead of setting it.",
            "Elimina il campo invece di impostarlo.",
            "Elimina el campo en lugar de ajustarlo.",
            "Supprime le champ au lieu de le définir.",
            "Entfernt das Feld, statt es zu setzen.",
        ],
    ), // tip697
    (
        "header_batch",
        "all_hdus",
        [
            "Also changes the extra images stored inside the same file.",
            "Modifica anche le immagini aggiuntive salvate nello stesso file.",
            "Cambia también las imágenes extra guardadas en el mismo archivo.",
            "Modifie aussi les images supplémentaires stockées dans le même fichier.",
            "Ändert auch die zusätzlichen Bilder in derselben Datei.",
        ],
    ), // tip698
    (
        "header_batch",
        "add_if_missing",
        [
            "Adds the field to files that do not have it.",
            "Aggiunge il campo ai file che non lo hanno.",
            "Añade el campo a los archivos que no lo tienen.",
            "Ajoute le champ aux fichiers qui ne l'ont pas.",
            "Fügt das Feld Dateien hinzu, die es nicht haben.",
        ],
    ), // tip699
    (
        "header_batch",
        "mask",
        [
            "Which files to change, for example *.fits for all FITS files.",
            "Quali file modificare, per esempio *.fits per tutti i file FITS.",
            "Qué archivos cambiar, por ejemplo *.fits para todos los FITS.",
            "Fichiers à modifier, par exemple *.fits pour tous les FITS.",
            "Welche Dateien geändert werden, zum Beispiel *.fits für alle FITS-Dateien.",
        ],
    ), // tip700
    (
        "batch_rename",
        "pattern",
        [
            "The new name. Words in braces are replaced by the file's information, for example {FILTER}, {EXPOSURE}, {#03} for a counter.",
            "Il nuovo nome. Le parole tra graffe vengono sostituite con le informazioni del file, per esempio {FILTER}, {EXPOSURE}, {#03} per un contatore.",
            "El nuevo nombre. Las palabras entre llaves se sustituyen por la información del archivo, por ejemplo {FILTER}, {EXPOSURE}, {#03} para un contador.",
            "Le nouveau nom. Les mots entre accolades sont remplacés par les informations du fichier, par exemple {FILTER}, {EXPOSURE}, {#03} pour un compteur.",
            "Der neue Name. Wörter in geschweiften Klammern werden durch Dateiinformationen ersetzt, zum Beispiel {FILTER}, {EXPOSURE}, {#03} für einen Zähler.",
        ],
    ), // tip701
    (
        "batch_rename",
        "mask",
        [
            "Which files to rename, for example *.fits for all FITS files.",
            "Quali file rinominare, per esempio *.fits per tutti i file FITS.",
            "Qué archivos renombrar, por ejemplo *.fits para todos los FITS.",
            "Fichiers à renommer, par exemple *.fits pour tous les FITS.",
            "Welche Dateien umbenannt werden, zum Beispiel *.fits für alle FITS-Dateien.",
        ],
    ), // tip702
    (
        "batch_rename",
        "start",
        [
            "First number of the counter {#}.",
            "Primo numero del contatore {#}.",
            "Primer número del contador {#}.",
            "Premier numéro du compteur {#}.",
            "Erste Zahl des Zählers {#}.",
        ],
    ), // tip703
    (
        "batch_rename",
        "slug",
        [
            "Replaces spaces with underscores and removes characters that cause problems.",
            "Sostituisce gli spazi con trattini bassi e toglie i caratteri che creano problemi.",
            "Sustituye los espacios por guiones bajos y quita los caracteres problemáticos.",
            "Remplace les espaces par des tirets bas et retire les caractères problématiques.",
            "Ersetzt Leerzeichen durch Unterstriche und entfernt problematische Zeichen.",
        ],
    ), // tip704
    (
        "batch_rename",
        "keep_ext",
        [
            "Adds the file extension when the template does not include {ext}.",
            "Aggiunge l'estensione del file quando il modello non contiene {ext}.",
            "Añade la extensión del archivo cuando la plantilla no incluye {ext}.",
            "Ajoute l'extension du fichier quand le modèle ne contient pas {ext}.",
            "Hängt die Dateiendung an, wenn die Vorlage kein {ext} enthält.",
        ],
    ), // tip705
    (
        "batch_rename",
        "apply",
        [
            "Off only shows a preview of the new names; on really renames the files.",
            "Spento mostra solo un'anteprima dei nuovi nomi; acceso rinomina davvero i file.",
            "Desactivado solo muestra una vista previa de los nombres; activado renombra de verdad los archivos.",
            "Désactivé affiche seulement un aperçu des noms ; activé renomme réellement les fichiers.",
            "Aus zeigt nur eine Vorschau der Namen; an benennt die Dateien wirklich um.",
        ],
    ), // tip706
    (
        "blink_comparator",
        "file",
        [
            "The second image to compare with this one.",
            "La seconda immagine da confrontare con questa.",
            "La segunda imagen que se compara con esta.",
            "La seconde image à comparer avec celle-ci.",
            "Das zweite Bild zum Vergleich mit diesem.",
        ],
    ), // tip707
    (
        "blink_comparator",
        "mode",
        [
            "How differences are shown: Difference shows what changed, Ratio shows relative changes.",
            "Come vengono mostrate le differenze: Differenza mostra cosa è cambiato, Rapporto mostra i cambiamenti relativi.",
            "Cómo se muestran las diferencias: Diferencia muestra lo que cambió, Cociente los cambios relativos.",
            "Affichage des différences : Différence montre ce qui a changé, Rapport les changements relatifs.",
            "Wie Unterschiede gezeigt werden: Differenz zeigt Änderungen, Verhältnis relative Änderungen.",
        ],
    ), // tip708
    (
        "blink_comparator",
        "gain",
        [
            "Makes the differences more visible.",
            "Rende le differenze più visibili.",
            "Hace más visibles las diferencias.",
            "Rend les différences plus visibles.",
            "Macht die Unterschiede sichtbarer.",
        ],
    ), // tip709
    (
        "astrobin_export",
        "noon",
        [
            "Images taken after midnight are counted with the evening before, as one night.",
            "Le immagini riprese dopo mezzanotte vengono contate con la sera prima, come una sola notte.",
            "Las imágenes tomadas después de medianoche cuentan con la tarde anterior, como una sola noche.",
            "Les images prises après minuit comptent avec la soirée précédente, comme une seule nuit.",
            "Nach Mitternacht aufgenommene Bilder zählen zum Vorabend, als eine Nacht.",
        ],
    ), // tip710
    (
        "astrobin_export",
        "bortle",
        [
            "How dark your sky is, from 1 (very dark) to 9 (city).",
            "Quanto è buio il tuo cielo, da 1 (molto buio) a 9 (città).",
            "Qué tan oscuro es tu cielo, de 1 (muy oscuro) a 9 (ciudad).",
            "Noirceur de votre ciel, de 1 (très sombre) à 9 (ville).",
            "Wie dunkel Ihr Himmel ist, von 1 (sehr dunkel) bis 9 (Stadt).",
        ],
    ), // tip711
    (
        "astrobin_export",
        "sqm",
        [
            "Sky brightness measured with a meter. Higher numbers mean darker skies.",
            "Luminosità del cielo misurata con uno strumento. Numeri più alti indicano cieli più bui.",
            "Brillo del cielo medido con un medidor. Números más altos indican cielos más oscuros.",
            "Luminosité du ciel mesurée avec un appareil. Plus le nombre est haut, plus le ciel est sombre.",
            "Mit einem Messgerät gemessene Himmelshelligkeit. Höhere Zahlen bedeuten dunkleren Himmel.",
        ],
    ), // tip712
    (
        "astrobin_export",
        "fwhm",
        [
            "Average star size of your images (from star analysis).",
            "Dimensione media delle stelle delle tue immagini (dall'analisi stelle).",
            "Tamaño medio de las estrellas de tus imágenes (del análisis de estrellas).",
            "Taille moyenne des étoiles de vos images (de l'analyse d'étoiles).",
            "Durchschnittliche Sterngröße Ihrer Bilder (aus der Sternanalyse).",
        ],
    ), // tip713
    (
        "astrobin_export",
        "filters",
        [
            "The AstroBin number of each of your filters, one per line, like Ha=4655.",
            "Il numero AstroBin di ciascun filtro, uno per riga, come Ha=4655.",
            "El número AstroBin de cada filtro, uno por línea, como Ha=4655.",
            "Le numéro AstroBin de chaque filtre, un par ligne, comme Ha=4655.",
            "Die AstroBin-Nummer jedes Filters, einer pro Zeile, etwa Ha=4655.",
        ],
    ), // tip714
    (
        "veralux_alchemy",
        "sensor_profile",
        [
            "Your camera sensor, so the separation of Ha and OIII light matches it.",
            "Il sensore della tua camera, perché la separazione della luce Ha e OIII sia adatta.",
            "El sensor de tu cámara, para que la separación de la luz Ha y OIII se ajuste a él.",
            "Le capteur de votre caméra, pour adapter la séparation des lumières Ha et OIII.",
            "Ihr Kamerasensor, damit die Trennung von Ha- und OIII-Licht dazu passt.",
        ],
    ), // tip715
    (
        "veralux_alchemy",
        "quantum_unmix",
        [
            "Separates the Ha and OIII light that a dual-band filter mixes in the colour channels.",
            "Separa la luce Ha e OIII che un filtro dual-band mescola nei canali colore.",
            "Separa la luz Ha y OIII que un filtro de doble banda mezcla en los canales de color.",
            "Sépare les lumières Ha et OIII qu'un filtre bi-bande mélange dans les canaux couleur.",
            "Trennt das Ha- und OIII-Licht, das ein Dualbandfilter in den Farbkanälen mischt.",
        ],
    ), // tip716
    (
        "veralux_alchemy",
        "bg_align",
        [
            "Makes the sky background of OIII match the one of Ha.",
            "Fa corrispondere lo sfondo del cielo di OIII a quello di Ha.",
            "Iguala el fondo del cielo de OIII con el de Ha.",
            "Aligne le fond de ciel de l'OIII sur celui du Ha.",
            "Gleicht den Himmelshintergrund von OIII an den von Ha an.",
        ],
    ), // tip717
    (
        "veralux_alchemy",
        "auto_fit",
        [
            "Brings the usually faint OIII up to the level of Ha.",
            "Porta l'OIII, di solito debole, al livello dell'Ha.",
            "Sube el OIII, normalmente débil, al nivel del Ha.",
            "Amène l'OIII, souvent faible, au niveau du Ha.",
            "Hebt das meist schwache OIII auf das Niveau von Ha.",
        ],
    ), // tip718
    (
        "veralux_alchemy",
        "boost",
        [
            "Makes the OIII stronger by hand. 100 leaves it as is.",
            "Rinforza a mano l'OIII. 100 lo lascia com'è.",
            "Refuerza a mano el OIII. 100 lo deja igual.",
            "Renforce manuellement l'OIII. 100 le laisse tel quel.",
            "Verstärkt OIII von Hand. 100 lässt es unverändert.",
        ],
    ), // tip719
    (
        "veralux_curves",
        "rgbk",
        [
            "Brightness curve for all colours. Draw it in the window.",
            "Curva di luminosità per tutti i colori. Disegnala nella finestra.",
            "Curva de brillo para todos los colores. Dibújala en la ventana.",
            "Courbe de luminosité pour toutes les couleurs. Tracez-la dans la fenêtre.",
            "Helligkeitskurve für alle Farben. Im Fenster zeichnen.",
        ],
    ), // tip720
    (
        "veralux_curves",
        "range_rgbk",
        [
            "Limits this curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita questa curva a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita esta curva a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite cette courbe à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt diese Kurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip721
    (
        "veralux_curves",
        "r",
        ["Curve for the red colour.", "Curva del colore rosso.", "Curva del color rojo.", "Courbe du rouge.", "Kurve für Rot."],
    ), // tip722
    (
        "veralux_curves",
        "range_r",
        [
            "Limits the red curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita la curva del rosso a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita la curva del rojo a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite la courbe du rouge à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt die Rotkurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip723
    (
        "veralux_curves",
        "g",
        ["Curve for the green colour.", "Curva del colore verde.", "Curva del color verde.", "Courbe du vert.", "Kurve für Grün."],
    ), // tip724
    (
        "veralux_curves",
        "range_g",
        [
            "Limits the green curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita la curva del verde a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita la curva del verde a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite la courbe du vert à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt die Grünkurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip725
    (
        "veralux_curves",
        "b",
        ["Curve for the blue colour.", "Curva del colore blu.", "Curva del color azul.", "Courbe du bleu.", "Kurve für Blau."],
    ), // tip726
    (
        "veralux_curves",
        "range_b",
        [
            "Limits the blue curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita la curva del blu a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita la curva del azul a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite la courbe du bleu à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt die Blaukurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip727
    (
        "veralux_curves",
        "l",
        [
            "Brightness curve that leaves the colours unchanged.",
            "Curva di luminosità che lascia invariati i colori.",
            "Curva de brillo que deja los colores sin cambios.",
            "Courbe de luminosité qui laisse les couleurs inchangées.",
            "Helligkeitskurve, die die Farben unverändert lässt.",
        ],
    ), // tip728
    (
        "veralux_curves",
        "range_l",
        [
            "Limits this curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita questa curva a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita esta curva a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite cette courbe à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt diese Kurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip729
    (
        "veralux_curves",
        "s",
        [
            "Curve for colour vividness (saturation).",
            "Curva della vivacità del colore (saturazione).",
            "Curva de la viveza del color (saturación).",
            "Courbe de la vivacité des couleurs (saturation).",
            "Kurve für die Farbintensität (Sättigung).",
        ],
    ), // tip730
    (
        "veralux_curves",
        "range_s",
        [
            "Limits this curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita questa curva a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita esta curva a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite cette courbe à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt diese Kurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip731
    (
        "veralux_curves",
        "c",
        [
            "Curve for colour strength, keeping brightness unchanged.",
            "Curva dell'intensità del colore, con luminosità invariata.",
            "Curva de la intensidad del color, sin cambiar el brillo.",
            "Courbe de l'intensité des couleurs, sans changer la luminosité.",
            "Kurve für die Farbstärke bei gleicher Helligkeit.",
        ],
    ), // tip732
    (
        "veralux_curves",
        "range_c",
        [
            "Limits this curve to a brightness range (min, max, softness). Empty: the whole image.",
            "Limita questa curva a un intervallo di luminosità (min, max, morbidezza). Vuoto: tutta l'immagine.",
            "Limita esta curva a un rango de brillo (mín, máx, suavidad). Vacío: toda la imagen.",
            "Limite cette courbe à une plage de luminosité (min, max, douceur). Vide : toute l'image.",
            "Begrenzt diese Kurve auf einen Helligkeitsbereich (Min, Max, Weichheit). Leer: ganzes Bild.",
        ],
    ), // tip733
    (
        "veralux_hms",
        "working_space",
        [
            "Your camera sensor, so brightness is computed from the colours the right way.",
            "Il sensore della tua camera, perché la luminosità venga calcolata dai colori nel modo giusto.",
            "El sensor de tu cámara, para calcular bien el brillo a partir de los colores.",
            "Le capteur de votre caméra, pour calculer correctement la luminosité à partir des couleurs.",
            "Ihr Kamerasensor, damit die Helligkeit richtig aus den Farben berechnet wird.",
        ],
    ), // tip734
    (
        "veralux_hms",
        "mode",
        [
            "Ready-to-Use gives a nice, finished look. Scientific keeps the values exact for measurements.",
            "Pronto all'uso dà un aspetto gradevole e finito. Scientifico mantiene i valori esatti per le misure.",
            "Listo para usar da un aspecto bonito y acabado. Científico mantiene los valores exactos para medir.",
            "Prêt à l'emploi donne un rendu fini et agréable. Scientifique garde les valeurs exactes pour les mesures.",
            "Gebrauchsfertig ergibt ein schönes, fertiges Bild. Wissenschaftlich hält die Werte für Messungen exakt.",
        ],
    ), // tip735
    (
        "veralux_hms",
        "target_bg",
        [
            "How bright the sky background should become.",
            "Quanto deve diventare luminoso lo sfondo del cielo.",
            "Qué tan brillante debe quedar el fondo del cielo.",
            "Luminosité souhaitée du fond de ciel.",
            "Wie hell der Himmelshintergrund werden soll.",
        ],
    ), // tip736
    (
        "veralux_hms",
        "auto_log_d",
        [
            "Finds by itself how strong the stretch must be to reach that background.",
            "Trova da solo quanto forte deve essere lo stiramento per raggiungere quello sfondo.",
            "Encuentra por sí solo qué tan fuerte debe ser el estirado para llegar a ese fondo.",
            "Trouve seul la force d'étirement nécessaire pour atteindre ce fond.",
            "Findet selbst, wie stark gestreckt werden muss, um diesen Hintergrund zu erreichen.",
        ],
    ), // tip737
    (
        "veralux_hms",
        "log_d",
        [
            "How strongly the image is brightened.",
            "Quanto viene schiarita l'immagine.",
            "Cuánto se aclara la imagen.",
            "Force d'éclaircissement de l'image.",
            "Wie stark das Bild aufgehellt wird.",
        ],
    ), // tip738
    (
        "veralux_hms",
        "protect_b",
        [
            "Protects bright areas and star cores from burning out. Higher protects more.",
            "Protegge le zone luminose e i nuclei delle stelle dal bruciarsi. Più alto protegge di più.",
            "Protege las zonas brillantes y los núcleos de las estrellas de quemarse. Más alto protege más.",
            "Protège les zones claires et le cœur des étoiles contre la saturation. Plus haut protège davantage.",
            "Schützt helle Bereiche und Sternkerne vor dem Ausbrennen. Höher schützt mehr.",
        ],
    ), // tip739
    (
        "veralux_hms",
        "convergence_power",
        [
            "How quickly the centres of bright stars turn white.",
            "Quanto velocemente i centri delle stelle luminose diventano bianchi.",
            "Qué tan rápido se vuelven blancos los centros de las estrellas brillantes.",
            "Vitesse à laquelle le centre des étoiles brillantes devient blanc.",
            "Wie schnell die Mitten heller Sterne weiß werden.",
        ],
    ), // tip740
    (
        "veralux_hms",
        "unified",
        [
            "Left cleans noise in dark areas, right softens bright areas, centre leaves colours as they are.",
            "A sinistra pulisce il rumore nelle zone scure, a destra ammorbidisce quelle luminose, al centro lascia i colori come sono.",
            "A la izquierda limpia el ruido en zonas oscuras, a la derecha suaviza las brillantes, al centro deja los colores igual.",
            "À gauche nettoie le bruit des zones sombres, à droite adoucit les zones claires, au centre laisse les couleurs.",
            "Links entfernt Rauschen in dunklen Bereichen, rechts mildert helle Bereiche, Mitte lässt die Farben.",
        ],
    ), // tip741
    (
        "veralux_hms",
        "color_grip",
        [
            "How faithfully the original colours are kept. 1 keeps them exactly.",
            "Quanto fedelmente vengono mantenuti i colori originali. 1 li mantiene esatti.",
            "Qué tan fielmente se mantienen los colores originales. 1 los mantiene exactos.",
            "Fidélité aux couleurs d'origine. 1 les garde exactement.",
            "Wie getreu die Originalfarben erhalten bleiben. 1 exakt.",
        ],
    ), // tip742
    (
        "veralux_hms",
        "shadow_convergence",
        [
            "Reduces coloured noise in dark areas.",
            "Riduce il rumore colorato nelle zone scure.",
            "Reduce el ruido de color en zonas oscuras.",
            "Réduit le bruit coloré dans les zones sombres.",
            "Verringert Farbrauschen in dunklen Bereichen.",
        ],
    ), // tip743
    (
        "veralux_hms",
        "linear_expansion",
        [
            "Spreads the result over the full range from black to white.",
            "Distribuisce il risultato su tutto l'intervallo dal nero al bianco.",
            "Reparte el resultado en todo el rango de negro a blanco.",
            "Étale le résultat sur toute la plage du noir au blanc.",
            "Verteilt das Ergebnis über den ganzen Bereich von Schwarz bis Weiß.",
        ],
    ), // tip744
    (
        "veralux_hms",
        "adaptive_anchor",
        [
            "Finds the black point from the shape of the histogram, which often works better on difficult images.",
            "Trova il punto del nero dalla forma dell'istogramma, che spesso funziona meglio su immagini difficili.",
            "Encuentra el punto negro a partir de la forma del histograma, que suele ir mejor en imágenes difíciles.",
            "Trouve le point noir à partir de la forme de l'histogramme, souvent mieux sur les images difficiles.",
            "Bestimmt den Schwarzpunkt aus der Histogrammform, was bei schwierigen Bildern oft besser klappt.",
        ],
    ), // tip745
    (
        "veralux_nox",
        "aggression",
        [
            "How strongly nebulae and galaxies are kept out of the removed gradient. Higher protects them more.",
            "Quanto vengono escluse nebulose e galassie dal gradiente tolto. Più alto le protegge di più.",
            "Cuánto se excluyen nebulosas y galaxias del gradiente que se quita. Más alto las protege más.",
            "Exclusion des nébuleuses et galaxies du gradient retiré. Plus haut les protège davantage.",
            "Wie stark Nebel und Galaxien aus dem entfernten Verlauf herausgehalten werden. Höher schützt mehr.",
        ],
    ), // tip746
    (
        "veralux_nox",
        "stiffness",
        [
            "How smooth the removed gradient is. Higher is flatter and safer for nebulae.",
            "Quanto è morbido il gradiente tolto. Più alto è più piatto e più sicuro per le nebulose.",
            "Qué tan suave es el gradiente que se quita. Más alto es más plano y más seguro para nebulosas.",
            "Douceur du gradient retiré. Plus haut est plus plat et plus sûr pour les nébuleuses.",
            "Wie glatt der entfernte Verlauf ist. Höher ist flacher und sicherer für Nebel.",
        ],
    ), // tip747
    (
        "veralux_nox",
        "automask",
        [
            "Keeps stars out of the gradient measurement.",
            "Esclude le stelle dalla misura del gradiente.",
            "Excluye las estrellas de la medida del gradiente.",
            "Exclut les étoiles de la mesure du gradient.",
            "Hält Sterne aus der Verlaufsmessung heraus.",
        ],
    ), // tip748
    (
        "veralux_revela",
        "texture",
        [
            "Brings out the finest details.",
            "Mette in risalto i dettagli più fini.",
            "Resalta los detalles más finos.",
            "Fait ressortir les détails les plus fins.",
            "Hebt die feinsten Details hervor.",
        ],
    ), // tip749
    (
        "veralux_revela",
        "structure",
        [
            "Brings out medium-size structures, for a more three-dimensional look.",
            "Mette in risalto le strutture di media dimensione, per un aspetto più tridimensionale.",
            "Resalta las estructuras medianas, para un aspecto más tridimensional.",
            "Fait ressortir les structures moyennes, pour un rendu plus en relief.",
            "Hebt mittelgroße Strukturen hervor, für einen plastischeren Eindruck.",
        ],
    ), // tip750
    (
        "veralux_revela",
        "shadow_auth",
        [
            "Leaves the dark sky alone so noise is not enhanced. Higher protects more of it.",
            "Lascia stare il cielo scuro così il rumore non viene rinforzato. Più alto ne protegge di più.",
            "Deja el cielo oscuro tranquilo para no reforzar el ruido. Más alto protege más.",
            "Laisse le ciel sombre intact pour ne pas renforcer le bruit. Plus haut en protège davantage.",
            "Lässt den dunklen Himmel unberührt, damit Rauschen nicht verstärkt wird. Höher schützt mehr.",
        ],
    ), // tip751
    (
        "veralux_revela",
        "protect_stars",
        [
            "Keeps stars from being sharpened, avoiding dark rings around them.",
            "Evita che le stelle vengano rese più nitide, evitando anelli scuri attorno.",
            "Evita enfocar las estrellas, sin anillos oscuros alrededor.",
            "Évite d'accentuer les étoiles, sans anneaux sombres autour.",
            "Schützt Sterne vor dem Schärfen und vermeidet dunkle Ringe.",
        ],
    ), // tip752
    (
        "veralux_revela",
        "return_mask",
        [
            "Shows which parts are protected instead of the result.",
            "Mostra quali parti sono protette al posto del risultato.",
            "Muestra qué partes están protegidas en lugar del resultado.",
            "Affiche les parties protégées au lieu du résultat.",
            "Zeigt statt des Ergebnisses, welche Teile geschützt sind.",
        ],
    ), // tip753
    (
        "veralux_silentium",
        "intensity",
        [
            "How much noise is removed.",
            "Quanto rumore viene tolto.",
            "Cuánto ruido se quita.",
            "Quantité de bruit retirée.",
            "Wie viel Rauschen entfernt wird.",
        ],
    ), // tip754
    (
        "veralux_silentium",
        "detail_guard",
        [
            "Protects edges and fine details from the noise reduction.",
            "Protegge bordi e dettagli fini dalla riduzione del rumore.",
            "Protege bordes y detalles finos de la reducción de ruido.",
            "Protège les bords et détails fins de la réduction du bruit.",
            "Schützt Kanten und feine Details vor der Rauschminderung.",
        ],
    ), // tip755
    (
        "veralux_silentium",
        "chroma_strength",
        [
            "How much coloured speckle noise is removed.",
            "Quanto rumore a puntini colorati viene tolto.",
            "Cuánto ruido de puntos de color se quita.",
            "Quantité de bruit coloré en points retirée.",
            "Wie viel buntes Punktrauschen entfernt wird.",
        ],
    ), // tip756
    (
        "veralux_silentium",
        "deep_smooth",
        [
            "Extra smoothing of the empty sky.",
            "Ammorbidimento aggiuntivo del cielo vuoto.",
            "Suavizado extra del cielo vacío.",
            "Lissage supplémentaire du ciel vide.",
            "Zusätzliche Glättung des leeren Himmels.",
        ],
    ), // tip757
    (
        "veralux_silentium",
        "adaptive_noise",
        [
            "Measures the noise separately in each area, useful when it is not even across the image.",
            "Misura il rumore separatamente in ogni zona, utile quando non è uniforme nell'immagine.",
            "Mide el ruido por separado en cada zona, útil cuando no es uniforme en la imagen.",
            "Mesure le bruit séparément dans chaque zone, utile quand il n'est pas uniforme.",
            "Misst das Rauschen in jedem Bereich getrennt, nützlich bei ungleichmäßigem Rauschen.",
        ],
    ), // tip758
    (
        "veralux_silentium",
        "enable_chroma",
        [
            "Also cleans coloured noise; off cleans only the grain.",
            "Pulisce anche il rumore colorato; spento pulisce solo la grana.",
            "También limpia el ruido de color; desactivado limpia solo el grano.",
            "Nettoie aussi le bruit coloré ; désactivé ne nettoie que le grain.",
            "Entfernt auch Farbrauschen; aus nur die Körnung.",
        ],
    ), // tip759
    (
        "veralux_silentium",
        "use_stars",
        [
            "Keeps stars sharp during the noise reduction.",
            "Mantiene nitide le stelle durante la riduzione del rumore.",
            "Mantiene nítidas las estrellas durante la reducción de ruido.",
            "Garde les étoiles nettes pendant la réduction du bruit.",
            "Hält Sterne bei der Rauschminderung scharf.",
        ],
    ), // tip760
    (
        "veralux_silentium",
        "auto_starless",
        [
            "Turns off star protection on images with almost no stars.",
            "Spegne la protezione delle stelle sulle immagini quasi senza stelle.",
            "Desactiva la protección de estrellas en imágenes casi sin estrellas.",
            "Désactive la protection des étoiles sur les images presque sans étoiles.",
            "Schaltet den Sternschutz bei Bildern fast ohne Sterne ab.",
        ],
    ), // tip761
    (
        "veralux_starcomposer",
        "starless",
        [
            "The image without stars to put the stars back on. Empty: only the stars.",
            "L'immagine senza stelle su cui rimettere le stelle. Vuoto: solo le stelle.",
            "La imagen sin estrellas sobre la que volver a poner las estrellas. Vacío: solo las estrellas.",
            "L'image sans étoiles sur laquelle remettre les étoiles. Vide : seulement les étoiles.",
            "Das sternlose Bild, auf das die Sterne gesetzt werden. Leer: nur die Sterne.",
        ],
    ), // tip762
    (
        "veralux_starcomposer",
        "sensor_profile",
        [
            "Your camera sensor, so brightness is computed from the colours the right way.",
            "Il sensore della tua camera, perché la luminosità venga calcolata dai colori nel modo giusto.",
            "El sensor de tu cámara, para calcular bien el brillo a partir de los colores.",
            "Le capteur de votre caméra, pour calculer correctement la luminosité à partir des couleurs.",
            "Ihr Kamerasensor, damit die Helligkeit richtig aus den Farben berechnet wird.",
        ],
    ), // tip763
    (
        "veralux_starcomposer",
        "log_d",
        [
            "How bright the stars become. Raise it to show fainter stars.",
            "Quanto diventano luminose le stelle. Alzalo per mostrare stelle più deboli.",
            "Qué tan brillantes quedan las estrellas. Súbelo para mostrar estrellas más débiles.",
            "Luminosité des étoiles. Augmentez-la pour montrer des étoiles plus faibles.",
            "Wie hell die Sterne werden. Erhöhen, um schwächere Sterne zu zeigen.",
        ],
    ), // tip764
    (
        "veralux_starcomposer",
        "b_hardness",
        [
            "Above 50 gives tighter, smaller stars; below 50 softer, wider ones.",
            "Sopra 50 dà stelle più strette e piccole; sotto 50 più morbide e larghe.",
            "Por encima de 50 da estrellas más pequeñas y compactas; por debajo, más suaves y anchas.",
            "Au-dessus de 50 donne des étoiles plus petites et serrées ; en dessous plus douces et larges.",
            "Über 50 ergibt kleinere, kompaktere Sterne; unter 50 weichere, breitere.",
        ],
    ), // tip765
    (
        "veralux_starcomposer",
        "color_grip",
        [
            "How faithfully the star colours are kept.",
            "Quanto fedelmente vengono mantenuti i colori delle stelle.",
            "Qué tan fielmente se mantienen los colores de las estrellas.",
            "Fidélité aux couleurs des étoiles.",
            "Wie getreu die Sternfarben erhalten bleiben.",
        ],
    ), // tip766
    (
        "veralux_starcomposer",
        "shadow_convergence",
        [
            "Hides the coloured noise left behind by star removal in dark areas.",
            "Nasconde il rumore colorato lasciato dalla rimozione delle stelle nelle zone scure.",
            "Oculta el ruido de color que deja la eliminación de estrellas en zonas oscuras.",
            "Masque le bruit coloré laissé par le retrait des étoiles dans les zones sombres.",
            "Verbirgt das Farbrauschen, das die Sternentfernung in dunklen Bereichen hinterlässt.",
        ],
    ), // tip767
    (
        "veralux_starcomposer",
        "lsr",
        [
            "Removes large non-star objects (like galaxy cores) from the stars image.",
            "Toglie dall'immagine delle stelle gli oggetti grandi che non sono stelle (come i nuclei delle galassie).",
            "Quita de la imagen de estrellas los objetos grandes que no son estrellas (como núcleos de galaxias).",
            "Retire de l'image d'étoiles les grands objets non stellaires (comme les cœurs de galaxies).",
            "Entfernt große Nicht-Stern-Objekte (wie Galaxienkerne) aus dem Sternbild.",
        ],
    ), // tip768
    (
        "veralux_starcomposer",
        "reduction",
        [
            "Makes stars smaller. Use with care.",
            "Rende le stelle più piccole. Usalo con attenzione.",
            "Hace las estrellas más pequeñas. Úsalo con cuidado.",
            "Rend les étoiles plus petites. À utiliser avec prudence.",
            "Macht Sterne kleiner. Vorsichtig verwenden.",
        ],
    ), // tip769
    (
        "veralux_starcomposer",
        "healing",
        [
            "Fixes coloured fringes around stars caused by the optics.",
            "Corregge le frange colorate attorno alle stelle dovute all'ottica.",
            "Corrige los bordes de color alrededor de las estrellas causados por la óptica.",
            "Corrige les franges colorées autour des étoiles dues à l'optique.",
            "Korrigiert farbige Säume um Sterne durch die Optik.",
        ],
    ), // tip770
    (
        "veralux_starcomposer",
        "adaptive_anchor",
        [
            "Sets the black level of the stars image automatically.",
            "Imposta automaticamente il livello del nero dell'immagine delle stelle.",
            "Ajusta automáticamente el nivel de negro de la imagen de estrellas.",
            "Règle automatiquement le niveau de noir de l'image d'étoiles.",
            "Setzt den Schwarzwert des Sternbilds automatisch.",
        ],
    ), // tip771
    (
        "veralux_starcomposer",
        "screen",
        [
            "Puts stars back without burning out the bright ones. Off adds them simply.",
            "Rimette le stelle senza bruciare quelle luminose. Spento le somma semplicemente.",
            "Vuelve a poner las estrellas sin quemar las brillantes. Desactivado las suma simplemente.",
            "Remet les étoiles sans brûler les plus brillantes. Désactivé les ajoute simplement.",
            "Setzt Sterne ein, ohne helle auszubrennen. Aus addiert sie einfach.",
        ],
    ), // tip772
    (
        "veralux_vectra",
        "hue_red",
        [
            "Shifts reds towards other colours (degrees).",
            "Sposta i rossi verso altri colori (gradi).",
            "Desplaza los rojos hacia otros colores (grados).",
            "Décale les rouges vers d'autres couleurs (degrés).",
            "Verschiebt Rottöne zu anderen Farben (Grad).",
        ],
    ), // tip773
    (
        "veralux_vectra",
        "sat_red",
        [
            "Makes reds more vivid or paler (percent).",
            "Rende i rossi più vivi o più pallidi (percentuale).",
            "Hace los rojos más vivos o más pálidos (porcentaje).",
            "Rend les rouges plus vifs ou plus pâles (pourcentage).",
            "Macht Rottöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip774
    (
        "veralux_vectra",
        "hue_green",
        [
            "Shifts greens towards other colours (degrees).",
            "Sposta i verdi verso altri colori (gradi).",
            "Desplaza los verdes hacia otros colores (grados).",
            "Décale les verts vers d'autres couleurs (degrés).",
            "Verschiebt Grüntöne zu anderen Farben (Grad).",
        ],
    ), // tip775
    (
        "veralux_vectra",
        "sat_green",
        [
            "Makes greens more vivid or paler (percent).",
            "Rende i verdi più vivi o più pallidi (percentuale).",
            "Hace los verdes más vivos o más pálidos (porcentaje).",
            "Rend les verts plus vifs ou plus pâles (pourcentage).",
            "Macht Grüntöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip776
    (
        "veralux_vectra",
        "hue_blue",
        [
            "Shifts blues towards other colours (degrees).",
            "Sposta i blu verso altri colori (gradi).",
            "Desplaza los azules hacia otros colores (grados).",
            "Décale les bleus vers d'autres couleurs (degrés).",
            "Verschiebt Blautöne zu anderen Farben (Grad).",
        ],
    ), // tip777
    (
        "veralux_vectra",
        "sat_blue",
        [
            "Makes blues more vivid or paler (percent).",
            "Rende i blu più vivi o più pallidi (percentuale).",
            "Hace los azules más vivos o más pálidos (porcentaje).",
            "Rend les bleus plus vifs ou plus pâles (pourcentage).",
            "Macht Blautöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip778
    (
        "veralux_vectra",
        "hue_yellow",
        [
            "Shifts yellows towards other colours (degrees).",
            "Sposta i gialli verso altri colori (gradi).",
            "Desplaza los amarillos hacia otros colores (grados).",
            "Décale les jaunes vers d'autres couleurs (degrés).",
            "Verschiebt Gelbtöne zu anderen Farben (Grad).",
        ],
    ), // tip779
    (
        "veralux_vectra",
        "sat_yellow",
        [
            "Makes yellows more vivid or paler (percent).",
            "Rende i gialli più vivi o più pallidi (percentuale).",
            "Hace los amarillos más vivos o más pálidos (porcentaje).",
            "Rend les jaunes plus vifs ou plus pâles (pourcentage).",
            "Macht Gelbtöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip780
    (
        "veralux_vectra",
        "hue_cyan",
        [
            "Shifts cyans towards other colours (degrees).",
            "Sposta i ciano verso altri colori (gradi).",
            "Desplaza los cianes hacia otros colores (grados).",
            "Décale les cyans vers d'autres couleurs (degrés).",
            "Verschiebt Cyantöne zu anderen Farben (Grad).",
        ],
    ), // tip781
    (
        "veralux_vectra",
        "sat_cyan",
        [
            "Makes cyans more vivid or paler (percent).",
            "Rende i ciano più vivi o più pallidi (percentuale).",
            "Hace los cianes más vivos o más pálidos (porcentaje).",
            "Rend les cyans plus vifs ou plus pâles (pourcentage).",
            "Macht Cyantöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip782
    (
        "veralux_vectra",
        "hue_magenta",
        [
            "Shifts magentas towards other colours (degrees).",
            "Sposta i magenta verso altri colori (gradi).",
            "Desplaza los magentas hacia otros colores (grados).",
            "Décale les magentas vers d'autres couleurs (degrés).",
            "Verschiebt Magentatöne zu anderen Farben (Grad).",
        ],
    ), // tip783
    (
        "veralux_vectra",
        "sat_magenta",
        [
            "Makes magentas more vivid or paler (percent).",
            "Rende i magenta più vivi o più pallidi (percentuale).",
            "Hace los magentas más vivos o más pálidos (porcentaje).",
            "Rend les magentas plus vifs ou plus pâles (pourcentage).",
            "Macht Magentatöne kräftiger oder blasser (Prozent).",
        ],
    ), // tip784
    (
        "veralux_vectra",
        "shadow_auth",
        [
            "Leaves the grey sky background untouched by the colour changes.",
            "Lascia lo sfondo grigio del cielo intatto dalle modifiche di colore.",
            "Deja el fondo gris del cielo sin tocar por los cambios de color.",
            "Laisse le fond gris du ciel à l'abri des changements de couleur.",
            "Lässt den grauen Himmelshintergrund von den Farbänderungen unberührt.",
        ],
    ), // tip785
    (
        "veralux_vectra",
        "protect_stars",
        [
            "Keeps star centres white.",
            "Mantiene bianchi i centri delle stelle.",
            "Mantiene blancos los centros de las estrellas.",
            "Garde le centre des étoiles blanc.",
            "Hält die Sternmitten weiß.",
        ],
    ), // tip786
    (
        "raw_editor",
        "exposure",
        [
            "Makes the whole image brighter or darker, like a longer or shorter exposure.",
            "Rende tutta l'immagine più chiara o più scura, come una posa più lunga o più corta.",
            "Hace toda la imagen más clara u oscura, como una exposición más larga o más corta.",
            "Rend toute l'image plus claire ou plus sombre, comme une pose plus longue ou plus courte.",
            "Macht das ganze Bild heller oder dunkler, wie eine längere oder kürzere Belichtung.",
        ],
    ), // tip787
    (
        "raw_editor",
        "brightness",
        [
            "Brightens or darkens the mid tones, leaving black and white in place.",
            "Schiarisce o scurisce i toni medi, lasciando fermi nero e bianco.",
            "Aclara u oscurece los tonos medios, dejando fijos el negro y el blanco.",
            "Éclaircit ou assombrit les tons moyens, en gardant le noir et le blanc.",
            "Hellt die Mitteltöne auf oder ab, Schwarz und Weiß bleiben.",
        ],
    ), // tip788
    (
        "raw_editor",
        "contrast",
        [
            "More contrast makes darks darker and brights brighter.",
            "Più contrasto rende gli scuri più scuri e i chiari più chiari.",
            "Más contraste oscurece los oscuros y aclara los claros.",
            "Plus de contraste assombrit les sombres et éclaircit les clairs.",
            "Mehr Kontrast macht Dunkles dunkler und Helles heller.",
        ],
    ), // tip789
    (
        "raw_editor",
        "highlights",
        [
            "Negative values bring back detail in the bright areas; positive values brighten them.",
            "Valori negativi recuperano i dettagli nelle zone chiare; valori positivi le schiariscono.",
            "Valores negativos recuperan detalle en las zonas claras; positivos las aclaran.",
            "Les valeurs négatives récupèrent les détails des zones claires ; positives les éclaircissent.",
            "Negative Werte holen Details in hellen Bereichen zurück, positive hellen sie auf.",
        ],
    ), // tip790
    (
        "raw_editor",
        "shadows",
        [
            "Positive values brighten the dark areas; negative values darken them.",
            "Valori positivi schiariscono le zone scure; valori negativi le scuriscono.",
            "Valores positivos aclaran las zonas oscuras; negativos las oscurecen.",
            "Les valeurs positives éclaircissent les zones sombres ; négatives les assombrissent.",
            "Positive Werte hellen dunkle Bereiche auf, negative dunkeln sie ab.",
        ],
    ), // tip791
    (
        "raw_editor",
        "whites",
        [
            "Moves the white point: how bright the brightest parts are.",
            "Sposta il punto del bianco: quanto sono chiare le parti più chiare.",
            "Mueve el punto blanco: qué tan claras son las partes más claras.",
            "Déplace le point blanc : luminosité des parties les plus claires.",
            "Verschiebt den Weißpunkt: wie hell die hellsten Teile sind.",
        ],
    ), // tip792
    (
        "raw_editor",
        "blacks",
        [
            "Moves the black point: how dark the darkest parts are.",
            "Sposta il punto del nero: quanto sono scure le parti più scure.",
            "Mueve el punto negro: qué tan oscuras son las partes más oscuras.",
            "Déplace le point noir : noirceur des parties les plus sombres.",
            "Verschiebt den Schwarzpunkt: wie dunkel die dunkelsten Teile sind.",
        ],
    ), // tip793
    (
        "raw_editor",
        "temperature",
        [
            "Warmer (orange) or cooler (blue) colours.",
            "Colori più caldi (arancione) o più freddi (blu).",
            "Colores más cálidos (naranja) o más fríos (azul).",
            "Couleurs plus chaudes (orange) ou plus froides (bleu).",
            "Wärmere (orange) oder kühlere (blaue) Farben.",
        ],
    ), // tip794
    (
        "raw_editor",
        "tint",
        [
            "More green or more magenta.",
            "Più verde o più magenta.",
            "Más verde o más magenta.",
            "Plus de vert ou plus de magenta.",
            "Mehr Grün oder mehr Magenta.",
        ],
    ), // tip795
    (
        "raw_editor",
        "saturation",
        [
            "Makes all colours more vivid or paler.",
            "Rende tutti i colori più vivi o più pallidi.",
            "Hace todos los colores más vivos o más pálidos.",
            "Rend toutes les couleurs plus vives ou plus pâles.",
            "Macht alle Farben kräftiger oder blasser.",
        ],
    ), // tip796
    (
        "raw_editor",
        "vibrance",
        [
            "Makes dull colours more vivid while leaving already vivid colours almost unchanged.",
            "Rende più vivi i colori spenti lasciando quasi invariati quelli già vivi.",
            "Aviva los colores apagados dejando casi igual los que ya son vivos.",
            "Avive les couleurs ternes en laissant presque intactes celles déjà vives.",
            "Belebt matte Farben und lässt bereits kräftige fast unverändert.",
        ],
    ), // tip797
    (
        "raw_editor",
        "sharpness",
        [
            "Brings out the finest details.",
            "Mette in risalto i dettagli più fini.",
            "Resalta los detalles más finos.",
            "Fait ressortir les détails les plus fins.",
            "Hebt die feinsten Details hervor.",
        ],
    ), // tip798
    (
        "raw_editor",
        "clarity",
        [
            "Adds contrast to medium-size details, giving more punch.",
            "Aggiunge contrasto ai dettagli medi, dando più incisività.",
            "Añade contraste a los detalles medianos, dando más fuerza.",
            "Ajoute du contraste aux détails moyens, pour plus de punch.",
            "Fügt mittelgroßen Details Kontrast hinzu, für mehr Biss.",
        ],
    ), // tip799
    (
        "raw_editor",
        "structure",
        [
            "Adds contrast to large structures.",
            "Aggiunge contrasto alle strutture grandi.",
            "Añade contraste a las estructuras grandes.",
            "Ajoute du contraste aux grandes structures.",
            "Fügt großen Strukturen Kontrast hinzu.",
        ],
    ), // tip800
    (
        "raw_editor",
        "dehaze",
        [
            "Removes (positive) or adds (negative) a milky haze.",
            "Toglie (positivo) o aggiunge (negativo) una foschia lattiginosa.",
            "Quita (positivo) o añade (negativo) una neblina lechosa.",
            "Retire (positif) ou ajoute (négatif) un voile laiteux.",
            "Entfernt (positiv) oder fügt (negativ) einen milchigen Dunst hinzu.",
        ],
    ), // tip801
    (
        "raw_editor",
        "ca_red_cyan",
        [
            "Fixes red or cyan fringes towards the corners caused by the lens.",
            "Corregge le frange rosse o ciano verso gli angoli dovute all'obiettivo.",
            "Corrige los bordes rojos o cian hacia las esquinas causados por el objetivo.",
            "Corrige les franges rouges ou cyan vers les coins dues à l'objectif.",
            "Korrigiert rote oder cyanfarbene Säume zu den Ecken durch das Objektiv.",
        ],
    ), // tip802
    (
        "raw_editor",
        "ca_blue_yellow",
        [
            "Fixes blue or yellow fringes towards the corners caused by the lens.",
            "Corregge le frange blu o gialle verso gli angoli dovute all'obiettivo.",
            "Corrige los bordes azules o amarillos hacia las esquinas causados por el objetivo.",
            "Corrige les franges bleues ou jaunes vers les coins dues à l'objectif.",
            "Korrigiert blaue oder gelbe Säume zu den Ecken durch das Objektiv.",
        ],
    ), // tip803
    (
        "raw_editor",
        "vignette_amount",
        [
            "Darkens (negative) or brightens (positive) the corners.",
            "Scurisce (negativo) o schiarisce (positivo) gli angoli.",
            "Oscurece (negativo) o aclara (positivo) las esquinas.",
            "Assombrit (négatif) ou éclaircit (positif) les coins.",
            "Dunkelt (negativ) oder hellt (positiv) die Ecken.",
        ],
    ), // tip804
    (
        "raw_editor",
        "vignette_midpoint",
        [
            "How far from the centre the effect begins.",
            "A che distanza dal centro inizia l'effetto.",
            "A qué distancia del centro empieza el efecto.",
            "Distance du centre où commence l'effet.",
            "Wie weit von der Mitte der Effekt beginnt.",
        ],
    ), // tip805
    (
        "raw_editor",
        "vignette_roundness",
        [
            "How round the effect is.",
            "Quanto è rotondo l'effetto.",
            "Qué tan redondo es el efecto.",
            "Rondeur de l'effet.",
            "Wie rund der Effekt ist.",
        ],
    ), // tip806
    (
        "raw_editor",
        "vignette_feather",
        [
            "How soft the edge of the effect is.",
            "Quanto è morbido il bordo dell'effetto.",
            "Qué tan suave es el borde del efecto.",
            "Douceur du bord de l'effet.",
            "Wie weich der Rand des Effekts ist.",
        ],
    ), // tip807
    (
        "raw_editor",
        "grain_amount",
        [
            "How much film grain is added.",
            "Quanta grana da pellicola viene aggiunta.",
            "Cuánto grano de película se añade.",
            "Quantité de grain argentique ajoutée.",
            "Wie viel Filmkorn hinzugefügt wird.",
        ],
    ), // tip808
    (
        "raw_editor",
        "grain_size",
        ["How big the grain is.", "Quanto è grande la grana.", "Qué tan grande es el grano.", "Taille du grain.", "Wie grob das Korn ist."],
    ), // tip809
    (
        "raw_editor",
        "grain_roughness",
        [
            "How irregular the grain looks.",
            "Quanto appare irregolare la grana.",
            "Qué tan irregular se ve el grano.",
            "Irrégularité du grain.",
            "Wie unregelmäßig das Korn wirkt.",
        ],
    ), // tip810
    (
        "raw_editor",
        "grading_blending",
        [
            "How softly the dark, middle and bright colour zones blend into each other.",
            "Quanto dolcemente si fondono le zone di colore scure, medie e chiare.",
            "Con qué suavidad se funden las zonas de color oscuras, medias y claras.",
            "Douceur du fondu entre les zones de couleur sombres, moyennes et claires.",
            "Wie weich die dunklen, mittleren und hellen Farbzonen ineinander übergehen.",
        ],
    ), // tip811
    (
        "raw_editor",
        "grading_balance",
        [
            "Moves the border between the dark and the bright colour zones.",
            "Sposta il confine tra le zone di colore scure e chiare.",
            "Mueve el límite entre las zonas de color oscuras y claras.",
            "Déplace la limite entre les zones de couleur sombres et claires.",
            "Verschiebt die Grenze zwischen dunklen und hellen Farbzonen.",
        ],
    ), // tip812
    (
        "raw_editor",
        "shadows_tint",
        [
            "Gives the dark areas a warm or cool tint.",
            "Dà alle zone scure una tinta calda o fredda.",
            "Da a las zonas oscuras un tono cálido o frío.",
            "Donne aux zones sombres une teinte chaude ou froide.",
            "Gibt dunklen Bereichen einen warmen oder kühlen Ton.",
        ],
    ), // tip813
    (
        "raw_editor",
        "luma_curve",
        [
            "Brightness curve. Draw it in the window.",
            "Curva di luminosità. Disegnala nella finestra.",
            "Curva de brillo. Dibújala en la ventana.",
            "Courbe de luminosité. Tracez-la dans la fenêtre.",
            "Helligkeitskurve. Im Fenster zeichnen.",
        ],
    ), // tip814
    (
        "raw_editor",
        "red_curve",
        [
            "Curve for the red colour. Draw it in the window.",
            "Curva del rosso. Disegnala nella finestra.",
            "Curva del rojo. Dibújala en la ventana.",
            "Courbe du rouge. Tracez-la dans la fenêtre.",
            "Kurve für Rot. Im Fenster zeichnen.",
        ],
    ), // tip815
    (
        "raw_editor",
        "green_curve",
        [
            "Curve for the green colour. Draw it in the window.",
            "Curva del verde. Disegnala nella finestra.",
            "Curva del verde. Dibújala en la ventana.",
            "Courbe du vert. Tracez-la dans la fenêtre.",
            "Kurve für Grün. Im Fenster zeichnen.",
        ],
    ), // tip816
    (
        "raw_editor",
        "blue_curve",
        [
            "Curve for the blue colour. Draw it in the window.",
            "Curva del blu. Disegnala nella finestra.",
            "Curva del azul. Dibújala en la ventana.",
            "Courbe du bleu. Tracez-la dans la fenêtre.",
            "Kurve für Blau. Im Fenster zeichnen.",
        ],
    ), // tip817
    (
        "fx",
        "blur_radius",
        [
            "How soft the glow is, in pixels.",
            "Quanto è morbido il bagliore, in pixel.",
            "Qué tan suave es el resplandor, en píxeles.",
            "Douceur de la lueur, en pixels.",
            "Wie weich das Leuchten ist, in Pixeln.",
        ],
    ), // tip818
    (
        "fx",
        "glow_brightness",
        [
            "How bright the glow is.",
            "Quanto è luminoso il bagliore.",
            "Qué tan brillante es el resplandor.",
            "Luminosité de la lueur.",
            "Wie hell das Leuchten ist.",
        ],
    ), // tip819
    (
        "fx",
        "highlight_protect",
        [
            "Reduces the effect where the image is already bright, to avoid burning out.",
            "Riduce l'effetto dove l'immagine è già luminosa, per non bruciarla.",
            "Reduce el efecto donde la imagen ya es brillante, para no quemarla.",
            "Réduit l'effet là où l'image est déjà claire, pour éviter de la brûler.",
            "Verringert den Effekt in bereits hellen Bereichen, um Ausbrennen zu vermeiden.",
        ],
    ), // tip820
    (
        "fx",
        "luma_recovery",
        [
            "Brings the brightness back down if the effect made the image too bright.",
            "Riporta giù la luminosità se l'effetto ha reso l'immagine troppo chiara.",
            "Baja de nuevo el brillo si el efecto aclaró demasiado la imagen.",
            "Ramène la luminosité si l'effet a trop éclairci l'image.",
            "Senkt die Helligkeit wieder, wenn der Effekt das Bild zu hell gemacht hat.",
        ],
    ), // tip821
    (
        "fx",
        "blend_mode",
        [
            "How the glow is mixed with the image (like the layer modes of photo editors).",
            "Come il bagliore viene mescolato all'immagine (come le modalità dei livelli nei programmi di fotoritocco).",
            "Cómo se mezcla el resplandor con la imagen (como los modos de capa de los editores de fotos).",
            "Façon de mélanger la lueur à l'image (comme les modes de calque des logiciels photo).",
            "Wie das Leuchten mit dem Bild gemischt wird (wie Ebenenmodi in Bildbearbeitungen).",
        ],
    ), // tip822
    (
        "fx",
        "radius",
        [
            "Where the darkening begins, from the centre. 1 is the edge.",
            "Dove inizia lo scurimento, dal centro. 1 è il bordo.",
            "Dónde empieza el oscurecimiento, desde el centro. 1 es el borde.",
            "Où commence l'assombrissement, depuis le centre. 1 est le bord.",
            "Wo das Abdunkeln beginnt, von der Mitte aus. 1 ist der Rand.",
        ],
    ), // tip823
    (
        "fx",
        "mono",
        [
            "On: the same grain in all colours. Off: coloured grain.",
            "Attivo: la stessa grana in tutti i colori. Spento: grana colorata.",
            "Activado: el mismo grano en todos los colores. Desactivado: grano de color.",
            "Activé : le même grain pour toutes les couleurs. Désactivé : grain coloré.",
            "An: gleiches Korn in allen Farben. Aus: farbiges Korn.",
        ],
    ), // tip824
    (
        "signature_insert",
        "image",
        [
            "Your signature or logo as a PNG with a transparent background.",
            "La tua firma o il tuo logo come PNG con sfondo trasparente.",
            "Tu firma o logotipo como PNG con fondo transparente.",
            "Votre signature ou logo en PNG à fond transparent.",
            "Ihre Signatur oder Ihr Logo als PNG mit transparentem Hintergrund.",
        ],
    ), // tip825
    (
        "signature_insert",
        "anchor",
        [
            "Where the signature goes, for example the bottom-right corner.",
            "Dove va la firma, per esempio l'angolo in basso a destra.",
            "Dónde va la firma, por ejemplo la esquina inferior derecha.",
            "Emplacement de la signature, par exemple le coin inférieur droit.",
            "Wo die Signatur hinkommt, zum Beispiel unten rechts.",
        ],
    ), // tip826
    (
        "signature_insert",
        "margin",
        [
            "Distance from the edge, in pixels: horizontal,vertical.",
            "Distanza dal bordo, in pixel: orizzontale,verticale.",
            "Distancia al borde, en píxeles: horizontal,vertical.",
            "Distance au bord, en pixels : horizontale,verticale.",
            "Abstand zum Rand in Pixeln: waagrecht,senkrecht.",
        ],
    ), // tip827
    (
        "raw_editor",
        "hsl_red_hue",
        [
            "Shifts the reds towards nearby colours.",
            "Sposta i rossi verso i colori vicini.",
            "Desplaza los rojos hacia colores cercanos.",
            "Décale les rouges vers les couleurs voisines.",
            "Verschiebt die Rottöne zu benachbarten Farben.",
        ],
    ), // tip828
    (
        "raw_editor",
        "hsl_red_sat",
        [
            "Makes the reds more vivid or paler.",
            "Rende i rossi più vivi o più pallidi.",
            "Hace los rojos más vivos o más pálidos.",
            "Rend les rouges plus vifs ou plus pâles.",
            "Macht die Rottöne kräftiger oder blasser.",
        ],
    ), // tip829
    (
        "raw_editor",
        "hsl_red_lum",
        [
            "Makes the reds brighter or darker.",
            "Rende i rossi più chiari o più scuri.",
            "Hace los rojos más claros u oscuros.",
            "Rend les rouges plus clairs ou plus sombres.",
            "Macht die Rottöne heller oder dunkler.",
        ],
    ), // tip830
    (
        "raw_editor",
        "hsl_orange_hue",
        [
            "Shifts the oranges towards nearby colours.",
            "Sposta i arancioni verso i colori vicini.",
            "Desplaza los naranjas hacia colores cercanos.",
            "Décale les oranges vers les couleurs voisines.",
            "Verschiebt die Orangetöne zu benachbarten Farben.",
        ],
    ), // tip831
    (
        "raw_editor",
        "hsl_orange_sat",
        [
            "Makes the oranges more vivid or paler.",
            "Rende i arancioni più vivi o più pallidi.",
            "Hace los naranjas más vivos o más pálidos.",
            "Rend les oranges plus vifs ou plus pâles.",
            "Macht die Orangetöne kräftiger oder blasser.",
        ],
    ), // tip832
    (
        "raw_editor",
        "hsl_orange_lum",
        [
            "Makes the oranges brighter or darker.",
            "Rende i arancioni più chiari o più scuri.",
            "Hace los naranjas más claros u oscuros.",
            "Rend les oranges plus clairs ou plus sombres.",
            "Macht die Orangetöne heller oder dunkler.",
        ],
    ), // tip833
    (
        "raw_editor",
        "hsl_yellow_hue",
        [
            "Shifts the yellows towards nearby colours.",
            "Sposta i gialli verso i colori vicini.",
            "Desplaza los amarillos hacia colores cercanos.",
            "Décale les jaunes vers les couleurs voisines.",
            "Verschiebt die Gelbtöne zu benachbarten Farben.",
        ],
    ), // tip834
    (
        "raw_editor",
        "hsl_yellow_sat",
        [
            "Makes the yellows more vivid or paler.",
            "Rende i gialli più vivi o più pallidi.",
            "Hace los amarillos más vivos o más pálidos.",
            "Rend les jaunes plus vifs ou plus pâles.",
            "Macht die Gelbtöne kräftiger oder blasser.",
        ],
    ), // tip835
    (
        "raw_editor",
        "hsl_yellow_lum",
        [
            "Makes the yellows brighter or darker.",
            "Rende i gialli più chiari o più scuri.",
            "Hace los amarillos más claros u oscuros.",
            "Rend les jaunes plus clairs ou plus sombres.",
            "Macht die Gelbtöne heller oder dunkler.",
        ],
    ), // tip836
    (
        "raw_editor",
        "hsl_green_hue",
        [
            "Shifts the greens towards nearby colours.",
            "Sposta i verdi verso i colori vicini.",
            "Desplaza los verdes hacia colores cercanos.",
            "Décale les verts vers les couleurs voisines.",
            "Verschiebt die Grüntöne zu benachbarten Farben.",
        ],
    ), // tip837
    (
        "raw_editor",
        "hsl_green_sat",
        [
            "Makes the greens more vivid or paler.",
            "Rende i verdi più vivi o più pallidi.",
            "Hace los verdes más vivos o más pálidos.",
            "Rend les verts plus vifs ou plus pâles.",
            "Macht die Grüntöne kräftiger oder blasser.",
        ],
    ), // tip838
    (
        "raw_editor",
        "hsl_green_lum",
        [
            "Makes the greens brighter or darker.",
            "Rende i verdi più chiari o più scuri.",
            "Hace los verdes más claros u oscuros.",
            "Rend les verts plus clairs ou plus sombres.",
            "Macht die Grüntöne heller oder dunkler.",
        ],
    ), // tip839
    (
        "raw_editor",
        "hsl_aqua_hue",
        [
            "Shifts the aquas towards nearby colours.",
            "Sposta i acquamarina verso i colori vicini.",
            "Desplaza los aguamarinas hacia colores cercanos.",
            "Décale les turquoises vers les couleurs voisines.",
            "Verschiebt die Türkistöne zu benachbarten Farben.",
        ],
    ), // tip840
    (
        "raw_editor",
        "hsl_aqua_sat",
        [
            "Makes the aquas more vivid or paler.",
            "Rende i acquamarina più vivi o più pallidi.",
            "Hace los aguamarinas más vivos o más pálidos.",
            "Rend les turquoises plus vifs ou plus pâles.",
            "Macht die Türkistöne kräftiger oder blasser.",
        ],
    ), // tip841
    (
        "raw_editor",
        "hsl_aqua_lum",
        [
            "Makes the aquas brighter or darker.",
            "Rende i acquamarina più chiari o più scuri.",
            "Hace los aguamarinas más claros u oscuros.",
            "Rend les turquoises plus clairs ou plus sombres.",
            "Macht die Türkistöne heller oder dunkler.",
        ],
    ), // tip842
    (
        "raw_editor",
        "hsl_blue_hue",
        [
            "Shifts the blues towards nearby colours.",
            "Sposta i blu verso i colori vicini.",
            "Desplaza los azules hacia colores cercanos.",
            "Décale les bleus vers les couleurs voisines.",
            "Verschiebt die Blautöne zu benachbarten Farben.",
        ],
    ), // tip843
    (
        "raw_editor",
        "hsl_blue_sat",
        [
            "Makes the blues more vivid or paler.",
            "Rende i blu più vivi o più pallidi.",
            "Hace los azules más vivos o más pálidos.",
            "Rend les bleus plus vifs ou plus pâles.",
            "Macht die Blautöne kräftiger oder blasser.",
        ],
    ), // tip844
    (
        "raw_editor",
        "hsl_blue_lum",
        [
            "Makes the blues brighter or darker.",
            "Rende i blu più chiari o più scuri.",
            "Hace los azules más claros u oscuros.",
            "Rend les bleus plus clairs ou plus sombres.",
            "Macht die Blautöne heller oder dunkler.",
        ],
    ), // tip845
    (
        "raw_editor",
        "hsl_purple_hue",
        [
            "Shifts the purples towards nearby colours.",
            "Sposta i viola verso i colori vicini.",
            "Desplaza los violetas hacia colores cercanos.",
            "Décale les violets vers les couleurs voisines.",
            "Verschiebt die Violetttöne zu benachbarten Farben.",
        ],
    ), // tip846
    (
        "raw_editor",
        "hsl_purple_sat",
        [
            "Makes the purples more vivid or paler.",
            "Rende i viola più vivi o più pallidi.",
            "Hace los violetas más vivos o más pálidos.",
            "Rend les violets plus vifs ou plus pâles.",
            "Macht die Violetttöne kräftiger oder blasser.",
        ],
    ), // tip847
    (
        "raw_editor",
        "hsl_purple_lum",
        [
            "Makes the purples brighter or darker.",
            "Rende i viola più chiari o più scuri.",
            "Hace los violetas más claros u oscuros.",
            "Rend les violets plus clairs ou plus sombres.",
            "Macht die Violetttöne heller oder dunkler.",
        ],
    ), // tip848
    (
        "raw_editor",
        "hsl_magenta_hue",
        [
            "Shifts the magentas towards nearby colours.",
            "Sposta i magenta verso i colori vicini.",
            "Desplaza los magentas hacia colores cercanos.",
            "Décale les magentas vers les couleurs voisines.",
            "Verschiebt die Magentatöne zu benachbarten Farben.",
        ],
    ), // tip849
    (
        "raw_editor",
        "hsl_magenta_sat",
        [
            "Makes the magentas more vivid or paler.",
            "Rende i magenta più vivi o più pallidi.",
            "Hace los magentas más vivos o más pálidos.",
            "Rend les magentas plus vifs ou plus pâles.",
            "Macht die Magentatöne kräftiger oder blasser.",
        ],
    ), // tip850
    (
        "raw_editor",
        "hsl_magenta_lum",
        [
            "Makes the magentas brighter or darker.",
            "Rende i magenta più chiari o più scuri.",
            "Hace los magentas más claros u oscuros.",
            "Rend les magentas plus clairs ou plus sombres.",
            "Macht die Magentatöne heller oder dunkler.",
        ],
    ), // tip851
    (
        "raw_editor",
        "red_hue",
        [
            "Shifts the reds towards nearby colours.",
            "Sposta i rossi verso i colori vicini.",
            "Desplaza los rojos hacia colores cercanos.",
            "Décale les rouges vers les couleurs voisines.",
            "Verschiebt die Rottöne zu benachbarten Farben.",
        ],
    ), // tip852
    (
        "raw_editor",
        "red_sat",
        [
            "Makes the reds more vivid or paler.",
            "Rende i rossi più vivi o più pallidi.",
            "Hace los rojos más vivos o más pálidos.",
            "Rend les rouges plus vifs ou plus pâles.",
            "Macht die Rottöne kräftiger oder blasser.",
        ],
    ), // tip853
    (
        "raw_editor",
        "green_hue",
        [
            "Shifts the greens towards nearby colours.",
            "Sposta i verdi verso i colori vicini.",
            "Desplaza los verdes hacia colores cercanos.",
            "Décale les verts vers les couleurs voisines.",
            "Verschiebt die Grüntöne zu benachbarten Farben.",
        ],
    ), // tip854
    (
        "raw_editor",
        "green_sat",
        [
            "Makes the greens more vivid or paler.",
            "Rende i verdi più vivi o più pallidi.",
            "Hace los verdes más vivos o más pálidos.",
            "Rend les verts plus vifs ou plus pâles.",
            "Macht die Grüntöne kräftiger oder blasser.",
        ],
    ), // tip855
    (
        "raw_editor",
        "blue_hue",
        [
            "Shifts the blues towards nearby colours.",
            "Sposta i blu verso i colori vicini.",
            "Desplaza los azules hacia colores cercanos.",
            "Décale les bleus vers les couleurs voisines.",
            "Verschiebt die Blautöne zu benachbarten Farben.",
        ],
    ), // tip856
    (
        "raw_editor",
        "blue_sat",
        [
            "Makes the blues more vivid or paler.",
            "Rende i blu più vivi o più pallidi.",
            "Hace los azules más vivos o más pálidos.",
            "Rend les bleus plus vifs ou plus pâles.",
            "Macht die Blautöne kräftiger oder blasser.",
        ],
    ), // tip857
    (
        "raw_editor",
        "shadows_hue",
        [
            "The colour given to the dark areas.",
            "Il colore dato alle zone scure.",
            "El color que se da a las zonas oscuras.",
            "La couleur donnée aux zones sombres.",
            "Die Farbe für die dunklen Bereiche.",
        ],
    ), // tip858
    (
        "raw_editor",
        "shadows_sat",
        [
            "How strong that colour is in the dark areas.",
            "Quanto è forte quel colore nelle zone scure.",
            "Qué tan fuerte es ese color en las zonas oscuras.",
            "Force de cette couleur dans les zones sombres.",
            "Wie stark diese Farbe in den dunklen Bereichen ist.",
        ],
    ), // tip859
    (
        "raw_editor",
        "shadows_lum",
        [
            "Makes the dark areas brighter or darker.",
            "Rende le zone scure più chiare o più scure.",
            "Hace las zonas oscuras más claras u oscuras.",
            "Rend les zones sombres plus claires ou plus sombres.",
            "Macht die dunklen Bereiche heller oder dunkler.",
        ],
    ), // tip860
    (
        "raw_editor",
        "midtones_hue",
        [
            "The colour given to the mid tones.",
            "Il colore dato ai toni medi.",
            "El color que se da a los tonos medios.",
            "La couleur donnée aux tons moyens.",
            "Die Farbe für die Mitteltöne.",
        ],
    ), // tip861
    (
        "raw_editor",
        "midtones_sat",
        [
            "How strong that colour is in the mid tones.",
            "Quanto è forte quel colore nei toni medi.",
            "Qué tan fuerte es ese color en los tonos medios.",
            "Force de cette couleur dans les tons moyens.",
            "Wie stark diese Farbe in den Mitteltönen ist.",
        ],
    ), // tip862
    (
        "raw_editor",
        "midtones_lum",
        [
            "Makes the mid tones brighter or darker.",
            "Rende i toni medi più chiari o più scuri.",
            "Hace los tonos medios más claros u oscuros.",
            "Rend les tons moyens plus clairs ou plus sombres.",
            "Macht die Mitteltöne heller oder dunkler.",
        ],
    ), // tip863
    (
        "raw_editor",
        "highlights_hue",
        [
            "The colour given to the bright areas.",
            "Il colore dato alle zone chiare.",
            "El color que se da a las zonas claras.",
            "La couleur donnée aux zones claires.",
            "Die Farbe für die hellen Bereiche.",
        ],
    ), // tip864
    (
        "raw_editor",
        "highlights_sat",
        [
            "How strong that colour is in the bright areas.",
            "Quanto è forte quel colore nelle zone chiare.",
            "Qué tan fuerte es ese color en las zonas claras.",
            "Force de cette couleur dans les zones claires.",
            "Wie stark diese Farbe in den hellen Bereichen ist.",
        ],
    ), // tip865
    (
        "raw_editor",
        "highlights_lum",
        [
            "Makes the bright areas brighter or darker.",
            "Rende le zone chiare più chiare o più scure.",
            "Hace las zonas claras más claras u oscuras.",
            "Rend les zones claires plus claires ou plus sombres.",
            "Macht die hellen Bereiche heller oder dunkler.",
        ],
    ), // tip866
    (
        "platesolve",
        "solver",
        [
            "How the position of the image in the sky is found. Native compares your stars with an online catalogue; ASTAP works offline but needs its star database installed.",
            "Come viene trovata la posizione dell'immagine nel cielo. Nativo confronta le tue stelle con un catalogo online; ASTAP funziona offline ma richiede il suo database di stelle installato.",
            "Cómo se encuentra la posición de la imagen en el cielo. Nativo compara tus estrellas con un catálogo en línea; ASTAP funciona sin conexión pero necesita su base de estrellas instalada.",
            "Façon de trouver la position de l'image dans le ciel. Natif compare vos étoiles avec un catalogue en ligne ; ASTAP fonctionne hors ligne mais nécessite sa base d'étoiles installée.",
            "Wie die Himmelsposition des Bildes gefunden wird. Nativ vergleicht Ihre Sterne mit einem Online-Katalog; ASTAP arbeitet offline, braucht aber seine installierte Sterndatenbank.",
        ],
    ), // tip867
    (
        "fits_bundle",
        "out",
        [
            "The single file that will hold all the images.",
            "Il file unico che conterrà tutte le immagini.",
            "El archivo único que contendrá todas las imágenes.",
            "Le fichier unique qui contiendra toutes les images.",
            "Die eine Datei, die alle Bilder enthält.",
        ],
    ), // tip868
    (
        "copy_astrometry",
        "from",
        [
            "An image of the same field whose sky position (plate solve) is copied to this one.",
            "Un'immagine dello stesso campo da cui copiare la posizione nel cielo (risoluzione astrometrica).",
            "Una imagen del mismo campo de la que se copia la posición en el cielo (resolución astrométrica).",
            "Une image du même champ dont la position céleste (résolution astrométrique) est copiée.",
            "Ein Bild desselben Feldes, dessen Himmelsposition (Astrometrie) übernommen wird.",
        ],
    ), // tip869
    (
        "eqcrop",
        "ra1",
        [
            "Sky coordinates of the first corner of the area to keep.",
            "Coordinate celesti del primo angolo della zona da tenere.",
            "Coordenadas celestes de la primera esquina de la zona que se conserva.",
            "Coordonnées célestes du premier coin de la zone à garder.",
            "Himmelskoordinaten der ersten Ecke des zu behaltenden Bereichs.",
        ],
    ), // tip870
    (
        "eqcrop",
        "dec1",
        [
            "Sky coordinates of the first corner of the area to keep.",
            "Coordinate celesti del primo angolo della zona da tenere.",
            "Coordenadas celestes de la primera esquina de la zona que se conserva.",
            "Coordonnées célestes du premier coin de la zone à garder.",
            "Himmelskoordinaten der ersten Ecke des zu behaltenden Bereichs.",
        ],
    ), // tip871
    (
        "eqcrop",
        "ra2",
        [
            "Sky coordinates of the opposite corner of the area to keep.",
            "Coordinate celesti dell'angolo opposto della zona da tenere.",
            "Coordenadas celestes de la esquina opuesta de la zona que se conserva.",
            "Coordonnées célestes du coin opposé de la zone à garder.",
            "Himmelskoordinaten der gegenüberliegenden Ecke des Bereichs.",
        ],
    ), // tip872
    (
        "eqcrop",
        "dec2",
        [
            "Sky coordinates of the opposite corner of the area to keep.",
            "Coordinate celesti dell'angolo opposto della zona da tenere.",
            "Coordenadas celestes de la esquina opuesta de la zona que se conserva.",
            "Coordonnées célestes du coin opposé de la zone à garder.",
            "Himmelskoordinaten der gegenüberliegenden Ecke des Bereichs.",
        ],
    ), // tip873
    (
        "gaia_library",
        "radius",
        [
            "How much sky around the centre is downloaded, in degrees. Empty covers the whole image.",
            "Quanto cielo attorno al centro viene scaricato, in gradi. Vuoto copre tutta l'immagine.",
            "Cuánto cielo alrededor del centro se descarga, en grados. Vacío cubre toda la imagen.",
            "Étendue de ciel téléchargée autour du centre, en degrés. Vide couvre toute l'image.",
            "Wie viel Himmel um die Mitte heruntergeladen wird, in Grad. Leer deckt das ganze Bild ab.",
        ],
    ), // tip874
    (
        "supernova_scan",
        "cosmetic",
        [
            "First fixes isolated bright and dark pixels in every image.",
            "Prima corregge i pixel isolati troppo chiari o scuri in ogni immagine.",
            "Primero corrige los píxeles aislados demasiado claros u oscuros en cada imagen.",
            "Corrige d'abord les pixels isolés trop clairs ou sombres de chaque image.",
            "Korrigiert zuerst einzelne zu helle oder dunkle Pixel in jedem Bild.",
        ],
    ), // tip875
    (
        "supernova_scan",
        "align",
        [
            "Lines up every image with the reference using the stars.",
            "Allinea ogni immagine al riferimento usando le stelle.",
            "Alinea cada imagen con la referencia usando las estrellas.",
            "Aligne chaque image sur la référence à l'aide des étoiles.",
            "Richtet jedes Bild anhand der Sterne an der Referenz aus.",
        ],
    ), // tip876
    (
        "supernova_scan",
        "adbe",
        [
            "Removes the sky gradient from every image before comparing them.",
            "Toglie il gradiente del cielo da ogni immagine prima di confrontarle.",
            "Quita el gradiente del cielo de cada imagen antes de compararlas.",
            "Retire le gradient du ciel de chaque image avant de les comparer.",
            "Entfernt den Himmelsverlauf aus jedem Bild vor dem Vergleich.",
        ],
    ), // tip877
    (
        "plot",
        "dat",
        [
            "A data file to draw as a chart. Empty draws a brightness profile of the image.",
            "Un file di dati da disegnare come grafico. Vuoto disegna un profilo di luminosità dell'immagine.",
            "Un archivo de datos que se dibuja como gráfico. Vacío dibuja un perfil de brillo de la imagen.",
            "Un fichier de données à tracer en graphique. Vide trace un profil de luminosité de l'image.",
            "Eine Datendatei, die als Diagramm gezeichnet wird. Leer zeichnet ein Helligkeitsprofil des Bildes.",
        ],
    ), // tip878
    (
        "fx",
        "threshold",
        [
            "Only parts brighter than this get the glow.",
            "Solo le parti più luminose di così ricevono il bagliore.",
            "Solo las partes más brillantes que esto reciben el resplandor.",
            "Seules les parties plus lumineuses reçoivent la lueur.",
            "Nur Teile heller als dieser Wert erhalten das Leuchten.",
        ],
    ), // tip879
    (
        "fx",
        "brightness",
        [
            "How much those bright parts are brightened.",
            "Quanto vengono schiarite quelle parti luminose.",
            "Cuánto se aclaran esas partes brillantes.",
            "Éclaircissement de ces parties lumineuses.",
            "Wie stark diese hellen Teile aufgehellt werden.",
        ],
    ), // tip880
    (
        "fx",
        "shadow_hue",
        [
            "The colour given to the dark areas.",
            "Il colore dato alle zone scure.",
            "El color que se da a las zonas oscuras.",
            "La couleur donnée aux zones sombres.",
            "Die Farbe für die dunklen Bereiche.",
        ],
    ), // tip881
    (
        "fx",
        "highlight_hue",
        [
            "The colour given to the bright areas.",
            "Il colore dato alle zone chiare.",
            "El color que se da a las zonas claras.",
            "La couleur donnée aux zones claires.",
            "Die Farbe für die hellen Bereiche.",
        ],
    ), // tip882
    (
        "rcastro",
        "engine",
        [
            "Where the tool runs. Auto picks the best available; GPU is the graphics card (fast), CPU the processor (slower, always works).",
            "Dove gira lo strumento. Auto sceglie il migliore disponibile; GPU è la scheda video (veloce), CPU il processore (più lento, funziona sempre).",
            "Dónde se ejecuta la herramienta. Auto elige el mejor disponible; GPU es la tarjeta gráfica (rápida), CPU el procesador (más lento, siempre funciona).",
            "Où tourne l'outil. Auto choisit le meilleur disponible ; GPU est la carte graphique (rapide), CPU le processeur (plus lent, fonctionne toujours).",
            "Wo das Werkzeug läuft. Auto wählt das Beste; GPU ist die Grafikkarte (schnell), CPU der Prozessor (langsamer, funktioniert immer).",
        ],
    ), // tip883
    (
        "rcastro",
        "high_freq",
        [
            "Strength on fine, grainy noise.",
            "Forza sul rumore fine e granuloso.",
            "Fuerza sobre el ruido fino y granulado.",
            "Force sur le bruit fin et granuleux.",
            "Stärke gegen feines, körniges Rauschen.",
        ],
    ), // tip884
    (
        "rcastro",
        "low_freq",
        [
            "Strength on large, blotchy noise.",
            "Forza sul rumore grande a chiazze.",
            "Fuerza sobre el ruido grande en manchas.",
            "Force sur le bruit large en taches.",
            "Stärke gegen großes, fleckiges Rauschen.",
        ],
    ), // tip885
    (
        "astrospike",
        "threshold",
        [
            "Which stars get spikes and how big: lower values take more stars and draw them larger, higher values keep only the brightest, smaller.",
            "Quali stelle ricevono le punte e quanto grandi: valori bassi prendono più stelle e le disegnano più grandi, valori alti tengono solo le più luminose, più piccole.",
            "Qué estrellas reciben puntas y de qué tamaño: valores bajos toman más estrellas y las dibujan más grandes, valores altos dejan solo las más brillantes, más pequeñas.",
            "Quelles étoiles reçoivent des aigrettes et de quelle taille : une valeur basse en prend plus et les dessine plus grandes, une valeur haute ne garde que les plus brillantes, plus petites.",
            "Welche Sterne Spikes bekommen und wie groß: niedrige Werte nehmen mehr Sterne und zeichnen sie größer, hohe Werte behalten nur die hellsten, kleiner.",
        ],
    ), // tip886
    (
        "astrospike",
        "star_amount",
        [
            "How many of the found stars get spikes, starting from the brightest.",
            "Quante delle stelle trovate ricevono le punte, partendo dalle più luminose.",
            "Cuántas de las estrellas encontradas reciben puntas, empezando por las más brillantes.",
            "Combien des étoiles trouvées reçoivent des aigrettes, en commençant par les plus brillantes.",
            "Wie viele der gefundenen Sterne Spikes bekommen, beginnend mit den hellsten.",
        ],
    ), // tip887
    (
        "astrospike",
        "min_star_size",
        [
            "Stars smaller than this get no spikes.",
            "Le stelle più piccole di così non ricevono punte.",
            "Las estrellas más pequeñas que esto no reciben puntas.",
            "Les étoiles plus petites que cela ne reçoivent pas d'aigrettes.",
            "Sterne, die kleiner sind, bekommen keine Spikes.",
        ],
    ), // tip888
    (
        "astrospike",
        "max_star_size",
        [
            "Stars larger than this get no spikes.",
            "Le stelle più grandi di così non ricevono punte.",
            "Las estrellas más grandes que esto no reciben puntas.",
            "Les étoiles plus grandes que cela ne reçoivent pas d'aigrettes.",
            "Sterne, die größer sind, bekommen keine Spikes.",
        ],
    ), // tip889
    (
        "astrospike",
        "quantity",
        [
            "How many spikes each star has (4 like most telescopes, 6 or 8 for other shapes).",
            "Quante punte ha ogni stella (4 come la maggior parte dei telescopi, 6 o 8 per altre forme).",
            "Cuántas puntas tiene cada estrella (4 como la mayoría de telescopios, 6 u 8 para otras formas).",
            "Combien d'aigrettes a chaque étoile (4 comme la plupart des télescopes, 6 ou 8 pour d'autres formes).",
            "Wie viele Spikes jeder Stern hat (4 wie bei den meisten Teleskopen, 6 oder 8 für andere Formen).",
        ],
    ), // tip890
    (
        "astrospike",
        "length",
        [
            "How long the spikes are. Larger and brighter stars get longer spikes.",
            "Quanto sono lunghe le punte. Le stelle più grandi e luminose hanno punte più lunghe.",
            "Qué tan largas son las puntas. Las estrellas más grandes y brillantes tienen puntas más largas.",
            "Longueur des aigrettes. Les étoiles plus grandes et plus brillantes ont des aigrettes plus longues.",
            "Wie lang die Spikes sind. Größere und hellere Sterne bekommen längere Spikes.",
        ],
    ), // tip891
    (
        "astrospike",
        "global_scale",
        [
            "Makes everything bigger or smaller at once: spikes, glow and halo.",
            "Ingrandisce o rimpicciolisce tutto insieme: punte, bagliore e alone.",
            "Agranda o reduce todo a la vez: puntas, resplandor y halo.",
            "Agrandit ou réduit tout à la fois : aigrettes, lueur et halo.",
            "Macht alles auf einmal größer oder kleiner: Spikes, Leuchten und Halo.",
        ],
    ), // tip892
    (
        "astrospike",
        "angle",
        [
            "Turns the spikes around the star.",
            "Ruota le punte attorno alla stella.",
            "Gira las puntas alrededor de la estrella.",
            "Fait tourner les aigrettes autour de l'étoile.",
            "Dreht die Spikes um den Stern.",
        ],
    ), // tip893
    (
        "astrospike",
        "intensity",
        [
            "How bright the spikes and the star centre are.",
            "Quanto sono luminose le punte e il centro della stella.",
            "Qué tan brillantes son las puntas y el centro de la estrella.",
            "Luminosité des aigrettes et du centre de l'étoile.",
            "Wie hell die Spikes und die Sternmitte sind.",
        ],
    ), // tip894
    (
        "astrospike",
        "spike_width",
        [
            "How thick the spikes are. Larger stars already get thicker spikes.",
            "Quanto sono spesse le punte. Le stelle più grandi hanno già punte più spesse.",
            "Qué tan gruesas son las puntas. Las estrellas más grandes ya tienen puntas más gruesas.",
            "Épaisseur des aigrettes. Les étoiles plus grandes ont déjà des aigrettes plus épaisses.",
            "Wie dick die Spikes sind. Größere Sterne bekommen schon dickere Spikes.",
        ],
    ), // tip895
    (
        "astrospike",
        "color_saturation",
        [
            "How strong the colour of each star is in its spikes: 0 makes them white.",
            "Quanto è forte il colore di ogni stella nelle sue punte: 0 le rende bianche.",
            "Qué tan fuerte es el color de cada estrella en sus puntas: 0 las vuelve blancas.",
            "Force de la couleur de chaque étoile dans ses aigrettes : 0 les rend blanches.",
            "Wie kräftig die Farbe jedes Sterns in seinen Spikes ist: 0 macht sie weiß.",
        ],
    ), // tip896
    (
        "astrospike",
        "hue_shift",
        [
            "Changes the colour of all spikes by turning it around the colour wheel.",
            "Cambia il colore di tutte le punte facendolo girare sulla ruota dei colori.",
            "Cambia el color de todas las puntas girándolo en la rueda de colores.",
            "Change la couleur de toutes les aigrettes en la faisant tourner sur la roue des couleurs.",
            "Ändert die Farbe aller Spikes, indem sie auf dem Farbkreis gedreht wird.",
        ],
    ), // tip897
    (
        "astrospike",
        "secondary_intensity",
        [
            "How bright the thinner spikes between the main ones are: 0 hides them.",
            "Quanto sono luminose le punte più sottili tra quelle principali: 0 le nasconde.",
            "Qué tan brillantes son las puntas finas entre las principales: 0 las oculta.",
            "Luminosité des aigrettes fines entre les principales : 0 les cache.",
            "Wie hell die dünneren Spikes zwischen den Hauptspikes sind: 0 blendet sie aus.",
        ],
    ), // tip898
    (
        "astrospike",
        "secondary_length",
        [
            "How long the thinner spikes are, compared with the main ones.",
            "Quanto sono lunghe le punte sottili rispetto a quelle principali.",
            "Qué tan largas son las puntas finas respecto a las principales.",
            "Longueur des aigrettes fines par rapport aux principales.",
            "Wie lang die dünneren Spikes im Vergleich zu den Hauptspikes sind.",
        ],
    ), // tip899
    (
        "astrospike",
        "secondary_offset",
        [
            "How far the thinner spikes are turned from the main ones.",
            "Di quanto le punte sottili sono ruotate rispetto a quelle principali.",
            "Cuánto están giradas las puntas finas respecto a las principales.",
            "De combien les aigrettes fines sont tournées par rapport aux principales.",
            "Wie weit die dünneren Spikes gegenüber den Hauptspikes gedreht sind.",
        ],
    ), // tip900
    (
        "astrospike",
        "soft_flare_intensity",
        [
            "A soft white glow around each star: 0 turns it off.",
            "Un bagliore bianco morbido attorno a ogni stella: 0 lo spegne.",
            "Un resplandor blanco suave alrededor de cada estrella: 0 lo apaga.",
            "Une douce lueur blanche autour de chaque étoile : 0 l'éteint.",
            "Ein weiches weißes Leuchten um jeden Stern: 0 schaltet es aus.",
        ],
    ), // tip901
    (
        "astrospike",
        "soft_flare_size",
        [
            "How far the glow spreads around the star.",
            "Quanto si allarga il bagliore attorno alla stella.",
            "Cuánto se extiende el resplandor alrededor de la estrella.",
            "Jusqu'où la lueur s'étend autour de l'étoile.",
            "Wie weit sich das Leuchten um den Stern ausbreitet.",
        ],
    ), // tip902
    (
        "astrospike",
        "enable_halo",
        [
            "Adds a coloured ring around the largest and brightest stars.",
            "Aggiunge un anello colorato attorno alle stelle più grandi e luminose.",
            "Añade un anillo de color alrededor de las estrellas más grandes y brillantes.",
            "Ajoute un anneau coloré autour des étoiles les plus grandes et les plus brillantes.",
            "Fügt einen farbigen Ring um die größten und hellsten Sterne hinzu.",
        ],
    ), // tip903
    (
        "astrospike",
        "halo_intensity",
        [
            "How visible the ring is.",
            "Quanto è visibile l'anello.",
            "Qué tan visible es el anillo.",
            "Visibilité de l'anneau.",
            "Wie sichtbar der Ring ist.",
        ],
    ), // tip904
    (
        "astrospike",
        "halo_scale",
        [
            "How far from the star the ring sits, compared with the star size.",
            "A che distanza dalla stella si trova l'anello, rispetto alla sua grandezza.",
            "A qué distancia de la estrella está el anillo, respecto a su tamaño.",
            "À quelle distance de l'étoile se trouve l'anneau, par rapport à sa taille.",
            "Wie weit der Ring vom Stern entfernt ist, im Verhältnis zur Sterngröße.",
        ],
    ), // tip905
    (
        "astrospike",
        "halo_width",
        [
            "How wide the ring is.",
            "Quanto è largo l'anello.",
            "Qué tan ancho es el anillo.",
            "Largeur de l'anneau.",
            "Wie breit der Ring ist.",
        ],
    ), // tip906
    (
        "astrospike",
        "halo_blur",
        [
            "How soft the edges of the ring are.",
            "Quanto sono morbidi i bordi dell'anello.",
            "Qué tan suaves son los bordes del anillo.",
            "Douceur des bords de l'anneau.",
            "Wie weich die Ränder des Rings sind.",
        ],
    ), // tip907
    (
        "astrospike",
        "halo_saturation",
        [
            "How strong the colour of the ring is.",
            "Quanto è forte il colore dell'anello.",
            "Qué tan fuerte es el color del anillo.",
            "Force de la couleur de l'anneau.",
            "Wie kräftig die Farbe des Rings ist.",
        ],
    ), // tip908
    (
        "astrospike",
        "enable_rainbow",
        [
            "Adds rainbow colours along the spikes.",
            "Aggiunge i colori dell'arcobaleno lungo le punte.",
            "Añade los colores del arcoíris a lo largo de las puntas.",
            "Ajoute les couleurs de l'arc-en-ciel le long des aigrettes.",
            "Fügt Regenbogenfarben entlang der Spikes hinzu.",
        ],
    ), // tip909
    (
        "astrospike",
        "rainbow_spikes",
        [
            "Puts the rainbow on the main spikes.",
            "Mette l'arcobaleno sulle punte principali.",
            "Pone el arcoíris en las puntas principales.",
            "Met l'arc-en-ciel sur les aigrettes principales.",
            "Legt den Regenbogen auf die Hauptspikes.",
        ],
    ), // tip910
    (
        "astrospike",
        "rainbow_intensity",
        [
            "How strong the rainbow colours are.",
            "Quanto sono forti i colori dell'arcobaleno.",
            "Qué tan fuertes son los colores del arcoíris.",
            "Force des couleurs de l'arc-en-ciel.",
            "Wie kräftig die Regenbogenfarben sind.",
        ],
    ), // tip911
    (
        "astrospike",
        "rainbow_frequency",
        [
            "How many times the colours repeat along the spike.",
            "Quante volte i colori si ripetono lungo la punta.",
            "Cuántas veces se repiten los colores a lo largo de la punta.",
            "Combien de fois les couleurs se répètent le long de l'aigrette.",
            "Wie oft sich die Farben entlang des Spikes wiederholen.",
        ],
    ), // tip912
    (
        "astrospike",
        "rainbow_length",
        [
            "How much of the spike, from the star outwards, shows the rainbow.",
            "Quanta parte della punta, dalla stella verso l'esterno, mostra l'arcobaleno.",
            "Qué parte de la punta, desde la estrella hacia fuera, muestra el arcoíris.",
            "Quelle part de l'aigrette, de l'étoile vers l'extérieur, montre l'arc-en-ciel.",
            "Wie viel des Spikes, vom Stern nach außen, den Regenbogen zeigt.",
        ],
    ), // tip913
];

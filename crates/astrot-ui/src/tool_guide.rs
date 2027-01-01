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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! What each tool does and when to use it, in the five languages of the interface. The guide
//! (`help_manual`, its `@tool` lines) and the help of each window (the `?` of its title bar)
//! show the same text.

/// The command of the tool, then English, Italian, Spanish, French and German.
pub const TOOL_GUIDE: &[(&str, [&str; 5])] = &[
    (
        "checkpoint_save",
        [
            "Keeps a named copy of the active image inside the open workspace project. Save one before a step you are not sure about: the copy stays in the project after AstroT is closed.",
            "Conserva una copia con nome dell'immagine attiva dentro il progetto di lavoro aperto. Salvane una prima di un passaggio incerto: la copia resta nel progetto anche dopo la chiusura di AstroT.",
            "Guarda una copia con nombre de la imagen activa dentro del proyecto de trabajo abierto. Guarda una antes de un paso dudoso: la copia permanece en el proyecto al cerrar AstroT.",
            "Conserve une copie nommée de l'image active dans le projet de travail ouvert. Enregistrez-en une avant une étape incertaine : la copie reste dans le projet après la fermeture d'AstroT.",
            "Bewahrt eine benannte Kopie des aktiven Bildes im geöffneten Arbeitsprojekt auf. Speichern Sie eine vor einem unsicheren Schritt: Die Kopie bleibt im Projekt, auch wenn AstroT geschlossen wird.",
        ],
    ),
    (
        "jsonmetadata",
        [
            "Writes the header of an image, and if you want the statistics of its channels, to a JSON text file that other programs and scripts can read. The image itself does not change.",
            "Scrive l'header di un'immagine e, se vuoi, le statistiche dei suoi canali in un file di testo JSON che altri programmi e script possono leggere. L'immagine non cambia.",
            "Escribe la cabecera de una imagen y, si quieres, las estadísticas de sus canales en un archivo de texto JSON que otros programas y scripts pueden leer. La imagen no cambia.",
            "Écrit l'en-tête d'une image et, si vous le souhaitez, les statistiques de ses canaux dans un fichier texte JSON lisible par d'autres programmes et scripts. L'image ne change pas.",
            "Schreibt den Header eines Bildes und auf Wunsch die Statistik seiner Kanäle in eine JSON-Textdatei, die andere Programme und Skripte lesen können. Das Bild selbst ändert sich nicht.",
        ],
    ),
    (
        "thresh",
        [
            "Changes only the pixels darker than a low level or brighter than a high level: they can be held at the level, set to zero, or the image can be reduced to pure black and white. Useful to cut a range of brightness or to prepare a mask.",
            "Modifica solo i pixel più scuri di un livello basso o più luminosi di un livello alto: possono essere fermati al livello, azzerati, oppure l'immagine può essere ridotta a bianco e nero puro. Utile per tagliare un intervallo di luminosità o preparare una maschera.",
            "Modifica solo los píxeles más oscuros que un nivel bajo o más brillantes que un nivel alto: pueden limitarse al nivel, ponerse a cero, o la imagen puede reducirse a blanco y negro puro. Útil para recortar un intervalo de brillo o preparar una máscara.",
            "Ne modifie que les pixels plus sombres qu'un niveau bas ou plus lumineux qu'un niveau haut : ils peuvent être limités au niveau, mis à zéro, ou l'image peut être réduite au noir et blanc pur. Utile pour couper une plage de luminosité ou préparer un masque.",
            "Ändert nur die Pixel, die dunkler als ein unterer oder heller als ein oberer Pegel sind: Sie werden auf den Pegel begrenzt oder auf null gesetzt, oder das Bild wird auf reines Schwarz-Weiß reduziert. Nützlich, um einen Helligkeitsbereich abzuschneiden oder eine Maske vorzubereiten.",
        ],
    ),
    (
        "selective_lum",
        [
            "Changes color, brightness and contrast only in the pixels of a chosen brightness range, for example the faint outskirts of a nebula or the core of a galaxy. Set the two limits first, soften them with the feather, then move the color controls.",
            "Modifica colore, luminosità e contrasto solo nei pixel di un intervallo di luminosità scelto, per esempio le zone deboli di una nebulosa o il nucleo di una galassia. Imposta prima i due limiti, ammorbidiscili con la sfumatura, poi muovi i controlli del colore.",
            "Cambia el color, el brillo y el contraste solo en los píxeles de un intervalo de brillo elegido, por ejemplo las zonas débiles de una nebulosa o el núcleo de una galaxia. Fija primero los dos límites, suavízalos con el difuminado y luego mueve los controles de color.",
            "Modifie la couleur, la luminosité et le contraste uniquement dans une plage de luminosité choisie, par exemple les zones faibles d'une nébuleuse ou le noyau d'une galaxie. Réglez d'abord les deux limites, adoucissez-les, puis agissez sur les couleurs.",
            "Ändert Farbe, Helligkeit und Kontrast nur in einem gewählten Helligkeitsbereich, zum Beispiel in den schwachen Ausläufern eines Nebels oder im Kern einer Galaxie. Legen Sie zuerst die beiden Grenzen fest, weichen Sie sie auf und bewegen Sie dann die Farbregler.",
        ],
    ),
    (
        "whitebalance",
        [
            "Balances the three channels so that white looks white. Star-Based uses the stars of the image and suits most astrophotos, Manual takes the gains you choose, Auto assumes that the image is grey on average. It needs no plate solving: for a calibration on the real colors of the stars use SPCC or PCC.",
            "Bilancia i tre canali in modo che il bianco appaia bianco. Il metodo basato sulle stelle usa quelle dell'immagine e va bene per quasi tutte le astrofoto, quello manuale applica i guadagni scelti da te, quello automatico suppone che l'immagine sia in media grigia. Non richiede la risoluzione astrometrica: per una calibrazione sui colori reali delle stelle usa SPCC o PCC.",
            "Equilibra los tres canales para que el blanco se vea blanco. El método basado en estrellas usa las de la imagen y sirve para casi todas las astrofotos, el manual aplica las ganancias que elijas y el automático supone que la imagen es gris en promedio. No necesita resolución astrométrica: para calibrar con los colores reales de las estrellas usa SPCC o PCC.",
            "Équilibre les trois canaux pour que le blanc paraisse blanc. La méthode basée sur les étoiles utilise celles de l'image et convient à la plupart des astrophotos, la méthode manuelle applique les gains choisis, l'automatique suppose une image grise en moyenne. Aucune résolution astrométrique n'est nécessaire : pour un étalonnage sur les couleurs réelles des étoiles, utilisez SPCC ou PCC.",
            "Gleicht die drei Kanäle so ab, dass Weiß weiß aussieht. Das sternbasierte Verfahren nutzt die Sterne des Bildes und passt für die meisten Astrofotos, das manuelle verwendet Ihre Verstärkungen, das automatische nimmt an, dass das Bild im Mittel grau ist. Plate Solving ist nicht nötig: Für eine Kalibrierung mit den echten Sternfarben nutzen Sie SPCC oder PCC.",
        ],
    ),
    (
        "ddp",
        [
            "A stretch that divides the image by a blurred copy of itself: the faint parts are brightened, the bright cores keep their detail. Use it on linear data as an alternative to the other stretch tools.",
            "Uno stretch che divide l'immagine per una sua copia sfocata: le parti deboli si schiariscono e i nuclei luminosi mantengono il dettaglio. Usalo su dati lineari come alternativa agli altri strumenti di stretch.",
            "Un stretch que divide la imagen por una copia desenfocada de sí misma: las partes débiles se aclaran y los núcleos brillantes conservan el detalle. Úsalo con datos lineales como alternativa a las demás herramientas de estirado.",
            "Un stretch qui divise l'image par une copie floue d'elle-même : les parties faibles s'éclaircissent et les noyaux brillants gardent leurs détails. À utiliser sur des données linéaires, comme alternative aux autres outils de stretch.",
            "Ein Stretch, der das Bild durch eine weichgezeichnete Kopie seiner selbst teilt: Schwache Bereiche werden heller, helle Kerne behalten ihre Details. Verwenden Sie ihn auf linearen Daten als Alternative zu den anderen Stretch-Werkzeugen.",
        ],
    ),
    (
        "hips_fetch",
        [
            "Downloads the picture of your field from a sky survey, aligned to the active image, and saves it to a file. Useful to see what is really in the sky, for example to tell a faint nebula from a gradient. The image must be plate-solved and an Internet connection is needed.",
            "Scarica l'immagine del tuo campo da una survey del cielo, allineata a quella attiva, e la salva in un file. Utile per vedere cosa c'è davvero nel cielo, per esempio per distinguere una nebulosa debole da un gradiente. L'immagine deve essere risolta astrometricamente e serve Internet.",
            "Descarga la imagen de tu campo de un sondeo del cielo, alineada con la activa, y la guarda en un archivo. Útil para ver lo que hay realmente en el cielo, por ejemplo para distinguir una nebulosa débil de un gradiente. La imagen debe estar resuelta astrométricamente y se necesita Internet.",
            "Télécharge l'image de votre champ depuis un relevé du ciel, alignée sur l'image active, et l'enregistre dans un fichier. Utile pour voir ce qui se trouve réellement dans le ciel, par exemple pour distinguer une nébuleuse faible d'un gradient. L'image doit être résolue astrométriquement et une connexion Internet est nécessaire.",
            "Lädt das Bild Ihres Feldes aus einer Himmelsdurchmusterung, ausgerichtet auf das aktive Bild, und speichert es in einer Datei. Nützlich, um zu sehen, was wirklich am Himmel steht, zum Beispiel um einen schwachen Nebel von einem Gradienten zu unterscheiden. Das Bild muss astrometrisch gelöst sein, und eine Internetverbindung ist nötig.",
        ],
    ),
    (
        "icctool",
        [
            "Gives the image a color profile, the label that tells other programs how to show its colors. Assign only adds the label and leaves the pixels as they are; Convert also changes the values so that the picture looks the same in the new profile. For the web use sRGB.",
            "Assegna all'immagine un profilo colore, l'etichetta che dice agli altri programmi come mostrarne i colori. L'assegnazione aggiunge solo l'etichetta e lascia i pixel come sono; la conversione cambia anche i valori, così la foto appare uguale nel nuovo profilo. Per il web usa sRGB.",
            "Da a la imagen un perfil de color, la etiqueta que indica a otros programas cómo mostrar sus colores. Asignar solo añade la etiqueta y deja los píxeles como están; convertir cambia también los valores para que la foto se vea igual en el nuevo perfil. Para la web usa sRGB.",
            "Donne à l'image un profil de couleur, l'étiquette qui indique aux autres programmes comment afficher ses couleurs. L'attribution ajoute seulement l'étiquette et laisse les pixels intacts ; la conversion change aussi les valeurs pour que la photo garde le même aspect dans le nouveau profil. Pour le web, utilisez sRGB.",
            "Gibt dem Bild ein Farbprofil, das anderen Programmen sagt, wie seine Farben darzustellen sind. Zuweisen fügt nur das Profil hinzu und lässt die Pixel unverändert; Konvertieren ändert auch die Werte, damit das Foto im neuen Profil gleich aussieht. Für das Web verwenden Sie sRGB.",
        ],
    ),
    (
        "soft_proof",
        [
            "Shows on screen how the image will look on a printer, a paper or another display, before you send it there. It can also mark the colors that the monitor or the chosen device cannot reproduce.",
            "Mostra sullo schermo come apparirà l'immagine su una stampante, una carta o un altro display, prima di inviarla. Può anche evidenziare i colori che il monitor o il dispositivo scelto non riescono a riprodurre.",
            "Muestra en pantalla cómo se verá la imagen en una impresora, un papel u otra pantalla antes de enviarla. También puede marcar los colores que el monitor o el dispositivo elegido no pueden reproducir.",
            "Montre à l'écran l'aspect qu'aura l'image sur une imprimante, un papier ou un autre écran avant de l'y envoyer. L'outil peut aussi signaler les couleurs que le moniteur ou l'appareil choisi ne peut pas reproduire.",
            "Zeigt auf dem Bildschirm, wie das Bild auf einem Drucker, einem Papier oder einem anderen Display aussehen wird, bevor Sie es dorthin senden. Farben, die der Monitor oder das gewählte Gerät nicht darstellen kann, lassen sich markieren.",
        ],
    ),
    (
        "cosmic_clarity",
        [
            "AI tools for sharpening, denoising, enlarging, and removing satellite trails or stars. Sharpening works best on linear data, before the stretch: leave the automatic PSF on and start with low amounts. The result opens as a new image; the models are installed the first time.",
            "Strumenti IA per aumentare la nitidezza, ridurre il rumore, ingrandire e togliere tracce di satelliti o stelle. La nitidezza rende meglio su dati lineari, prima dello stretch: lascia attiva la PSF automatica e parti da valori bassi. Il risultato si apre come nuova immagine; i modelli si installano la prima volta.",
            "Herramientas de IA para dar nitidez, reducir el ruido, ampliar y quitar trazas de satélites o estrellas. La nitidez funciona mejor con datos lineales, antes del stretch: deja activa la PSF automática y empieza con valores bajos. El resultado se abre como imagen nueva; los modelos se instalan la primera vez.",
            "Outils d'IA pour accentuer la netteté, réduire le bruit, agrandir et retirer les traînées de satellites ou les étoiles. La netteté fonctionne mieux sur des données linéaires, avant le stretch : laissez la PSF automatique active et commencez par de faibles valeurs. Le résultat s'ouvre dans une nouvelle image ; les modèles s'installent la première fois.",
            "KI-Werkzeuge zum Schärfen, Entrauschen, Vergrößern und zum Entfernen von Satellitenspuren oder Sternen. Schärfen wirkt am besten auf linearen Daten, vor dem Stretch: Lassen Sie die automatische PSF an und beginnen Sie mit kleinen Werten. Das Ergebnis öffnet sich als neues Bild; die Modelle werden beim ersten Mal installiert.",
        ],
    ),
    (
        "graxpert",
        [
            "Removes the sky gradient with an AI model, or reduces the noise, without any sample to place by hand. Remove the gradient on linear data, after cropping the edges and before the color calibration. The result opens as a new image.",
            "Toglie il gradiente del cielo con un modello IA, oppure riduce il rumore, senza campioni da mettere a mano. Togli il gradiente su dati lineari, dopo aver ritagliato i bordi e prima della calibrazione del colore. Il risultato si apre come nuova immagine.",
            "Quita el gradiente del cielo con un modelo de IA, o reduce el ruido, sin colocar muestras a mano. Quita el gradiente con datos lineales, después de recortar los bordes y antes de la calibración del color. El resultado se abre como imagen nueva.",
            "Retire le gradient du ciel avec un modèle d'IA, ou réduit le bruit, sans échantillons à placer à la main. Retirez le gradient sur des données linéaires, après avoir rogné les bords et avant l'étalonnage des couleurs. Le résultat s'ouvre dans une nouvelle image.",
            "Entfernt den Himmelsgradienten mit einem KI-Modell oder reduziert das Rauschen, ganz ohne von Hand gesetzte Messpunkte. Entfernen Sie den Gradienten auf linearen Daten, nach dem Beschneiden der Ränder und vor der Farbkalibrierung. Das Ergebnis öffnet sich als neues Bild.",
        ],
    ),
    (
        "starnet",
        [
            "Removes the stars, so that nebulae and galaxies can be processed on their own. Tell it whether the image is still linear, and ask for the star mask if you want to put the stars back later with Star Recomposition. The program is installed separately and its path is set in Settings.",
            "Toglie le stelle, così nebulose e galassie si possono elaborare da sole. Indica se l'immagine è ancora lineare e chiedi la maschera stellare se vuoi rimettere le stelle più tardi con Ricombinazione Stelle. Il programma si installa a parte e il suo percorso si imposta nelle Impostazioni.",
            "Quita las estrellas para poder procesar nebulosas y galaxias por separado. Indica si la imagen todavía es lineal y pide la máscara de estrellas si quieres devolverlas después con Recomposición de Estrellas. El programa se instala aparte y su ruta se define en los Ajustes.",
            "Retire les étoiles afin de traiter séparément nébuleuses et galaxies. Indiquez si l'image est encore linéaire et demandez le masque d'étoiles si vous voulez les remettre plus tard avec Recomposition des Étoiles. Le programme s'installe à part et son chemin se règle dans les Paramètres.",
            "Entfernt die Sterne, damit Nebel und Galaxien für sich bearbeitet werden können. Geben Sie an, ob das Bild noch linear ist, und fordern Sie die Sternmaske an, wenn Sie die Sterne später mit Stern-Rekombination wieder einsetzen möchten. Das Programm wird separat installiert, sein Pfad steht in den Einstellungen.",
        ],
    ),
    (
        "nbextract",
        [
            "Separates the two lights that a dual-band filter mixes in a color camera, for example Ha and OIII, into two images. Choose your filter, or type the wavelength and the width of its bands; the separation is calibrated on the stars of the image, compared with their Gaia spectra. The buttons go in order: solve the image, with ASTAP or with Gaia, download the spectra of the field, calibrate and extract.",
            "Separa in due immagini le due luci che un filtro dual band mescola in una camera a colori, per esempio Ha e OIII. Scegli il tuo filtro o scrivi lunghezza d'onda e larghezza delle sue bande; la separazione si calibra sulle stelle dell'immagine, confrontate con i loro spettri Gaia. I pulsanti vanno in ordine: risolvi l'immagine, con ASTAP o con Gaia, scarica gli spettri del campo, calibra ed estrai.",
            "Separa en dos imágenes las dos luces que un filtro de doble banda mezcla en una cámara de color, por ejemplo Ha y OIII. Elige tu filtro o escribe la longitud de onda y el ancho de sus bandas; la separación se calibra con las estrellas de la imagen, comparadas con sus espectros Gaia. Los botones van en orden: resolver la imagen, con ASTAP o con Gaia, descargar los espectros del campo, calibrar y extraer.",
            "Sépare en deux images les deux lumières qu'un filtre double bande mélange dans une caméra couleur, par exemple Ha et OIII. Choisissez votre filtre ou saisissez la longueur d'onde et la largeur de ses bandes ; la séparation est étalonnée sur les étoiles de l'image, comparées à leurs spectres Gaia. Les boutons se suivent dans l'ordre : résoudre l'image, avec ASTAP ou avec Gaia, télécharger les spectres du champ, calibrer et extraire.",
            "Trennt die beiden Lichtanteile, die ein Dualbandfilter in einer Farbkamera mischt, zum Beispiel Ha und OIII, in zwei Bilder. Wählen Sie Ihren Filter oder geben Sie Wellenlänge und Breite seiner Bänder ein; die Trennung wird an den Sternen des Bildes kalibriert, verglichen mit ihren Gaia-Spektren. Die Schaltflächen folgen der Reihe nach: Bild mit ASTAP oder Gaia lösen, Spektren des Feldes herunterladen, kalibrieren und extrahieren.",
        ],
    ),
    (
        "nb_integration",
        [
            "Adds narrowband images to a color image: Ha, SII and OIII are each tinted with a color of your choice and blended over it. Use it to strengthen the nebulae of an RGB picture without changing its stars and sky too much. The images must be aligned and of the same size.",
            "Aggiunge immagini a banda stretta a un'immagine a colori: Ha, SII e OIII vengono tinte ciascuna con un colore a scelta e fuse sopra di essa. Serve a rafforzare le nebulose di una foto RGB senza alterare troppo stelle e cielo. Le immagini devono essere allineate e della stessa dimensione.",
            "Añade imágenes de banda estrecha a una imagen en color: Ha, SII y OIII se tiñen cada una con un color a tu elección y se funden sobre ella. Sirve para reforzar las nebulosas de una foto RGB sin alterar demasiado las estrellas y el cielo. Las imágenes deben estar alineadas y tener el mismo tamaño.",
            "Ajoute des images à bande étroite à une image couleur : Ha, SII et OIII sont teintées chacune d'une couleur au choix puis fondues par-dessus. Utile pour renforcer les nébuleuses d'une photo RVB sans trop modifier les étoiles et le ciel. Les images doivent être alignées et de même taille.",
            "Fügt einem Farbbild Schmalbandbilder hinzu: Ha, SII und OIII werden jeweils in einer Farbe Ihrer Wahl getönt und darübergeblendet. So lassen sich die Nebel eines RGB-Bildes verstärken, ohne Sterne und Himmel stark zu verändern. Die Bilder müssen ausgerichtet und gleich groß sein.",
        ],
    ),
    (
        "swap_rb",
        [
            "Exchanges the red and the blue channel. Use it when an image opens with its colors reversed, as happens with some cameras and capture programs.",
            "Scambia il canale rosso con quello blu. Usalo quando un'immagine si apre con i colori invertiti, come capita con alcune camere e programmi di acquisizione.",
            "Intercambia el canal rojo con el azul. Úsalo cuando una imagen se abre con los colores invertidos, como ocurre con algunas cámaras y programas de captura.",
            "Échange le canal rouge et le canal bleu. À utiliser lorsqu'une image s'ouvre avec des couleurs inversées, comme cela arrive avec certaines caméras et certains logiciels de capture.",
            "Vertauscht den roten und den blauen Kanal. Verwenden Sie es, wenn sich ein Bild mit vertauschten Farben öffnet, wie es bei manchen Kameras und Aufnahmeprogrammen vorkommt.",
        ],
    ),
    (
        "mono_to_rgb",
        [
            "Turns a black and white image into an RGB image with three equal channels. It looks the same, but the tools that need a color image can work on it.",
            "Trasforma un'immagine in bianco e nero in una RGB con tre canali uguali. L'aspetto non cambia, ma ci possono lavorare gli strumenti che richiedono un'immagine a colori.",
            "Convierte una imagen en blanco y negro en una RGB con tres canales iguales. Su aspecto no cambia, pero pueden trabajar en ella las herramientas que necesitan una imagen en color.",
            "Transforme une image en noir et blanc en image RVB à trois canaux identiques. Son aspect ne change pas, mais les outils qui exigent une image couleur peuvent la traiter.",
            "Wandelt ein Schwarz-Weiß-Bild in ein RGB-Bild mit drei gleichen Kanälen um. Es sieht gleich aus, kann aber von Werkzeugen bearbeitet werden, die ein Farbbild brauchen.",
        ],
    ),
    (
        "deconv",
        [
            "Recovers detail lost to seeing and optics by undoing the blur of the stars. Work on linear data with little noise: choose the size of the blur, or a kernel saved from Star Analysis, and use few iterations. Dark rings around the stars mean that the blur is set too large or the iterations are too many.",
            "Recupera il dettaglio perso per colpa del seeing e dell'ottica annullando la sfocatura delle stelle. Lavora su dati lineari con poco rumore: scegli la dimensione della sfocatura, o un kernel salvato da Analisi Stelle, e usa poche iterazioni. Anelli scuri attorno alle stelle indicano una sfocatura impostata troppo grande o troppe iterazioni.",
            "Recupera el detalle perdido por el seeing y la óptica deshaciendo el desenfoque de las estrellas. Trabaja con datos lineales y poco ruido: elige el tamaño del desenfoque, o un kernel guardado desde Análisis de Estrellas, y usa pocas iteraciones. Los anillos oscuros alrededor de las estrellas indican un desenfoque demasiado grande o demasiadas iteraciones.",
            "Récupère les détails perdus à cause du seeing et de l'optique en annulant le flou des étoiles. Travaillez sur des données linéaires peu bruitées : choisissez la taille du flou, ou un noyau enregistré depuis Analyse des Étoiles, et peu d'itérations. Des anneaux sombres autour des étoiles indiquent un flou réglé trop grand ou trop d'itérations.",
            "Holt Details zurück, die durch Seeing und Optik verloren gingen, indem die Unschärfe der Sterne rückgängig gemacht wird. Arbeiten Sie auf linearen, rauscharmen Daten: Wählen Sie die Größe der Unschärfe oder einen in der Stern-Analyse gespeicherten Kernel und wenige Iterationen. Dunkle Ringe um Sterne bedeuten eine zu große Unschärfe oder zu viele Iterationen.",
        ],
    ),
    (
        "denoise",
        [
            "Reduces the noise without AI, by comparing small patches of the image that look alike. Lower the modulation to keep some grain and a more natural look. On very dark images, made of few photons, try the Anscombe transform. The Classical Filters tab holds the simpler methods: total variation, non-local means, bilateral, Gaussian, median and wavelets.",
            "Riduce il rumore senza IA, confrontando piccole porzioni dell'immagine che si somigliano. Abbassa la modulazione per conservare un po' di grana e un aspetto più naturale. Su immagini molto scure, fatte di pochi fotoni, prova la trasformata di Anscombe. La scheda Filtri classici contiene i metodi più semplici: variazione totale, medie non locali, bilaterale, gaussiano, mediana e wavelet.",
            "Reduce el ruido sin IA, comparando pequeñas partes de la imagen que se parecen. Baja la modulación para conservar algo de grano y un aspecto más natural. En imágenes muy oscuras, con pocos fotones, prueba la transformada de Anscombe. La pestaña Filtros clásicos reúne los métodos más sencillos: variación total, medias no locales, bilateral, gaussiano, mediana y wavelets.",
            "Réduit le bruit sans IA, en comparant de petites portions de l'image qui se ressemblent. Baissez la modulation pour garder un peu de grain et un aspect plus naturel. Sur des images très sombres, faites de peu de photons, essayez la transformée d'Anscombe. L'onglet Filtres classiques réunit les méthodes plus simples : variation totale, moyennes non locales, bilatéral, gaussien, médian et ondelettes.",
            "Reduziert das Rauschen ohne KI, indem kleine, einander ähnliche Bildausschnitte verglichen werden. Senken Sie die Modulation, um etwas Korn und ein natürlicheres Aussehen zu behalten. Bei sehr dunklen Bildern mit wenigen Photonen probieren Sie die Anscombe-Transformation. Der Reiter Klassische Filter enthält die einfacheren Verfahren: totale Variation, Non-Local Means, bilateral, Gauß, Median und Wavelets.",
        ],
    ),
    (
        "unsharp",
        [
            "The classic sharpening: it strengthens the details of the size you choose. Use small amounts on a stretched image and stop before the noise or the halos around the stars show. With an amount of 0 it blurs the image instead.",
            "La nitidezza classica: rafforza i dettagli della dimensione scelta. Usa valori piccoli su un'immagine già stirata e fermati prima che compaiano rumore o aloni attorno alle stelle. Con quantità 0 sfoca l'immagine.",
            "La nitidez clásica: refuerza los detalles del tamaño elegido. Usa valores pequeños en una imagen ya estirada y detente antes de que aparezcan ruido o halos alrededor de las estrellas. Con cantidad 0 desenfoca la imagen.",
            "L'accentuation classique : elle renforce les détails de la taille choisie. Utilisez de petites valeurs sur une image étirée et arrêtez-vous avant l'apparition du bruit ou de halos autour des étoiles. Avec une quantité de 0, elle floute l'image.",
            "Das klassische Schärfen: Es verstärkt Details der gewählten Größe. Verwenden Sie kleine Werte auf einem gestreckten Bild und hören Sie auf, bevor Rauschen oder Höfe um die Sterne sichtbar werden. Mit der Stärke 0 wird das Bild stattdessen weichgezeichnet.",
        ],
    ),
    (
        "wavelets",
        [
            "Splits the image into layers by size of detail, from the finest to the largest, and gives each one its own strength. Above 1 a layer is sharpened, below 1 it is softened, at 0 it is removed. It is most effective on the Moon, the Sun and the planets.",
            "Divide l'immagine in strati per dimensione dei dettagli, dal più fine al più grande, e dà a ciascuno la sua forza. Sopra 1 uno strato diventa più nitido, sotto 1 più morbido, a 0 sparisce. Rende al meglio su Luna, Sole e pianeti.",
            "Divide la imagen en capas según el tamaño del detalle, del más fino al más grande, y da a cada una su fuerza. Por encima de 1 una capa gana nitidez, por debajo se suaviza y con 0 desaparece. Rinde mejor en la Luna, el Sol y los planetas.",
            "Divise l'image en couches selon la taille des détails, des plus fins aux plus grands, et donne à chacune sa force. Au-dessus de 1 une couche est accentuée, en dessous elle est adoucie, à 0 elle disparaît. Particulièrement efficace sur la Lune, le Soleil et les planètes.",
            "Zerlegt das Bild nach Detailgröße in Ebenen, von den feinsten bis zu den größten, und gibt jeder ihre eigene Stärke. Über 1 wird eine Ebene geschärft, unter 1 weicher, bei 0 entfernt. Besonders wirksam bei Mond, Sonne und Planeten.",
        ],
    ),
    (
        "freqsep",
        [
            "Splits the image into a soft base layer and a layer of fine details, so that the details can be sharpened or cleaned without touching the large shapes and the colors. The radius decides which details go to the fine layer.",
            "Divide l'immagine in uno strato base morbido e uno di dettagli fini, così i dettagli si possono rafforzare o ripulire senza toccare le grandi forme e i colori. Il raggio decide quali dettagli finiscono nello strato fine.",
            "Divide la imagen en una capa base suave y otra de detalles finos, para reforzar o limpiar los detalles sin tocar las formas grandes ni los colores. El radio decide qué detalles van a la capa fina.",
            "Sépare l'image en une couche de base douce et une couche de détails fins, afin d'accentuer ou de nettoyer les détails sans toucher aux grandes formes ni aux couleurs. Le rayon décide quels détails vont dans la couche fine.",
            "Trennt das Bild in eine weiche Grundebene und eine Ebene mit feinen Details, damit sich Details schärfen oder säubern lassen, ohne große Formen und Farben zu verändern. Der Radius bestimmt, welche Details in die feine Ebene kommen.",
        ],
    ),
    (
        "epf",
        [
            "Smooths the even areas, such as the sky background, and leaves the edges sharp. Useful to clean a light noise without blurring stars and structures; lower the modulation for a softer effect.",
            "Ammorbidisce le zone uniformi, come il fondo cielo, e lascia nitidi i bordi. Utile per pulire un rumore leggero senza sfocare stelle e strutture; abbassa la modulazione per un effetto più delicato.",
            "Suaviza las zonas uniformes, como el fondo del cielo, y deja nítidos los bordes. Útil para limpiar un ruido ligero sin desenfocar estrellas ni estructuras; baja la modulación para un efecto más suave.",
            "Lisse les zones uniformes, comme le fond de ciel, et garde les bords nets. Utile pour nettoyer un bruit léger sans flouter étoiles et structures ; baissez la modulation pour un effet plus doux.",
            "Glättet gleichmäßige Bereiche wie den Himmelshintergrund und lässt Kanten scharf. Nützlich, um leichtes Rauschen zu entfernen, ohne Sterne und Strukturen unscharf zu machen; für einen sanfteren Effekt senken Sie die Modulation.",
        ],
    ),
    (
        "banding_reduction",
        [
            "Removes the horizontal or vertical stripes that some cameras leave in the background. Choose the direction of the stripes and keep the protection of the highlights on, so that stars and bright objects do not disturb the measure.",
            "Toglie le strisce orizzontali o verticali che alcune camere lasciano nel fondo. Scegli la direzione delle strisce e tieni attiva la protezione delle alte luci, così stelle e oggetti luminosi non disturbano la misura.",
            "Quita las bandas horizontales o verticales que algunas cámaras dejan en el fondo. Elige la dirección de las bandas y mantén activa la protección de las altas luces, para que estrellas y objetos brillantes no alteren la medida.",
            "Retire les bandes horizontales ou verticales que certaines caméras laissent dans le fond. Choisissez la direction des bandes et gardez la protection des hautes lumières, pour que les étoiles et les objets brillants ne faussent pas la mesure.",
            "Entfernt waagerechte oder senkrechte Streifen, die manche Kameras im Hintergrund hinterlassen. Wählen Sie die Richtung der Streifen und lassen Sie den Schutz der Lichter an, damit Sterne und helle Objekte die Messung nicht stören.",
        ],
    ),
    (
        "linear_defect",
        [
            "Repairs a single line, such as a satellite trail, a scratch or a bad column. Click its two ends on the image, add the middle point if the line is curved, then set how wide the repaired strip is: it is filled from the pixels beside it.",
            "Ripara una singola linea, come la traccia di un satellite, un graffio o una colonna difettosa. Fai clic sui due estremi nell'immagine, aggiungi il punto centrale se la linea è curva, poi imposta la larghezza della striscia da riparare: viene riempita con i pixel accanto.",
            "Repara una sola línea, como la traza de un satélite, un arañazo o una columna defectuosa. Haz clic en sus dos extremos en la imagen, añade el punto central si la línea es curva y ajusta el ancho de la franja: se rellena con los píxeles vecinos.",
            "Répare une seule ligne, comme la traînée d'un satellite, une rayure ou une colonne défectueuse. Cliquez sur ses deux extrémités dans l'image, ajoutez le point central si la ligne est courbe, puis réglez la largeur de la bande : elle est remplie avec les pixels voisins.",
            "Repariert eine einzelne Linie, etwa eine Satellitenspur, einen Kratzer oder eine defekte Spalte. Klicken Sie im Bild auf ihre beiden Enden, fügen Sie bei gebogener Linie den Mittelpunkt hinzu und stellen Sie die Breite des Streifens ein: Er wird aus den Pixeln daneben gefüllt.",
        ],
    ),
    (
        "cosme",
        [
            "Corrects the isolated pixels that are always too bright or too dark. It finds them by itself, or follows a list of known defects. Tick the CFA option if the image comes from a color camera and is not debayered yet.",
            "Corregge i pixel isolati sempre troppo luminosi o troppo scuri. Li trova da solo, oppure segue un elenco di difetti noti. Spunta l'opzione CFA se l'immagine viene da una camera a colori e non è ancora stata debayerizzata.",
            "Corrige los píxeles aislados que siempre son demasiado brillantes u oscuros. Los encuentra por sí mismo o sigue una lista de defectos conocidos. Marca la opción CFA si la imagen viene de una cámara de color y aún no se ha hecho el debayer.",
            "Corrige les pixels isolés toujours trop brillants ou trop sombres. L'outil les trouve lui-même ou suit une liste de défauts connus. Cochez l'option CFA si l'image vient d'une caméra couleur et n'est pas encore dématricée.",
            "Korrigiert einzelne Pixel, die immer zu hell oder zu dunkel sind. Das Werkzeug findet sie selbst oder folgt einer Liste bekannter Defekte. Aktivieren Sie die CFA-Option, wenn das Bild von einer Farbkamera stammt und noch nicht debayert ist.",
        ],
    ),
    (
        "isophote",
        [
            "Fits ellipses of equal brightness to a galaxy and builds a smooth model of it. Subtracting the model shows what is hidden in the glow of the galaxy: arms, dust lanes, shells and companions. A window shows how brightness and shape change from the centre outwards.",
            "Adatta a una galassia ellissi di uguale luminosità e ne costruisce un modello liscio. Sottraendo il modello appare ciò che è nascosto nel chiarore della galassia: bracci, bande di polvere, gusci e compagne. Una finestra mostra come cambiano luminosità e forma dal centro verso l'esterno.",
            "Ajusta a una galaxia elipses de igual brillo y construye un modelo suave de ella. Al restar el modelo aparece lo que oculta el resplandor de la galaxia: brazos, bandas de polvo, capas y compañeras. Una ventana muestra cómo cambian el brillo y la forma desde el centro hacia fuera.",
            "Ajuste à une galaxie des ellipses d'égale luminosité et en construit un modèle lisse. En soustrayant le modèle, on voit ce que cache la lueur de la galaxie : bras, bandes de poussière, coquilles et compagnes. Une fenêtre montre l'évolution de la luminosité et de la forme du centre vers l'extérieur.",
            "Passt einer Galaxie Ellipsen gleicher Helligkeit an und erstellt daraus ein glattes Modell. Zieht man das Modell ab, erscheint, was im Schein der Galaxie verborgen ist: Arme, Staubbänder, Schalen und Begleiter. Ein Fenster zeigt, wie sich Helligkeit und Form von der Mitte nach außen ändern.",
        ],
    ),
    (
        "neg",
        [
            "Inverts the image, so that black becomes white. On a negative the faintest nebulosity is often easier to see. Run it again to go back to the positive.",
            "Inverte l'immagine: il nero diventa bianco. Su un negativo le nebulosità più deboli spesso si vedono meglio. Eseguilo di nuovo per tornare al positivo.",
            "Invierte la imagen: el negro pasa a ser blanco. En un negativo las nebulosidades más débiles suelen verse mejor. Ejecútalo de nuevo para volver al positivo.",
            "Inverse l'image : le noir devient blanc. Sur un négatif, les nébulosités les plus faibles se voient souvent mieux. Relancez l'outil pour revenir au positif.",
            "Kehrt das Bild um: Schwarz wird Weiß. Auf einem Negativ sind schwächste Nebel oft leichter zu erkennen. Führen Sie es erneut aus, um zum Positiv zurückzukehren.",
        ],
    ),
    (
        "wavescale_dark_enhance",
        [
            "Makes dust lanes and dark nebulae stand out by deepening only the details of the dark areas; the bright parts stay as they are. Raise the mask gamma to limit the effect to the darkest zones, or give your own mask.",
            "Fa risaltare bande di polvere e nebulose oscure accentuando solo i dettagli delle zone scure; le parti luminose restano come sono. Alza il gamma della maschera per limitare l'effetto alle zone più scure, oppure usa una tua maschera.",
            "Resalta las bandas de polvo y las nebulosas oscuras acentuando solo los detalles de las zonas oscuras; las partes brillantes quedan como están. Sube el gamma de la máscara para limitar el efecto a las zonas más oscuras, o usa tu propia máscara.",
            "Fait ressortir les bandes de poussière et les nébuleuses sombres en accentuant seulement les détails des zones sombres ; les parties lumineuses ne changent pas. Augmentez le gamma du masque pour limiter l'effet aux zones les plus sombres, ou fournissez votre propre masque.",
            "Hebt Staubbänder und Dunkelnebel hervor, indem nur die Details der dunklen Bereiche vertieft werden; helle Bereiche bleiben unverändert. Erhöhen Sie das Gamma der Maske, um den Effekt auf die dunkelsten Zonen zu beschränken, oder verwenden Sie eine eigene Maske.",
        ],
    ),
    (
        "synthstar",
        [
            "Finds the stars of the image and draws each of them again as a clean, round synthetic star, with the brightness and color it measured. The result is an image of the stars alone: use it as a star mask, or to replace stars deformed by the optics or the tracking.",
            "Trova le stelle dell'immagine e ridisegna ciascuna come una stella sintetica pulita e rotonda, con la luminosità e il colore misurati. Il risultato è un'immagine delle sole stelle: usala come maschera stellare o per sostituire stelle deformate dall'ottica o dall'inseguimento.",
            "Encuentra las estrellas de la imagen y vuelve a dibujar cada una como una estrella sintética limpia y redonda, con el brillo y el color medidos. El resultado es una imagen solo con las estrellas: úsala como máscara estelar o para sustituir estrellas deformadas por la óptica o el seguimiento.",
            "Trouve les étoiles de l'image et redessine chacune comme une étoile synthétique propre et ronde, avec la luminosité et la couleur mesurées. Le résultat est une image des seules étoiles : utilisez-la comme masque d'étoiles ou pour remplacer des étoiles déformées par l'optique ou le suivi.",
            "Findet die Sterne des Bildes und zeichnet jeden als sauberen, runden künstlichen Stern neu, mit der gemessenen Helligkeit und Farbe. Das Ergebnis ist ein Bild nur mit den Sternen: Verwenden Sie es als Sternmaske oder um durch Optik oder Nachführung verformte Sterne zu ersetzen.",
        ],
    ),
    (
        "psf_kernel",
        [
            "Draws the shape of a blurred star from a few numbers and saves it as a file, to be used in Deconvolution. Use it when you know the size of your stars; to measure the shape on the image use Star Analysis.",
            "Disegna la forma di una stella sfocata a partire da pochi numeri e la salva in un file da usare nella Deconvoluzione. Usalo quando conosci la dimensione delle tue stelle; per misurare la forma sull'immagine usa Analisi Stelle.",
            "Dibuja la forma de una estrella desenfocada a partir de unos pocos números y la guarda en un archivo para usarla en la deconvolución. Úsalo cuando conozcas el tamaño de tus estrellas; para medir la forma en la imagen usa Análisis de Estrellas.",
            "Dessine la forme d'une étoile floue à partir de quelques nombres et l'enregistre dans un fichier à utiliser dans la déconvolution. À utiliser si vous connaissez la taille de vos étoiles ; pour mesurer la forme sur l'image, utilisez Analyse des Étoiles.",
            "Zeichnet die Form eines unscharfen Sterns aus wenigen Zahlen und speichert sie als Datei für die Dekonvolution. Verwenden Sie es, wenn Sie die Größe Ihrer Sterne kennen; um die Form im Bild zu messen, nutzen Sie die Stern-Analyse.",
        ],
    ),
    (
        "dynpsf",
        [
            "Measures one star: click it on the image to read its size (FWHM), roundness, brightness and position. Compare a star at the centre with one in a corner to judge focus, tracking and collimation.",
            "Misura una stella: fai clic su di essa nell'immagine per leggerne dimensione (FWHM), rotondità, luminosità e posizione. Confronta una stella al centro con una in un angolo per valutare fuoco, inseguimento e collimazione.",
            "Mide una estrella: haz clic en ella en la imagen para leer su tamaño (FWHM), redondez, brillo y posición. Compara una estrella del centro con otra de una esquina para valorar el enfoque, el seguimiento y la colimación.",
            "Mesure une étoile : cliquez dessus dans l'image pour lire sa taille (FWHM), sa rondeur, sa luminosité et sa position. Comparez une étoile au centre avec une étoile dans un coin pour juger la mise au point, le suivi et la collimation.",
            "Misst einen Stern: Klicken Sie ihn im Bild an, um Größe (FWHM), Rundheit, Helligkeit und Position abzulesen. Vergleichen Sie einen Stern in der Mitte mit einem in der Ecke, um Fokus, Nachführung und Kollimation zu beurteilen.",
        ],
    ),
    (
        "dither_analysis",
        [
            "Draws how the pointing moved from frame to frame in a registered sequence. Good dithering looks like a random cloud of points; a line or an arc means drift, the cause of the diagonal streaks called walking noise. Meridian flips and groups of frames are marked too.",
            "Disegna come si è spostato il puntamento da un frame all'altro in una sequenza registrata. Un buon dithering appare come una nuvola casuale di punti; una linea o un arco indicano deriva, la causa delle striature diagonali dette walking noise. Sono segnalati anche i ribaltamenti al meridiano e i gruppi di frame.",
            "Dibuja cómo se movió el apuntado de un fotograma a otro en una secuencia registrada. Un buen dithering parece una nube aleatoria de puntos; una línea o un arco indican deriva, la causa de las estrías diagonales llamadas walking noise. También se marcan los giros de meridiano y los grupos de fotogramas.",
            "Dessine le déplacement du pointage d'une image à l'autre dans une séquence alignée. Un bon dithering ressemble à un nuage de points aléatoire ; une ligne ou un arc signalent une dérive, la cause des stries diagonales appelées walking noise. Les retournements au méridien et les groupes d'images sont aussi signalés.",
            "Zeichnet, wie sich die Ausrichtung in einer registrierten Sequenz von Bild zu Bild bewegt hat. Gutes Dithering sieht wie eine zufällige Punktwolke aus; eine Linie oder ein Bogen bedeutet Drift, die Ursache der diagonalen Streifen, die man Walking Noise nennt. Auch Meridian-Flips und Bildgruppen werden markiert.",
        ],
    ),
    (
        "focal_plane",
        [
            "Measures the stars over the whole frame and maps their size, elongation and direction, to tell a tilted sensor from field curvature, wrong back focus or poor tracking. It needs many stars: use a single calibrated frame or a stack, not yet stretched.",
            "Misura le stelle su tutto il campo e mappa dimensione, allungamento e direzione, per distinguere un sensore inclinato da curvatura di campo, backfocus errato o inseguimento impreciso. Servono molte stelle: usa un singolo frame calibrato o uno stack non ancora stirato.",
            "Mide las estrellas de todo el campo y traza mapas de su tamaño, alargamiento y dirección, para distinguir un sensor inclinado de la curvatura de campo, un backfocus incorrecto o un mal seguimiento. Necesita muchas estrellas: usa un fotograma calibrado o un apilado aún sin estirar.",
            "Mesure les étoiles sur tout le champ et cartographie leur taille, leur allongement et leur direction, pour distinguer un capteur incliné d'une courbure de champ, d'un mauvais backfocus ou d'un suivi imprécis. Il faut beaucoup d'étoiles : utilisez une image calibrée ou un empilement pas encore étiré.",
            "Misst die Sterne im ganzen Feld und kartiert Größe, Streckung und Richtung, um einen verkippten Sensor von Bildfeldwölbung, falschem Backfokus oder ungenauer Nachführung zu unterscheiden. Es braucht viele Sterne: Nehmen Sie ein kalibriertes Einzelbild oder einen noch nicht gestreckten Stack.",
        ],
    ),
    (
        "plot",
        [
            "Draws as a chart the brightness along a row, a column or the mean of the columns of the image, or the numbers of a profile file. The chart is saved as an SVG file, which stays sharp at any size.",
            "Disegna in un grafico la luminosità lungo una riga, una colonna o la media delle colonne dell'immagine, oppure i numeri di un file di profilo. Il grafico si salva come file SVG, che resta nitido a ogni dimensione.",
            "Dibuja en un gráfico el brillo a lo largo de una fila, una columna o la media de las columnas de la imagen, o los números de un archivo de perfil. El gráfico se guarda como archivo SVG, nítido a cualquier tamaño.",
            "Trace dans un graphique la luminosité le long d'une ligne, d'une colonne ou de la moyenne des colonnes de l'image, ou les nombres d'un fichier de profil. Le graphique est enregistré en SVG, net à toutes les tailles.",
            "Zeichnet als Diagramm die Helligkeit entlang einer Zeile, einer Spalte oder des Spaltenmittels des Bildes oder die Zahlen einer Profildatei. Das Diagramm wird als SVG-Datei gespeichert, die in jeder Größe scharf bleibt.",
        ],
    ),
    (
        "copy_astrometry",
        [
            "Copies the sky coordinates of a plate-solved image onto another image of the same field and the same framing, without solving it again. Handy for the channels of one target, or when a processed copy has lost its solution.",
            "Copia le coordinate celesti di un'immagine risolta su un'altra dello stesso campo e con la stessa inquadratura, senza risolverla di nuovo. Comodo per i canali di uno stesso soggetto o quando una copia elaborata ha perso la soluzione.",
            "Copia las coordenadas celestes de una imagen resuelta a otra del mismo campo y con el mismo encuadre, sin resolverla de nuevo. Práctico para los canales de un mismo objeto o cuando una copia procesada ha perdido la solución.",
            "Copie les coordonnées célestes d'une image résolue vers une autre image du même champ et de même cadrage, sans la résoudre à nouveau. Pratique pour les canaux d'une même cible ou quand une copie traitée a perdu sa solution.",
            "Kopiert die Himmelskoordinaten eines gelösten Bildes auf ein anderes Bild desselben Feldes mit gleichem Ausschnitt, ohne es erneut zu lösen. Praktisch für die Kanäle eines Objekts oder wenn eine bearbeitete Kopie ihre Lösung verloren hat.",
        ],
    ),
    (
        "astrometric_distortion",
        [
            "Shows how much the optics bend the field: a grid with the distortion exaggerated, and how far the stars fall from their true position. The image must be plate-solved with the distortion terms (SIP).",
            "Mostra quanto l'ottica deforma il campo: una griglia con la distorsione esagerata e di quanto le stelle si scostano dalla posizione reale. L'immagine deve essere risolta con i termini di distorsione (SIP).",
            "Muestra cuánto deforma el campo la óptica: una cuadrícula con la distorsión exagerada y cuánto se apartan las estrellas de su posición real. La imagen debe estar resuelta con los términos de distorsión (SIP).",
            "Montre à quel point l'optique déforme le champ : une grille où la distorsion est exagérée, et l'écart des étoiles à leur position réelle. L'image doit être résolue avec les termes de distorsion (SIP).",
            "Zeigt, wie stark die Optik das Feld verzerrt: ein Gitter mit überhöhter Verzeichnung und den Abstand der Sterne von ihrer wahren Position. Das Bild muss mit den Verzeichnungstermen (SIP) gelöst sein.",
        ],
    ),
    (
        "unwarp",
        [
            "Redraws the image without the distortion of the optics, using the SIP terms of its plate solution. Use it before building a mosaic or comparing images taken with different telescopes.",
            "Ridisegna l'immagine senza la distorsione dell'ottica, usando i termini SIP della sua soluzione astrometrica. Usalo prima di comporre un mosaico o di confrontare immagini riprese con telescopi diversi.",
            "Vuelve a dibujar la imagen sin la distorsión de la óptica, usando los términos SIP de su solución astrométrica. Úsalo antes de componer un mosaico o comparar imágenes tomadas con telescopios distintos.",
            "Redessine l'image sans la distorsion de l'optique, à partir des termes SIP de sa solution astrométrique. À utiliser avant de composer une mosaïque ou de comparer des images prises avec des télescopes différents.",
            "Zeichnet das Bild ohne die Verzeichnung der Optik neu, anhand der SIP-Terme seiner astrometrischen Lösung. Verwenden Sie es vor dem Bau eines Mosaiks oder dem Vergleich von Bildern verschiedener Teleskope.",
        ],
    ),
    (
        "eqcrop",
        [
            "Crops the image to an area of sky given by the coordinates of two opposite corners, so that images of different nights or telescopes show the same field. The image must be plate-solved.",
            "Ritaglia l'immagine su un'area di cielo data dalle coordinate di due angoli opposti, così immagini di notti o telescopi diversi mostrano lo stesso campo. L'immagine deve essere risolta astrometricamente.",
            "Recorta la imagen a una zona del cielo dada por las coordenadas de dos esquinas opuestas, para que imágenes de noches o telescopios distintos muestren el mismo campo. La imagen debe estar resuelta astrométricamente.",
            "Rogne l'image sur une zone du ciel définie par les coordonnées de deux coins opposés, pour que des images de nuits ou de télescopes différents montrent le même champ. L'image doit être résolue astrométriquement.",
            "Beschneidet das Bild auf ein Himmelsgebiet, das durch die Koordinaten zweier gegenüberliegender Ecken gegeben ist, damit Bilder verschiedener Nächte oder Teleskope dasselbe Feld zeigen. Das Bild muss astrometrisch gelöst sein.",
        ],
    ),
    (
        "field_rotation",
        [
            "Computes how fast the sky turns in the field of an alt-azimuth mount, and the longest exposure before the stars in the corners become streaks. Give your latitude, where the target is, and the data of the camera. No image is changed.",
            "Calcola quanto velocemente ruota il cielo nel campo di una montatura altazimutale e la posa più lunga prima che le stelle negli angoli si allunghino. Indica la latitudine, la posizione del soggetto e i dati della camera. Nessuna immagine viene modificata.",
            "Calcula con qué rapidez gira el cielo en el campo de una montura altazimutal y la exposición más larga antes de que las estrellas de las esquinas se alarguen. Indica tu latitud, dónde está el objeto y los datos de la cámara. No se modifica ninguna imagen.",
            "Calcule la vitesse de rotation du ciel dans le champ d'une monture altazimutale et la pose la plus longue avant que les étoiles des coins ne s'allongent. Indiquez votre latitude, la position de la cible et les données de la caméra. Aucune image n'est modifiée.",
            "Berechnet, wie schnell sich der Himmel im Feld einer azimutalen Montierung dreht, und die längste Belichtung, bevor die Sterne in den Ecken zu Strichen werden. Geben Sie Breitengrad, Position des Ziels und Kameradaten an. Kein Bild wird verändert.",
        ],
    ),
    (
        "catalogue_export",
        [
            "Saves the image in the folder of its catalogue, with the name of the object: M31 goes with the Messier objects, NGC 5060 with the NGC ones. Set the folders once and your collection of finished images keeps itself in order.",
            "Salva l'immagine nella cartella del suo catalogo, con il nome dell'oggetto: M31 va con gli oggetti Messier, NGC 5060 con quelli NGC. Imposta le cartelle una volta sola e la raccolta delle immagini finite resta in ordine da sé.",
            "Guarda la imagen en la carpeta de su catálogo, con el nombre del objeto: M31 va con los objetos Messier, NGC 5060 con los NGC. Define las carpetas una vez y tu colección de imágenes terminadas se mantiene ordenada.",
            "Enregistre l'image dans le dossier de son catalogue, sous le nom de l'objet : M31 va avec les objets Messier, NGC 5060 avec les NGC. Réglez les dossiers une seule fois et votre collection d'images finies reste en ordre.",
            "Speichert das Bild im Ordner seines Katalogs unter dem Namen des Objekts: M31 kommt zu den Messier-Objekten, NGC 5060 zu den NGC-Objekten. Legen Sie die Ordner einmal fest, und Ihre Sammlung fertiger Bilder bleibt von selbst geordnet.",
        ],
    ),
    (
        "gaia_library",
        [
            "Keeps on disk the Gaia stars of a region of the sky, and if you want their spectra, so that color calibration and the local catalogue work there without Internet. With a plate-solved image open, its own field is proposed. Downloading needs a connection, and fainter limits take more space.",
            "Conserva su disco le stelle Gaia di una regione di cielo e, se vuoi, i loro spettri, così la calibrazione del colore e il catalogo locale funzionano lì anche senza Internet. Con un'immagine risolta aperta viene proposto il suo campo. Per scaricare serve la connessione, e limiti più deboli occupano più spazio.",
            "Guarda en disco las estrellas Gaia de una región del cielo y, si quieres, sus espectros, para que la calibración del color y el catálogo local funcionen allí sin Internet. Con una imagen resuelta abierta se propone su campo. Para descargar hace falta conexión, y los límites más débiles ocupan más espacio.",
            "Conserve sur le disque les étoiles Gaia d'une région du ciel et, au choix, leurs spectres, pour que l'étalonnage des couleurs et le catalogue local y fonctionnent sans Internet. Avec une image résolue ouverte, son champ est proposé. Le téléchargement demande une connexion, et des limites plus faibles prennent plus de place.",
            "Speichert die Gaia-Sterne einer Himmelsregion und auf Wunsch ihre Spektren auf der Festplatte, damit Farbkalibrierung und lokaler Katalog dort ohne Internet arbeiten. Ist ein gelöstes Bild geöffnet, wird sein Feld vorgeschlagen. Der Download braucht eine Verbindung, und schwächere Grenzen benötigen mehr Platz.",
        ],
    ),
    (
        "magnitude_measure",
        [
            "Measures the brightness of an object in magnitudes, by comparing the stars of the image with a catalogue, and tells how dark your sky is (surface brightness and Bortle class). Draw a box around the object and one on empty sky. The image must be plate-solved and still linear.",
            "Misura la luminosità di un oggetto in magnitudini, confrontando le stelle dell'immagine con un catalogo, e dice quanto è scuro il tuo cielo (brillanza superficiale e classe Bortle). Disegna un riquadro attorno all'oggetto e uno sul cielo vuoto. L'immagine deve essere risolta astrometricamente e ancora lineare.",
            "Mide el brillo de un objeto en magnitudes comparando las estrellas de la imagen con un catálogo, e indica lo oscuro que es tu cielo (brillo superficial y clase Bortle). Dibuja un recuadro alrededor del objeto y otro en cielo vacío. La imagen debe estar resuelta astrométricamente y ser aún lineal.",
            "Mesure la luminosité d'un objet en magnitudes en comparant les étoiles de l'image à un catalogue, et indique la noirceur de votre ciel (brillance de surface et classe de Bortle). Tracez un cadre autour de l'objet et un autre sur le ciel vide. L'image doit être résolue astrométriquement et encore linéaire.",
            "Misst die Helligkeit eines Objekts in Größenklassen durch Vergleich der Sterne mit einem Katalog und gibt an, wie dunkel Ihr Himmel ist (Flächenhelligkeit und Bortle-Klasse). Zeichnen Sie einen Rahmen um das Objekt und einen auf leeren Himmel. Das Bild muss astrometrisch gelöst und noch linear sein.",
        ],
    ),
    (
        "snr_tool",
        [
            "Measures how much an object stands out from the noise of the sky, as a signal to noise ratio. Draw a box on the object; the background is found by itself or drawn by you. Compare the value between stacks to see whether more exposure is worth it.",
            "Misura quanto un oggetto emerge dal rumore del cielo, come rapporto segnale/rumore. Disegna un riquadro sull'oggetto; il fondo viene trovato da solo o lo disegni tu. Confronta il valore tra stack diversi per capire se conviene aggiungere pose.",
            "Mide cuánto destaca un objeto sobre el ruido del cielo, como relación señal/ruido. Dibuja un recuadro sobre el objeto; el fondo se busca solo o lo dibujas tú. Compara el valor entre apilados para saber si compensa añadir exposición.",
            "Mesure à quel point un objet se détache du bruit du ciel, sous forme de rapport signal sur bruit. Tracez un cadre sur l'objet ; le fond est trouvé automatiquement ou tracé par vous. Comparez la valeur entre empilements pour savoir si davantage de pose en vaut la peine.",
            "Misst, wie deutlich sich ein Objekt vom Rauschen des Himmels abhebt, als Signal-Rausch-Verhältnis. Zeichnen Sie einen Rahmen auf das Objekt; der Hintergrund wird selbst gesucht oder von Ihnen gezeichnet. Vergleichen Sie den Wert zwischen Stacks, um zu sehen, ob sich mehr Belichtung lohnt.",
        ],
    ),
    (
        "supernova_scan",
        [
            "Looks for what is new in the sky: it compares your images with an older one of the same field and marks the points that appeared or moved, such as supernovae and asteroids. Lower the detection sigma to find fainter candidates, at the price of more false ones, and always check them by eye.",
            "Cerca ciò che è nuovo nel cielo: confronta le tue immagini con una più vecchia dello stesso campo e segna i punti comparsi o spostati, come supernove e asteroidi. Abbassa il sigma di rilevamento per trovare candidati più deboli, a costo di più falsi, e controllali sempre a occhio.",
            "Busca lo que hay de nuevo en el cielo: compara tus imágenes con otra más antigua del mismo campo y marca los puntos que han aparecido o se han movido, como supernovas y asteroides. Baja el sigma de detección para hallar candidatos más débiles, a costa de más falsos, y compruébalos siempre a ojo.",
            "Cherche ce qui est nouveau dans le ciel : compare vos images à une plus ancienne du même champ et marque les points apparus ou déplacés, comme les supernovae et les astéroïdes. Baissez le sigma de détection pour trouver des candidats plus faibles, au prix de plus de faux, et vérifiez-les toujours à l'œil.",
            "Sucht nach Neuem am Himmel: Vergleicht Ihre Bilder mit einem älteren desselben Feldes und markiert Punkte, die aufgetaucht oder gewandert sind, etwa Supernovae und Asteroiden. Senken Sie das Erkennungs-Sigma für schwächere Kandidaten, was mehr Fehltreffer bringt, und prüfen Sie sie immer mit dem Auge.",
        ],
    ),
    (
        "slap",
        [
            "Colors a black and white image of the Sun, the Moon or a planet with a ready-made palette. It also lists, for each kind of target, the recommended steps and the settings of the other tools to use before.",
            "Colora un'immagine in bianco e nero del Sole, della Luna o di un pianeta con una tavolozza pronta. Elenca inoltre, per ogni tipo di soggetto, i passaggi consigliati e le impostazioni degli altri strumenti da usare prima.",
            "Colorea una imagen en blanco y negro del Sol, la Luna o un planeta con una paleta ya preparada. También enumera, para cada tipo de objeto, los pasos recomendados y los ajustes de las demás herramientas que conviene usar antes.",
            "Colore une image en noir et blanc du Soleil, de la Lune ou d'une planète avec une palette prête à l'emploi. L'outil indique aussi, pour chaque type de cible, les étapes conseillées et les réglages des autres outils à utiliser avant.",
            "Färbt ein Schwarz-Weiß-Bild der Sonne, des Mondes oder eines Planeten mit einer fertigen Palette ein. Außerdem nennt es für jede Art von Ziel die empfohlenen Schritte und die Einstellungen der anderen Werkzeuge, die vorher zu verwenden sind.",
        ],
    ),
    (
        "derotate",
        [
            "Turns a planet about its own axis, so that stacks taken some minutes apart show the same face and can be combined without blur. Give the centre and the radius of the disc, the tilt of the axis, and how many degrees the planet has turned, or let the window compute it from the times of the frame and of a reference image.",
            "Ruota un pianeta attorno al suo asse, così stack ripresi a qualche minuto di distanza mostrano la stessa faccia e si possono unire senza sfocatura. Indica centro e raggio del disco, inclinazione dell'asse e di quanti gradi è ruotato il pianeta, oppure lascia che la finestra lo calcoli dagli orari del fotogramma e di un'immagine di riferimento.",
            "Gira un planeta sobre su propio eje, para que apilados tomados con unos minutos de diferencia muestren la misma cara y se combinen sin desenfoque. Indica el centro y el radio del disco, la inclinación del eje y cuántos grados ha girado el planeta, o deja que la ventana lo calcule a partir de las horas del fotograma y de una imagen de referencia.",
            "Fait tourner une planète autour de son axe, pour que des empilements pris à quelques minutes d'intervalle montrent la même face et se combinent sans flou. Indiquez le centre et le rayon du disque, l'inclinaison de l'axe et de combien de degrés la planète a tourné, ou laissez la fenêtre le calculer à partir des heures de l'image et d'une image de référence.",
            "Dreht einen Planeten um seine eigene Achse, damit im Abstand von Minuten aufgenommene Stacks dieselbe Seite zeigen und sich ohne Unschärfe kombinieren lassen. Geben Sie Mittelpunkt und Radius der Scheibe, die Neigung der Achse und den Drehwinkel des Planeten an, oder lassen Sie das Fenster ihn aus den Aufnahmezeiten des Bildes und eines Referenzbildes berechnen.",
        ],
    ),
    (
        "planet_wavelets",
        [
            "Everything a planetary stack needs in one window: levels, alignment of the color channels, sharpening of fine and larger details, and a final noise reduction. Start from the strength of the fine details and raise it until the noise appears, then go back a little.",
            "Tutto ciò che serve a uno stack planetario in una sola finestra: livelli, allineamento dei canali colore, nitidezza dei dettagli fini e più grandi e riduzione finale del rumore. Parti dalla forza dei dettagli fini, alzala finché compare il rumore e poi torna un po' indietro.",
            "Todo lo que necesita un apilado planetario en una sola ventana: niveles, alineación de los canales de color, nitidez de los detalles finos y mayores, y reducción final del ruido. Empieza por la fuerza de los detalles finos, súbela hasta que aparezca el ruido y luego baja un poco.",
            "Tout ce dont un empilement planétaire a besoin dans une seule fenêtre : niveaux, alignement des canaux couleur, accentuation des détails fins et plus grands, puis réduction du bruit. Commencez par la force des détails fins, augmentez-la jusqu'à l'apparition du bruit, puis revenez un peu en arrière.",
            "Alles, was ein Planeten-Stack braucht, in einem Fenster: Tonwerte, Ausrichtung der Farbkanäle, Schärfen feiner und größerer Details und abschließende Rauschminderung. Beginnen Sie mit der Stärke der feinen Details, erhöhen Sie sie, bis Rauschen erscheint, und gehen Sie dann etwas zurück.",
        ],
    ),
    (
        "solar_process",
        [
            "Finishes an image of the Sun: sharpening by deconvolution and unsharp masks, a tone curve to balance the disc with the prominences, and a color palette. The settings can be saved to a file and used again on other images.",
            "Rifinisce un'immagine del Sole: nitidezza con deconvoluzione e maschere di contrasto, una curva dei toni per bilanciare il disco con le protuberanze e una tavolozza di colori. Le impostazioni si possono salvare in un file e riusare su altre immagini.",
            "Da el acabado a una imagen del Sol: nitidez con deconvolución y máscaras de enfoque, una curva de tonos para equilibrar el disco con las protuberancias y una paleta de colores. Los ajustes pueden guardarse en un archivo y reutilizarse en otras imágenes.",
            "Finalise une image du Soleil : accentuation par déconvolution et masques flous, courbe des tons pour équilibrer le disque et les protubérances, et palette de couleurs. Les réglages peuvent être enregistrés dans un fichier et réutilisés sur d'autres images.",
            "Vollendet ein Sonnenbild: Schärfen durch Dekonvolution und Unscharf-Masken, eine Tonwertkurve, um Scheibe und Protuberanzen auszugleichen, und eine Farbpalette. Die Einstellungen lassen sich in einer Datei speichern und für andere Bilder wiederverwenden.",
        ],
    ),
    (
        "planetproj",
        [
            "Turns the flat picture of a planet or a galaxy into a 3D view: a stereo pair, a red-cyan anaglyph, an animation that turns, or a relief surface. Saturn can be drawn with its rings, and a tilted galaxy can be seen face-on.",
            "Trasforma la foto piatta di un pianeta o di una galassia in una vista 3D: una coppia stereo, un anaglifo rosso-ciano, un'animazione che ruota o una superficie in rilievo. Saturno si può disegnare con gli anelli e una galassia inclinata si può vedere di fronte.",
            "Convierte la imagen plana de un planeta o una galaxia en una vista 3D: un par estéreo, un anaglifo rojo-cian, una animación que gira o una superficie en relieve. Saturno puede dibujarse con sus anillos y una galaxia inclinada puede verse de frente.",
            "Transforme l'image plate d'une planète ou d'une galaxie en vue 3D : une paire stéréo, un anaglyphe rouge-cyan, une animation qui tourne ou une surface en relief. Saturne peut être dessinée avec ses anneaux et une galaxie inclinée peut être vue de face.",
            "Macht aus dem flachen Bild eines Planeten oder einer Galaxie eine 3D-Ansicht: ein Stereopaar, ein Rot-Cyan-Anaglyphenbild, eine rotierende Animation oder eine Reliefoberfläche. Saturn kann mit Ringen gezeichnet und eine geneigte Galaxie von oben gesehen werden.",
        ],
    ),
    (
        "autocrop",
        [
            "Cuts away the empty borders of a stack: the black or empty bands that frames shifted, turned or placed side by side in a mosaic leave around the image. It keeps the largest rectangle with data on every side and the astrometric solution. A margin removes a few more pixels where the edges are covered by fewer frames.",
            "Taglia i bordi vuoti di uno stacking: le fasce nere o vuote che i fotogrammi spostati, ruotati o affiancati in un mosaico lasciano attorno all'immagine. Tiene il rettangolo più grande con dati su ogni lato e la soluzione astrometrica. Un margine toglie qualche pixel in più dove i bordi sono coperti da meno fotogrammi.",
            "Recorta los bordes vacíos de un apilado: las bandas negras o vacías que los fotogramas desplazados, girados o colocados uno junto a otro en un mosaico dejan alrededor de la imagen. Conserva el rectángulo más grande con datos en todos los lados y la solución astrométrica. Un margen quita algunos píxeles más donde los bordes están cubiertos por menos fotogramas.",
            "Coupe les bords vides d'un empilement : les bandes noires ou vides que les images décalées, tournées ou juxtaposées dans une mosaïque laissent autour de l'image. Il garde le plus grand rectangle avec des données de chaque côté et la solution astrométrique. Une marge retire quelques pixels de plus là où les bords sont couverts par moins d'images.",
            "Schneidet die leeren Ränder eines Stacks ab: die schwarzen oder leeren Streifen, die verschobene, gedrehte oder in einem Mosaik nebeneinander gelegte Bilder um das Bild lassen. Es behält das größte Rechteck mit Daten auf jeder Seite und die astrometrische Lösung. Ein Rand entfernt ein paar Pixel mehr, wo die Kanten von weniger Bildern abgedeckt sind.",
        ],
    ),
    (
        "resizecanvas",
        [
            "Makes the frame around the image larger or smaller without touching its pixels: the new area is filled with one brightness, the excess is cut. Choose which side or corner stays in place. To enlarge the picture itself use Upscale.",
            "Ingrandisce o riduce il bordo attorno all'immagine senza toccarne i pixel: la nuova area si riempie con una luminosità fissa, l'eccesso viene tagliato. Scegli quale lato o angolo resta fermo. Per ingrandire la foto stessa usa Ingrandimento.",
            "Agranda o reduce el marco alrededor de la imagen sin tocar sus píxeles: la zona nueva se rellena con un brillo fijo y el exceso se recorta. Elige qué lado o esquina permanece en su sitio. Para ampliar la foto misma usa Ampliación.",
            "Agrandit ou réduit le cadre autour de l'image sans toucher à ses pixels : la nouvelle zone est remplie d'une luminosité fixe, l'excédent est coupé. Choisissez quel côté ou coin reste en place. Pour agrandir la photo elle-même, utilisez Agrandissement.",
            "Vergrößert oder verkleinert die Fläche um das Bild, ohne seine Pixel zu verändern: Die neue Fläche wird mit einer festen Helligkeit gefüllt, Überstehendes abgeschnitten. Wählen Sie, welche Seite oder Ecke fest bleibt. Um das Foto selbst zu vergrößern, nutzen Sie Hochskalieren.",
        ],
    ),
    (
        "hdr",
        [
            "Joins images of the same subject taken with different exposure times: the burnt areas of the long ones, such as the core of Orion, are replaced by the short ones. The images must be aligned and linear; the exposure time in their header tells which ones are the long ones.",
            "Unisce immagini dello stesso soggetto riprese con tempi di posa diversi: le zone bruciate di quelle lunghe, come il nucleo di Orione, vengono sostituite con quelle corte. Le immagini devono essere allineate e lineari; il tempo di posa nell'header dice quali sono quelle lunghe.",
            "Une imágenes del mismo objeto tomadas con distintos tiempos de exposición: las zonas quemadas de las largas, como el núcleo de Orión, se sustituyen por las cortas. Las imágenes deben estar alineadas y ser lineales; el tiempo de exposición de la cabecera indica cuáles son las largas.",
            "Réunit des images du même sujet prises avec des temps de pose différents : les zones brûlées des poses longues, comme le cœur d'Orion, sont remplacées par les poses courtes. Les images doivent être alignées et linéaires ; le temps de pose de l'en-tête indique lesquelles sont les longues.",
            "Vereint Bilder desselben Motivs mit verschiedenen Belichtungszeiten: Ausgebrannte Bereiche der langen Belichtungen, etwa der Kern von Orion, werden durch die kurzen ersetzt. Die Bilder müssen ausgerichtet und linear sein; die Belichtungszeit im Header zeigt, welche die langen sind.",
        ],
    ),
    (
        "header_batch",
        [
            "Adds, changes or deletes one entry of the header in all the FITS files of a folder at once, for example to write the missing FILTER or OBJECT. The files themselves are changed: try it on a copy first.",
            "Aggiunge, modifica o cancella una voce dell'header in tutti i file FITS di una cartella in un colpo solo, per esempio per scrivere FILTER o OBJECT mancanti. Vengono modificati i file stessi: prova prima su una copia.",
            "Añade, cambia o borra una entrada de la cabecera en todos los archivos FITS de una carpeta a la vez, por ejemplo para escribir el FILTER o el OBJECT que faltan. Se modifican los propios archivos: prueba antes con una copia.",
            "Ajoute, modifie ou supprime une entrée de l'en-tête dans tous les fichiers FITS d'un dossier à la fois, par exemple pour écrire un FILTER ou un OBJECT manquant. Les fichiers eux-mêmes sont modifiés : essayez d'abord sur une copie.",
            "Ergänzt, ändert oder löscht einen Headereintrag in allen FITS-Dateien eines Ordners auf einmal, zum Beispiel ein fehlendes FILTER oder OBJECT. Die Dateien selbst werden geändert: Probieren Sie es zuerst an einer Kopie.",
        ],
    ),
    (
        "batch_rename",
        [
            "Gives the FITS files of a folder new names made from their header, such as the object, the filter, the exposure and a counter. Look at the preview first: the files are renamed only when you turn on the option that does it.",
            "Dà ai file FITS di una cartella nuovi nomi costruiti dal loro header, per esempio oggetto, filtro, posa e un contatore. Guarda prima l'anteprima: i file vengono rinominati solo quando attivi l'opzione apposita.",
            "Da a los archivos FITS de una carpeta nombres nuevos formados a partir de su cabecera, como el objeto, el filtro, la exposición y un contador. Mira antes la vista previa: los archivos solo se renombran al activar la opción correspondiente.",
            "Donne aux fichiers FITS d'un dossier de nouveaux noms tirés de leur en-tête, comme l'objet, le filtre, la pose et un compteur. Regardez d'abord l'aperçu : les fichiers ne sont renommés que si vous activez l'option prévue.",
            "Gibt den FITS-Dateien eines Ordners neue Namen aus ihrem Header, etwa Objekt, Filter, Belichtung und einen Zähler. Sehen Sie sich zuerst die Vorschau an: Umbenannt wird erst, wenn Sie die entsprechende Option einschalten.",
        ],
    ),
    (
        "astrobin_export",
        [
            "Reads your light frames and writes the acquisition table that AstroBin imports, with the exposures already grouped by night, filter and duration. Add the AstroBin number of each filter once, then upload the CSV on the page of your image.",
            "Legge i tuoi light e scrive la tabella di acquisizione che AstroBin importa, con le pose già raggruppate per notte, filtro e durata. Inserisci una volta il numero AstroBin di ogni filtro, poi carica il CSV nella pagina della tua immagine.",
            "Lee tus lights y escribe la tabla de adquisición que AstroBin importa, con las exposiciones ya agrupadas por noche, filtro y duración. Indica una vez el número de AstroBin de cada filtro y sube el CSV en la página de tu imagen.",
            "Lit vos lights et écrit le tableau d'acquisition qu'AstroBin importe, avec les poses déjà regroupées par nuit, filtre et durée. Indiquez une fois le numéro AstroBin de chaque filtre, puis envoyez le CSV sur la page de votre image.",
            "Liest Ihre Lights und schreibt die Aufnahmetabelle, die AstroBin importiert, mit den Belichtungen bereits nach Nacht, Filter und Dauer gruppiert. Tragen Sie einmal die AstroBin-Nummer jedes Filters ein und laden Sie die CSV-Datei auf der Seite Ihres Bildes hoch.",
        ],
    ),
    (
        "veralux_alchemy",
        [
            "Prepares the image of a dual-band filter and turns it into a color palette: it separates Ha and OIII, brings the weaker OIII to the level of Ha, and lets you decide how much of each goes into red, green and blue.",
            "Prepara l'immagine di un filtro dual band e la trasforma in una tavolozza di colori: separa Ha e OIII, porta il più debole OIII al livello di Ha e ti lascia decidere quanto di ciascuno va in rosso, verde e blu.",
            "Prepara la imagen de un filtro de doble banda y la convierte en una paleta de color: separa Ha y OIII, lleva el OIII, más débil, al nivel del Ha y te deja decidir cuánto de cada uno va al rojo, al verde y al azul.",
            "Prépare l'image d'un filtre double bande et la transforme en palette de couleurs : sépare Ha et OIII, amène l'OIII plus faible au niveau du Ha et vous laisse décider de leur part dans le rouge, le vert et le bleu.",
            "Bereitet das Bild eines Dualbandfilters auf und macht daraus eine Farbpalette: Ha und OIII werden getrennt, das schwächere OIII auf das Niveau von Ha gebracht, und Sie bestimmen, wie viel davon in Rot, Grün und Blau fließt.",
        ],
    ),
    (
        "veralux_curves",
        [
            "Curves for brightness, for each color, for saturation and for chroma, and each of them can be limited to a range of brightness. Useful to add contrast to the nebula while the sky and the stars stay as they are.",
            "Curve per la luminosità, per ogni colore, per la saturazione e per la croma, ciascuna limitabile a un intervallo di luminosità. Utile per dare contrasto alla nebulosa lasciando cielo e stelle come sono.",
            "Curvas para el brillo, para cada color, para la saturación y para el croma, y cada una puede limitarse a un intervalo de brillo. Útil para dar contraste a la nebulosa dejando el cielo y las estrellas como están.",
            "Courbes pour la luminosité, pour chaque couleur, pour la saturation et pour la chroma, chacune pouvant être limitée à une plage de luminosité. Utile pour donner du contraste à la nébuleuse sans toucher au ciel ni aux étoiles.",
            "Kurven für die Helligkeit, für jede Farbe, für Sättigung und Chroma, jede auf einen Helligkeitsbereich begrenzbar. Nützlich, um dem Nebel Kontrast zu geben, während Himmel und Sterne bleiben, wie sie sind.",
        ],
    ),
    (
        "veralux_hms",
        [
            "Stretches a linear image while keeping the true colors of the stars and protecting their cores. Choose your sensor and how bright the background should be, and let it compute the strength. Ready-to-Use gives a finished look, Scientific keeps the values faithful.",
            "Esegue lo stretch di un'immagine lineare mantenendo i colori reali delle stelle e proteggendone i nuclei. Scegli il sensore e quanto deve essere luminoso il fondo, e lascia calcolare la forza. Una modalità dà un aspetto già finito, quella scientifica mantiene i valori fedeli.",
            "Estira una imagen lineal conservando los colores reales de las estrellas y protegiendo sus núcleos. Elige tu sensor y el brillo que debe tener el fondo, y deja que calcule la fuerza. Un modo da un aspecto acabado y el científico mantiene los valores fieles.",
            "Étire une image linéaire en gardant les vraies couleurs des étoiles et en protégeant leurs cœurs. Choisissez votre capteur et la luminosité du fond, et laissez l'outil calculer la force. Un mode donne un rendu fini, le mode scientifique garde des valeurs fidèles.",
            "Streckt ein lineares Bild, behält dabei die echten Sternfarben und schützt die Sternkerne. Wählen Sie Ihren Sensor und die gewünschte Hintergrundhelligkeit und lassen Sie die Stärke berechnen. Ein Modus liefert ein fertiges Aussehen, der wissenschaftliche hält die Werte originalgetreu.",
        ],
    ),
    (
        "veralux_nox",
        [
            "Removes gradients and light pollution from a linear image, without samples to place. Raise the signal rejection if a large nebula starts to fade, and the stiffness if the removed background follows the object too closely.",
            "Toglie gradienti e inquinamento luminoso da un'immagine lineare, senza campioni da posizionare. Alza il rifiuto del segnale se una nebulosa estesa comincia a sbiadire, e la rigidità se il fondo rimosso segue troppo da vicino l'oggetto.",
            "Quita gradientes y contaminación lumínica de una imagen lineal, sin colocar muestras. Sube el rechazo de señal si una nebulosa grande empieza a apagarse, y la rigidez si el fondo eliminado sigue demasiado de cerca al objeto.",
            "Retire les gradients et la pollution lumineuse d'une image linéaire, sans échantillons à placer. Augmentez le rejet du signal si une grande nébuleuse commence à pâlir, et la rigidité si le fond retiré suit de trop près l'objet.",
            "Entfernt Gradienten und Lichtverschmutzung aus einem linearen Bild, ohne Messpunkte zu setzen. Erhöhen Sie die Signalunterdrückung, wenn ein großer Nebel verblasst, und die Steifigkeit, wenn der entfernte Hintergrund dem Objekt zu genau folgt.",
        ],
    ),
    (
        "veralux_revela",
        [
            "Brings out fine texture and medium-sized structures in a stretched image, for a more three-dimensional look. The dark sky is protected so that the noise does not grow, and the stars can be left out to avoid dark rings around them.",
            "Fa emergere la trama fine e le strutture di media grandezza in un'immagine già stirata, per un aspetto più tridimensionale. Il cielo scuro è protetto perché il rumore non cresca, e le stelle si possono escludere per evitare anelli scuri.",
            "Resalta la textura fina y las estructuras medianas en una imagen ya estirada, para un aspecto más tridimensional. El cielo oscuro queda protegido para que no crezca el ruido, y las estrellas pueden excluirse para evitar anillos oscuros.",
            "Fait ressortir la texture fine et les structures moyennes d'une image étirée, pour un rendu plus tridimensionnel. Le ciel sombre est protégé pour que le bruit n'augmente pas, et les étoiles peuvent être exclues pour éviter les anneaux sombres.",
            "Hebt feine Textur und mittelgroße Strukturen eines gestreckten Bildes hervor und lässt es räumlicher wirken. Der dunkle Himmel wird geschützt, damit das Rauschen nicht wächst, und Sterne lassen sich ausnehmen, um dunkle Ringe zu vermeiden.",
        ],
    ),
    (
        "veralux_silentium",
        [
            "Reduces grain and color noise while protecting details and stars. Raise the intensity a little at a time and use the detail guard to keep the edges; the shadow smoothness cleans the empty sky further.",
            "Riduce la grana e il rumore di colore proteggendo dettagli e stelle. Alza l'intensità poco per volta e usa la protezione dei dettagli per conservare i bordi; la morbidezza delle ombre pulisce ancora di più il cielo vuoto.",
            "Reduce el grano y el ruido de color protegiendo los detalles y las estrellas. Sube la intensidad poco a poco y usa la protección de detalles para conservar los bordes; la suavidad de las sombras limpia aún más el cielo vacío.",
            "Réduit le grain et le bruit de couleur en protégeant les détails et les étoiles. Augmentez l'intensité peu à peu et utilisez la protection des détails pour garder les bords ; la douceur des ombres nettoie davantage le ciel vide.",
            "Reduziert Korn und Farbrauschen und schützt dabei Details und Sterne. Erhöhen Sie die Intensität schrittweise und nutzen Sie den Detailschutz, um Kanten zu erhalten; die Schattenglättung säubert den leeren Himmel zusätzlich.",
        ],
    ),
    (
        "veralux_starcomposer",
        [
            "Puts the stars back on a starless image. It stretches the linear image of the stars by itself, with control over their brightness, size and color, and then blends them over the processed nebula.",
            "Rimette le stelle su un'immagine senza stelle. Esegue da sé lo stretch dell'immagine lineare delle stelle, con il controllo di luminosità, dimensione e colore, e poi le fonde sulla nebulosa elaborata.",
            "Devuelve las estrellas a una imagen sin ellas. Estira por sí misma la imagen lineal de las estrellas, con control de su brillo, tamaño y color, y después las funde sobre la nebulosa procesada.",
            "Remet les étoiles sur une image sans étoiles. L'outil étire lui-même l'image linéaire des étoiles, avec le contrôle de leur luminosité, de leur taille et de leur couleur, puis les fond sur la nébuleuse traitée.",
            "Setzt die Sterne wieder in ein sternloses Bild ein. Das lineare Sternbild wird dabei selbst gestreckt, mit Kontrolle über Helligkeit, Größe und Farbe, und dann über den bearbeiteten Nebel geblendet.",
        ],
    ),
    (
        "veralux_vectra",
        [
            "Color grading one hue at a time: reds, yellows, greens, cyans, blues and magentas can each be shifted towards another color or made more or less vivid, while the brightness stays the same. The dark sky and the stars can be protected.",
            "Correzione creativa del colore una tinta per volta: rossi, gialli, verdi, ciani, blu e magenta si possono spostare verso un altro colore o rendere più o meno vividi, mentre la luminosità resta uguale. Cielo scuro e stelle si possono proteggere.",
            "Gradación de color tono a tono: rojos, amarillos, verdes, cianes, azules y magentas pueden desplazarse hacia otro color o hacerse más o menos vivos, mientras el brillo no cambia. El cielo oscuro y las estrellas pueden protegerse.",
            "Étalonnage créatif teinte par teinte : les rouges, jaunes, verts, cyans, bleus et magentas peuvent être décalés vers une autre couleur ou rendus plus ou moins vifs, à luminosité constante. Le ciel sombre et les étoiles peuvent être protégés.",
            "Farbgestaltung Ton für Ton: Rot, Gelb, Grün, Cyan, Blau und Magenta lassen sich zu einer anderen Farbe verschieben oder kräftiger und blasser machen, während die Helligkeit gleich bleibt. Dunkler Himmel und Sterne können geschützt werden.",
        ],
    ),
    (
        "fx",
        [
            "Creative effects for the final, already stretched image: Orton glow and soft focus give a dreamy light, Bloom spreads the brightest parts, Vignette darkens the corners, Split Tone tints shadows and highlights, Film Grain adds texture. Choose one effect and dose it with its sliders; apply the tool again to add another.",
            "Effetti creativi per l'immagine finale già stirata: il bagliore Orton e la messa a fuoco morbida danno una luce sognante, Bloom diffonde le parti più luminose, la vignettatura scurisce gli angoli, la tonalità divisa colora ombre e luci, la grana della pellicola aggiunge trama. Scegli un effetto e dosalo con i suoi cursori; applica di nuovo lo strumento per aggiungerne un altro.",
            "Efectos creativos para la imagen final ya estirada: el brillo Orton y el enfoque suave dan una luz de ensueño, Bloom difunde las partes más brillantes, el viñeteado oscurece las esquinas, el tono dividido tiñe sombras y luces y el grano de película añade textura. Elige un efecto y dosifícalo con sus controles; aplica de nuevo la herramienta para añadir otro.",
            "Effets créatifs pour l'image finale déjà étirée : la lueur Orton et le flou artistique donnent une lumière rêveuse, Bloom diffuse les parties les plus lumineuses, le vignettage assombrit les coins, le virage partiel teinte ombres et lumières, le grain de film ajoute de la texture. Choisissez un effet et dosez-le avec ses curseurs ; appliquez de nouveau l'outil pour en ajouter un autre.",
            "Kreative Effekte für das fertige, bereits gestreckte Bild: Orton-Glühen und Weichzeichnung geben ein traumhaftes Licht, Bloom lässt die hellsten Stellen ausstrahlen, die Vignette dunkelt die Ecken ab, die Tontrennung färbt Schatten und Lichter, Filmkorn gibt Textur. Wählen Sie einen Effekt und dosieren Sie ihn mit den Reglern; wenden Sie das Werkzeug erneut an, um einen weiteren hinzuzufügen.",
        ],
    ),
    (
        "signature_insert",
        [
            "Places your signature or logo on the image, in a corner or wherever you choose, with its own size, rotation and opacity. Use a PNG with a transparent background, as the last step before exporting.",
            "Mette la tua firma o il tuo logo sull'immagine, in un angolo o dove preferisci, con dimensione, rotazione e opacità proprie. Usa un PNG con sfondo trasparente, come ultimo passaggio prima di esportare.",
            "Coloca tu firma o logotipo en la imagen, en una esquina o donde prefieras, con su propio tamaño, rotación y opacidad. Usa un PNG con fondo transparente, como último paso antes de exportar.",
            "Place votre signature ou votre logo sur l'image, dans un coin ou à l'endroit de votre choix, avec sa taille, sa rotation et son opacité. Utilisez un PNG à fond transparent, en dernière étape avant l'exportation.",
            "Setzt Ihre Signatur oder Ihr Logo in eine Ecke oder an eine beliebige Stelle des Bildes, mit eigener Größe, Drehung und Deckkraft. Verwenden Sie ein PNG mit transparentem Hintergrund, als letzten Schritt vor dem Export.",
        ],
    ),
    (
        "convert",
        [
            "Turns all the images of the working folder, RAW files included, into a numbered sequence, the form that calibration, registration and stacking work on. Debayer here only if the frames are not going to be calibrated: darks and flats must be applied before the color conversion.",
            "Trasforma tutte le immagini della cartella di lavoro, RAW compresi, in una sequenza numerata, la forma su cui lavorano calibrazione, registrazione e stacking. Esegui qui il debayer solo se i frame non vanno calibrati: dark e flat si applicano prima della conversione a colori.",
            "Convierte todas las imágenes de la carpeta de trabajo, RAW incluidos, en una secuencia numerada, la forma con la que trabajan la calibración, el registro y el apilado. Haz aquí el debayer solo si los fotogramas no se van a calibrar: los darks y flats se aplican antes de la conversión a color.",
            "Transforme toutes les images du dossier de travail, RAW compris, en une séquence numérotée, la forme utilisée par la calibration, l'alignement et l'empilement. Ne dématricez ici que si les images ne seront pas calibrées : darks et flats s'appliquent avant la conversion en couleur.",
            "Macht aus allen Bildern des Arbeitsordners, auch RAW-Dateien, eine nummerierte Sequenz, mit der Kalibrierung, Registrierung und Stacking arbeiten. Debayern Sie hier nur, wenn die Bilder nicht kalibriert werden: Darks und Flats werden vor der Farbumwandlung angewendet.",
        ],
    ),
    (
        "apply_mask",
        [
            "Attaches a mask to the active image: the tools you use next work fully on its white parts and leave the black ones alone. Invert swaps the two. Remove Mask, in the same menu, gives the whole image back to the tools.",
            "Aggancia una maschera all'immagine attiva: gli strumenti usati dopo agiscono in pieno sulle parti bianche e lasciano stare quelle nere. L'inversione scambia le due. La voce per rimuovere la maschera, nello stesso menu, restituisce tutta l'immagine agli strumenti.",
            "Une una máscara a la imagen activa: las herramientas que uses después actúan por completo en las partes blancas y respetan las negras. La inversión intercambia ambas. La opción de quitar la máscara, en el mismo menú, devuelve toda la imagen a las herramientas.",
            "Attache un masque à l'image active : les outils utilisés ensuite agissent pleinement sur ses parties blanches et laissent les noires intactes. L'inversion échange les deux. La commande de suppression du masque, dans le même menu, rend toute l'image aux outils.",
            "Hängt eine Maske an das aktive Bild: Die danach verwendeten Werkzeuge wirken voll auf die weißen Bereiche und lassen die schwarzen unberührt. Umkehren vertauscht beide. Der Eintrag zum Entfernen der Maske im selben Menü gibt das ganze Bild wieder frei.",
        ],
    ),
];

/// The description of the tool `command` in a language.
pub fn describe(command: &str, lang: crate::l10n::Lang) -> Option<&'static str> {
    use crate::l10n::Lang;
    let (_, texts) = TOOL_GUIDE.iter().find(|(c, _)| *c == command)?;
    let lang = if lang == Lang::System { crate::l10n::current_lang() } else { lang };
    Some(texts[lang.column()])
}

/// The name the menus give to the tool `command`.
pub fn title(command: &str) -> &'static str {
    use crate::menus::{Action, MENU, leaf};
    let item = MENU.iter().find(|m| matches!(m.action, Action::Tool(c) | Action::Run(c) if c == command));
    item.map_or("", |m| leaf(m.path).trim_end_matches("..."))
}

/// That name in a language: the menu table holds some of them with their dots only.
pub fn title_in(command: &str, lang: crate::l10n::Lang) -> &'static str {
    use crate::menus::{Action, MENU, leaf};
    let plain = title(command);
    let told = crate::l10n::tr(lang, plain);
    if told != plain {
        return told;
    }
    let item = MENU.iter().find(|m| matches!(m.action, Action::Tool(c) | Action::Run(c) if c == command));
    item.map_or(plain, |m| crate::l10n::tr(lang, leaf(m.path)).trim_end_matches("..."))
}

/// The section of the guide about a tool that has more to say than one paragraph.
pub fn section(command: &str) -> Option<&'static str> {
    Some(match command {
        "astro_stretch" => "Auto Stretch",
        "ghs" => "GHS (Generalized Hyperbolic Stretch)",
        "curves" => "Curves Transformation",
        "mtf" => "Histogram Transformation",
        "asinh" => "ArcSinh Stretch",
        "star_stretch" => "Star Stretch",
        "abe" => "Auto Background Extraction (ABE)",
        "cbe" => "Catalog Background Extraction (CBE)",
        "pcc" => "Photometric Color Calibration (PCC)",
        "spcc" => "SPCC (Spectrophotometric Color Calibration)",
        "background_neutralization" => "Background Neutralization",
        "scnr" => "SCNR (Selective Color Noise Reduction)",
        "saturation" => "Saturation",
        "temperature_tint" => "Temperature & Tint",
        "magenta_correction" => "Magenta Correction",
        "selective_color" => "Selective Color Correction",
        "rcastro" => "RCAstro",
        "rar" => "Aberration Remover (RAR)",
        "linear_fit" => "Linear Fit",
        "star_recomposition" => "Star Recomposition",
        "blend" => "Image Blending",
        "debayer" => "Debayer",
        "extract_luminance" => "Extract Luminance",
        "recombine_luminance" => "Recombine Luminance",
        "perfectpalette" => "Perfect Palette Picker",
        "continuum_subtract" => "Continuum Subtraction",
        "align_views" => "Align Channels",
        "nb_rgb_stars" => "NB to RGB Stars",
        "nb_normalization" => "Narrowband Normalization",
        "clahe" => "CLAHE",
        "wavescale_hdr" => "Wavescale HDR",
        "multiscale_decomp" => "Multiscale Decomposition",
        "star_halo_removal" => "Star Halo Removal",
        "morphology" => "Morphology",
        "psf_viewer" => "Star Analysis",
        "aberration_inspector" => "Aberration Inspector",
        "platesolve" => "Plate Solving",
        "annotate" => "Image Annotator",
        "wcs_mosaic_builder" => "WCS Mosaic Builder",
        "surface_mosaic" => "Lunar & Solar Mosaic",
        "pm" => "Pixel Math",
        "crop_rotate" => "Rotate & Crop",
        "binning" => "Image Binning",
        "resample" => "Image Upscale",
        "correction_brush" => "Correction Brush",
        "blink_comparator" => "Blink Comparator",
        "fits_bundle" => "FITS Bundle Export",
        "astrospike" => "AstroSpike",
        "raw_editor" => "RawEditor (Light and Color)",
        "create_mask" | "invert_mask" => "Masks",
        "pedestal" => "Remove Pedestal",
        "header_edit" => "FITS Header Editor",
        "convert_raw_fits" => "RAW to FITS Converter",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::help_manual::MANUAL;
    use crate::menus::{Action, MENU, UiAction};

    /// What the guide says of the entries that are not a tool: the heading of their section.
    fn heading_of(action: UiAction) -> &'static str {
        use UiAction as A;
        match action {
            A::ProjectNew => "Creating a New Project",
            A::ProjectOpen => "Opening an Existing Project",
            A::ProjectSave | A::ProjectSaveAs | A::ProjectClose | A::ProjectDelete => "Working with Projects",
            A::ExtractChannels => "Extract Channels",
            A::CombineChannels => "Combine Channels",
            A::ShowHeader => "FITS Header Editor",
            A::Bundles => "Bundles and Workflows",
            A::ConvertRaw => "RAW to FITS Converter",
            A::Preprocessing => "Image Calibration",
            A::Registration => "Image Registration",
            A::Stacking => "Image Stacking",
            A::RunScript => "Scripts",
            A::PlanetStacking => "Planet Stacking",
            A::LiveStacking => "Live Stacking",
            A::RemoveMask | A::ToggleMaskOverlay => "Masks",
            A::TileGrid | A::TileVertical | A::TileHorizontal | A::CompareImages | A::ToggleWcsGrid => "View Menu",
            A::Snapshot | A::ClipboardSnapshot | A::ScriptConsole => "View Menu",
            A::PdfViewer => "PDF Viewer",
            A::ExportAnimation => "Export Animation",
            A::ExportWeb => "Export for the Web",
            A::BatchProcessing => "Batch Processing",
            A::MultiNight => "Multi-Night Stacking",
            A::SortFrames => "Sort Frames",
            A::LightCurve => "Light Curve",
            A::SolarObjects => "Asteroids and Comets",
            A::MovingObjects => "Asteroid Measurement",
            A::Period => "Period Analysis",
            A::DownloadAiComponents => "AI Components",
            A::AllCommands => "Tool Search & Discovery",
            _ => "",
        }
    }

    #[test]
    fn the_guide_describes_every_entry_of_the_menus() {
        let has = |heading: &str| MANUAL.lines().any(|l| l.trim_start_matches('#').trim_start() == heading && l.starts_with("##"));
        for item in MENU {
            let told = match item.action {
                Action::Tool(c) | Action::Run(c) => {
                    MANUAL.lines().any(|l| l.strip_prefix("@tool ") == Some(c)) && describe(c, crate::l10n::Lang::En).is_some()
                        || section(c).is_some_and(has)
                }
                Action::Ui(action) => has(heading_of(action)),
            };
            assert!(told, "the guide says nothing of {}", item.path);
        }
    }

    #[test]
    fn the_titles_follow_the_language() {
        use crate::l10n::Lang;
        assert_eq!(title_in("denoise", Lang::It), "Riduzione rumore (VST, DA3D o SOS)");
    }

    #[test]
    fn every_description_is_shown_once_and_written_in_every_language() {
        for (command, texts) in TOOL_GUIDE {
            assert!(!title(command).is_empty(), "{command} is in no menu");
            assert!(section(command).is_none(), "{command} is described twice");
            assert_eq!(MANUAL.lines().filter(|l| l.strip_prefix("@tool ") == Some(command)).count(), 1, "{command}");
            for (i, text) in texts.iter().enumerate() {
                assert!(text.ends_with('.') && !texts[..i].contains(text), "{command}: {text}");
            }
        }
    }
}

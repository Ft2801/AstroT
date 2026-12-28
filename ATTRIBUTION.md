# ATTRIBUTION

Every data artefact, bundled asset and source AstroT carries, with author, source, licence and
pinned revision. `cargo xtask assets` fails when a `data.lock` entry or a file under `assets/` has
no row here.

## Source code (behaviour, algorithms and formats)

| Origin               | Author                                                 | Source                                             | Licence          | Pinned revision |
| -------------------- | ------------------------------------------------------ | -------------------------------------------------- | ---------------- | --------------- |
| TStar                | Fabio Tempera (Ft2801)                                 | https://github.com/Ft2801/TStar                    | GPL-3.0          | sha256 e4f4eccd |
| Siril                | Cyril Richard, Vincent Hourdin and the team free-astro | https://gitlab.com/free-astro/siril                | GPL-3.0-or-later | e89421cd        |
| Seti Astro Suite Pro | Franklin Marek (Seti Astro)                            | https://github.com/setiastro/setiastrosuitepro     | GPL-3.0          | eb52f66d        |
| RapidRAW             | Timon Kach                                             | https://github.com/CyberTimon/RapidRAW             | AGPL-3.0-only    | 707a78d6        |
| VeraLux Suite        | Riccardo Paterniti                                     | https://gitlab.com/RikyPate/vera-lux-siril-scripts | GPL-3.0-or-later | gitlab master   |

Every module that carries code of another project names it in the attribution block of its own
header; the RawEditor module carries the AGPL-3.0 block of its origin as well.

## Bundled ICC profiles

Elle Stone's V4 profiles are redistributed byte for byte as Siril embeds them in
`src/core/icc_default_profiles.h`, and the Display P3 profile as Seti Astro Suite Pro carries it; the
local copies and their tone responses are documented in `crates/astrot-color/data/icc/README.md`.

| Profile                                                   | Author               | Source                                                                  | Licence      |
| --------------------------------------------------------- | -------------------- | ----------------------------------------------------------------------- | ------------ |
| `crates/astrot-color/data/icc/sRGB_elle_V4_g10.icc`       | Elle Stone           | https://github.com/ellelstone/elles_icc_profiles, as embedded by Siril  | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/sRGB_elle_V4_srgbtrc.icc`   | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/Rec2020_elle_V4_g10.icc`    | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/Rec2020_elle_V4_rec709.icc` | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/Gray_elle_V4_g10.icc`       | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/Gray_elle_V4_srgbtrc.icc`   | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/Gray_elle_V4_rec709.icc`    | Elle Stone           | same upstream profile set and Siril revision                            | CC BY-SA 3.0 |
| `crates/astrot-color/data/icc/DisplayP3.icc`              | Seti Astro Suite Pro | setiastrosuitepro `src/setiastro/saspro/legacy/resources/DisplayP3.icc` | GPL-3.0      |

## AI model bundles (downloaded at the request of the user, never distributed)

The networks are fetched by the `models` command from the project release endpoint or the pinned
mirror named in the manifest, and verified against the pinned size and SHA-256 of
`crates/astrot-net/src/models.rs`. They are not part of the repository, are not covered by the
licence of AstroT, and each remains under the terms its own project states. See `docs/models.md`.

| Bundle     | Files and versions                                                                       | Author / project                                                                      | Source                                                                                     | Licence                                           |
| ---------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ------------------------------------------------- |
| `graxpert` | background 1.0.1, denoise 3.0.2, object deconvolution 1.0.1, stellar deconvolution 1.0.0 | GraXpert, initiated by Frank Sackenheim, developed by Steffen Hirtle and contributors | https://github.com/Steffenhir/GraXpert, models `jromanghf/graxpert-models` on Hugging Face | CC BY-NC-SA 4.0 (networks), GPL-3.0 (application) |
| `rar`      | aberration remover 2.5.0                                                                 | Riccardo Alberghi                                                                     | https://github.com/riccardoalberghi/abberation_models                                      | CC BY-NC-SA 4.0                                   |

## External programs (invoked on request, never redistributed)

These programs are not bundled and remain under their own licences. AstroT only starts the
executable the user configured or that it finds in the usual install folders, or downloads the ASTAP star database at the user's request:

| Program              | Role in AstroT                                                                                                              | Project                                        |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- |
| ASTAP                | Alternative plate solver; `download_astap` fetches the D50 star database                                                    | https://www.hnsky.org/astap.htm                |
| GraXpert             | Background extraction and AI denoise                                                                                        | https://github.com/Steffenhir/GraXpert         |
| StarNet++            | Star removal                                                                                                                | https://sourceforge.net/projects/starnet       |
| RCAstro CLI          | BlurXTerminator, StarXTerminator and NoiseXTerminator                                                                       | https://www.rc-astro.com                       |
| Local astrometry.net | Optional local/blind plate solving through `solve-field`                                                                    | https://astrometry.net                         |
| Seti Astro Suite Pro | Runs Cosmic Clarity: its unmodified package ships in the Python runtime and installs its AI runtime and models on first use | https://github.com/setiastro/setiastrosuitepro |

## Online sky surveys (downloaded on request, never redistributed)

Catalog Background Extraction and `hips_fetch` download the field of the image from the HiPS service
of the CDS, Strasbourg (https://alasky.cds.unistra.fr). The images keep the terms of their authors:

| Survey                               | Author                                                | Terms                                          |
| ------------------------------------ | ----------------------------------------------------- | ---------------------------------------------- |
| DSS2                                 | Digitized Sky Survey, STScI/NASA, healpixed by CDS    | https://archive.stsci.edu/dss/copyright.html   |
| Northern Sky Narrowband Survey DR0.2 | Stefan Ziegenbalg (http://www.simg.de/nebulae3/dr0_2) | CC BY-NC-SA 4.0                                |
| Pan-STARRS DR1                       | PS1 Science Consortium                                | https://outerspace.stsci.edu/display/PANSTARRS |
| unWISE                               | D. Lang, from the WISE data of NASA/IPAC              | http://unwise.me                               |

## Online star spectra (downloaded on request, never redistributed)

Narrowband Extraction and `gaia_library` download the sampled XP spectra of Gaia DR3 from the TAP
service of the GAVO data center, Heidelberg (https://dc.g-vo.org). The data come from the European
Space Agency mission Gaia (https://www.cosmos.esa.int/gaia), processed by the Gaia Data Processing
and Analysis Consortium (DPAC).

## Runtime data (`data/`, pinned by `data.lock`)

Release packages carry these files in their `data/` folder for offline use. `cargo xtask data`
(`scripts/fetch_data.py`) fetches the same revisions and verifies their SHA-256 into
`~/.cache/astrot-data`, one of the runtime lookup locations. The generated `README.txt` of a data
directory points back here for provenance and licences.

| Artefact (path in the data dir)   | Author / origin                                                                                                          | Source                                                                           | Licence                               |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------- | ------------------------------------- |
| `messier.csv`                     | Siril annotation catalogue                                                                                               | siril `data/messier.csv` @ e89421cd                                              | GPL-3.0-or-later (Siril distribution) |
| `ngc.csv`                         | Siril annotation catalogue                                                                                               | siril `data/ngc.csv` @ e89421cd                                                  | GPL-3.0-or-later (Siril distribution) |
| `ic.csv`                          | Siril annotation catalogue                                                                                               | siril `data/ic.csv` @ e89421cd                                                   | GPL-3.0-or-later (Siril distribution) |
| `ldn.csv`                         | Siril annotation catalogue (Lynds dark nebulae)                                                                          | siril `data/ldn.csv` @ e89421cd                                                  | GPL-3.0-or-later (Siril distribution) |
| `sh2.csv`                         | Siril annotation catalogue (Sharpless)                                                                                   | siril `data/sh2.csv` @ e89421cd                                                  | GPL-3.0-or-later (Siril distribution) |
| `stars.csv`                       | Siril annotation catalogue (named stars)                                                                                 | siril `data/stars.csv` @ e89421cd                                                | GPL-3.0-or-later (Siril distribution) |
| `constellations.csv`              | Siril constellation lines                                                                                                | siril `data/constellations.csv` @ e89421cd                                       | GPL-3.0-or-later (Siril distribution) |
| `constellationsnames.csv`         | Siril constellation names                                                                                                | siril `data/constellationsnames.csv` @ e89421cd                                  | GPL-3.0-or-later (Siril distribution) |
| `spcc-database`                   | Siril SPCC database (filters, sensors, white references; community contributed)                                          | https://gitlab.com/free-astro/siril-spcc-database @ 87af70a9                     | GPL-3.0                               |
| `sample_data.fits`                | Seti Astro Suite Pro spectral-reference table, with Pickles and SWIRE SED components                                     | setiastrosuitepro `src/setiastro/data/SASP_data.fits` @ eb52f66d                 | GPL-3.0                               |
| `pgc_bright.csv`                  | TStar annotation catalogue: bright PGC galaxies with minor axis and position angle (the ellipses of the annotation tool) | TStar `data/pgc.csv` @ abb0b5bd                                                  | GPL-3.0                               |
| `celestial/celestial_catalog.csv` | Seti Astro Suite Pro object catalogue (finder chart, WIMI)                                                               | setiastrosuitepro `src/setiastro/data/catalogs/celestial_catalog.csv` @ eb52f66d | GPL-3.0                               |
| `celestial/astrobin_filters.csv`  | Seti Astro Suite Pro filter list                                                                                         | setiastrosuitepro `src/setiastro/data/catalogs/astrobin_filters.csv` @ eb52f66d  | GPL-3.0                               |

## Bundled assets (`assets/`)

| Asset                                                                                                                                                          | Author                            | Source                                                                                                                                                                      | Licence |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| `assets/icons/adapt.png`                                                                                                                                       | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ADAPT` inline SVG), rasterised with rsvg-convert                                                                                                      | GPL-3.0 |
| `assets/icons/astrometry.png`                                                                                                                                  | Fabio Tempera (TStar)             | TStar `src/images/astrometry.svg`, rasterised with rsvg-convert                                                                                                             | GPL-3.0 |
| `assets/icons/burn.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/images/burn.svg`, rasterised with rsvg-convert                                                                                                                   | GPL-3.0 |
| `assets/icons/color_management.png`                                                                                                                            | Fabio Tempera (TStar)             | TStar `src/images/color_management.svg`, rasterised with rsvg-convert                                                                                                       | GPL-3.0 |
| `assets/icons/crop.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`CROP` inline SVG), rasterised with rsvg-convert                                                                                                       | GPL-3.0 |
| `assets/icons/false_color.png`                                                                                                                                 | Fabio Tempera (TStar)             | TStar `src/images/false-color.svg`, rasterised with rsvg-convert                                                                                                            | GPL-3.0 |
| `assets/icons/fit_screen.png`                                                                                                                                  | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`FIT_SCREEN` inline SVG), rasterised with rsvg-convert                                                                                                 | GPL-3.0 |
| `assets/icons/flip_horiz.png`                                                                                                                                  | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`FLIP_HORIZ` inline SVG), rasterised with rsvg-convert                                                                                                 | GPL-3.0 |
| `assets/icons/flip_vert.png`                                                                                                                                   | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`FLIP_VERT` inline SVG), rasterised with rsvg-convert                                                                                                  | GPL-3.0 |
| `assets/icons/help.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/images/help.svg`, rasterised with rsvg-convert                                                                                                                   | GPL-3.0 |
| `assets/icons/home.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/images/home.svg`, rasterised with rsvg-convert                                                                                                                   | GPL-3.0 |
| `assets/icons/info.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/images/info.svg`, rasterised with rsvg-convert                                                                                                                   | GPL-3.0 |
| `assets/icons/invert.png`                                                                                                                                      | Fabio Tempera (TStar)             | TStar `src/images/invert.svg`, rasterised with rsvg-convert                                                                                                                 | GPL-3.0 |
| `assets/icons/linked.png`                                                                                                                                      | Fabio Tempera (TStar)             | TStar `src/images/linked.svg`, rasterised with rsvg-convert                                                                                                                 | GPL-3.0 |
| `assets/icons/redo.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`REDO` inline SVG), rasterised with rsvg-convert                                                                                                       | GPL-3.0 |
| `assets/icons/refresh.png`                                                                                                                                     | Fabio Tempera (TStar)             | TStar `src/images/refresh.svg`, rasterised with rsvg-convert                                                                                                                | GPL-3.0 |
| `assets/icons/resize.png`                                                                                                                                      | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`RESIZE` inline SVG), rasterised with rsvg-convert                                                                                                     | GPL-3.0 |
| `assets/icons/rotate_left.png`                                                                                                                                 | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ROTATE_LEFT` inline SVG), rasterised with rsvg-convert                                                                                                | GPL-3.0 |
| `assets/icons/rotate_right.png`                                                                                                                                | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ROTATE_RIGHT` inline SVG), rasterised with rsvg-convert                                                                                               | GPL-3.0 |
| `assets/icons/undo.png`                                                                                                                                        | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`UNDO` inline SVG), rasterised with rsvg-convert                                                                                                       | GPL-3.0 |
| `assets/icons/unlinked.png`                                                                                                                                    | Fabio Tempera (TStar)             | TStar `src/images/unlinked.svg`, rasterised with rsvg-convert                                                                                                               | GPL-3.0 |
| `assets/icons/win_close.png`                                                                                                                                   | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`WIN_CLOSE` inline SVG), rasterised with rsvg-convert                                                                                                  | GPL-3.0 |
| `assets/icons/win_maximize.png`                                                                                                                                | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`WIN_MAXIMIZE` inline SVG), rasterised with rsvg-convert                                                                                               | GPL-3.0 |
| `assets/icons/win_restore.png`                                                                                                                                 | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`WIN_RESTORE` inline SVG), rasterised with rsvg-convert                                                                                                | GPL-3.0 |
| `assets/icons/win_shade.png`                                                                                                                                   | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`WIN_SHADE` inline SVG), rasterised with rsvg-convert                                                                                                  | GPL-3.0 |
| `assets/icons/win_unshade.png`                                                                                                                                 | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`WIN_UNSHADE` inline SVG), rasterised with rsvg-convert                                                                                                | GPL-3.0 |
| `assets/icons/zoom_100.png`                                                                                                                                    | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ZOOM_100` inline SVG), rasterised with rsvg-convert                                                                                                   | GPL-3.0 |
| `assets/icons/zoom_in.png`                                                                                                                                     | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ZOOM_IN` inline SVG), rasterised with rsvg-convert                                                                                                    | GPL-3.0 |
| `assets/icons/zoom_out.png`                                                                                                                                    | Fabio Tempera (TStar)             | TStar `src/Icons.h` (`ZOOM_OUT` inline SVG), rasterised with rsvg-convert                                                                                                   | GPL-3.0 |
| `assets/images/logo.png`                                                                                                                                       | Fabio Tempera (AstroT)            | AstroT `logo.png` (application icon, splash logo, installer bitmaps; sizes in `assets/icons/app/`)                                                                          | GPL-3.0 |
| `assets/icons/app/logo_16.png`, `assets/icons/app/logo_24.png`, `assets/icons/app/logo_32.png`, `assets/icons/app/logo_48.png`, `assets/icons/app/logo_64.png` | Fabio Tempera (AstroT)            | AstroT `assets/images/logo.png` rendered at 16..64 px by `packaging/scripts/make_assets.py`                                                                                 | GPL-3.0 |
| `assets/icons/app/logo_128.png`, `assets/icons/app/logo_256.png`                                                                                               | Fabio Tempera (AstroT)            | AstroT `assets/images/logo.png` rendered at 128 and 256 px by `packaging/scripts/make_assets.py`                                                                            | GPL-3.0 |
| `assets/logo-svg/logo_ui.svg`, `assets/logo-svg/logo.svg`                                                                                                      | Fabio Tempera (AstroT)            | AstroT logo sources supplied by the author (October 2026)                                                                                                                   | GPL-3.0 |
| `assets/images/logo_ui.png`                                                                                                                                    | Fabio Tempera (AstroT)            | AstroT `assets/logo-svg/logo_ui.svg` rendered at 736x835 px, the logo of the README                                                                                         | GPL-3.0 |
| `assets/images/splash_pleiades.png`                                                                                                                            | Fabio Tempera (AstroT)            | Photograph of the Pleiades supplied by the author (December 2026), behind the splash screen                                                                                 | GPL-3.0 |
| `assets/Logo_AstroT.af`                                                                                                                                        | Fabio Tempera (AstroT)            | AstroT logo design source (Affinity) supplied by the author (November 2026)                                                                                                 | GPL-3.0 |
| `assets/fonts/SpaceGrotesk-Regular.ttf`                                                                                                                        | The Space Grotesk Project Authors | Google Fonts, Space Grotesk weight 400 (<https://fonts.google.com/specimen/Space+Grotesk>), UI typeface; licence in `assets/fonts/OFL.txt`                                  | OFL-1.1 |
| `assets/fonts/SpaceGrotesk-Variable.ttf`                                                                                                                       | The Space Grotesk Project Authors | Google Fonts, Space Grotesk variable, weights 300 to 700 (<https://fonts.google.com/specimen/Space+Grotesk>), texts of the splash screen; licence in `assets/fonts/OFL.txt` | OFL-1.1 |

The platform icons and installer pictures under `packaging/assets/` are generated from
`assets/images/logo.png` and the Space Grotesk typeface by `packaging/scripts/make_assets.py`;
their sources and licences are the rows above.

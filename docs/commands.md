<!-- prettier-ignore-start -->

# Command Reference

Every command of the engine, as the console, the scripts (`.ssf`, `.tss`) and `astrot-cli` run it. Parameters in `[brackets]` are optional, `{a | b}` is a choice. `help <command>` prints the same usage in the application.

This file is generated from the command registry: run `ASTROT_BLESS=1 cargo test -p astrot-engine --lib command_reference` after changing a command.

378 commands.

## aavso_batch

```text
aavso_batch add -starid=NAME [-kname=] [-kmag=] [-filter=V] [-airmass=] [-jd=] | list | remove -index=i,j | clear | export -obscode=XXX -out=file.txt
```

AAVSO submission of the Magnitude Tool: the last measurement as AAVSO rows, a batch per target, an AAVSO Extended file

## aavso_export

```text
aavso_export lightcurve [-target=name] -ra=deg -dec=deg [-obscode=XXX] [-filter=CV] [-chart=id] [-kname=name] [-kmag=mag] [-out=file]
```

Export a light curve in the AAVSO Extended file format

## abe

```text
abe [-degree=0..6] [-samples=n] [-down=n] [-patch=n] [-rbf[=0|1]] [-smooth=x] [-normalize=0|1] [-showbg] [-exclude=x,y,...;...]
```

AstroT Automatic Background Extraction: polynomial and radial model through the dimmest patches, outside the exclusion areas

Needs a loaded image.

## aberration_inspector

```text
aberration_inspector [-grid=3] [-crop=256]
```

Aberration Inspector: the stars and the mean FWHM of every region of the grid, corners, edges and centre

Needs a loaded image.

## addmax

```text
addmax filename
```

Keep the brightest pixel of the loaded image and another image

Needs a loaded image.

## addwcs

```text
addwcs [filename [-flip]]
```

Pipeline addwcs: copy the solution of another file, or remove the solution of the image

Needs a loaded image.

## align_channels

```text
align_channels [-ref=0|1|2]
```

AstroT Align Channels: the two channels that are not the reference registered against it

Needs a loaded image.

## align_views

```text
align_views reference [-rotation=1] [-scale=0] [-sigma=4]
```

AstroT Align Channels: registers the image against a reference image and warps it onto it

Also: `alignpsf`, `aligndft`, `alinglobal`.

## alignkombat

```text
alignkombat sequencename [-trans=shift|similarity|affine|homography] [-2pass]
```

A-Kombat pipeline: registration with the requested transformation followed by stacking, through the Pipeline engines

## annotate

```text
annotate [-grid=on|off] [-grid_step=deg] [-compass=on|off] [-scalebar=off|auto|arcsec] [-reticle=on|off] [-font=f] [-out=file]
```

AstroT Image Annotator: burn the catalogue labels, the grid, the compass and the scale bar into the frame at its own resolution

Also: `annotator`, `draw_annotations`. Needs a loaded image.

## annotate_objects

```text
annotate_objects [-catalog=messier,ngc,ic,ldn,sh2,pgc,stars,constellations|all] [-dir=data folder]
```

The catalogue objects of the Annotation Tool, merged and drawn over the image

Needs a loaded image.

## apply_mask

```text
apply_mask [-invert]
```

Multiply the image by its mask

Needs a loaded image.

## asinh

```text
asinh [-human] stretch [offset] [-clipmode=] | asinh -stretch=beta
```

Arcsinh stretch (the one logarithmic-hyperbolic stretch of the suite)

Also: `arcsinh`, `asinhstretch`, `arcsinhstretch`. Needs a loaded image.

## astrobin_export

```text
astrobin_export -dir=folder [-files=a.fit,b.fit] [-out=acquisitions.csv] [-fnumber=] [-darks=] [-flats=] [-flatdarks=] [-bias=] [-bortle=] [-sqm=] [-fwhm=] [-filters=Name=ID,...] [-noon]
```

AstroBin Exporter: the light frames grouped by night, filter and exposure into the acquisition CSV of AstroBin

Also: `astrobin_exporter`.

## astrometric_distortion

```text
astrometric_distortion [-grid=10] [-amplify=60]
```

Image Peeker: the SIP distortion grid, the star residuals and their histogram

Needs a loaded image.

## astrospike

```text
astrospike [-threshold=1..100] [-star_amount=] [-min_star_size=] [-max_star_size=] [-add_star=x,y] [-erase_star=x,y] [-star_size=] [-erase_radius=] [-quantity=] [-length=] [-global_scale=] [-angle=] [-intensity=] [-spike_width=] [-color_saturation=] [-hue_shift=] [-secondary_intensity=] [-secondary_length=] [-secondary_offset=] [-soft_flare_intensity=] [-soft_flare_size=] [-halo=on|off] [-halo_intensity=] [-halo_scale=] [-halo_width=] [-halo_blur=] [-halo_saturation=] [-rainbow=on|off] [-rainbow_spikes=on|off] [-rainbow_intensity=] [-rainbow_frequency=] [-rainbow_length=]
```

AstroT AstroSpike: detect the stars and draw diffraction spikes, glow, halo and rainbow over the image

Also: `spikes`, `diffraction`. Needs a loaded image.

## autoghs

```text
autoghs [-linked] shadows_clipping amount [-b=] [-lp=] [-hp=] [-clipmode=]
```

Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image

Needs a loaded image.

## autostack

```text
autostack <project>
```

Run the whole pipeline of a project: calibrate, register and stack

## autostretch

```text
autostretch [-linked] [shadowsclip [targetbg]]
```

Automatic histogram stretch (STF method)

Also: `auto_stretch`, `stf`. Needs a loaded image.

## background_neutralization

```text
background_neutralization [-left=0] [-top=0] [-width=0] [-height=0] [-find] [-box=50] [-margin=100] [-sample=mean|median] [-mode=offset|pivot] [-pedestal]
```

AstroT Background Neutralization: the means of the rectangle become the grey of the image

Needs a loaded image.

## bake_display_stretch

```text
bake_display_stretch [-target=] [-sigma=] [-linked] [-noblackclip] [-bits=12|24]
```

Bake the display stretch into the pixels

Also: `display_stretch`. Needs a loaded image.

## banding_reduction

```text
banding_reduction [-amount=1] [-noprotect] [-sigma=3] [-axis=h] [-channels=1,2,3]
```

Banding Blaster: subtract the row (or column) medians of every channel from the global median

Needs a loaded image.

## batch_rename

```text
batch_rename -pattern=<template> [-folder=] [-mask=] [-dest=] [-start=] [-lower] [-slug] [-noext] [-apply]
```

Rename FITS files from their header keywords (`{KEY}`, `{KEY:fmt}`, `{#03}`, `{ext}`, filters after a pipe)

## bg

```text
bg
```

Background level of each channel (median, on the selection if any)

Needs a loaded image.

## bgnoise

```text
bgnoise
```

Background noise of each channel with its SNR (CFITSIO FnNoise1)

Also: `noiseest`. Needs a loaded image.

## binning

```text
binning [factor]
```

Binning (mean of each block in double precision)

Needs a loaded image.

## binxy

```text
binxy coefficient [-sum]
```

Software binning

Also: `bin`. Needs a loaded image.

## blend

```text
blend -with=file [-mode=normal|multiply|screen|overlay|add|subtract|difference|softlight|hardlight] [-opacity=1] [-low=0] [-high=1] [-feather=0] [-channel=all]
```

AstroT Image Blending: blend modes with intensity range mask

Also: `image_blend`, `image_combine`. Needs a loaded image.

## blink

```text
blink [file1 file2 ...]
```

Blink-table comparator: per-file stats of the listed frames or of the working folder

## blink_comparator

```text
blink_comparator second_image [-mode=difference|absdiff|ratio] [-gain=1]
```

AstroT Blink Comparator: difference, absolute difference or ratio with a second image

Needs a loaded image.

## boxselect

```text
boxselect [-clear] [x y width height]
```

Show, set or clear the selection used by stat, bg, entropy, crop, fill

Needs a loaded image.

## burn_display

```text
burn_display [-mode=linear|autostretch|histogram|arcsinh|sqrt|log] [-target=] [-linked] [-inverted] [-falsecolor] [-channel=rgb|r|g|b] [-table]
```

Burn the display view into the pixels

Needs a loaded image.

## calibrate

```text
calibrate sequencename [-bias=filename|=level] [-dark=filename] [-flat=filename] [-cc=dark [siglo sighi] || -cc=bpm bpmfile] [-cfa] [-debayer] [-fix_xtrans] [-equalize_cfa] [-opt[=exp]] [-all] [-prefix=] [-fitseq]
```

Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)

## calibrate_single

```text
calibrate_single imagename [-bias=filename|=level] [-dark=filename] [-flat=filename] [-cc=dark [siglo sighi] || -cc=bpm bpmfile] [-cfa] [-debayer] [-fix_xtrans] [-equalize_cfa] [-opt[=exp]] [-prefix=]
```

Calibrate one image with the preprocessing

## capabilities

```text
capabilities
```

Print what this build can do: version, threads, memory and file formats

## catalog_query

```text
catalog_query -catalog=gaia|gaiadr3|apass|nomad|tycho2|bsc|ppmxl|gcvs|vsx|varisum|pgc|hyperleda|simbad -ra=deg -dec=deg [-radius=30] [-limitmag=] [-max=3000] [-out=file.csv]
```

Query SIMBAD, VizieR or Gaia through TAP around a position, with the columns of Pipeline's catalogue interface

Also: `online_catalog`.

## catalog_search

```text
catalog_search -catalog=messier|ngc|ic|ldn|sh2|stars|constellations|constellationsnames|pgc|celestial|all [-name=text] [-ra=deg -dec=deg -radius=arcmin] [-mag=limit] [-max=50] [-out=file.csv] [-dir=data folder]
```

Search the bundled offline catalogues (deep-sky and stellar lists) by name or around a position

Also: `catalog_lookup`.

## catalogue_export

```text
catalogue_export -name=<object> [-format=png|jpg|tif|fit] -master=<dir> [-messier=] [-ngc=] [-ic=] [-caldwell=]
```

Astro Catalogue Viewer exporter: save the image in the folder of its catalogue (M, NGC, IC, Caldwell, master)

Also: `acv_export`. Needs a loaded image.

## catmag

```text
catmag [reftemp] [dtemp]
```

Pipeline catmag: the mean magnitude offset between the frame and the catalogue, filtered by the reference temperature

Needs a loaded image.

## catquery

```text
catquery [limit_magnitude] [-cat=] [-ra=] [-dec=] [-radius=] [-obscode=] [-out=filename]
```

Pipeline catquery: query a catalogue around a position and save the result to a CSV file

## catsearch

```text
catsearch name
```

Pipeline catsearch: catalog search

## cbe

```text
cbe [-reference=<file>|-survey=<hips>] [-smoothing=<16..1024>] [-gradient] [-protect_stars=on|off] [-flip_h=on|off] [-flip_v=on|off] [-rotate=<deg>]
```

AstroT Catalog Background Extraction: subtract the gradient measured against an aligned survey reference

Also: `catalog_background_extraction`, `catalogbg`. Needs a loaded image.

## ccm

```text
ccm m00 m01 m02 m10 m11 m12 m20 m21 m22 [gamma]
```

Apply a 3x3 colour conversion matrix to an RGB image, then the power 1/gamma

Needs a loaded image.

## cd

```text
cd directory
```

Set the working directory

## cdg

```text
cdg
```

Print the centre of gravity of the bright pixels of the image

Needs a loaded image.

## check_updates

```text
check_updates
```

Ask the release feed of the project whether a newer version exists and return its notes and the package of this platform

Also: `update_check`.

## checkpoint_save

```text
checkpoint_save [-name=<label>]
```

checkpoint: a named copy of the image kept inside the project

Needs a loaded image.

## clahe

```text
clahe [-js] [-opacity=0..100] clip_limit tileSize
```

Adaptive histogram equalisation: on the lightness of the Lab planes of a colour image

Needs a loaded image.

## classical_denoise

```text
classical_denoise [-method=tv|nlmeans|bilateral|gaussian|median|wavelet] [-allchannels] [-weight=] [-iters=] [-h=] [-patch=] [-dist=] [-d=] [-sigmacolor=] [-sigmaspace=] [-sigma=] [-size=] [-wavelet=db1|db2|db4|db8|sym4|sym8|coif1|bior1.3] [-wmode=soft|hard] [-strength=1]
```

convo/deconvo: TV Chambolle, non-local means, bilateral, Gaussian, median or wavelet denoising, on L* or per channel

Also: `tv_denoise`. Needs a loaded image.

## clear

```text
clear
```

Clear the log of the console

## clear_mask

```text
clear_mask
```

Remove the mask of the loaded image

## clearstar

```text
clearstar
```

Pipeline clearstar: forget the star list of the loaded image

## close

```text
close
```

Close the current image

## conesearch

```text
conesearch [limit_magnitude] [-cat=] [-phot] [-obscode=] [-tag={on|off}] [-log={on|off}] [-trix=] [-out=]
```

Pipeline conesearch: cone search

Needs a loaded image.

## continuum_pipeline

```text
continuum_pipeline continuum_file [-q=0.8] [-threshold=5] [-nonlinear] [-target=0.25] [-curves=0.5]
```

AstroT Continuum Subtraction: neutralise, match red to green, balance by the stars, R - Q (G - median)

Needs a loaded image.

## continuum_subtract

```text
continuum_subtract continuum_file [-factors=r,g,b]
```

AstroT Continuum Subtraction (scripting form): x - continuum x factor

Needs a loaded image.

## convert

```text
convert basename [-start=index] [-out=]
```

Convert the images of the working directory (FITS, XISF, TIFF, PNG) to a FITS sequence

## convert_raw_fits

```text
convert_raw_fits file... [-outdir=dir] [-format=fits|xisf|tiff] [-bits=32] [-debayer=1]
```

AstroT Convert RAW Files to FITS: a list of RAW, FITS or TIFF files written as FITS, XISF or TIFF, 16 or 32 bits

## convertall

```text
convertall <pattern> [--out=<dir>]
```

Convert every raw frame the pattern names into one sequence

## convertraw

```text
convertraw basename [-debayer] [-fitseq] [-ser] [-start=index] [-out=]
```

Pipeline convertraw: RAW conversion

## convo

```text
convo [-radius=f] [-kurtosis=f] [-aspect=f] [-rotation=f]
```

Convo: convolution with the built-in elliptical Gaussian PSF

Needs a loaded image.

## copy_astrometry

```text
copy_astrometry -from=<file> [-nosip]
```

Copy the astrometric solution (WCS cards) of another image onto the loaded image

Needs a loaded image.

## correction_brush

```text
correction_brush -x= -y= [-radius=12] [-feather=0.5] [-opacity=1] [-channels=rgb] [-method=contentaware|standard]
```

AstroT Correction Brush: fill a blemish with a median of nearby patches or a content aware patch

Also: `heal`, `blemish`. Needs a loaded image.

## cosme

```text
cosme [filename.lst] [-list=file] [-cfa] | cosme [-hot=sigma] [-cold=sigma]
```

Cosmetic correction: a defect list, or the automatic hot and cold pixels of the frame

Also: `cosmeticcorr`, `cosmetic`. Needs a loaded image.

## cosme_cfa

```text
cosme_cfa [filename.lst]
```

Cosmetic correction of an undebayered CFA image from a defect list (same-colour neighbours)

Needs a loaded image.

## cosmic_clarity

```text
cosmic_clarity [-mode=sharpen|denoise|both|superres|satellite] [-sharpenmode=Both] [-psf=3] [-stellar=0.5] [-nonstellar=0.5] [-luma=0.5] [-color=0.5] [-denoisemode=full|luminance] [-scale=2x|3x|4x] [-satmode=full|luminance] [-sensitivity=0.1] [-noclip] [-cpu]
```

AstroT Cosmic Clarity: sharpening, denoising or super-resolution by the Cosmic Clarity models

Needs a loaded image.

## create_mask

```text
create_mask [-lo=0] [-hi=1] [-smooth=0.05] [-soft] [-invert]
```

Cut a mask out of a band of luminance

Needs a loaded image.

## crop

```text
crop x y width height [-frame=bottomup|topdown]
```

Crop (Pipeline frame: y from the top of Pipeline's bottom-up display)

Needs a loaded image.

## crop_rotate

```text
crop_rotate [-left=] [-top=] [-width=] [-height=] [-angle=]
```

Crop and rotate (AstroT CropRotate)

Needs a loaded image.

## curves

```text
curves -points=x1,y1,x2,y2[,...] [-channels=rgb|l|c] [-interp=spline|akima]
```

AstroT Curves Transformation: natural cubic spline through the control points

Needs a loaded image.

## ddp

```text
ddp level coeff sigma
```

Divide the image by a blurred copy of itself: the DDP background flattening stretch

Needs a loaded image.

## debayer

```text
debayer [sequence] [-pattern=auto|detect|RGGB|BGGR|GBRG|GRBG] [-method=edge|bilinear|superpixel|rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse]
```

Demosaic a loaded CFA image or AstroT-style sequence; auto prefers a recognized Bayer/X-Trans header, falls back to Bayer scoring, and routes X-Trans to Pipeline's default one-pass Markesteijn method.

## deconv

```text
deconv [-method=gaussian|rl|sb|wiener|vancittert] [-iters=n] [-sigma=f]
```

Deconvolution: Richardson-Lucy, Split Bregman, Wiener or Van Cittert on the image or through its PSF

Also: `deconvolution`, `rl`, `sb`, `wiener`, `vancittert`. Needs a loaded image.

## denoise

```text
denoise [-nocosmetic] [-mod=m] [ -vst | -da3d | -sos=n [-rho=r] ] [-indep]
```

Pipeline NL-Bayes denoise with the SOS iterations, the Anscombe VST, the independent channel mode and the DA3D final stage

Needs a loaded image.

## derotate

```text
derotate -cx=X -cy=Y -r=R [-dlon=deg] [-pole=deg] [-sublat=deg] [-border=0]
```

planetary derotation: turn a planet or lunar disc about its own axis by a longitude shift

Needs a loaded image.

## detect_streaks

```text
detect_streaks [-bright] [length]
```

Pipeline detect_streaks: the satellite trails of the frame, their photometry and the .streaks CSV

Needs a loaded image.

## disto

```text
disto [clear]
```

Pipeline disto: the distortion of the astrometric solution of the image

Needs a loaded image.

## dither_analysis

```text
dither_analysis <sequence.seq|file.sasd> [-out=report.txt] [-frames]
```

Dither analysis of a registered sequence: where the centre of every frame went, the size of the steps, meridian flips, walking noise and clusters

Also: `dithering_analysis`.

## download_astap

```text
download_astap
```

AstroT Settings downloader: download the ASTAP D50 star database installer for this platform and launch it

## download_models

```text
download_models [-dest=dir]
```

AstroT Settings downloader: download and install the Cosmic Clarity AI4 model archive into the models directory

## download_rar

```text
download_rar
```

AstroT RAR dialog downloader: download the pinned aberration remover ONNX model into the model store

## download_update

```text
download_update [-dest=dir] [-install]
```

Download the package of the latest release, verify it against the published checksum and optionally start its installer

Also: `update_download`.

## dumpheader

```text
dumpheader
```

Print the FITS header

Needs a loaded image.

## dynpsf

```text
dynpsf [-x=px] [-y=px] [-radius=7]
```

Dynamic PSF: the PSF fit of the star picked on the image (the fit of psf on the box around it)

Also: `pickstar`. Needs a loaded image.

## entropy

```text
entropy
```

Entropy of the image (or of the selection)

Needs a loaded image.

## epf

```text
epf [-guided] [-d=diameter] [-si=sigma] [-ss=sigma] [-mod=modulation] [-guideimage=file]
```

Edge preserving filter: a guided filter with -guided, a bilateral one without

Needs a loaded image.

## eqcrop

```text
eqcrop ra1 dec1 ra2 dec2 [ { -marginpx= | -marginasec= } ] [-minsize=]
```

Pipeline eqcrop: crop the rectangle the two equatorial corners describe

Needs a loaded image.

## exit

```text
exit
```

Ask the front end to stop, and stop the script on this line

## exportfits

```text
exportfits [-file=name] [-format=u8|u16|f32|f64]
```

export through the verified FITS writer

Needs a loaded image.

## extract

```text
extract NbPlans
```

Save the NbPlans planes of the B3-spline wavelet transform as layer00 to layerNN

Needs a loaded image.

## extract_green

```text
extract_Green
```

Save the green channel of a CFA image (mean of the two green samples of each cell) as Green_<name>

Needs a loaded image.

## extract_ha

```text
extract_Ha [-upscale]
```

Save the red (H-alpha) samples of a CFA image as Ha_<name> (half size)

Needs a loaded image.

## extract_haoiii

```text
extract_HaOIII [-resample=]
```

Save Ha_<name> (red samples) and OIII_<name> (green and scaled blue samples, interpolated at red sites) from a CFA image

Needs a loaded image.

## extract_luminance

```text
extract_luminance [-method=rec709|rec601|rec2020|average|max|median|snr|custom] [-weights=r,g,b] [-noise=r,g,b]
```

AstroT Extract Luminance: replaces the image by its luminance

Also: `extractlum`, `extract_lum`, `rgb_to_mono`, `grayscale`, `monochrome`. Needs a loaded image.

## fdiv

```text
fdiv filename scalar
```

Divide the loaded image by an image and multiply by a scalar

Needs a loaded image.

## ffill

```text
ffill value [x y width height]
```

Fill a rectangle and its point reflection through the centre with a value (ADU)

Needs a loaded image.

## fftd

```text
fftd modulus phase
```

Pipeline fftd: the Fourier transform of the image, as its modulus and its phase

Needs a loaded image.

## ffti

```text
ffti modulus phase
```

Pipeline ffti: the image the modulus and the phase of a transform come back to

Needs a loaded image.

## field_rotation

```text
field_rotation [-lat=45] {-az=0 -alt=45 | -ra=deg -dec=deg [-lon=deg] [-date=iso]} [-exposure=600] [-sw=36] [-sh=24] [-pitch=3.76] [-maxpix=1]
```

Field rotation of an alt-azimuth mount and the longest exposure its corners survive

## fill

```text
fill value [x y width height]
```

Fill the image or an area with a value (0 to 65535)

Needs a loaded image.

## find_cosme

```text
find_cosme cold_sigma hot_sigma
```

Detect and correct cold and hot pixels (sigma factors of the average deviation)

Needs a loaded image.

## find_cosme_cfa

```text
find_cosme_cfa cold_sigma hot_sigma
```

find_cosme on an undebayered CFA image (same-colour neighbours)

Needs a loaded image.

## find_hot

```text
find_hot filename cold_sigma hot_sigma
```

Write the list of cold and hot pixels of a mono master dark to filename.lst

Needs a loaded image.

## findcompstars

```text
findcompstars star_name [-narrow|-wide] [-catalog={nomad|apass}] [-dvmag=3] [-dbv=0.5] [-emag=0.03] [-out=nina_file.csv]
```

Pipeline findcompstars: comparison stars

Also: `compstars`. Needs a loaded image.

## findstar

```text
findstar [-out=] [-layer=] [-maxstars=]
```

Detect stars (Pipeline peaker + PSF fits); -out= writes the star list

Needs a loaded image.

## fits_bundle

```text
fits_bundle -out=<file.fit> <file> [<file> ...] [-separate] [-format=f32|f64|u16|u8]
```

Export several images into one multi-extension FITS bundle, optionally with one file each

Also: `export_fits_bundle`.

## fix_xtrans

```text
fix_xtrans
```

Pipeline fix_xtrans: correct the auto-focus pixels of an X-Trans sensor

Needs a loaded image.

## fixbanding

```text
fixbanding amount sigma [-vertical]
```

Reduce horizontal (or vertical) banding: each row is offset by its median below the background, highlights protected

Needs a loaded image.

## flythrough

```text
flythrough [-fromx=] [-fromy=] [-fromzoom=4] [-tox=] [-toy=] [-tozoom=1] [-frames=60] [-size=0] [-prefix=name] [-out=folder]
```

Render a camera path across the frame into a numbered sequence

Needs a loaded image.

## fmedian

```text
fmedian ksize modulation
```

Median filter of size ksize x ksize (odd, 3 to 15) blended with the image by modulation

Needs a loaded image.

## fmul

```text
fmul scalar | fmul -factor=f
```

Multiply every pixel by a constant (the old scale_img)

Also: `scale_img`. Needs a loaded image.

## focal_plane

```text
focal_plane [-pixel=um] [-focal=mm] [-aperture=mm] [-thresh=3] [-stars=1000] [-prefix=out] [-maps=side]
```

Maps of the width, the ellipticity and the orientation of the stars, with the diagnosis of the optics

Also: `field_curvature`. Needs a loaded image.

## freqsep

```text
freqsep [-method=gaussian|median|bilateral] [-radius=10] [-tolerance=50] [-sharpen=1] [-wavelet] [-level=2] [-boost=1.2] [-denoise] [-strength=3] [-passes=1] [-lf=file] [-hf=file] [-output=combined|lf|hf] [-offset=0]
```

Frequency Separation: low and high frequencies split, the high ones enhanced, and put together again

Also: `frequency_separation`. Needs a loaded image.

## fx

```text
fx [-effect=orton_glow|soft_focus|bloom|vignette|split_tone|film_grain] [-opacity=0] [-blur_radius=0] [-glow_brightness=0] [-brightness=0] [-threshold=0] [-highlight_protect=0] [-luma_recovery=0] [-amount=0] [-radius=0] [-softness=0] [-shadow_hue=0] [-highlight_hue=0] [-balance=0] [-strength=0] [-blend_mode=screen|soft_light|lighten]
```

FX (Orton glow, soft focus, bloom, vignette and split tone)

Needs a loaded image.

## gaia_library

```text
gaia_library {download|status|clear} [-ra=] [-dec=] [-radius=1] [-mag=15.5] [-xp] [-max=20000]
```

Gaia Local Library: the Gaia DR3 stars of a region, and their XP spectra, kept on disk for the local catalogue and the spectral calibrations

Also: `gaia_local_library`.

## gauss

```text
gauss sigma
```

Gaussian blur: the unsharp kernel with amount 0

Also: `gaussianblur`, `gaussian_blur`. Needs a loaded image.

## get

```text
get { -a | -A | variable }
```

Print preferences by their Pipeline names

## getref

```text
getref sequencename
```

Print the reference image of a sequence

## ghs

```text
ghs -D= -B= -SP= -LP= -HP= -BP= -mode= -color= -clipmode= [channels]
```

Generalised hyperbolic stretch with AstroT dialog semantics (raw D)

Also: `universal_hyperbolic_stretch`. Needs a loaded image.

## ght

```text
ght -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]
```

Generalised hyperbolic stretch (Pipeline CLI: D is expm1-mapped)

Also: `payne`. Needs a loaded image.

## gps

```text
gps [{-ro|-header|-crop=N} | row_number [start|s|end|e|middle|m]]
```

Read the QHY GPS metadata of a frame, or the timestamp of one pixel row of a rolling-shutter frame

Needs a loaded image.

## graxpert

```text
graxpert [-denoise] [-smoothing=1] [-strength=0.5] [-ai_version=...] [-cpu]
```

AstroT GraXpert: background extraction or denoising by the external GraXpert tool

Needs a loaded image.

## grey_flat

```text
grey_flat
```

Equalise the CFA channels of a monochrome flat

Needs a loaded image.

## hdr

```text
hdr file1 file2 [file3 ...] [-feather=value]
```

Pipeline hdr: compose images of different exposure times into one with an extended dynamic range

## header_batch

```text
header_batch -key=<keyword> [-value=<text>] [-comment=<text>] [-delete] [-allhdus] [-noadd] [-folder=] [-mask=]
```

Add, replace or delete one header card in every FITS file of a folder

## header_edit

```text
header_edit -key=<keyword> [-value=<text>] [-comment=<text>] [-delete]
```

AstroT FITS Header Editor: set or replace a header card, or delete the first card with a keyword

Also: `header_set`. Needs a loaded image.

## header_import

```text
header_import -from=<file>
```

AstroT FITS Header Editor: replace the header cards with the ones of another image

Needs a loaded image.

## healpix

```text
healpix map.fits [-out=skymap.fit] [-proj=aitoff|mollweide|car|tan] [-w=2048] [-h=1024] [-scaledeg=0.5] [-center=lon,lat] [-interp=bilinear|nearest] [-frame=map|gal|eq] [-channel=0] [-fill=0]
```

Draw a HEALPix sky map on a plane image

Also: `skymap`, `draw_healpix`.

## help

```text
help [command]
```

Print the usage of every command, or of the one the line names

## helpbrowser

```text
helpbrowser [topic]
```

Pipeline documentation browser: self-contained HTML page of the registered commands

## hide_mask

```text
hide_mask
```

Stop drawing the mask over the image

## hips_clear_cache

```text
hips_clear_cache
```

Empty the folder of the HiPS reference images, as the Clear Cache button of the CBE dialog does

Also: `clear_hips_cache`.

## hips_fetch

```text
hips_fetch -hips=<survey> -out=<file>
```

AstroT CBE: download a HiPS survey cutout of the field and align it to the active frame

Also: `hips`. Needs a loaded image.

## histogram

```text
histogram [-out=file.svg] [-bins=n] | histogram -channel=N [-dat]
```

Histogram of the image: an SVG plot, or the 65536-bin data file of one channel

Also: `histo`. Needs a loaded image.

## history

```text
history
```

Commands applied to the current image

## iadd

```text
iadd filename
```

Add an image to the loaded image

Needs a loaded image.

## icc_assign

```text
icc_assign profile
```

Pipeline icc_assign: say what the colours of the image mean (ICC-001)

Needs a loaded image.

## icc_convert_to

```text
icc_convert_to profile [intent]
```

Pipeline icc_convert_to: the checks of the line, the conversion being refused (ICC-002)

Needs a loaded image.

## icc_remove

```text
icc_remove
```

Pipeline icc_remove: forget the colour profile of the image

Needs a loaded image.

## icctool

```text
icctool [-profile=name] [-intent=name]
```

Pipeline ICC tool: built-in profile conversion of the RGB image

Needs a loaded image.

## idiv

```text
idiv filename
```

Divide the loaded image by an image

Needs a loaded image.

## imagepeeker

```text
imagepeeker [-grid=3] [-panel=256] [-sep=4]
```

Image Peeker: mosaic of the crops of the frame with geometry, per-channel statistics, file origin and WCS state

Needs a loaded image.

## import

```text
import name [-from=file.ser|file.avi] [-bayer=auto|none|rggb|bggr|gbrg|grbg]
```

Import a SER or AVI capture of the working directory as a sequence

## imul

```text
imul filename
```

Multiply the loaded image by an image

Needs a loaded image.

## info

```text
info
```

Image geometry and range

Also: `imageinfo`. Needs a loaded image.

## inspector

```text
inspector [name]
```

Pipeline inspector: the nine crops of the CCD inspector and what each of them holds

Needs a loaded image.

## invert_mask

```text
invert_mask
```

Turn the mask the other way round

Needs a loaded image.

## invght

```text
invght -D= [-B=] [-LP=] [-SP=] [-HP=] [...] [channels]
```

Inverse GHS

Needs a loaded image.

## invmodasinh

```text
invmodasinh -D= [-LP=] [-SP=] [-HP=] [...] [channels]
```

Inverse modified arcsinh

Needs a loaded image.

## invmtf

```text
invmtf low mid high [channels]
```

Inverse midtones transfer function

Needs a loaded image.

## isophote

```text
isophote [-cx=x] [-cy=y] [-sma0=10] [-eps=0.2] [-pa=0] [-minsma=0] [-maxsma=0] [-step=0.1] [-sclip=3] [-nclip=0] [-fix_center] [-fix_pa] [-fix_eps] [-high_harm] [-wedge=pa,width] [-downsample=1] [-model=file] [-residual=file] [-table=file.csv]
```

Isophote model: fit elliptical isophotes to a galaxy and write the model, the residual and the table

Also: `isophote_model`. Needs a loaded image.

## isub

```text
isub filename
```

Subtract an image from the loaded image

Needs a loaded image.

## jsonmetadata

```text
jsonmetadata FITS_file [-stats_from_loaded] [-nostats] [-out=]
```

Write the header, and the statistics of the channels, as a JSON file

## larsen

```text
larsen [-center=x,y] [-radial=0] [-angular=1] [-divide] [-blend=softlight|screen|none] [-strength=1]
```

convo/deconvo: Larson-Sekanina rotational gradient about a centre

Also: `larson_sekanina`. Needs a loaded image.

## light_curve

```text
light_curve sequencename channel [-autoring] {-at=x,y | -wcs=ra,dec} {-refat=x,y | -refwcs=ra,dec} ... | -ninastars=file [-maxrefs=19]
```

Pipeline light_curve: the light curve of a variable star and its comparison stars (LC-001)

Also: `ninalightcurve`.

## limit

```text
limit { -clip | -posrescale | -rescale }
```

Bring out-of-range float pixels back into [0, 1] by clipping or rescaling

Needs a loaded image.

## linear_defect

```text
linear_defect -p0=x,y -p1=x,y [-mid=x,y] [-thickness=6] [-feather=0.5] [-opacity=1] [-full] [-channels=1,2,3]
```

Linear Blaster: heal a straight or bent defect from the parallel lines around it

Needs a loaded image.

## linear_fit

```text
linear_fit [-channel=highest|lowest|red|green|blue] [-rescale=clip|normalize|none] [-ref=file]
```

Linear Fit

Needs a loaded image.

## linear_match

```text
linear_match reference target [-out=] | linear_match reference low high
```

Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range

Also: `linearmatch`.

## link

```text
link basename [-date] [-start=index] [-out=] [-ser|-fitseq]
```

Link the FITS files of the working directory as a sequence, or open the SER or AVI capture with -ser, or one FITSEQ with -fitseq

## linstretch

```text
linstretch -BP= [-sat] [channels]
```

Linear black-point stretch

Needs a loaded image.

## livestack

```text
livestack filename
```

Pipeline livestack: live stack

## load

```text
load filename[.ext]
```

Load an image (FITS, XISF, TIFF, PNG, JPEG, camera RAW)

## load_seq

```text
load_seq sequencename[.ext]
```

Load a sequence as the one of the session

## log

```text
log
```

Logarithmic scaling of the loaded image

Needs a loaded image.

## ls

```text
ls [directory]
```

List the images and sequences of a directory

Also: `dir`.

## magenta_correction

```text
magenta_correction [-amount=0.5] [-threshold=0.1] [-starmask]
```

AstroT Magenta Correction: blue pulled toward green in magenta pixels above a luma threshold

Needs a loaded image.

## magnitude_measure

```text
magnitude_measure [-band=L|R|G|B] [-sigma=5] [-clip=2.5] [-sys=0.10] [-cat=stars.csv|auto|gaia|simbad|apass] [-at=x,y] [-region=x,y,w,h|ellipse:x,y,w,h|path:x,y;x,y;...] [-bg=x,y,w,h] [-bgbox=50] [-quadrants] [-save=name] [-named=name] [-forget=name] [-library=file] [-pixscale=arcsec] [-out=table.csv]
```

magnitude tool: aperture photometry of the stars, photometric zero point, integrated magnitude, surface brightness and Bortle class

Also: `mag_measure`, `photometry`, `magtool`. Needs a loaded image.

## makepsf

```text
makepsf clear | makepsf load <file> | makepsf save <file> | makepsf stars [-sym] [-ks=] [-savepsf=] | makepsf manual { -gaussian | -moffat | -disc | -airy } [-fwhm=] [-angle=] [-ratio=] [-beta=] [-dia=] [-fl=] [-wl=] [-pixelsize=] [-obstruct=] [-ks=] [-savepsf=]
```

Pipeline makepsf: the deconvolution kernel, from the stars of the image or from the parameters of the line

## mask_autostretch

```text
mask_autostretch
```

Stretch the mask with the linked midtones balance

Needs a loaded image.

## mask_bitpix

```text
mask_bitpix
```

Change the storage depth of the mask to 8, 16 or 32 bits

Needs a loaded image.

## mask_blur

```text
mask_blur -r=
```

Gaussian blur of the mask

Needs a loaded image.

## mask_feather

```text
mask_feather -dist= {-mode=}
```

Feather the mask boundary inwards, outwards or on both sides

Needs a loaded image.

## mask_fmul

```text
mask_fmul factor
```

Multiply every mask weight by a factor

Needs a loaded image.

## mask_from_channel

```text
mask_from_channel -channel= {-bitdepth=} {-invert} {-autostretch} {-filename=}
```

Build the mask from one channel of the image or of another file

Needs a loaded image.

## mask_from_color

```text
mask_from_color -cr= -cg= -cb= -tol= {-lum_min=} {-lum_max=} {-fr=} {-invert} {-bitdepth=}
```

Select the pixels of a colour range (chromaticity plus luminance) into the mask

Needs a loaded image.

## mask_from_gradient

```text
mask_from_gradient
```

Replace the mask with the magnitude of its Sobel gradient

Needs a loaded image.

## mask_from_lum

```text
mask_from_lum {-even} {-human} {-rw=} {-gw=} {-bw=} {-invert} {-autostretch} {-filename=} {-bitdepth=}
```

Build the mask from the weighted luminance of the image

Needs a loaded image.

## mask_from_stars

```text
mask_from_stars channel -r= {-invert} {-feather=} {-bitdepth=}
```

Fill a disc of r times the FWHM on every detected star

Needs a loaded image.

## mask_invert

```text
mask_invert
```

Invert every mask weight

Needs a loaded image.

## mask_select

```text
mask_select <name>
```

AstroT applyMaskAction: pick a saved mask as the current mask

Needs a loaded image.

## mask_shapes

```text
mask_shapes [-shapes=json] [-blur=px] [-invert]
```

AstroT MaskCanvas: rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference

Needs a loaded image.

## mask_store

```text
mask_store <name>
```

AstroT MaskManager::addMask: save the current mask under a name

Needs a loaded image.

## mask_threshold

```text
mask_threshold {-lo=} {-hi=} {-fr=}
```

Keep the mask weights inside a range, optionally feathered

Needs a loaded image.

## masks

```text
masks
```

AstroT MaskManager::getMaskNames: the names of the saved masks

Needs a loaded image.

## merge

```text
merge sequence1 sequence2 [sequence3 ...] output_sequence
```

Merge the frames of several sequences into one FITS sequence

## merge_cfa

```text
merge_cfa file_CFA0 file_CFA1 file_CFA2 file_CFA3 bayerpattern
```

Rebuild a Bayer mosaic from four sub-images (the inverse of split_cfa); the result becomes the loaded image

## mfdeconv

```text
mfdeconv sequence [-iters=20] [-psf=auto|sigma|kernel] [-combine=mean|median] [-out=file]
```

Multi-frame deconvolution: deconvolve every frame of a sequence with the same point spread function and combine the results

## mirror

```text
mirror [-axis=x|y] [-bottomup]
```

Mirror about the horizontal axis (top/bottom) or the vertical one (left/right)

Also: `mirrorx`, `mirrory`, `flip_vertical`, `flip_horizontal`. Needs a loaded image.

## mirrorx_single

```text
mirrorx_single image
```

Mirror a FITS file in place to bottom-up row order unless it is already bottom-up

## modasinh

```text
modasinh -D= [-LP=] [-SP=] [-HP=] [...] [channels]
```

Modified arcsinh stretch

Needs a loaded image.

## models

```text
models [list|status|get|verify|remove|dir] [bundle]
```

AI model store: list the pinned bundles (GraXpert, aberration remover, Cosmic Clarity), download and verify one, check or delete what is installed

## mono_to_rgb

```text
mono_to_rgb
```

Repeat the single channel in the three channels

Needs a loaded image.

## morphology

```text
morphology [-op=erode|dilate|open|close|gradient|tophat|blackhat] [-size=3] [-iterations=1]
```

AstroT Morphology: erosion, dilation and the five operations built on them, with an ellipse kernel

Needs a loaded image.

## mpp

```text
mpp seqname [-out=file] [-scale=N (1.0..3.0)] [-stack-percent=N] [-stack-frames=N] [-keeps=5,10,20,40] [-bg-fraction=F] [-bg-blend=F] [-skip-failed-aps] [-engine={patch|warp}] [-debayer={rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse}] [-align={planet|surface}] [-half-box=N] [-search-width=N] [-search-global=N] [-register-percent=N] [-ref-percent=N] [-fast-changing] [-min-brightness=N] [-min-contrast=N] [-min-structure=F] [-no-shifts] [-no-normalize] [-no-float-rank] [-noseed] [-zero-mean] [-no-refine] [-refine-frames=N] [-ap-step=N] [-shift-smooth=F] [-ap-select={auto|disc|prominences|roi}] [-roi=x,y,w,h] [-prom-margin=F] [-prom-ratio=F] [-ap-map=file] [-ap-only] [-32b] [-avi-bayer={auto|none|rggb|bggr|gbrg|grbg}] [-derot] [-derot-cx=N] [-derot-cy=N] [-derot-r=N] [-derot-pole=D] [-derot-sublat=D] [-derot-step=D] [-derot-period=H [-derot-interval=S]]
```

Multipoint registration and stacking of a sequence (stages A+B+C)

## mtf

```text
mtf low mid high [channels]
```

Midtones transfer function

Also: `levels`. Needs a loaded image.

## multiscale_decomp

```text
multiscale_decomp [-layers=4] [-sigma=1] [-mode=threshold|linear] [-noresidual] [-layerN=enabled,gain,thr,amount,denoise] | -detail=amount [-layers=5]
```

AstroT Multiscale Decomposition (dialog per-layer operations, or the scripting detail gain)

Needs a loaded image.

## nb_integration

```text
nb_integration -ha=<ha.fit> [-sii=<sii.fit>] [-oiii=<oiii.fit>] [-ha_hue=4] [-ha_amount=1] [-ha_sat=1] [-ha_levels=0,0.5,1]
```

Narrowband Integration: screen the colourised Ha, SII and OIII frames into the colour frame

Also: `narrowband_integration`. Needs a loaded image.

## nb_normalization

```text
nb_normalization {-ha=file -oiii=file [-sii=file] | -fromimage} [-scenario=sho|hso|hos|hoo] [-mode=nonlinear|linear] [-blackpoint=0.25] [-lightness=0] [-hlrecover=1] [-hlreduct=1] [-brightness=1] [-blendmode=0] [-hablend=0.6] [-oiiiboost=1] [-siiboost=1] [-oiiiboost2=1] [-noscnr]
```

AstroT Narrowband Normalization: normalised channels mapped to an RGB palette

Also: `narrowbandnorm`.

## nb_rgb_stars

```text
nb_rgb_stars [-ha=file] [-oiii=file] [-sii=file] [-osc=file] [-ratio=0.3] [-factor=5] [-nostretch] [-saturation=1] [-noscnr]
```

AstroT NB -> RGB Stars: narrowband (and OSC) star layers combined to RGB

Also: `nbtorgb`.

## nbextract

```text
nbextract [-preset=ha_oiii|sii_oiii|sii_hb|custom] [-line1=name] [-line2=name] [-center1=nm] [-center2=nm] [-bw1=nm] [-bw2=nm] [-maxstars=300] [-sigma=5] [-matrix=r1,r2,g1,g2,b1,b2] [-q1=0..1] [-q2=0..1] [-nomatch] [-fallback] [-calibrate] [-out=prefix]
```

Narrowband extraction: the two emission lines a dual band colour frame is a mixture of, calibrated on its stars

Needs a loaded image.

## neg

```text
neg [-mode=subtractive|sign|maximum]
```

Polarity of the image: negative (1-x), algebraic sign (-x) or frame maximum (max-x)

Also: `invert`, `negative`, `negate`, `invert_img`. Needs a loaded image.

## newproject

```text
newproject <path> [-masters=...] | newproject <width> <height> <channels> [file] | newproject -name=name
```

New: a stacking project with its directory layout, a blank image, or an untitled workspace project

Also: `new`, `new_project`, `project_new`.

## nozero

```text
nozero level
```

Replace null (and negative) values by level

Needs a loaded image.

## offline

```text
offline
```

Forbid the commands that need the network from using it

## offset

```text
offset value
```

Add a constant (ADU)

Needs a loaded image.

## online

```text
online
```

Allow the commands that need the network to use it

## open_project

```text
open_project <dir>
```

AstroT StackingProject load: open an existing stacking project and activate its directory

## orbit_explorer

```text
orbit_explorer [-name=body] [-a=AU] [-e=0..0.999] [-i=deg] [-node=deg] [-argp=deg] [-m=deg] [-epoch=JD] [-jd=JD] [-n=deg/day] [-track=days]
```

Position of a minor body from its orbital elements, with its orbit and its apparent track

## parse

```text
parse expression [-r]
```

Pipeline parse: the name a sentence of keywords stands for

## pcc

```text
pcc [-catalog=gaia|gaiadr3|apass|nomad|tycho2|bsc|simbad|local] [-catfile=file.csv] [-limitmag=20] [-radius=1.0] [-max=3000] [-bgtol=-2.8,2.0] [-noneutralize] [-aperture=10] [-annulus=20,30] [-dist=file.csv]
```

AstroT photometric colour calibration: Gaia DR3 stars of the field, aperture photometry and repeated median fit

Also: `photometric_color_calibration`. Needs a loaded image.

## pcc_distribution

```text
pcc_distribution -dist=file.csv [-out=file.svg]
```

Draw the R/G and B/G star distribution of a photometric calibration as an SVG

Also: `pcc_dist`.

## pedestal

```text
pedestal [-mode=min|percentile|first_nonzero] [-pct=0.1] [-global]
```

Pedestal Removal: the minimum, a low percentile or the first non-zero level of every channel taken away

Also: `removepedestal`, `remove_pedestal`. Needs a loaded image.

## perfectpalette

```text
perfectpalette [-ha=file] [-oiii=file] [-sii=file] [-osc1=file] [-osc2=file] [-palette=SHO|HOO|...] [-hafactor=1] [-oiiifactor=1] [-siifactor=1] [-nostretch] [-target=0.25] [-out=file]
```

Perfect Palette Picker: paint Ha/OIII/SII or OSC frames with one of the palettes, stretched and balanced

Also: `palette_pick`, `perfect_palette`, `ppp`.

## planet_wavelets

```text
planet_wavelets [-offset=adu] [-gain=f] [-gamma=f] [-noalign] [-prefilter=px] [-wiener=0..6] [-psf=px] [-hf-size=n] [-hf=n] [-lf-size=n] [-lf=n] [-noise-mode=n1|x1|x2] [-noise=n] [-r=f] [-g=f] [-b=f]
```

Planetary Wavelets: levels, colour alignment, Wiener deconvolution, high and low wavelet bands and smoothing of a planetary stack

Needs a loaded image.

## planetarystacker

```text
planetarystacker sequencename [-out=file] [-keep=percent] [-stack-frames=N] [-align={planet|surface}] [-engine={lucky|warp|patch}] [-ap-size=N] [-ap-spacing=N] [-ap-min=F] [-disc-threshold=F] [-center] [-quality={lapl|classic}] [-noise=N] [-global] [-debayer=method] [-32b] [-derot ...]
```

planetary stacker: Lucky Imaging selection of the sharpest frames, combined by the stacking engine with the working-directory sequence

## planetproj

```text
planetproj [-mode=parallel|cross|anaglyph|galaxy] [-type=planet|saturn|pseudo|galaxy] [-theta=deg] [-disk=cx,cy,r] [-ringpa=deg] [-ringtilt=b/a] [-ringouter=k] [-ringinner=k] [-norings] [-pad=k] [-min=px] [-max=px] [-nostars] [-density=f] [-seed=n] [-bgdepth=n] [-psgamma=f] [-psblur=px] [-inverted]
```

Planet Projection: stereo pair, anaglyph or pseudo surface of a planet (and the rings of Saturn), face-on view of a galaxy

Needs a loaded image.

## platesolve

```text
platesolve [ra,dec] [-focal=] [-pixelsize=] [-order=] [-limitmag=[+-]] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-pixelscale=<arcsec/px>] [-fov=<deg>] [-solver=astap|native]
```

Solves the field with ASTAP and writes the solution into the header

Needs a loaded image.

## plot

```text
plot [-dat=file.dat] [-series=name -x=name] [-title=text] [-width=800] [-height=480] [-out=plot.svg]
```

Draw the curves of a profile file (Pipeline plot .dat) or a row of the image as an SVG

Also: `plot_profile`.

## pm

```text
pm "expression" [-rescale [low] [high]] [-nosum] | pm "expression" [-ref=file]... [-mode=tstar|pipeline]
```

Pixel Math: an expression over $file$ and $T, or over the channels r, g, b and the references I1 to I10

Also: `pixel_math`, `pixelmath`.

## profile

```text
profile -from=x,y -to=x,y [-tri] [-cfa] [-savedat] [-arcsec] [-width=] [-spacing=] [-layer=red|green|blue|lum|col] [-filename=] [-title=]
```

Intensity profile of the image along a line between two points

Needs a loaded image.

## project_close

```text
project_close
```

AstroT Workspace Project: leave the project, keeping the images

## project_delete

```text
project_delete [project file]
```

AstroT Workspace Project: remove a project and its snapshots

## project_open

```text
project_open <project file>
```

AstroT Workspace Project: load a project and the image it holds

## project_save

```text
project_save [project file]
```

AstroT Workspace Project: save the project, under a new name if one is given

## project_save_as

```text
project_save_as <project file>
```

AstroT Workspace Project: save the project under another name

## psf

```text
psf [channel]
```

Pipeline PSF: fit the star of the selection and measure it (aperture photometry)

Needs a loaded image.

## psf_kernel

```text
psf_kernel <psf.fit> [-radius=3] [-kurtosis=2] [-aspect=1] [-rotation=0]
```

convo/deconvo: writes the elliptical Gaussian point spread function as a FITS kernel

Also: `gaussian_psf`.

## psf_viewer

```text
psf_viewer [-auto=on] [-thresh=15] [-stars=1000] [-out=psf.fit] [-list]
```

The shapes of the stars of the frame, their statistics and the median star

Needs a loaded image.

## pwd

```text
pwd
```

Print the current working directory

## pyscript

```text
pyscript [-async] script [args]
```

Pipeline pyscript: run a Python script with the interpreter of the machine

## rar

```text
rar [-model=file.onnx] [-patch=512] [-overlap=64] [-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU]
```

AstroT Residual Aberration Removal: the aberration taken away by an ONNX model run by the worker of the tool

Also: `aberrationremover`. Needs a loaded image.

## raw_editor

```text
raw_editor [-exposure=] [-brightness=] [-contrast=] [-highlights=] [-shadows=] [-whites=] [-blacks=] [-temperature=] [-tint=] [-saturation=] [-vibrance=] [-red_hue=] [-green_hue=] [-blue_hue=] [-red_sat=] [-green_sat=] [-blue_sat=] [-shadows_tint=] [-shadows_hue=] [-shadows_sat=] [-shadows_lum=] [-midtones_hue=] [-midtones_sat=] [-midtones_lum=] [-highlights_hue=] [-highlights_sat=] [-highlights_lum=] [-grading_blending=] [-grading_balance=] [-hsl_<red|orange|yellow|green|aqua|blue|purple|magenta>_<hue|sat|lum>=] [-sharpness=] [-clarity=] [-structure=] [-dehaze=] [-luma_nr=] [-color_nr=] [-ca_red_cyan=] [-ca_blue_yellow=] [-vignette_amount=] [-vignette_midpoint=] [-vignette_roundness=] [-vignette_feather=] [-grain_amount=] [-grain_size=] [-grain_roughness=] [-luma_curve=x,y,...] [-red_curve=x,y,...] [-green_curve=x,y,...] [-blue_curve=x,y,...]
```

AstroT RawEditor (Light and Color): tone, white balance, calibration, HSL, grading, detail, vignette and grain

Also: `raweditor`, `raw_edit`. Needs a loaded image.

## rcastro

```text
rcastro -product=bxt|sxt|nxt [-engine=auto|gpu|cpu|gpuN] [bxt: -correct_only -sharpen_stars=v -adjust_star_halos=v -manual_nsr -nonstellar_psf=v -sharpen_nonstellar=v -lp] [sxt: -nostars -unscreen -overlap=v] [nxt: -mode=simple|ic|freq|icfreq -denoise=v -denoise_intensity=v -denoise_color=v -high_freq=v -low_freq=v -intensity_high_freq=v -intensity_low_freq=v -color_high_freq=v -color_low_freq=v -frequency_scale=v -iterations=v] [-ml_version=v] [-nooverwrite] | rcastro -probe | -list_devices | -download_models | -upgrade | -status -product=... | -email=e -key=k -product=...
```

RC-Astro: BlurX/StarX/NoiseXTerminator through the external rc-astro CLI, with license activation, status, model download and CLI upgrade management

Also: `blurxterminator`, `starxterminator`, `noisexterminator`, `rc-astro`, `rc_astro`.

## recombine_luminance

```text
recombine_luminance luminance_file [-colorspace=hsl|hsv|lab] [-blend=1] [-sat=0] [-chroma_nr=0] [-resample]
```

Recombine Luminance: replaces lightness, value or L* by a luminance image, with an optional saturation boost, chrominance noise reduction and a resampled source

Needs a loaded image.

## register

```text
register sequencename [-2pass] [-selected] [-prefix=] [-scale=] [-layer=] [-transf=shift|similarity|affine|homography] [-minpairs=] [-maxstars=] [-nostarlist] [-interp=nearest|linear|cubic|area|lanczos4|none] [-noclamp]
```

Global star registration of a sequence (star alignment, RANSAC fitting and warpPerspective)

## register_3stars

```text
register_3stars sequencename [-layer=N] -at=x,y [-at=x,y [-at=x,y]] [-onlyshift] [-followstar] [-selected]
```

1-2-3 stars registration: sequence PSF fits of up to three clicked stars )

## register_comet

```text
register_comet sequencename -at=frame,x,y -at=frame,x,y
```

Comet/asteroid registration: velocity from two picked frames, compensating shifts on the star registration (AstroT StackingSequence::computeCometShifts)

## register_dft

```text
register_dft sequencename [-layer=N] (selection required, squared automatically)
```

DFT (planetary full-disk) registration via FFT cross-correlation of a squared selection )

## register_kombat

```text
register_kombat sequencename [-layer=N] [-percent=P] (selection required)
```

KOMBAT registration: normalized cross-correlation pattern matching of the selection )

## register_mpp

```text
register_mpp seqname [-align={planet|surface}] [-half-box=N] [-search-width=N] [-search-global=N] [-register-percent=N] [-ref-percent=N] [-fast-changing] [-min-brightness=N] [-min-contrast=N] [-min-structure=F] [-no-shifts] [-no-normalize] [-no-float-rank] [-noseed] [-zero-mean] [-no-refine] [-refine-frames=N] [-ap-step=N] [-shift-smooth=F] [-avi-bayer={auto|none|rggb|bggr|gbrg|grbg}]
```

Multipoint registration Stages A+B, persisting the <seqname>.mpp sidecar

## reloadscripts

```text
reloadscripts
```

Pipeline reloadscripts: the list of the scripts of the session (`.ssf` and `.py`, with the title of their first comment)

## remove_mask

```text
remove_mask
```

Drop the mask

## requires

```text
requires min_version [max_version]
```

Script version gate

## resample

```text
resample { factor | -width= | -height= | -maxdim= } [-interp=] [-noclamp]
```

Resize

Also: `rescale`. Needs a loaded image.

## resizecanvas

```text
resizecanvas -width=W -height=H [-anchor=center] [-fill=0] | -left=n -right=n -top=n -bottom=n [-fill=0]
```

Resize Canvas: a new canvas without resampling, the frame pinned to one of nine anchors

Also: `resize_canvas`, `canvas_resize`, `pad`. Needs a loaded image.

## rgbalign

```text
rgbalign [-global] [-psf] [-dft] [-kombat]
```

Pipeline rgbalign: align the three channels of the colour image with the star match, the PSF of one star, the phase correlation or the KOMBAT template match

Needs a loaded image.

## rgbcomp

```text
rgbcomp red green blue | rgbcomp -r= -g= -b= [-out=file] | rgbcomp -layer=file [-tint=r,g,b] [-weight=w] [-dx=] [-dy=] ... [-out=file]
```

Compose RGB from three mono files, or from one to eight tinted, weighted and shifted layers

Also: `combinechannels`, `rgbcompose`.

## rgradient

```text
rgradient xc yc dR dalpha
```

Rotational gradient (Larson-Sekanina) around (xc, yc) with radial shift dR and rotation dalpha in degrees

Needs a loaded image.

## rotate

```text
rotate degree [-interp=] [-nocrop] [-noclamp] | rotate -turn=cw|ccw|180 | rotate -angle=degree
```

Rotate by any angle, or by an exact quarter/half turn (lossless, WCS kept)

Also: `rotateany`, `rotation`, `rotatepi`, `rotate_180`, `rot180`, `rot90cw`, `rotate_clockwise`, `rotation90`, `rot90ccw`, `rotate_counterclockwise`, `rotation270`. Needs a loaded image.

## saturation

```text
saturation [-mode=dialog|pipeline|chroma] [-amount=1] [-bgfactor=1]              [-huecenter=] [-huewidth=] [-huesmooth=] [-huerange=0..6] [-strength=] [-curve=h:m,...]
```

Saturation: three models of the suite behind one selector, one kernel each

Also: `satu`, `satchroma`. Needs a loaded image.

## save

```text
save filename [-chksum]
```

Save as FITS (current setext / set16bits/set32bits)

Needs a loaded image.

## save_psb

```text
save_psb <file.psb>
```

Save the image as a Photoshop large document: 8 bits, RGB or grey, one plane per channel

Also: `savepsb`. Needs a loaded image.

## save_webp

```text
save_webp <file.webp> [-quality=0..100] [-lossless]
```

Save the image as a WebP picture, 8 bits, lossy at the given quality or lossless

Also: `savewebp`. Needs a loaded image.

## savebmp

```text
savebmp filename
```

Save as 24-bit BMP

Needs a loaded image.

## savejpg

```text
savejpg filename [quality]
```

Save as JPEG (quality 10..100, default 100)

Needs a loaded image.

## savejxl

```text
savejxl filename [-quality=value] [-effort=value] [-8bit]
```

Pipeline savejxl: save the image as a JPEG XL picture (quality, effort, 8 bits)

Needs a loaded image.

## savepng

```text
savepng filename
```

Save as PNG (16-bit unless the source was 8-bit)

Needs a loaded image.

## savepnm

```text
savepnm filename
```

Save as 16-bit NetPBM (PGM mono, PPM colour)

Needs a loaded image.

## savetif

```text
savetif filename [-astro] [-deflate]
```

Save as 16-bit TIFF

Needs a loaded image.

## savetif32

```text
savetif32 filename [-astro] [-deflate]
```

Save as 32-bit float TIFF

Needs a loaded image.

## savetif8

```text
savetif8 filename [-astro] [-deflate]
```

Save as 8-bit TIFF

Needs a loaded image.

## savexisf

```text
savexisf filename [-codec=zlib|lz4] [-shuffle] [-format=8|16|32|32f|64f]
```

Save as XISF

Needs a loaded image.

## scnr

```text
scnr [-channel=G|R|B|M|C|Y] [-method=average|maximum|minimum|maximum-mask|additive-mask] [-amount=1] [-preserve|-nopreserve] | scnr [type] [amount]
```

Subtractive chromatic noise reduction: one target channel, five neutral references,              L* preserved

Also: `rmgreen`, `remove_green`, `removegreen`, `scnr_extra`, `scnr_method`. Needs a loaded image.

## select

```text
select sequencename from to
```

Include images from..to (1-based) in the sequence selection

## selective_color

```text
selective_color [-huestart=0] [-hueend=360] [-smoothness=0] [-minchroma=0] [-intensity=1] [-invert] [-cyan=0] [-magenta=0] [-yellow=0] [-red=0] [-green=0] [-blue=0] [-luminance=0] [-saturation=0] [-contrast=0]
```

AstroT Selective Color: nine adjustments under a mask of the hues of the image

Needs a loaded image.

## selective_lum

```text
selective_lum [-lo=0] [-hi=0.349] [-smooth=0.05] [-blur=5] [-intensity=1] [-soft] [-invert] [-mode=chroma|saturation] [-cyan=0] [-magenta=0] [-yellow=0] [-red=0] [-green=0] [-blue=0] [-luminance=0] [-chroma=0] [-saturation=0] [-contrast=0]
```

Selective Luminance Correction (adjustments inside a band of luminance)

Needs a loaded image.

## seqapplyreg

```text
seqapplyreg sequencename [-prefix=] [-scale=] [-layer=] [-framing=current|min|max|cog] [-interp=nearest|linear|cubic|area|lanczos4|none] [-noclamp] [-filter-fwhm=value[%|k]] [-filter-wfwhm=value[%|k]] [-filter-round=value[%|k]] [-filter-bkg=value[%|k]] [-filter-nbstars=value[%|k]] [-filter-quality=value[%|k]] [-filter-incl]
```

Apply the registration data stored in a sequence (framing modes and image filters)

## seqatrous

```text
seqatrous sequencename nbr_layers type [c1 c2 c3 ...] [-anscombe] [-denoise] [-bishrink|-threshold] [-soft|-hard] [-perband] [-k=value] [-f1=value ... -f6=value] [-prefix=]
```

Pipeline seqatrous: the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix

Needs a loaded image.

## seqccm

```text
seqccm sequencename m00 m01 m02 m10 m11 m12 m20 m21 m22 [gamma] [-prefix=]
```

Apply a colour conversion matrix to every selected image of an RGB sequence (prefix ccm_)

## seqclean

```text
seqclean sequencename [-reg] [-stat] [-sel] [-mpp]
```

Clear registration data, statistics and/or the selection of a sequence

## seqcosme

```text
seqcosme sequencename [filename].lst [-prefix=]
```

cosme on every selected image of a sequence (prefix cosme_)

## seqcosme_cfa

```text
seqcosme_cfa sequencename [filename].lst [-prefix=]
```

cosme_cfa on every selected image of a sequence (prefix cosme_)

## seqcrop

```text
seqcrop sequencename x y width height [-prefix=]
```

Crop every selected image of a sequence (prefix cropped_)

## seqextract_green

```text
seqextract_Green sequencename [-prefix=]
```

extract_Green on every selected image of a sequence (prefix Green_)

## seqextract_ha

```text
seqextract_Ha sequencename [-prefix=] [-upscale]
```

extract_Ha on every selected image of a sequence (prefix Ha_)

## seqextract_haoiii

```text
seqextract_HaOIII sequencename [-resample=]
```

extract_HaOIII on every selected image of a sequence (prefixes Ha_ and OIII_)

## seqfind_cosme

```text
seqfind_cosme sequencename cold_sigma hot_sigma [-prefix=]
```

find_cosme on every selected image of a sequence (prefix cc_)

## seqfind_cosme_cfa

```text
seqfind_cosme_cfa sequencename cold_sigma hot_sigma [-prefix=]
```

find_cosme_cfa on every selected image of a sequence (prefix cc_)

## seqfindstar

```text
seqfindstar sequencename [-layer=] [-maxstars=]
```

Detect the stars of every selected frame and save the lists to cache/

## seqfixbanding

```text
seqfixbanding sequencename amount sigma [-prefix=] [-vertical]
```

fixbanding on every selected image of a sequence (prefix unband_)

## seqght

```text
seqght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]
```

ght on every selected image of a sequence (prefix stretch_)

## seqgps

```text
seqgps sequencename [-crop=N]
```

Read the QHY GPS metadata of every frame of a sequence and remove the metadata rows

## seqheader

```text
seqheader sequencename keyword [keyword2 ...] [-sel] [-out=file.csv]
```

Print (or write to a CSV file) FITS keyword values of every frame

## seqinvght

```text
seqinvght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]
```

invght on every selected image of a sequence (prefix stretch_)

## seqinvmodasinh

```text
seqinvmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]
```

invmodasinh on every selected image of a sequence (prefix stretch_)

## seqlinstretch

```text
seqlinstretch sequence -BP= [channels] [-sat] [-prefix=]
```

linstretch on every selected image of a sequence (prefix stretch_)

## seqmerge_cfa

```text
seqmerge_cfa sequencename0 sequencename1 sequencename2 sequencename3 bayerpattern [-prefixout=]
```

merge_cfa on the images of four sequences (prefix mCFA_)

## seqmodasinh

```text
seqmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]
```

modasinh on every selected image of a sequence (prefix stretch_)

## seqmtf

```text
seqmtf sequencename low mid high [channels] [-prefix=]
```

mtf on every selected image of a sequence (prefix mtf_)

## seqplatesolve

```text
seqplatesolve sequencename [ra,dec] [-force] [-noreg] [-focal=] [-pixelsize=] [-radius=] [-limitmag=]
```

Pipeline seqplatesolve: solve every frame of a sequence with the ASTAP solver and write its WCS

## seqprofile

```text
seqprofile sequencename -from=x,y -to=x,y [-tri] [-cfa] [-savedat] [-arcsec] [-width=] [-spacing=] [-layer=red|green|blue|lum|col] [-title=]
```

Intensity profile of every image of a sequence along a line

## seqpsf

```text
seqpsf sequencename [channel] [{ -at=x,y | -wcs=ra,dec }] [-followstar]
```

Pipeline PSF on every frame of a sequence: fit and photometry of one star

## seqresample

```text
seqresample sequencename { -scale= | -width= | -height= } [-interp=] [-prefix=]
```

Resample every selected image of a sequence (prefix scaled_, area interpolation by default)

## seqrl

```text
seqrl sequencename [-loadpsf=] [-alpha=] [-iters=] [-stop=] [-gdstep=] [-tv] [-fh] [-mul]
```

Pipeline seqrl: sequence Richardson-Lucy

## seqsb

```text
seqsb sequencename [-loadpsf=] [-alpha=] [-iters=]
```

Pipeline seqsb: sequence Split Bregman

## seqsetmag

```text
seqsetmag magnitude [sequencename]
```

Pipeline seqsetmag: reference magnitude of the sequence measured by seqpsf

## seqsplit_cfa

```text
seqsplit_cfa sequencename [-prefix=]
```

split_cfa on every selected image of a sequence (outputs CFA0_ to CFA3_)

## seqstat

```text
seqstat sequencename output_file [option] [-cfa]
```

Statistics of every selected frame of a sequence into a CSV file (basic, main or full)

## seqsubsky

```text
seqsubsky sequencename { -auto | -rbf | degree } [-nodither] [-samples=20] [-tolerance=1.0] [-smooth=0.5] [-prefix=bkg_] [-samples_at=x,y;...]
```

Background gradient extraction on every frame of a sequence (`-auto` included)

## seqtilt

```text
seqtilt sequencename
```

Pipeline tilt on every selected image of a sequence

## sequnsetmag

```text
sequnsetmag
```

Pipeline sequnsetmag: forget the reference magnitude of the sequence

## sequpdate_key

```text
sequpdate_key sequencename key value [keycomment] | -delete key | -modify key newkey | -comment text
```

Set, delete, rename a FITS keyword (or add a comment) in every selected frame

## seqwiener

```text
seqwiener sequencename [-loadpsf=] [-alpha=]
```

Pipeline seqwiener: sequence Wiener

## set

```text
set { -import=inifilepath | variable=value }
```

Set a preference by its group.key=value name

## set16bits

```text
set16bits
```

Save processed images as 16-bit

## set32bits

```text
set32bits
```

Save processed images as 32-bit float

## setcompress

```text
setcompress 0/1 [-type=rice|gzip1|gzip2|hcompress] [q]
```

FITS compression setting (the save commands write tile-compressed files)

## setcpu

```text
setcpu number
```

Number of worker threads for parallel commands

## setext

```text
setext { fit | fits | fts }
```

Default FITS extension

## setfindstar

```text
setfindstar [reset] [-radius=] [-sigma=] [-roundness=] [-focal=] [-pixelsize=] [-convergence=] [-gaussian|-moffat] [-minbeta=] [-relax=on|off] [-minA=] [-maxA=] [-maxR=]
```

Star detection parameters for findstar and registration

## setmag

```text
setmag magnitude
```

Pipeline setmag: measure the star of the selection and give it that magnitude

Needs a loaded image.

## setmaster

```text
setmaster <bias|dark|flat|darkflat> <file>
```

Set the master calibration frame the calibrations fall back on

## setmem

```text
setmem ratio
```

Ratio of the available memory used for stacking, in [0.05, 4]

## setphot

```text
setphot [-inner=] [-outer=] [-aperture=] [-gain=] [-min_val=] [-max_val=] [-dyn_ratio=]
```

Aperture photometry settings of psf and seqpsf

## setref

```text
setref sequencename image_number
```

Set the reference image of a sequence (1-based)

## show

```text
show [-clear] [-list=file.csv | name RA Dec] [-nolog] [-notag]
```

Pipeline show: the objects of a catalogue tagged over a plate solved image

Needs a loaded image.

## show_mask

```text
show_mask
```

Draw the mask over the image

## signature_insert

```text
signature_insert -image=file.png [-anchor=bottom_right] [-margin=20,20] [-scale=100] [-rotation=0] [-opacity=100]
```

Signature Insert: scale, rotate and place a raster with alpha on an anchor of the frame

Also: `apply_signature`. Needs a loaded image.

## slap

```text
slap [-list] [-palettes] [-workflow=NAME] [-tips=MODE] [-palette=NAME]
```

Solar Lunar and Planetary toolkit: the five canned recipes, the nine palettes and their settings

Also: `slap_toolkit`.

## snr_tool

```text
snr_tool -roi=x,y,width,height|ellipse:x,y,w,h|path:x,y;x,y;... [-bg=x,y,width,height] [-bgbox=50]
```

Signal to noise ratio of a target against a region of empty sky

Needs a loaded image.

## soft_proof

```text
soft_proof [-profile=icc|name] [-intent=perceptual|relative|saturation|absolute] [-proof_intent=] [-bpc=on|off] [-gamut=off|proof] [-paper=neutral|warm|cool] [-saturation=0.85] [-black=0.02] [-white=0.98] [-strength=1]
```

Proof the frame through an ICC profile of a printer, or against the paper tint and the black point of a print

Needs a loaded image.

## solar_process

```text
solar_process [-preset=file.xml] [-normalize -norm_min=0 -norm_max=1] [-lr_sigma=1.3] [-lr_iters=30] [-deringing] [-masks=adaptive,sigma,min,max,threshold,width;...] [-curve=x,y;x,y;...] [-linear] [-gamma=g] [-palette=NAME] [-stage=final|sharpened|masked] [-save_preset=file.xml]
```

Solar post-processing: Lucy-Richardson deconvolution, unsharp masks, free tone curve, palette; settings files as presets

Also: `solar_post`, `lrsharpen`. Needs a loaded image.

## spcc

```text
spcc [-limitmag=[+-]value] [-catalog={gaia|localgaia}] { -monosensor=<name> -rfilter=<name> -gfilter=<name> -bfilter=<name> | -oscsensor=<model> [-oscfilter=<name>] [-osclpf=<name>] } [-whiteref=<name>] [-narrowband [-rwl=] [-gwl=] [-bwl=] [-rbw=] [-gbw=] [-bbw=]] [-bgtol=lower,upper] [-atmos [-obsheight=] [-pressure=] [-slp]]
```

Pipeline spcc: spectrophotometric colour calibration against the Gaia XP spectra of the catalogue stars

Also: `spectrophotometric_color_calibration`, `sfcc`, `sssc`, `sssc_calibrate`, `standard_star_calibration`. Needs a loaded image.

## spcc_list

```text
spcc_list <oscsensor|monosensor|redfilter|greenfilter|bluefilter|oscfilter|osclpf|whiteref>
```

Pipeline SPCC database: list the sensors, filters, low-pass filters or white references of the spectral database

Also: `spectral_list`, `spcc_database`.

## split

```text
split [file1 file2 ...] [-hsl|-hsv|-lab] [-prefix=name]
```

Save every channel of the frame as a mono file

Also: `channelsplit`, `extractchannels`, `channel_split`. Needs a loaded image.

## split_cfa

```text
split_cfa
```

Split a CFA image into its four Bayer sub-images CFA0_ to CFA3_ (half size)

Needs a loaded image.

## spot_heal

```text
spot_heal -x=N -y=N [-radius=12] | spot_heal -target=x,y -source=x,y [-radius=40]
```

One blemish tool: heal a spot from its neighbouring patches, or stamp a copy from another point

Also: `clone_stamp`, `clone_dab`. Needs a loaded image.

## ssr

```text
ssr [knoise]
```

Pipeline ssr: erase the detected stars with a disc at median + knoise * noise

Needs a loaded image.

## stack

```text
stack seqfilename [ sum | min | max | med | rej [type] sigma_low sigma_high ] [-nonorm, -norm=] [-fastnorm] [-output_norm] [-rgb_equal] [-weight=] [-rejmap[s]] [-filter-incl] [-32b] [-out=]
```

Stack a sequence with the algorithms of the engine

## stack_mpp

```text
stack_mpp seqname [-out=file] [-scale=N (1.0..3.0)] [-stack-percent=N] [-stack-frames=N] [-bg-fraction=F] [-bg-blend=F] [-skip-failed-aps] [-engine={patch|warp}] [-debayer={rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse}] [-32b] [-derot] [-derot-cx=N] [-derot-cy=N] [-derot-r=N] [-derot-pole=D] [-derot-sublat=D] [-derot-step=D] [-derot-period=H [-derot-interval=S]]
```

Consume the <seqname>.mpp sidecar and run multipoint stage C stacking

## stackall

```text
stackall [ sum | min | max | med | rej [type] sigma_low sigma_high ] [options]
```

Stack every sequence of the working directory

## stackall_multi

```text
stackall_multi [-reject=sigma|none]
```

Stack every sequence of the working directory through the Pipeline stacking engine

## stackextended

```text
stackextended sequencename [-reject=sigma|none] [-feather=pixels] [-upscale] [-out=file]
```

Extended stacking of a sequence with feather blending, upscale and output normalization through the Pipeline stacking engine

## stackingsuite

```text
stackingsuite sequencename [-mode=deepsky|planetary|lunar] [-out=file]
```

stacking suite: registration and integration with the settings that fit the data class

## star_analysis

```text
star_analysis [-channel=] [-list]
```

AstroT star analysis: count and describe the stars (HQ detection)

Needs a loaded image.

## star_halo_removal

```text
star_halo_removal [-level=0|1|2|3] [-linear=on|off] | -radius=50 -strength=1 -threshold=3
```

AstroT Star Halo Removal: the ring around every detected star dimmed towards its edge

Needs a loaded image.

## star_recomposition

```text
star_recomposition star_layer [-stretch=0] [-b=0.5] [-sp=0] [-mode=ghs] [-blend=screen|add] [-ratio=1]
```

AstroT Star Recomposition: a stretched star layer blended back by screen or add at a ratio

Also: `add_stars`. Needs a loaded image.

## star_spikes

```text
star_spikes [-radius=128] [-obstruction=0.2] [-vanes=4] [-vane_width=4] [-rotation=0] [-flux_min=30] [-flux_max=300] [-bscale=10,30] [-shrink=1,5] [-boost=1.5] [-blur=2] [-threshold=5] [-aperture=circular|jwst] [-out=file.fit]
```

Diffraction Spikes: simulate the pupil of the telescope and add its spikes to every star

Also: `diffraction_spikes`. Needs a loaded image.

## star_stats

```text
star_stats [-sigma=5] [-minarea=5]
```

AstroT Star Analysis: the stars of the luminance by connected regions, with flux, HFR and axes

Needs a loaded image.

## star_stretch

```text
star_stretch [-amount=5] [-boost=1] [-scnr]
```

Rational star stretch with a colour boost and optional green suppression.

Needs a loaded image.

## starnet

```text
starnet [-method=net|sequence] [-nostretch] [-stride=256] [-upsample=1] [-mask] [-cpu] | starnet seqname
```

Star removal: the external StarNet++ engine on the image or on a whole sequence

Also: `removestars`, `seqstarnet`, `starremoval`, `star_removal`.

## start_ls

```text
start_ls [-dark=filename] [-flat=filename] [-rotate] [-32bits] [-gradient_removal] [-watch_files]
```

Pipeline start_ls: start live stacking. `-watch_files` opens a polling session on the working
folder: the frontend runs `Engine::run_live_session` (the CLI runs it inside `exec`/`script`,
the `live` subcommand and the application on the worker of the live stacking window) and
`stop_ls` closes it. The frame files must be stable for two seconds: acquisition software should
write elsewhere and rename, or the first frame that has not finished writing is retried after
the change of its size or date.

## stat

```text
stat [-cfa] [main] | stat -full
```

Per-channel statistics of the image or the selection (Pipeline statistics)

Also: `imgstats`. Needs a loaded image.

## stat_stretch

```text
stat_stretch [-target=0.25] [-unlinked] [-normalize] [-curves=b] [-hdr=a] [-knee=k] [-luma] [-lumamode=0|1|2] [-highrange] [-hrpedestal=p] [-hrsoftceil=pct] [-hrhardceil=pct] [-hrsoftclip=t] [-bpsigma=s] [-noblackclip]
```

AstroT/statistical auto-stretch

Also: `statstretch`, `statistical_stretch`. Needs a loaded image.

## stop_ls

```text
stop_ls
```

Pipeline stop_ls: stop live stacking

## subsky

```text
subsky { -auto | -rbf | degree } [-samples=20] [-tolerance=1.0] [-smooth=0.5] [-dither] [-existing] [-samples_at=x,y;...]
```

Background gradient extraction (sample-free automatic model with `-auto`, or polynomial of degree 1 to 4 / thin-plate RBF through a grid of samples, or through the samples picked on the image)

Needs a loaded image.

## supernova_scan

```text
supernova_scan -ref=<file> [<file> ...] [-search=<file,...>] [-cosmetic] [-noalign] [-noadbe] [-adbe_degree=2] [-norbf] [-sigma=5] [-minarea=5] [-maxdim=200] [-border=5] [-bin=2] [-psf=1.5] [-grow=4] [-csv=<file>] [-diff=<file>]
```

Supernova and Asteroid Hunter: transient and moving objects in the difference of search frames and a reference

Also: `supernova_hunter`, `supernovahunter`.

## swap_rb

```text
swap_rb
```

Swap the red and the blue channel

Needs a loaded image.

## synthstar

```text
synthstar
```

Pipeline synthstar: the star mask of the image, rebuilt from the stars the finder measured

Needs a loaded image.

## table

```text
table new <name> <col1,col2,...> | table add <name> <v1,v2,...> | table delete <name> <row> | table clear <name> | table save <name> <file.csv> | table list
```

Create and edit a table document of named columns and rows, saved as a comma separated file

Also: `create_table`.

## temperature_tint

```text
temperature_tint [-temperature=0] [-tint=0] [-noprotect] | -kelvin=K [-tint=0]
```

White balance with temperature and tint controls, or Kelvin input in scripts.

Needs a loaded image.

## thresh

```text
thresh [lo [hi]] [-mode=clamp|clip-low|clip-high] [-lo=] [-hi=] [-level=] [-tss]
```

Threshold: clamp to a range, clip one side, zero below a level or binarise

Also: `threshlo`, `threshhi`. Needs a loaded image.

## tilt

```text
tilt [clear]
```

Pipeline tilt: sensor tilt and off-axis aberration from the stars of the image

Also: `showtilt`. Needs a loaded image.

## tilt_analysis

```text
tilt_analysis [-pixel=um] [-focal=mm] [-aperture=mm] [-thresh=3] [-stars=1000] [-prefix=out] [-maps=side]
```

Sensor tilt and field curvature, fitted together on the widths of the stars

Needs a loaded image.

## trixel

```text
trixel [-p]
```

Pipeline trixel: HTM trixel

Needs a loaded image.

## unclipstars

```text
unclipstars
```

Pipeline unclipstars: give the saturated stars of the image their clipped profile back

Needs a loaded image.

## unpurple

```text
unpurple [-starmask] [-mod=value] [-thresh=value]
```

Reduce purple fringing: pull the blue of purple pixels towards the green (above thresh or in a star mask)

Needs a loaded image.

## unselect

```text
unselect sequencename from to
```

Exclude images from..to (1-based) from the sequence selection

## unsetmag

```text
unsetmag
```

Pipeline unsetmag: magnitudes are printed relative again

## unsharp

```text
unsharp [sigma [amount]] [-sigma=] [-amount=] | gauss sigma
```

Gaussian blur and unsharp mask on one kernel: amount 0 is the plain blur of gauss

Also: `unsharpmask`, `usm`, `sharpen`. Needs a loaded image.

## unwarp

```text
unwarp [-noexpand] [-order=0|1|3] [-fill=0]
```

Unwarp: draw the frame again on the tangent plane, removing the SIP distortion

Needs a loaded image.

## update_key

```text
update_key key value [keycomment]
```

Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)

Needs a loaded image.

## veralux_alchemy

```text
veralux_alchemy [-sensor=Generic_OSC] [-unmix] [-no_bg] [-no_fit] [-boost=100] [-mix=0,100,100]
```

VeraLux Alchemy: dual-band narrowband normalization, quantum unmixing and palette mixing

Also: `alchemy`. Needs a loaded image.

## veralux_curves

```text
veralux_curves [-rgbk=x:y;..] [-r=..] [-g=..] [-b=..] [-l=..] [-s=..] [-c=..] [-range_<channel>=min,max,feather]
```

VeraLux Curves: Akima-spline curves per channel (RGB/K, R, G, B, Lab L, HSV S, Lab chroma) with luminance range masks

Also: `vcurves`. Needs a loaded image.

## veralux_hms

```text
veralux_hms [-log_d=2.0] [-b=6.0] [-conv=3.5] [-space=Rec.709] [-mode=ready_to_use|scientific] [-target_bg=0.20] [-unified=0] [-grip=1.0] [-shadow=0.0] [-expansion=0.0] [-adaptive_anchor] [-auto]
```

VeraLux HyperMetric Stretch: precision linear-to-nonlinear photometric stretching engine

Also: `hms`, `hypermetric`. Needs a loaded image.

## veralux_nox

```text
veralux_nox [-aggression=50] [-stiffness=2.0] [-no_automask] [-stars=list.lst]
```

VeraLux Nox: gradient removal by a weighted thin membrane on a coarse grid, with star veto and linked pedestal

Also: `nox`. Needs a loaded image.

## veralux_revela

```text
veralux_revela [-texture=0] [-structure=0] [-shadow_auth=33] [-no_stars] [-mask]
```

VeraLux Revela: multiscale structure and micro-contrast enhancement engine

Also: `revela`. Needs a loaded image.

## veralux_silentium

```text
veralux_silentium [-intensity=25] [-guard=50] [-chroma=30] [-shadow=10] [-no_adaptive] [-luma] [-no_stars] [-no_auto_starless] [-stars=list.lst]
```

VeraLux Silentium: stationary wavelet denoiser with signal gating, detail guard and star protection

Also: `silentium`. Needs a loaded image.

## veralux_starcomposer

```text
veralux_starcomposer [-starless=file] [-log_d=1.0] [-b=50] [-grip=50] [-shadow=0] [-lsr=0] [-reduction=0] [-healing=0] [-space=Rec.709] [-noadaptive] [-add]
```

VeraLux StarComposer: star mask stretching with rational tone mapping and composition over the starless image

Also: `starcomposer`. Needs a loaded image.

## veralux_vectra

```text
veralux_vectra [-shadow_auth=0] [-no_stars] [-h_red=0] [-s_red=0] [-h_yellow=0] [-s_yellow=0] [-h_green=0] [-s_green=0] [-h_cyan=0] [-s_cyan=0] [-h_blue=0] [-s_blue=0] [-h_magenta=0] [-s_magenta=0]
```

VeraLux Vectra: LCH vector colour grading with luminance lock, shadow authority and star protection

Also: `vectra`. Needs a loaded image.

## visu

```text
visu low high
```

Pipeline visu: the two levels the image is displayed from and to

Needs a loaded image.

## wavelets

```text
wavelets [-type=1|2] [-layers=6] [-w1=1] ... [-w6=1] | wavelets -mode=layers|atrous|reconstruct [...]
```

Wavelets: a trous decomposition and reconstruction with one gain per layer, or its transform steps

Also: `wavelet`, `atrous`, `wrecons`. Needs a loaded image.

## wavescale_dark_enhance

```text
wavescale_dark_enhance [-scales=6] [-boost=5] [-mask_gamma=1] [-iterations=2] [-mask=file]
```

WaveScale Dark Enhance: the negative wavelet details of the dark areas pushed further down

Needs a loaded image.

## wavescale_hdr

```text
wavescale_hdr [-scales=5] [-compression=1.5] [-mask_gamma=5] [-dim_gamma=1] [-opacity=1] | -layers=5 -amount=1
```

AstroT WaveScale HDR: a trous compression of the coarse scales under a luminance mask (or the scripting form, a per-channel sharpening)

Needs a loaded image.

## wcs_grid

```text
wcs_grid [-out=file.svg] [-step=arcmin]
```

Pipeline wcs_grid: WCS coordinate grid overlay as SVG

Needs a loaded image.

## wcs_mosaic_builder

```text
wcs_mosaic_builder file1.fit file2.fit [...] [-out=mosaic.fit] [-reference=0] [-feather=100]
```

Combine plate-solved images into one sky-correct mosaic FITS

Also: `mosaic`, `build_mosaic`, `mosaicmaster`, `surfacemosaic`.

## whitebalance

```text
whitebalance [-mode=star|manual|auto] [-r=g] [-g=g] [-b=g] [-threshold=50] [-matrix[=0.7]]
```

White Balance: the gains of the median detected star, manual per-channel gains or the grey-world estimate

Also: `white_balance`. Needs a loaded image.

<!-- prettier-ignore-end -->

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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The manual of the Help & Tutorial window: one text, in a plain markup the window draws
//! (`# `, `## ` and `### ` headings, `- ` bullets, `**bold**` and `` `code` `` spans). An `@tool`
//! line stands for the title and the description that `tool_guide` has for a command.

pub const MANUAL: &str = r#"# Astrophotography Processing Guide
Welcome! This guide covers the tools and workflows available in this application.
This single guide explains the whole application from the first start to the final image. Scroll through it, or use the Tool Search panel to reach a tool directly.
## Before You Start
- **Optional models:** manage downloadable AI models in Settings; configure any required external processing tool there.
- **Plate solving:** the native solver needs nothing to install: it matches the stars with the Gaia catalog online, from the center of the field and the pixel scale. ASTAP, when installed, solves offline with its own star database.
- **External processing tools:** set their locations in Settings when a model or workflow requires them.
- **Online catalogs:** some astrometric and photometric tools query remote services; a query that fails for a passing reason is tried again after a pause, on the mirrors too, the console reports connection problems, and the tools are available again when service resumes.
## Recommended Workflow
Follow these steps in order. The order matters: every step prepares the data for the next one, and some tools only work on linear data, before the stretch.
### 1. From Frames to a Stacked Image
- **Convert:** turn the lights, darks, flats and biases into sequences (Stacking, Convert Images to Sequence).
- **Calibrate:** subtract the master bias and the master dark and divide by the master flat (Stacking, Preprocessing).
- **Register:** align every frame on the reference with the stars (Stacking, Registration). Mosaics are registered from their plate solutions. The raw frames of a color camera are debayered by themselves; the result of an earlier stack is left out.
- **Stack:** combine the aligned frames with rejection and normalization (Stacking, Stacking). For a mosaic add the feathering; the overlap normalization suits a few panels, and with many frames it takes minutes.
- **Or run a script:** put the frames in the folders biases, darks, flats and lights, choose the folder that holds them with the house icon at the top left and run a script such as OSC_Preprocessing (Stacking, Run Script): it does these four steps in one click, for color cameras, mono cameras and mosaics.
### 2. On the Linear Image
- **Crop:** remove the dark or uneven edges that the alignment leaves around the image.
- **Remove gradients:** correct the uneven sky background before color calibration, using a background-extraction or gradient-removal tool.
- **Solve the field:** Plate Solving writes the sky coordinates in the header. The color calibration and the annotations need them.
- **Calibrate the color:** use SPCC or PCC for a color based on the real spectra of the stars, then remove any residual green with SCNR.
- **Sharpen and denoise:** run the deconvolution and the first noise reduction now, while the data is still linear.
### 3. The Stretch
- **Separate the stars (optional):** create starless and stars-only layers so the background object and stars can be processed separately, then recombine them.
- **Stretch:** make the image visible for good with Auto Stretch, Histogram or GHS. The Auto Stretch of the display never changes the pixels: it only shows them.
### 4. On the Stretched Image
- **Refine:** adjust contrast and color with Curves and Saturation, using masks to work only where it is needed.
- **Final noise reduction:** remove what the stretch has made visible, without flattening the details.
- **Put the stars back:** Star Recomposition returns the stars to the processed nebula, with their own intensity.
- **Save and export:** keep a 32-bit FITS or XISF master of the work, and export a TIFF, PNG, JPEG or WebP for publication.
## Consoles and Logs
The console on the left shows the messages of the application and of the commands you type there. Conversion, calibration, registration, stacking, planetary stacking, scripts and the other tools with a console of their own keep their log in their own window, line by line while they work.
## Getting Started
Supported inputs and outputs include FITS/FIT, XISF, TIFF/TIF, PNG, JPG/JPEG, WebP, JXL, BMP, NetPBM, plus common camera RAW formats when the necessary decoder is available.
- **Open Image:** Click Open or press Ctrl+O
- **Save Image:** Click Save or press Ctrl+S
- **Recent files:** the Open and Project menus list the last images and the last projects; Clear List empties the list.
- **Drag & Drop:** Drag files directly onto the workspace; a folder dropped on the Stacking, Calibration, Registration, Planet Stacking or Live Stacking window becomes the folder of its frames, and one dropped elsewhere opens in Sort Frames
- **End of long tasks:** when a task of more than 10 seconds ends while AstroT is in the background, its icon flashes in the taskbar (it bounces in the Dock on macOS)
- **From the file manager:** images, workspace projects (.astrotproj) and scripts (.atsf) open in AstroT with a double click or Open With; FITS and XISF images keep the program chosen for them as default.
## Tool Search & Discovery
Find and launch any tool quickly using the integrated Tool Search panel. Use arrow keys to navigate and Enter to launch.
### Image Stats Widget
Panel widget that computes and displays global pixel statistics, FWHM, roundness, and photometry for the active image.
### Welcome Dialog
Startup screen displaying a quick start guide and preliminary setup instructions for new users.
- **What would you like to do?:** the workspace offers eight functions in its top right corner. Right click one to put another function in its place, or to go back to the default ones. The panel gives way to the tools: it comes back when none is open. The panel can be turned off in Settings.
- **First Steps:** a card in the corner of the workspace follows the first image through a complete workflow, from the crop to the color calibration, the stretch and the save. It goes on when each step is done, and any step can be skipped; the First Steps button of the welcome window opens it again.
## Workspace Projects
Organize your astrophotography workflow using Workspace Projects. A project maintains a dedicated working directory where all associated images, calibration files, and processing results are stored.
### Creating a New Project
To create a new workspace project:
- Open the Project menu and choose New Workspace Project...
- Enter a project name and select a directory location
- The project becomes active and sets its directory as the working location
- All subsequent Open and Save operations default to the project directory
### Opening an Existing Project
To work with an existing project:
- Open the Project menu, choose Open Workspace Project..., and select the saved project file.
- Opening another project closes the current one and makes the new folder the working directory
- The project's working directory automatically becomes the default location for file operations
### Project Benefits
- Isolation: Keep different imaging sessions completely separate
- Organization: All related files (lights, darks, flats, processed results) in one place
- Context: Scripts and processing operations maintain awareness of project-specific paths
- Portability: Move entire projects to different machines with all relative paths intact
### Working with Projects
- One Project at a Time: opening a project closes the current one; closing it keeps the current working directory
- Unsaved Changes: closing the project, opening another one or quitting the application asks whether to save the changes
- Save and Delete: Save the current project or create a named copy; deleting a project removes its data folder and offers to delete the project files that point to it
- Closing Project: Use Project > Close Workspace Project to deactivate the current project
- What a Project Keeps: the images as they are on the screen, with their masks, the steps of their histories and the windows. Saving and opening go on in the background, with their progress in the status bar; a save that fails or is stopped leaves the last version as it was
### History Panel
The History panel, located in the sidebar, shows the complete undo/redo stack for the currently active image window:
- The topmost entry represents the original unmodified state of the image
- Each subsequent entry corresponds to a processing operation that has been applied
- The current state is displayed in bold so you can immediately locate your position in the history
- **Save as Script...:** saves the steps applied as a JavaScript file; opened in the Script Console, it runs the same tools with the same settings on another image
- **Compare...:** shows the image before its last step beside the image of now; with an earlier step chosen in the list, that state beside the last one
- **Buttons of a step:** a click on a step in the list brings the image to it, and the buttons above the list act on it. Change the Settings opens its tool with the settings it had, on the image as it was before that step; Apply asks whether the steps after it are repeated with their settings, go with the change on a new image while this one keeps its history, or are removed. Remove this Step takes it out, and New Image from this State makes a copy
- A step made by hand, by a script or with another open image cannot be repeated: a change before it can go on a new image or remove the steps after it, and AstroT says which one stops them
- **Undo the Change of the History:** puts the steps back as they were, until the image changes again and when the memory has room for both versions
- **Large images:** when the steps fill the memory, the older ones go to temporary files on the disk and Undo still reaches them. At least 10 GB of the disk always stay free: without room there either, a notice appears before the oldest steps are removed
- **Apply to a Folder...:** opens Batch Processing with the steps applied, to run them on every image of a folder
@tool checkpoint_save
@tool jsonmetadata
## Navigation Controls
- **Zoom In/Out:** Mouse wheel or Ctrl + and Ctrl -
- **Pan:** Click and drag to move around the image
- **Fit to Window:** Press Ctrl+0
- **1:1 Zoom:** Click the 1:1 button for 100% zoom
- **Undo/Redo:** Ctrl+Z / Ctrl+Shift+Z
- **Preview of a tool:** the mouse wheel zooms, a drag moves the image and a double click fits it; the bar under the preview has -, +, Fit, 1:1 and the current zoom
- **Values of a tool:** move the slider, type the number in its box or change it with the arrows
- **Right click on an image:** fit to screen, 100% zoom, copy of the view to the clipboard, save, Rotate & Crop and Compare Images
- **Status bar:** the size, the channels and the depth of the active image, then the pixel under the pointer; while something runs, its progress and the Stop button
- **Favorites and Recent Tools:** at the top of the Process menu. The star that appears at the end of a row puts the tool among the favorites, or takes it away
- **Long operations:** the Stop button ends them; the computer does not go to sleep until they finish, and a warning comes before the start when the disk has not enough room
- **After a crash:** AstroT keeps a copy of the images not saved yet, made shortly after the last change, and offers to open them again at the next start. The copies go when the images are saved or closed
### View Management
- Open multiple image views in independent subwindows with preserved image aspect ratio
- Tile views automatically (grid, horizontal, vertical) for side-by-side analysis
- Collapse (shade) views to title bars and monitor them from the right-side preview panel
- Optionally hide minimized/collapsed views from the workspace while keeping quick preview access
- Use the magnifier (cursor-following loupe) for precise focus checks while navigating
## Display Modes
Use the dropdown menu in the toolbar to change visualization:
- **Linear:** Raw pixel values without stretch
- **Auto Stretch:** Automatic histogram stretch for best visibility
- **Histogram:** Histogram equalization
- **ArcSinh:** Non-linear stretch preserving star colors
- **Square Root / Logarithmic:** Alternative stretches
- **Lock Auto Stretch:** the last row of the display menu shows every image with the automatic stretch of the active one, so that their brightness and their background can be compared; the button of the menu stays lit until it is turned off
Tip: Toggle RGB Link to stretch channels independently or together.
### 24-bit Display Stretch
Enable in Settings for smoother gradients and reduced banding in auto-stretched previews. Uses high-precision floating-point calculations instead of 16-bit histogram binning. Burn Display follows the same setting in every mode, inversion and false color included.
## Stretch Tools
### Auto Stretch
Brings a linear image, still dark after the stack, to its final look in one step. Start from the values it opens with and change them one at a time: the preview follows.
- **Median:** the brightness of the sky; the subject and the stars follow it
- **Shadows:** how much the darkest parts stand out from the sky: higher gives depth to the dark nebulae and shows more noise
- **Midtones:** brightness of what lies between the background and the cores: lower it when a nebula or a galaxy looks washed out, raise it to bring up the faint parts
- **Highlights:** how much of the bright cores is recovered: they keep their detail and their colors instead of turning white
- **Contrast:** how much the subject stands out, without changing the brightness of the sky
- **Stars and Color:** how much the stars stand out, and how strong the colors are; at 0 the image is gray
### GHS (Generalized Hyperbolic Stretch)
Advanced stretch tool with full control:
- **D (Stretch):** Controls stretch intensity (0-10)
- **B (Intensity):** Local intensity adjustment (-5 to 15)
- **SP (Symmetry Point):** Focus point for stretch (click on image to pick)
- **LP/HP (Protection):** Protect shadows/highlights from clipping
- **BP (Black Point):** Set black clipping level
### Curves Transformation
Changes brightness and contrast with a curve you draw over the histogram. Click to add a point and drag it: up brightens those tones, down darkens them. A gentle S shape adds contrast. Use it on an image already stretched.
### Histogram Transformation
Brightens the image by hand with three sliders under the histogram. Move the midtones to the left first, to bring out the faint parts, then bring the shadows close to the start of the peak without cutting into it. Leave the highlights at 1 to protect the stars.
### ArcSinh Stretch
Brightens a linear image and keeps the ratio between the colors, so that the stars do not turn white. Raise the stretch factor until the faint parts show, then raise the black point a little to darken the sky.
### Star Stretch
Specialized tool to stretch stars while preserving their color and size:
- **Stretch Amount:** Controls the non-linear expansion of stars.
- **Color Boost:** Increases color saturation specifically for stars.
- **SCNR:** Optional green noise removal during the stretch.
@tool thresh
## Color Management
### Auto Background Extraction (ABE)
Removes gradients and light pollution from your image:
- Draw exclusion areas on the image to keep the object out of the samples; Clear Selections removes them
- Set the degree of the polynomial background model, with an optional radial (RBF) refinement
- Normalize Background aligns the backgrounds of the channels; leave it off after a photometric color calibration
### Photometric Color Calibration (PCC)
Calibrates colors using star catalog data:
- Requires plate-solved image (WCS data)
- Uses reference stars for accurate color calibration
- Before the calibration, the stars of the image are compared with the catalog: when the plate solution does not fit them, the tool stops and offers to solve the image again
### Background Neutralization
Neutralizes color casts in the background sky:
- Select a region of pure background
- The tool will balance RGB channels
### PCC Distribution
Visualizes the color distribution of stars after Photometric Color Calibration:
- Shows Red/Green and Blue/Green scatter plots
- Compares measured star colors (Image) vs expected colors (Catalog)
- Opens with Show Star Color Distribution in the Photometric Color Calibration window, once a calibration is done
- Useful for verifying calibration accuracy
### SCNR (Selective Color Noise Reduction)
Removes the green cast that color cameras often leave in the sky and in the nebulae: almost nothing in the sky is really green. Use it after the color calibration, and lower the amount if the image turns magenta.
### SPCC (Spectrophotometric Color Calibration)
Scientific color calibration based on spectral response curves and stellar photometry:
- Uses spectral database data (filters, sensors, SED curves) for physically grounded calibration
- Works with plate-solved images and measured star photometry
- Before the calibration, the stars of the image are compared with the catalog: when the plate solution does not fit them, the tool stops and offers to solve the image again
- Supports model fitting and optional chromatic gradient correction
### Saturation
Makes the colors stronger or weaker, all together or only around the hue you choose. Work on a stretched image and in small steps; keep the background factor low, so that the noise of the sky does not become colored.
### Workspace Color Management
Workspace-level color management keeps display and processing behavior consistent across tools and sessions.
### Catalog Background Extraction (CBE)
Advanced background extraction using catalog reference images:
- Retrieves a reference image from an online sky survey using the image's WCS coordinates.
- Compares your image with the reference: what the reference shows is sky and stays, what only your image shows is gradient and is removed
- The two DSS2 surveys cover the whole sky; DSS2 Red also shows the nebulae in H-alpha
- NSNS shows the wide and faint nebulae best, without saturation; it covers the sky north of about -17° and its license is for non-commercial use
- Needs the plate solution of the image: when it is missing, the image is solved first
### Temperature & Tint
Adjust the color balance of the image by shifting towards warm (red) or cool (blue) tones and balancing green/magenta tints. Useful for manual white balance correction.
### Magenta Correction
Reduces the magenta cast of stars and nebulae by pulling the blue channel toward the green one in magenta pixels:
- **Amount:** strength of the correction
- **Luma Threshold:** only the pixels brighter than the threshold are corrected
- **Restrict to Stars:** only the stars are corrected, through a star mask
### Selective Color Correction
Adjust colors within a specific hue range without affecting other colors:
- Select a color range using presets (Red, Green, Blue, etc.) or custom hue values
- Adjust Cyan/Magenta/Yellow, RGB, Luminance, Saturation, and Contrast for the selected range
- Use Smoothness to feather the selection edges
@tool selective_lum
@tool whitebalance
@tool ddp
@tool hips_fetch
@tool icctool
@tool soft_proof
## AI Processing
### AI-Assisted Processing
Optional AI tools handle deconvolution, noise reduction, background extraction and star separation: GraXpert, StarNet, Cosmic Clarity, the Aberration Remover and the RCAstro tools. Each tool leaves the current image unchanged and opens its result as a new image named after the tool (for example _starless, _graxpert, _cc, _bxt). Models and external programs are configured in Settings.
@tool cosmic_clarity
@tool graxpert
@tool starnet
### RCAstro
BlurXTerminator, StarXTerminator and NoiseXTerminator run through the RCAstro command line, installed separately from the RCAstro website.
Activate each license once with RCAstro itself (rc-astro license in a terminal): AstroT never asks for license codes. In Settings, set the executable if it is not found automatically and use the license status buttons to check the activation.
RCAstro downloads each AI model the first time a tool runs; Download All Models in Settings fetches them in advance. StarXTerminator can also create a stars-only image, opened beside the starless one.
### Aberration Remover (RAR)
Makes round again the stars that the optics have deformed, such as the ones stretched by coma or astigmatism in the corners, with an AI model. Use it on linear data, before the sharpening. The model is downloaded the first time.
### AI Components
The AI tools and the Python scripts run on components that the setup does not bring, so that it stays small. AstroT asks to download them the first time a tool needs them; after a No it asks again the next time, and they can be downloaded at any moment from Process > AI Processing > Download AI Components or from the Settings. A download that stops goes on from where it was.
## Image Pipeline
The image pipeline moves from preprocessing to stacking in this order: Conversion -> Calibration -> Registration -> Stacking.
### Image Conversion
Convert raw images to a standardized format before processing:
- **RAW to FITS:** Converts camera RAW (CR2, NEF, ARW, etc.) to FITS format with metadata preservation
- **Debayer:** Converts Bayer pattern (OSC/DSLR) images to full RGB color
- **Format Normalization:** Ensures all input images are in the same format (FITS recommended for astrophotography)
- **Batch Processing:** Convert multiple files at once
- **Metadata Handling:** FITS keywords and image properties are automatically transferred to preserve EXIF data
### Sort Frames
Tells the lights, darks, flats, dark flats and bias of a folder apart, and makes from them the folders the scripts use.
- **Images in:** the folder with the images, in any order, also in folders inside it: FITS, XISF, TIFF and RAW. The kind, the exposure, the filter, the gain and the temperature are read in the headers; where a header says nothing, the names of the files and of the folders count
- **Images found:** a row for the frames alike; the box at its left corrects what they are, or leaves them out
- **Folders to stack:** one for each object, filter and exposure, and for each night with flats of its own, with the darks, the flats and the bias that go with those lights. Open Script opens the right script on that folder
- The originals stay where they are: the folders hold a second name of each file, which takes no room, or a copy on the disks that do not allow it
### Image Calibration
Corrects light frames using master calibration images to remove instrumental signature and improve image quality:
- **Master Bias:** Removes the electronic noise floor introduced by the camera sensor
- **Master Dark:** Removes thermal noise that accumulates over exposure time
- **Master Flat:** Corrects vignetting and uneven illumination across the field of view
Calibration Workflow:
- Create the masters in this order: bias, dark, flat. The bias is taken off the flats, and off the lights only when there is no master dark, which already holds it
- Load Light Frames: Select all science images to be calibrated
- **Masters beside the lights:** a master in a masters folder, or named as one in a folder beside the lights, is put in its empty field by itself when it goes with them
- **Masters folder:** choose the folder that holds your masters, and the bias, the dark and the flat taken like the lights are put in their fields; the log says which ones and what is missing. For the flats, the ones of the nearest night win. The folder is remembered
- Apply Calibration: The Calibration Dialog applies masters in the correct order
- Before the start, the size, exposure, gain, offset, temperature and filter of the masters are compared with the ones of the lights: a master that does not match can be left out with one click
- Optional Normalization: Flat field normalization normalizes the flat frame before division
- Output: Calibrated light frames ready for registration
- Registration and Stacking open on the frames of the step before: calibrated, then registered. The Frames list goes back to the images of the folder
- The masters go to a masters folder next to their frames, and the stacked image to astrot_result
Tip: Create separate master frames for each filter (e.g., L, R, G, B, Ha, OIII, SII)
### Image Registration
Aligns a sequence of calibrated images to a common reference frame using star-based registration with sub-pixel accuracy:
- **Star Detection:** Identifies bright stars in each image as reference points
- **Transformation:** Computes translation, rotation, and optional scale corrections
- **Sub-pixel Accuracy:** Aligns images with precision better than a single pixel for optimal stacking results
- **Reference Frame:** First image in sequence used as reference (or manually selected)
Registration Parameters:
- **Transformation:** shift, similarity, affine or homography
- **Min Star Pairs and Max Stars:** the matched stars a frame needs, and the most stars detected on it
- **Two-pass and Drizzle:** pick the best reference in a first pass; drizzle the frames to a larger scale
- **External reference:** a FITS image outside the sequence to align on. To join several nights, register each one in its own folder on the same image, then add the registered sequences in the Stacking window
Tip: Registration must be completed before stacking; misaligned frames will produce low-quality stacks
### Image Stacking
Combines registered images to reduce noise and increase signal-to-noise ratio (SNR). Different stacking modes offer various trade-offs between noise reduction and artifact rejection:
- **Average:** Simple mean of all pixels. Fast but sensitive to outliers (cosmic rays, hot pixels).
- **Median:** Middle value of sorted pixels. Excellent outlier rejection but slower than average.
- **Sigma and MAD Clipping:** reject, iteratively, the pixels beyond N standard deviations (or median absolute deviations) from the median
- **Winsorized Sigma:** Similar to Kappa-Sigma but replaces outliers with clipped values instead of rejecting them completely.
- **Linear Fit and Generalized ESD:** rejection around a fitted line, and the Generalized Extreme Studentized Deviate test for large stacks
Advanced Stacking Options:
- **Image Weighting:** weight the frames by noise, weighted FWHM, star count or the number of stacked images
- **Scaling:** Normalize brightness variations between frames
- **Normalization Mode:** additive or multiplicative, with or without scaling; Fast normalization uses quicker estimators
- **Overlap Normalization:** Levels the frames of a mosaic by measuring only the areas they share, using the statistics stored in the sequence file.
- **Feathering:** Blends the edges of the frames over the chosen distance, using distance masks kept in the cache folder of the sequence.
- **Crop the empty borders:** after the stack, cuts away the borders where no frame has data and keeps the largest rectangle with data on every side; useful with Maximize framing and for mosaics.
- **Quality Filters:** leaves out of the stack the frames with a FWHM, a background, a roundness or a number of stars outside the bounds you set
- **Percentile Clipping:** rejects the pixels too far from the median in proportion to it, for small stacks
- **Drizzle:** enabled at registration, it stacks undersampled frames at a larger scale
- **Suggest the Scale:** with Drizzle on, chooses the scale from the size of the stars, the number of the frames and the dithering, and says why in the console
- **Warnings before the start:** the settings that would spoil the result with the frames there are, each with a button that corrects it. They can be turned off in Settings, Stacking defaults.
- **Add Sequence:** stacks the registered frames of other nights together with the ones of the folder, in one run; the Acquisition Summary counts them all
- **Open Result:** brings the stacked image to the front. The window is reduced to its title bar; the arrow in the bar opens it again.
- **Acquisition Summary:** when the stack ends, a text to copy with the frames, the total integration by filter and by night, the gain and the sensor temperature
- **If you go on:** the Acquisition Summary also says how much the noise would drop with more hours under the same sky
- **Smart telescopes:** frames of a Seestar or of a DWARF, recognized from their header, can go through the script of that telescope, which converts, calibrates, registers and stacks them in one go; the script opens set to their folder and saves the result beside it.
Stacking Workflow:
- Load Registered Images: Select the aligned image sequence
- Choose Stacking Mode: Select algorithm matching your needs and data quality
- Configure Rejection: Set sigma levels or percentages based on frame count
- Configure Weighting: Optionally weight by quality metrics
- Configure Normalization: Select normalization method for frame scaling
- Execute Stack: Combine and output final integrated image
Tip: More frames allow aggressive rejection. With N=3 frames, use median. With N>10, sigma clipping with sigma=2.5 works well
### Multi-Night Stacking
Stacks the frames of several nights, each calibrated with its own darks, flats and bias.
- **Add Night:** the folder of a night, with the folders lights, darks, flats and bias inside, or a folder that holds all the nights; single frames or masters. The folders can also be dragged on the window, several at once
- **Shared frames:** a folder with the darks, bias or flats for the nights that have none of their own
- **Merge the exposure times in HDR:** when the lights have different exposure times, each time is calibrated with its own darks and stacked by itself, and the stacks are merged: a core burnt out in the long exposures comes from the short ones. The times are read from the header; the lights and the darks of several times can share a folder
- Every night is registered on the first one, then all the frames go in one stack; the nights must share the filter and the camera
### Planet Stacking
Stacks a planetary, lunar or solar video with multiple alignment points: the best frames of the sequence are aligned piece by piece and combined.
- **Frames:** the frames of the sequence, with their quality.
- **Alignment points:** where the disc is measured; their size and number decide how local the alignment is.
- **Advanced:** the step between the points, the size of their boxes and how far they are searched; the default values suit most videos.
- **Rotation:** the rotation of the disc during the capture, corrected before stacking.
- **Show Alignment Points:** shows the points on the first frame, to check them before the stack.
- **Open Result:** brings the stacked image to the front. The window is reduced to its title bar; the arrow in the bar opens it again.
- **Dark and flat before the stack:** optional; a master, or a film of darks and of flats, calibrates every frame before the stack
### Live Stacking
Stacks the frames of a watched folder while they are captured: every new frame is calibrated, registered on the first one and added to the running stack.
- **Folder:** the folder the capture software writes into; a frame is read only once it has been written completely.
- **Masters:** the master dark and the master flat that calibrate every frame.
- **Combination:** the average lowers the noise as the frames arrive; the maximum keeps the brightest value of every pixel, for star trails and meteors.
- **Align the frames on the stars:** turn it off for star trails, where the stars must leave their trace.
- **Start / Stop:** begins or ends the session; the stack shows in its own image window and grows with every frame.
- **Frame Quality:** frames whose stars are too wide, not round enough or too few are left out of the stack; with the weighting a softer frame counts less than a sharp one. The first frame is the reference and is always kept.
- **Filters:** with a mono camera every filter, read from the FILTER keyword, gets its own stack aligned on the first frame, and the stacks are shown together in color with the chosen palette.
- **Frames:** the measures of every frame in a plot; the frames left out of the stack are red, and a click on a point shows its values.
@tool convert
### Output & Quality Assessment
After stacking, the result is ready for post-processing:
- Statistical Quality: Check SNR improvement from number of stacked frames
- Visual Inspection: Inspect for comet trails, airplane tracks, or registration errors
- Background Removal: Apply ABE or CBE to eliminate gradients
- Color Correction: Calibrate colors using PCC or manual temperature adjustment
- Stretching & Enhancement: Apply GHS, curves, or AI tools for final presentation
## Channel Operations
### Extract Channels
Splits RGB image into separate R, G, B windows.
### Combine Channels
Joins separate red, green and blue images into one color image, which opens as a new view.
- **Red, Green, Blue:** an open image from the list, or a file chosen with Browse. The open images are matched to the channels by their name (_R, FILTER-G, blue) or by the FILTER keyword of their header
- **Luminance:** an optional mono image whose brightness replaces the one of the colors (LRGB)
- **Linear Fit (Match medians):** brings the channels to the same median before joining them
- **Layers:** up to eight images, each with its own color, weight and shift in pixels, in place of the three channels
### Linear Fit
Fits the levels of images linearly. Useful before combining separate channels into a color image, or to bring two images to the same brightness.
- **The channels of this image to each other:** the reference is the brightest channel, the faintest one, or R, G or B
- **This image to a reference, over a range of levels:** a line is fitted between the two images using only the levels from Low to High, so that stars and empty sky can be left out
- **This mono image to a reference, by the median:** the medians of the two images are made equal
### Star Recomposition
Puts the stars back on an image from which they were removed. Open the starless image, choose the one with only the stars, and brighten them as much as you like: only the stars are stretched here, so that they can stay small and colored over a bright nebula.
### Image Blending
Advanced tool to blend two images (Base and Top) with common layer-blending modes and range masking:
- **Supported Modes:** Normal, Multiply, Screen, Overlay, Add, Subtract, Difference, Soft Light, Hard Light.
- **Range Masking:** Control the range of pixels from the top image that are applied using Low/High range and feathering.
- **Channel Choice:** Select specific channels (R, G, B, or All) when blending a monochrome image onto a color one.
### Debayer
Turns the raw frame of a color camera, which looks like a gray checkerboard, into a color image. Leave the pattern on automatic: change it only if the colors come out wrong. Frames to be calibrated with darks and flats must be debayered after the calibration.
### Extract Luminance
Extracts the luminance (brightness) channel from an RGB image into a separate grayscale window. Useful for processing the L channel independently before recombining.
### Recombine Luminance
Replaces the luminance channel of an RGB image with a processed version. Select the source luminance and target color image, then blend with adjustable intensity.
### Remove Pedestal
Subtracts the black floor of the image: its minimum, a low percentile or the first non-zero value, per channel or on all channels together. Useful before stretching to ensure true black levels.
### Perfect Palette Picker
Create stunning narrowband composites with full control:
- Mix Ha, OIII, and SII channels with adjustable intensity
- Choose from presets like SHO (Hubble), HOO, HSO, Foraxx, and more
- Preview of the color palette
### Continuum Subtraction
Enhances narrowband details by subtracting broadband continuum/star light:
- The stars of the two images give the scale of the continuum, which is then subtracted: only emission stays, while a nebula that reflects the light of its stars goes dark
- Adjust Q-Factor to control subtraction strength
- Reveals faint nebular structures hidden by stars
### Align Channels
Aligns multiple open images to a reference using star registration:
- Ideal for aligning separate narrowband or RGB channel exposures
- Supports translation, rotation, and scale correction
- **The channels of one color image:** the second choice of the window. It lines up red, green and blue of a single image on the reference channel, which does not move; green suits most images
- **Method:** Shift and rotation for channels taken at different times or with a different framing; Lateral color of the optics when the stars have red and blue edges that grow towards the corners, best used before cropping
- **Show Preview:** opens the four corners of the color image before and after the alignment. If red or blue is still off, the sliders of Adjust by Hand move that channel at the corners, sideways or up and down, and the corners follow at once. Align then writes the image the preview shows
### NB to RGB Stars
Blends narrowband star channels with RGB star data:
- Load Ha, OIII, and SII narrowband star channels
- Optionally add OSC broadband star data
- Adjust Ha:OIII ratio, star stretch, and color saturation
### Narrowband Normalization
Normalizes and balances narrowband channels for compositing:
- Supports Ha/OIII/SII with multiple blend and lightness modes
- Dynamic range compression with highlight recovery
- Compatible with pure narrowband and mixed narrowband/OSC workflows
@tool nbextract
@tool nb_integration
@tool swap_rb
@tool mono_to_rgb
## Filters & Enhancement
### CLAHE
Contrast Limited Adaptive Histogram Equalization. Enhances local contrast in different regions of the image:
- **Clip Limit:** Controls contrast amplification. Higher values increase contrast but may introduce noise.
- **Grid Size:** Size of tiles for local processing. Smaller tiles increase local detail.
### Wavescale HDR
Multiscale HDR transformation to reveal details in both highlights and shadows:
- Uses wavelet decomposition to process different structural scales
- **Compression:** Controls dynamic range compression strength
- **Scales:** Number of wavelet layers to process
- **Mask Gamma:** Adjusts protection of bright areas
### Multiscale Decomposition
Decomposes the image into multiple wavelet layers for local editing:
- Each layer represents structures at a specific spatial scale
- Independently adjust gain, threshold, and noise reduction per layer
- Preview individual layers or the final recomposed result
- Send the result to a new image or apply it to the current one
### Star Halo Removal
Weakens the glow that filters and optics leave around the bright stars. Start from the lowest level and raise it until the halo fades: too much leaves dark rings. Say whether the image is still linear.
### Morphology
Applies morphological operations (Erosion, Dilation, Opening, Closing, Gradient, Top Hat, Black Hat) to modify the shape and size of structures in the image, such as stars. Useful for star reduction or enhancing fine details.
@tool deconv
@tool denoise
@tool unsharp
@tool wavelets
@tool freqsep
@tool epf
@tool banding_reduction
@tool linear_defect
@tool cosme
@tool isophote
@tool neg
@tool wavescale_dark_enhance
## Stars, PSF & Optics
### Star Analysis
Measures the shape and size of the stars of the image:
- A histogram of the half flux radius (HFR) or of the flux, and a table with the median, smallest, largest and standard deviation of HFR, FWHM, eccentricity, axes, orientation and flux
- The median star, which can be saved as a kernel for the deconvolution
### Aberration Inspector
Displays a 3x3 grid of zoomed panels from the corners, edges, and center of your image. Useful for evaluating optical quality, coma, and field curvature across your frame.
@tool synthstar
@tool psf_kernel
@tool dynpsf
@tool dither_analysis
@tool focal_plane
@tool plot
## Astrometry & Photometry
### Plate Solving
Identifies the exact sky coordinates of your image:
- Adds WCS (World Coordinate System) metadata
- Required for PCC and annotation tools
- The native solver matches the stars with the Gaia catalog online, from the center of the field and the pixel scale (read from the header when present)
- Object names can be typed in any way: m42, M 42 and Messier 42, or ngc7000 and NGC 7000, are the same object
- ASTAP, when installed, solves offline with its own star database, also without a known center
### Image Annotator
Manual + automatic annotation system for scientific overlays and presentation exports:
- Automatic catalogs: Messier, Caldwell, NGC, IC, LdN, Sh2, HyperLeda (PGC), Stars and Constellations, with a compass
- Optional WCS RA/Dec grid overlay with dynamic spacing
- Manual drawing tools: circles, rectangles, arrows, and text labels
- Undo/Redo editing workflow with persistent annotations across reopen
- Use Save with Burn Annotations to imprint overlays into exported display images
### WCS Mosaic Builder
Assembles multiple plate-solved images into a single seamless mosaic:
- Select two or more open images - all must carry valid WCS astrometric solutions
- Choose a reference anchor image that defines the output projection plane and pixel scale
- Every panel is brought to the level of the reference before the blend, so that the joins do not show
- Set the feathering distance (pixels) to control the width of the blending transition between panels
@tool copy_astrometry
@tool astrometric_distortion
@tool unwarp
@tool eqcrop
@tool field_rotation
@tool catalogue_export
@tool gaia_library
### Asteroids and Comets
Shows which asteroids, comets and planets were in an image when it was taken.
- The image must be plate solved and have its date in the header; the objects come from an online archive
- **Magnitude limit:** the faintest objects to show; a single exposure rarely goes beyond 19 or 20
- **Observatory code:** the one of the Minor Planet Center, if you have it: from the surface of the Earth the nearest asteroids are seen in another place
- **Time correction:** hours to add when the camera wrote the local time: with a wrong time every object is drawn shifted along its path
- The objects are drawn over the image with name and magnitude, also in the exports with annotations; Hide Them removes them and Save List... writes them to a table
### Asteroid Measurement
Finds what moves among the stars over the images of one night, and measures its position and magnitude for the Minor Planet Center.
- **Images in:** the folder with the calibrated images of one field, four at least and better over an hour or more; they need not be registered. Do not use the stack: there the asteroids are gone
- **Fastest motion:** objects faster than this are not looked for: raise it for the asteroids that pass near the Earth
- **Time correction:** hours to add when the camera wrote the local time: the positions are worth nothing with a wrong time
- **Find:** the known objects are listed with their name, the unknown ones with a provisional name that you can change; Play runs the images one after the other and a click on an object shows it enlarged
- **Add by Hand:** an object that the search has missed is measured from two clicks, on two images far apart in time
- O-C, shown by the pointer over the values of a known object, is how far it was found from the expected place: some arcseconds for all the objects along their motion mean a wrong clock
- **Write the Report:** makes mpc_report.psv, in the ADES format the Minor Planet Center asks for, and mpc_report.txt with the older lines of 80 characters, in the folder of the images. An unknown object must be seen on two nights before it is sent, and a first report without a code serves to ask for one
### Light Curve
Measures a star over the images of a night, or of many: variable stars, transits of exoplanets, asteroids that turn.
- **Images in:** the folder with the images of one field, calibrated. They need not be registered: each one is matched to the image shown by its stars, also after the telescope has turned the field over. Calibration frames, stacks, other filters and copies of the same exposure are left out, and the log says which
- **Click to choose:** the star to measure, the comparison stars and a check star; a second click lets a star go. Without comparison stars, steady ones about as bright as the target are chosen by themselves
- **Magnitude:** with the known magnitude of one comparison star or more the curve is in magnitudes, otherwise it is the difference from the comparison stars
- **Aperture and Sky ring:** the circle the light is summed in and the ring the sky is measured in; 0 takes them from the size of the stars
- **Curve:** the measures with their errors and, if there is one, the check star, whose scatter tells how far the curve can be trusted; the pointer shows the values of a point
- **AAVSO Report:** with an observer code, the name of the star and the magnitude of a comparison star the report for AAVSO is written too
- **Find the Period:** once the curve is measured, opens Period Analysis with it
- The results are written in the folder of the images: light_curve.csv with every value, light_curve.dat with date, magnitude and error for the sites that collect the curves, light_curve.png with the plot
### Period Analysis
Finds the period of a variable star, of a binary or of an asteroid that turns, and draws the curve folded on it.
- **Light Curves:** the files light_curve.csv of the Light Curve window, one for each night, or other tables with date, magnitude and error; the times are corrected for the motion of the Earth when the curve holds them
- **Search:** the shortest and the longest period are taken from the points; raise the waves for narrow eclipses, and bring the nights to one level when they have different comparison stars
- **Folded Curve:** all the points in one turn, drawn twice, with a color for each night; if the two minima of a binary are laid over each other, press Double
- **Periodogram:** how well each period explains the points; the other peaks, often a day apart, are the ones the pauses between the nights can confuse with the true one, and a click tries them
- **Save:** writes folded_curve.csv and folded_curve.png next to the first curve
@tool magnitude_measure
@tool snr_tool
@tool supernova_scan
## Planetary & Solar
@tool slap
@tool derotate
@tool planet_wavelets
@tool solar_process
### Lunar & Solar Mosaic
Joins the panels of the Moon or of the Sun into one image, without a plate solution:
- Use panels already stacked and processed, at the same scale, that overlap by a tenth at least: the open images are listed by themselves, and Add Files... adds others
- The panels are aligned from craters, sunspots and the other details of the surface; the ones with no details in common are left out and marked in the list
- Follow the seeing bends the panels by the small shifts left by the air, so that the details meet at the seams
- Match the brightness of the panels evens out their exposure, and Blend sets how wide the fade across the seams is
- The preview shows the mosaic and the borders of the panels; Create Mosaic makes it at full size as a new image
@tool planetproj
## Utilities
### Pixel Math
Apply mathematical expressions to images:
- Combine images with formulas
- Use $T for the target image, image files between $ signs ($file.fit$), the channels r, g, b and the references I1 to I10
### Rotate & Crop
Crop and rotate the image with precision:
- Draw a crop selection directly on the image
- **Width and Height:** the size of the cropped image in pixels. They follow the box while you draw or resize it; typed, they resize the box, or place a new one in the middle of the image
- Set an aspect ratio constraint or crop freely
- Rotate by any angle in degrees
- Batch Crop: applies the same crop to all currently open images, leaving out the ones it does not reach
### Image Binning
Reduce image dimensions by combining adjacent pixels:
- Improves signal-to-noise ratio by coherent data aggregation
- Supported binning factors: 2x2, 3x3 and 4x4
- Useful for reducing file size while preserving essential data integrity
- Ideal for preprocessing undersampled or noisy data
### Image Upscale
Enlarge images with selectable interpolation methods:
- **Nearest Neighbor:** Fastest method, preserves sharp transitions, suitable for specific use cases
- **Bilinear:** Good balance between speed and quality
- **Bicubic:** Higher quality with smooth gradations (recommended for most astrophotography images)
- **Lanczos4:** Highest quality interpolation, best for detailed astronomical data (slower)
### Correction Brush
Interactive tool to remove artifacts and blemishes:
- **Content-Aware:** fills the disc with the best matching patch of the surroundings, blended seamlessly (slower but best quality)
- **Standard:** Uses median sampling from surrounding areas (faster)
- **Clone Stamp:** Ctrl+click sets the source; every click copies the disc from the same offset
### RAW to FITS Converter
Batch converts camera RAW files to FITS format:
- Supports common camera RAW formats
- Preserves capture metadata in FITS headers
### FITS Header Editor
Shows the header of the image, the list of data written by the camera and by the programs, and lets you change it. Click a row to bring it into the fields at the top, change it and press Set, or type a new entry there; the image keeps its header until Save Changes.
### FITS Bundle Export
Writes several images into one multi-extension FITS file:
- One cube of frames, or one image extension per frame
- 32-bit or 64-bit float, 16-bit or 8-bit integer samples
### Blink Comparator
Overlay and compare two active views by alternating their display:
- Select two views from the dropdown menus
- Adjust blink rate (ms) and use Play/Pause to toggle the animation
- Use zoom controls (+, -, Fit) and AutoStretch for better inspection
- **Frames of a Folder:** the frames run like a film, all with the stretch of the first one, so that clouds, planes and trails show. The arrows change frame, the space bar plays and pauses, X discards the shown frame
- The discarded frames move to the subfolder discarded, and can come back; opened with Blink Frames from the Stacking window, they are left out of its list instead
@tool resizecanvas
@tool autocrop
@tool hdr
@tool header_batch
@tool batch_rename
@tool astrobin_export
### Export Animation
Writes a list of frames as an animated GIF, APNG or WebP, for the Sun, the Moon, a comet or a timelapse.
- **Frames:** the open images, ticked and in the order of the list, or image files added from disk and sorted by their names; Up, Down and Remove change the list.
- **Stretch:** Linear, or the AutoStretch of the first frame applied to every frame, so that the frames keep their differences of brightness.
- **Longest side:** the size of the frames in pixels, 0 for the size of the first frame; a frame of another shape is stretched to the size of the first one.
- **Frames per second, Loop and Format:** how fast the frames follow each other, whether the animation starts again at the end, and the kind of file.
- The frames play in the window before they are written; Export asks where to save them.
### Export for the Web
Writes the open image as a picture for a site, a forum or a phone, in sRGB.
- **Preset:** the usual sizes, and the presets you save with a name.
- **Longest side:** the size of the picture in pixels, 0 for the size of the image; an image is never enlarged.
- **AutoStretch:** for an image still linear, which would come out dark.
- **Signature:** a PNG with a transparent background, with its position, width, margin and opacity.
- **HDR photo:** a JPEG whose stars and cores shine more on the phones and screens that can show it, from the chosen level up; every other screen shows the normal picture. A site or an app that compresses the photo again may drop the HDR part.
- The preview shows the file as it will be written, with its size. The data of the header, such as the place of the observatory, is not written.
### Batch Processing
Runs the same steps on every image of a folder and saves the results in another folder.
- **Steps:** the history of an open image, or a Function Bundle; a step without its tick is left out. A step that needs another open image, or whose settings are not in the history, cannot be repeated and says so.
- **Folder and Save in:** the images to process and where the results go; the originals are never changed.
- **Format, Bit depth and Add to the name:** how each result is saved; a camera file becomes FITS when the format is the same as the original.
- An image that cannot be processed is reported in the console and the others go on.
### Bundles and Workflows
Saves sequences of commands and groups of images, and runs them in one go.
- **Function Bundles:** named lists of commands with their settings, typed as command lines or taken from the history of the active image.
- **View Bundles:** named groups of open images that a bundle or a command is applied to at once.
- **Workflow Assistant:** runs the steps of a bundle one at a time, with their notes.
@tool veralux_alchemy
@tool veralux_curves
@tool veralux_hms
@tool veralux_nox
@tool veralux_revela
@tool veralux_silentium
@tool veralux_starcomposer
@tool veralux_vectra
### View Menu
The View menu arranges the image windows and adds what helps to read them:
- **Tile Images:** places the open images side by side, in a grid, in columns or in rows.
- **Compare Images:** shows two open images on one canvas with the same zoom and stretch: a line to drag between them, side by side, or their difference.
- **WCS Grid & Compass:** draws the lines of right ascension and declination and the directions of north and east over a plate-solved image.
- **Display Snapshot:** saves as PNG, or copies to the clipboard, the image as you see it on the screen; its data does not change.
- **Script Console:** opens the JavaScript console in the panel on the right.
### Compare Images
Shows two open images on one canvas, with the same zoom, pan and stretch.
- **Image A / Image B:** the two images; Swap A/B exchanges them.
- **Step:** when an image has a history, the state to compare: the image of now, the initial state or any step in between.
- **Mode:** Swipe shows A left of a line you drag and B right of it; Side by side shows them in two halves that move together; Difference shows |A - B|.
- **Stretch:** Linear, or the AutoStretch of A applied to B and to the difference too, so that both are read the same way.
- **AutoStretch of each image:** gives A and B a stretch of their own, to compare an image before and after a stretch.
- **Zoom:** -, Fit, 1:1 and +; the mouse wheel zooms on the cursor and a drag pans.
- An image B of another size is shown scaled to the size of A.
### PDF Viewer
Reads a PDF document inside the application, one page at a time.
- **Open / < Prev / Next > / Fit:** choose the file, turn the pages and fit the page to the window; the mouse wheel zooms.
### Updates and Diagnostics
For troubleshooting, use Settings, Help, or the Console to check update information or open the session log folder.
## Masks
Create and apply masks for selective processing:
- **Create Mask:** Generate masks using Binary, Range Selection, Lightness, Chrominance, Star Mask, and Color-based workflows
- **Apply Mask:** Load and apply existing mask
- **Invert Mask:** Invert mask selection
- **Range Selection:** Control lower/upper limits, fuzziness, linked limits, inversion, and screening options
- **Color Range:** Target Red/Orange/Yellow/Green/Cyan/Blue/Violet/Magenta with hue fuzziness
- **Show Overlay:** Toggle mask visualization
@tool apply_mask
## Main Toolbar & View Controls
- **Display Modes:** Linear, Auto Stretch, Histogram, ArcSinh, Square Root, and Logarithmic
- **Channel View:** Switch display between RGB, R, G, and B channels
- **RGB Link:** Toggle linked/unlinked channel stretching in preview
- **AutoStretch Target:** Quick target-median presets for display stretch behavior
- **Burn Display:** Permanently apply current display transform to image data, in full precision when the 24-bit setting is on
- **Invert Colors:** Diagnostic inverted display toggle
- **False Color:** False-color visualization for tonal/structural inspection
- **Link Views:** Synchronize zoom/pan across multiple image windows
- **View Tiling:** Smart grid, vertical, and horizontal tiling modes
- **Magnifier Loupe:** Cursor-following magnifier for precise local inspection
## Effects
### AstroSpike
Adds artificial diffraction spikes to bright stars for aesthetic effect:
- Detection threshold (lower values take more stars and draw them larger) and star size range of the stars that receive spikes
- Primary and secondary spikes, halos and rainbow effects with their own sliders
- Add Star and Eraser tools to place or remove stars by hand on the canvas
### RawEditor (Light and Color)
Global light and color adjustments on one view, with a preview:
- Exposure, brightness, contrast, highlights, shadows, whites and blacks
- White balance, saturation, vibrance, HSL per color band and color grading
- Tone curves, sharpness, clarity, structure, dehaze, noise reduction, vignette and grain
@tool fx
@tool signature_insert
## Scripting & Automation
Scripts automate repeatable processing workflows:
### Scripts
Browse and execute built-in processing scripts:
- Pre-built workflows for common astrophotography tasks
- Preview script content before executing
- Double-click a script, or use Run Script, to open it in the Script Runner
- Mosaics: OSC_Mosaic_Preprocessing, Seestar_Mosaic_Preprocessing and Mono_Mosaic_Preprocessing calibrate the panels, place each one on the sky by plate solving and blend their edges; the lights need approximate coordinates, focal length and pixel size in their header
- Long and short exposures: OSC_HDR_Preprocessing and Mono_HDR_Preprocessing stack lights_long and lights_short by themselves, with the darks of each, and merge the two stacks in HDR
- Smart telescopes: Seestar_Preprocessing and Dwarf_Preprocessing stack the lights of a Seestar or of a DWARF without calibration frames; the Stacking window offers them when it recognizes the frames from their header
### Script Runner
Write and run custom processing scripts (.atsf):
- The script runs in the working folder, the one of the house icon at the top left: the preprocessing scripts look there for biases, darks, flats and lights, and the window names the ones that are missing
- The text in the editor is what runs, edits included; ${NAME} stands for the name of the active image
- The output and the Console panel can be selected and copied, Ctrl+A selects all
- Automate complex multi-step image processing workflows
### Two Kinds of Scripts
- **AstroT scripts (.atsf):** AstroT commands, one per line. Script Runner, the command line of the Console panel, the console window and astrot-cli run them in the same way; .ssf files open too.
- **JavaScript (.js):** programs for the Script Console, with logic, dialogs and previews; they run the same commands through App.run.
## Keyboard Shortcuts
- Ctrl+O | Open file
- Ctrl+S | Save file
- Ctrl+Z | Undo
- Ctrl+Shift+Z | Redo
- Ctrl+Y | Redo
- Ctrl+0 | Fit to window
- Ctrl+1 | Zoom 100%
- Ctrl + | Zoom in
- Ctrl - | Zoom out
- F1 | Help
- Ctrl+W | Close the active window; an image with unsaved changes asks first
- Enter | Apply the active tool
- Esc | Close the active tool, or stop it while it runs
- Ctrl+D | Duplicate the active image
- Ctrl+E | Export for the Web
- Ctrl+H | Show or hide the History panel
- Ctrl+F | Search
- While typing in a text field, only Ctrl+O, Ctrl+S, Ctrl+F and F1 act; the other keys belong to the text
## Tips & Best Practices
- Always work on a copy of your original data
- Use Undo frequently - every operation is reversible
- Each image keeps up to 10 undo steps; when they fill the memory, the older ones go to temporary files on the disk, deleted when the image or AstroT is closed
- Images created by a tool have no file yet: closing them, or AstroT, asks whether to keep them
- For best results, stretch AFTER background removal
- Enable RGB Link for color images to maintain color balance
- Check the Console panel for processing messages
## Commands of the Scripts
Scripts (.atsf and .ssf) contain one command per line. Parameters in [brackets] are optional, and a line that starts with # is a comment shown in the log. A word that the command does not know stops the script with an error.
- `cd <path>`: Change the working directory
- `load <file>`: Load an image
- `save <file>`: Save the current image, at the depth chosen with set16bits or set32bits
- `close`: Close the current image
- `convert <name> [-debayer] [-out=<folder>]`: Convert the files of the folder into a sequence
- `link <name> [-out=<folder>]`: Link the FITS files of the folder into a sequence
- `calibrate <seq> [-bias=<file>] [-dark=<file>] [-flat=<file>] [-cfa] [-debayer]`: Calibrate a sequence
- `register <seq> [-2pass] [-drizzle]`: Register a sequence on its stars
- `seqplatesolve <seq> [-force] [-noreg] [-catalog=<name>] [-localasnet]`: Solve every frame of a sequence, skipping those already solved
- `seqapplyreg <seq> [-framing=max]`: Write the aligned frames of a registered sequence
- `stack <seq> rej <low> <high> [-norm=addscale] [-weight=<noise|wfwhm|nbstars|nbstack|psfsw|psfsnr>] [-overlap_norm] [-feather=<px>] [-out=<name>]`: Stack a sequence
- `rgbcomp <r> <g> <b> [-out=<name>]`: Create a color image from three mono images
- `rgbcomp -lum=<l> <r> <g> <b> [-hsl|-hsv|-lab] [-nosum] [-out=<name>]`: The same with a luminance image
- `pm "<expression>"`: Run a PixelMath formula
- `rotate <angle>`, `resample <factor>`, `crop [x y w h]`: Geometric transformations
- `fmul <value>`, `offset <value>`, `neg`: Basic pixel operations
Every command, with all its options, is listed by `help` in the console and in the Command Reference of the documentation (docs/commands.md).
"#;

/// The opening of the guide, the text of the welcome window: what to set up and the recommended
/// workflow.
pub fn welcome_text() -> &'static str {
    let opening = MANUAL.split_once("## Getting Started").map_or(MANUAL, |(opening, _)| opening);
    // The window has its own title.
    opening.split_once('\n').map_or(opening, |(_, rest)| rest)
}

/// The text as the search reads it, a character for each one: small letters without accents.
fn plain(text: &str) -> Vec<char> {
    let bare = |c: char| match c {
        '\u{e0}'..='\u{e5}' => 'a',
        '\u{e7}' => 'c',
        '\u{e8}'..='\u{eb}' => 'e',
        '\u{ec}'..='\u{ef}' => 'i',
        '\u{f1}' => 'n',
        '\u{f2}'..='\u{f6}' => 'o',
        '\u{f9}'..='\u{fc}' => 'u',
        '\u{2019}' => '\'',
        c => c,
    };
    text.chars().map(|c| bare(c.to_lowercase().next().unwrap_or(c))).collect()
}

/// The words looked for.
pub fn words_of(query: &str) -> Vec<String> {
    query.split_whitespace().map(|w| plain(w).into_iter().collect()).collect()
}

/// Whether the text has every word.
pub fn holds(words: &[String], text: &str) -> bool {
    let text: String = if words.is_empty() { return true } else { plain(text).into_iter().collect() };
    words.iter().all(|w| text.contains(w.as_str()))
}

/// The parts of the guide, each from its heading to the next one, that have every word in the
/// language they are read in; all of them without words.
pub fn find(words: &[String], lang: crate::l10n::Lang) -> Vec<&'static str> {
    if words.is_empty() {
        return vec![MANUAL];
    }
    let mut blocks = Vec::new();
    let (mut start, mut at) = (0, 0);
    for line in MANUAL.split_inclusive('\n') {
        if at > start && (line.starts_with('#') || line.starts_with("@tool ")) {
            blocks.push(&MANUAL[start..at]);
            start = at;
        }
        at += line.len();
    }
    blocks.push(&MANUAL[start..]);
    let read = |block: &str| {
        let mut text = String::new();
        for line in block.lines() {
            if let Some(command) = line.strip_prefix("@tool ") {
                text += crate::tool_guide::title_in(command, lang);
                text.push('\n');
                text += crate::tool_guide::describe(command, lang).unwrap_or_default();
            } else {
                let line = line.trim_start_matches('#').trim_start();
                text += crate::l10n::tr(lang, line.strip_prefix("- ").unwrap_or(line));
            }
            text.push('\n');
        }
        text.replace("**", "").replace('`', "")
    };
    blocks.retain(|b| holds(words, &read(b)));
    blocks
}

/// Adds `text` to the line with the words found on a coloured ground.
pub fn append(job: &mut egui::text::LayoutJob, text: &str, format: &egui::TextFormat, words: &[String]) {
    if words.is_empty() {
        job.append(text, 0.0, format.clone());
        return;
    }
    let small = plain(text);
    let mut lit = vec![false; small.len()];
    for w in words.iter().map(|w| w.chars().collect::<Vec<_>>()).filter(|w| !w.is_empty() && w.len() <= small.len()) {
        for i in 0..=small.len() - w.len() {
            if small[i..i + w.len()] == w[..] {
                lit[i..i + w.len()].fill(true);
            }
        }
    }
    let found = egui::TextFormat { background: egui::Color32::from_rgb(0x4a, 0x3c, 0x10), color: egui::Color32::WHITE, ..format.clone() };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let end = (i..chars.len()).find(|&k| lit[k] != lit[i]).unwrap_or(chars.len());
        let piece: String = chars[i..end].iter().collect();
        job.append(&piece, 0.0, if lit[i] { found.clone() } else { format.clone() });
        i = end;
    }
}

/// Draws a part of the guide in a language: headings, bullets and paragraphs, with the bold and
/// code spans of the markup; `words` are the ones looked for.
pub fn render_text(ui: &mut egui::Ui, source: &str, lang: crate::l10n::Lang, words: &[String]) {
    use crate::theme::PALETTE;
    for line in source.lines() {
        if let Some(command) = line.strip_prefix("@tool ") {
            let title = crate::tool_guide::title_in(command, lang);
            let mut line = |text: &str, size: f32, color| {
                let format = egui::TextFormat { font_id: egui::FontId::proportional(size), color, ..Default::default() };
                let mut job = egui::text::LayoutJob::default();
                append(&mut job, text, &format, words);
                ui.label(job);
            };
            line(title, 15.0, PALETTE.text_blue);
            if let Some(text) = crate::tool_guide::describe(command, lang) {
                line(text, 13.0, PALETTE.help_body);
                ui.add_space(2.0);
            }
            continue;
        }
        let (text, size, color, bullet) = if let Some(t) = line.strip_prefix("### ") {
            (t, 15.0, PALETTE.text_blue, false)
        } else if let Some(t) = line.strip_prefix("## ") {
            ui.add_space(8.0);
            (t, 17.0, PALETTE.text_blue, false)
        } else if let Some(t) = line.strip_prefix("# ") {
            (t, 22.0, PALETTE.text_blue, false)
        } else if let Some(t) = line.strip_prefix("- ") {
            (t, 13.0, PALETTE.help_body, true)
        } else {
            (line, 13.0, PALETTE.help_body, false)
        };
        if text.trim().is_empty() {
            continue;
        }
        let text = crate::l10n::tr(lang, text);
        let heading = size > 13.5;
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = ui.available_width() - if bullet { 18.0 } else { 0.0 };
        let mut bold = false;
        let mut code = false;
        let mut rest = text;
        while !rest.is_empty() {
            let (cut, toggle) = match (rest.find("**"), rest.find('`')) {
                (Some(a), Some(b)) if a < b => (a, 1),
                (Some(a), None) => (a, 1),
                (_, Some(b)) => (b, 2),
                (None, None) => (rest.len(), 0),
            };
            let piece = &rest[..cut];
            if !piece.is_empty() {
                let mut format = egui::TextFormat {
                    font_id: if code {
                        egui::FontId::monospace(f32::max(size - 1.0, crate::theme::TEXT))
                    } else {
                        egui::FontId::proportional(size)
                    },
                    color: if bold && !heading { PALETTE.text_blue } else { color },
                    ..Default::default()
                };
                if code {
                    format.background = egui::Color32::from_gray(51);
                }
                append(&mut job, piece, &format, words);
            }
            match toggle {
                1 => {
                    bold = !bold;
                    rest = &rest[cut + 2..];
                }
                2 => {
                    code = !code;
                    rest = &rest[cut + 1..];
                }
                _ => break,
            }
        }
        if bullet {
            ui.horizontal_top(|ui| {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("\u{2022}").color(PALETTE.help_body));
                // In a row a label takes the width of its text unless it is told to wrap.
                ui.add(egui::Label::new(job).wrap());
            });
        } else if heading {
            ui.label(job);
        } else {
            ui.label(job);
            ui.add_space(2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::Lang;

    #[test]
    fn the_search_reads_the_guide_in_its_language_without_accents() {
        assert_eq!(find(&[], Lang::En), vec![MANUAL]);
        let found = find(&words_of("Sort DARKS script"), Lang::En);
        assert!(found.iter().any(|b| b.starts_with("### Sort Frames")) && found.len() < 20, "{}", found.len());
        let one = |q: &str, lang| find(&words_of(q), lang).len();
        assert!(one("perch\u{e9}", Lang::It) == one("perche", Lang::It));
        assert!(one("ordina i frame", Lang::It) > 0 && one("xyzzy", Lang::It) == 0);
        // a tool is found by the text of its description
        assert!(find(&words_of("starnet"), Lang::En).iter().any(|b| b.starts_with("@tool ")));
    }

    #[test]
    fn the_words_found_are_lit_and_the_text_stays_whole() {
        let mut job = egui::text::LayoutJob::default();
        append(&mut job, "Pi\u{f9} luce, pi\u{f9} stelle", &egui::TextFormat::default(), &words_of("piu"));
        assert_eq!(job.text, "Pi\u{f9} luce, pi\u{f9} stelle");
        assert_eq!(job.sections.len(), 4);
    }
}

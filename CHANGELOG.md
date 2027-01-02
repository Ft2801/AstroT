# Changelog

All notable changes to AstroT are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## v1.4.2

- Every tool that asks for an image file also takes one of the open images
- Long file names no longer widen menus and windows
- XISF images keep the astrometric solution made by other programs
- WCS Mosaic Builder is several times quicker
- Registration and Stacking debayer the raw frames of color cameras by themselves
- The result of a stack left in the folder of its frames is no longer stacked with them
- Plate solving of a sequence asks the star catalogue once for all the frames
- A warning tells when a folder holds frames of different filters
- Added the Midtones control in Auto Stretch, for images that look washed out
- Batch Crop leaves out the images that the rectangle does not reach
- Background extraction, stretching and other tools no longer count as sky the empty borders left by registration and mosaics
- Tools that only measure an image no longer add a step to its history
- Fixed several tools that could overwrite an original image, when the result had the same name in the same folder
- Other minor fixes for UI/UX, IO operations, network and batch processing

## v1.4.1

- Fixed the star search, and some tools, on images with areas without data
- Fixed file names with a dot, such as `M42 1.5h`, which could lose their end or their extension
- Fixed the update check, which could say that the server cannot be reached
- Setup much smaller and quicker to open: the Python environment of the AI tools is downloaded in the app the first time a tool needs it
- Fixed the file window of macOS, which did not let some formats be chosen
- On Linux, AstroT starts also where the OpenGL driver does not work, and names the system libraries that are missing
- Convert also takes JPEG, JPEG XL, WebP, BMP and NetPBM images
- Fixed Ctrl+C in the command line of Linux and macOS, which did not stop anything
- Fixed the list of the formats of the `capabilities` command
- Other minor fixes

## v1.4.0

- New Sort Frames: tells lights, darks, flats and bias of a folder apart from their headers and makes the folders for the scripts
- Image Calibration finds by itself the masters that go with the lights, and Registration and Stacking the frames prepared by a script
- New HDR preprocessing method in Multi-Night Stacking
- New HDR preprocessing scripts for color and mono cameras
- Fixed some camera RAW files that did not open
- New shortcuts: Ctrl+D duplicates the image, Ctrl+E exports for the web, Ctrl+H opens the history, and Ctrl+F searches in place of Ctrl+K
- New Auto Stretch engine in place of the previous one, for a real HDR stretch
- New Light Curve: measures a variable star or a transit over the images of a night, registered or not, with comparison and check stars, plot, tables and AAVSO report
- New Period Analysis: period of variable stars, binaries and asteroids from the curves of one or more nights, with periodogram and folded curve
- New Asteroids and Comets: draws and lists the solar system objects that were in the image, with their magnitude
- New Asteroid Measurement: finds the asteroids that move over the images of a night, known or not, measures them and writes the report for the Minor Planet Center
- New search in Help & Tutorial, over the guide and the commands
- Updated First Steps with a complete workflow, instead of 4 basic steps
- Images that appear not complete or corrupted are left out and named in the whole preprocessing
- Fewer problems with images on external disks: short interruptions are waited for, and copies are checked
- Fixed the script console, which opened a second window of the image at every tool
- Fixed PixelMath in the script console, which could not read other images nor expressions with spaces
- Other minor fixes

## v1.3.1

- Up to 10x faster processing across the whole application
- Every image opens faster and takes less memory
- Fixed some operations that could never end on images with wide areas of equal values
- Fixed the colors of linear DNG files, whose channels were mixed
- Other minor fixes

## v1.3.0

- Overall performance improvements across the software
- New editable history: change the settings of an earlier step, or remove it, and repeat automatically the steps after it, on the image or on a copy
- New Lunar & Solar Mosaic: joins the panels of Sun and Moon
- New Multi-Night Stacking: a folder for each night, calibrated with its own masters
- New Batch Processing: the steps of an image, or a bundle, on every image of a folder
- New Export for the Web: size, quality, sRGB, signature and presets in one window
- New HDR photos in the Export for the Web, for screens that support them
- History steps go to temporary files on the disk to avoid losing them
- Projects are saved and opened in the background, and a save that fails leaves the previous version as it was
- Compare Images also compares an image with an earlier step of its history
- Stacking suggests the scale of the drizzle from the stars and the frames
- The Acquisition Summary says how much the noise would drop with more hours
- Planet Stacking can calibrate the film with a dark and a flat
- The result of a planetary stacking carries the data of the raw files
- Align Channels can remove the aberrations of the optics at the edges
- The interface can be read by screen readers
- Fixed the registration of 32-bit frames with stars above white
- Fixed the RCD debayer, which failed or left empty edges with some image sizes
- Fixed Narrowband Extraction, which could not download the Gaia spectra of the field
- Fixed XISF images from other programs, which opened upside down
- Fixed Catalogue Export, which wrote its pictures upside down
- Fixed PNG, TIFF and JPEG images saved in a project, which lost their orientation
- Fixed images copied by the scripts, which lost their header
- Other minor fixes

## v1.2.1

- StarNet and other AI tools show their percentage while they run in the scripts
- Fixed Plate Solving after a binning or a resize
- Fixed some bugs in the mask tool and the color profile management
- Other minor fixes

## v1.2.0

- New "What would you like to do?" panel in the workspace, which can be turned off in Settings
- New First Steps card that guides new users through their first image
- New Acquisition Summary at the end of a stacking, ready to copy
- New warning before the start of an operation, if the disk has not enough space
- New splash screen background
- Recent images and recent projects in the Open and Project menus
- Favorites and Recent Tools at the top of the Process menu
- A right click on an image opens a menu with zoom, copy, save, crop and compare
- Lock Auto Stretch: every image shown with the same stretch, to compare them
- Caldwell objects in the Image Annotator and in the search of an object
- Several nights can be stacked together from the Stacking window
- Registration can be done on an external reference
- Live Stacking can keep the maximum and leave the frames unaligned, for star trails and meteors
- Blink Comparator runs the frames of a folder, to discard the bad ones before the stacking
- Images not saved can be restored after a crash
- The Calibration window chooses by itself, from a folder, the masters that match the lights
- Stacking and Calibration warn about unsuitable settings and masters before the start
- Calibration, also from the scripts, and Live Stacking warn about a master dark taken at another temperature
- PCC, SPCC and Narrowband Extraction stop when the plate solution does not fit the stars of the image
- Before its first use, Cosmic Clarity says what it downloads and how much it weighs on your system
- Plate Solving searches around the given centre, when the mount wrote a wrong pointing
- Catalog Background Extraction solves the image by itself, when the plate solution is missing
- Images extracted from a Bayer frame (Ha, OIII, green, CFA) keep the plate solution
- The mask of an image follows it when the image is cropped, turned, resized or binned
- Planet Derotation finds the planet by itself and no longer cuts its edge
- The installer of an update is deleted once the new version starts
- Fixed the online star catalogues on crowded fields: the brightest stars are kept
- Fixed the patch engine of Planet Stacking, which could never end
- Fixed the opening of TIFF images over 256 MB
- Fixed Pixel Math on 8-bit images
- Fixed Convert RAW to FITS without debayering, which cut the darkest values of darks and bias
- Other minor fixes

## v1.1.0

- New Compare Images window: swipe, side by side and difference views
- New Export Animation tool: GIF, APNG and WebP from open images or files
- The History panel saves the steps as a script for the Script Console
- A folder dropped on Stacking, Calibration, Registration, Planet Stacking or Live Stacking becomes their folder of frames
- The Stacking window recognises Seestar and DWARF frames and offers their script
- The taskbar icon flashes when a long task ends while AstroT is in the background
- Planet Derotation computes the rotation from the times of the frames
- FFTW settings of the Preferences apply to every tool
- Large images open one after the other without freezing the window
- Smoother, more detailed histograms in the stretching windows
- Fixed the final flip of the Seestar and OSC Master Dark Bias scripts
- Other minor fixes

## v1.0.6

- New OSC and Mono mosaic scripts; the Seestar mosaic script stacks now in 32 bits
- New Auto Crop tool, also as an option of the Stacking window
- Portable packages for Windows, MacOS and Linux
- Calibration finds masters saved with FITS compression
- Linux: lighter dependencies of the Debian package
- Windows: readable progress texts in the installer
- Other minor fixes

## v1.0.5

- Added missing sections in the Help dialog
- Slightly larger UI text for better accessibility
- Removed Trail Detection and the redundant New Stacking Project window
- Removed an unused galaxy catalogue
- Other minor fixes

## v1.0.4

- New star detection logic in AstroSpike
- New images created by a tool ask to be saved before closing
- Stretch tools stay open after Apply
- Wider panel for the previews of minimized images
- The installer follows the language of the system
- Other minor fixes

## v1.0.3

- Updates install in place: a progress bar only, no wizard, AstroT starts again by itself, with a log of the installation
- Every log line of scripts and of the command line also reaches the Console panel and the log file
- Other minor fixes

## v1.0.2

- Added Launch AstroT to the last page of the Windows installer
- AI tools always open their result as a new image, also from the console
- Sped up the Windows installer by grouping MSI components
- Revised some tooltips
- Fixed the RCAstro tools: default strengths, console, clear errors, no stored licenses
- Fixed the update check: releases publish SHA256SUMS.txt and the package names are recognized

## v1.0.1

- Fixed the crash on Apple Silicon when a file dialog is open
- Fixed the Cosmic Clarity denoise of Continuum Subtraction

## v1.0.0

First app release.

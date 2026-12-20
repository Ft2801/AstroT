# Changelog

All notable changes to AstroT are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## v1.1.0

- New Compare Images window: swipe, side by side and difference views
- New Export Animation tool: GIF, APNG and WebP from open images or files
- Planet Derotation computes the rotation from the times of the frames
- The Stacking window recognises Seestar and DWARF frames and offers their script
- Fixed the final flip of the Seestar and OSC Master Dark Bias scripts
- FFTW settings of the Preferences apply to every tool
- The History panel saves the steps as a script for the Script Console
- A folder dropped on Stacking, Calibration, Registration, Planet Stacking or Live Stacking becomes their folder of frames
- The taskbar icon flashes when a long task ends while AstroT is in the background
- Large images open one after the other without freezing the window
- Smoother, more detailed histograms in the stretching windows
- Other minor fixes

## v1.0.6

- New OSC and Mono mosaic scripts; the Seestar mosaic script stacks now in 32 bits
- New Auto Crop tool, also as an option of the Stacking window
- Calibration finds masters saved with FITS compression
- Portable packages for Windows, MacOS and Linux
- Linux: lighter dependencies of the Debian package
- Windows: readable progress texts in the installer
- Other minor fixes

## v1.0.5

- Removed Trail Detection and the redundant New Stacking Project window
- Removed an unused galaxy catalogue
- Slightly larger UI text for better accessibility
- Added missing sections in the Help dialog
- Other minor fixes

## v1.0.4

- New images created by a tool ask to be saved before closing
- Wider panel for the previews of minimized images
- The installer follows the language of the system
- Stretch tools stay open after Apply
- New star detection logic in AstroSpike
- Other minor fixes

## v1.0.3

- Updates install in place: a progress bar only, no wizard, AstroT starts again by itself, with a log of the installation
- Every log line of scripts and of the command line also reaches the Console panel and the log file
- Other minor fixes

## v1.0.2

- Fixed the RCAstro tools: default strengths, console, clear errors, no stored licenses
- AI tools always open their result as a new image, also from the console
- Added Launch AstroT to the last page of the Windows installer
- Sped up the Windows installer by grouping MSI components
- Fixed the update check: releases publish SHA256SUMS.txt and the package names are recognized
- Revised some tooltips

## v1.0.1

- Fixed the crash on Apple Silicon when a file dialog is open
- Fixed the Cosmic Clarity denoise of Continuum Subtraction

## v1.0.0

First app release.

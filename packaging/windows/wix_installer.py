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
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------

"""Stage the Windows installation and generate its native MSI authoring.

The Windows installer of AstroT is a native Windows Installer package (`.msi`), built with the
WiX Toolset v5, installed as a .NET local tool, so the build needs only the .NET SDK and Python.

The script does the two halves of the job, identically on a developer PC and on the GitHub runner:

1. ``stage`` copies the dist binaries, the catalogues, the AI bridges, the Python runtime, the
   FFTW libraries, the licences and the documentation into ``packaging/stage/windows``, in the
   layout the Windows installation uses: ``bin`` and ``data`` side by side (the data lookup of the
   application reads ``..\\data`` from the executable), ``scripts`` and ``python`` for the AI
   tools, ``docs`` with the repository documents (``docs/docs``) and the licences of FFTW
   (``docs/licenses``), and it renders the icon and the licence text from the master logo and the
   documents.
2. ``author`` walks that stage and writes ``packaging/stage/windows/AstroT.wxs``, the WiX source
   of the MSI: one component per file with a stable GUID derived from its path, Start menu and
   desktop shortcuts, the licence page, the user interface in the language of the system and the
   major-upgrade rule that removes the previous version before the new one is installed.

``packaging/windows/build_installer.bat`` and ``dev/automation/build_release.py`` call both steps
and then run ``wix build``, which produces ``dist/AstroT_Setup_<version>.msi`` on x86-64 and
``dist/AstroT_Setup_<version>_arm64.msi`` on ARM64.

Compatibility: Windows Installer has shipped since Windows 2000, so the package itself loads on
every supported Windows; the ``Launch`` conditions stop the installation with a clear message on
a system older than the binaries: Windows 10 (10.0.17763, x86-64) and Windows 11 on ARM
(10.0.22000, ARM64), the baseline of the Rust dist binaries and of the bundled FFTW libraries.
"""

from __future__ import annotations

import argparse
import os
import hashlib
import re
import shutil
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# The WiX extension of the standard user interface (the licence page and the install folder picker).
# The GUIDs of the components and the identifiers of the elements are the same in every run, so an
# upgrade of the package always finds the files the previous version installed.
WIX_UI_EXTENSION = "WixToolset.UI.wixext"
STAGE = ROOT / "packaging/stage/windows"
WIX_NS = "http://wixtoolset.org/schemas/v4/wxs"
WIX_UI_NS = "http://wixtoolset.org/schemas/v4/wxs/ui"
WIX_LOC_NS = "http://wixtoolset.org/schemas/v4/wxl"
# The binary of the picture of the finish page.
FINISH_BITMAP_ID = "AstroTFinishBmp"
# The languages of the installer, the ones of AstroT: the culture of WiX (its standard pages come
# translated with the UI extension) and the Windows language id. The first is the package itself,
# the others are embedded in it as language transforms, and Windows Installer applies the one of
# the language of the user; any other language gets the first.
CULTURES = (("en-us", 1033), ("it-it", 1040), ("es-es", 3082), ("fr-fr", 1036), ("de-de", 1031))
# The texts of the package outside the standard pages, per culture.
TEXTS = {
    "en-us": {
        "DowngradeError": "A newer version of [ProductName] is already installed.",
        "NeedsWindows10": "[ProductName] requires Windows 10 (64-bit) or later.",
        "NeedsWindowsArm": "[ProductName] requires Windows 11 on ARM (64-bit).",
        "LaunchAfterInstall": "Launch AstroT",
        "AppDescription": "Astronomical image processing",
        "CliName": "AstroT Command Line",
        "CliDescription": "AstroT command line",
        "ChangelogName": "AstroT changelog",
    },
    "it-it": {
        "DowngradeError": "È già installata una versione più recente di [ProductName].",
        "NeedsWindows10": "[ProductName] richiede Windows 10 (64 bit) o successivo.",
        "NeedsWindowsArm": "[ProductName] richiede Windows 11 su ARM (64 bit).",
        "LaunchAfterInstall": "Avvia AstroT",
        "AppDescription": "Elaborazione di immagini astronomiche",
        "CliName": "Riga di comando di AstroT",
        "CliDescription": "Riga di comando di AstroT",
        "ChangelogName": "Novità di AstroT",
    },
    "es-es": {
        "DowngradeError": "Ya está instalada una versión más reciente de [ProductName].",
        "NeedsWindows10": "[ProductName] requiere Windows 10 (64 bits) o posterior.",
        "NeedsWindowsArm": "[ProductName] requiere Windows 11 en ARM (64 bits).",
        "LaunchAfterInstall": "Iniciar AstroT",
        "AppDescription": "Procesamiento de imágenes astronómicas",
        "CliName": "Línea de comandos de AstroT",
        "CliDescription": "Línea de comandos de AstroT",
        "ChangelogName": "Novedades de AstroT",
    },
    "fr-fr": {
        "DowngradeError": "Une version plus récente de [ProductName] est déjà installée.",
        "NeedsWindows10": "[ProductName] nécessite Windows 10 (64 bits) ou une version ultérieure.",
        "NeedsWindowsArm": "[ProductName] nécessite Windows 11 sur ARM (64 bits).",
        "LaunchAfterInstall": "Lancer AstroT",
        "AppDescription": "Traitement d'images astronomiques",
        "CliName": "Ligne de commande AstroT",
        "CliDescription": "Ligne de commande AstroT",
        "ChangelogName": "Nouveautés d'AstroT",
    },
    "de-de": {
        "DowngradeError": "Eine neuere Version von [ProductName] ist bereits installiert.",
        "NeedsWindows10": "[ProductName] erfordert Windows 10 (64 Bit) oder neuer.",
        "NeedsWindowsArm": "[ProductName] erfordert Windows 11 auf ARM (64 Bit).",
        "LaunchAfterInstall": "AstroT starten",
        "AppDescription": "Astronomische Bildbearbeitung",
        "CliName": "AstroT-Befehlszeile",
        "CliDescription": "AstroT-Befehlszeile",
        "ChangelogName": "Neuerungen in AstroT",
    },
}
UPGRADE_CODE = "{7C1E42B9-6D3A-4F58-9E27-5B0D8A4C3F61}"
MANUFACTURER = "Fabio Tempera"
PRODUCT_NAME = "AstroT"
ICON_ID = "AstroT.ico"
URL = "https://github.com/Ft2801/AstroT"
# The Markdown documents a user reads from the Start menu, copied under docs as they are.
DOCUMENTS = (
    "README.md",
    "CHANGELOG.md",
    "BUILDING.md",
    "CONTRIBUTING.md",
    "CODE_OF_CONDUCT.md",
    "SECURITY.md",
    "ATTRIBUTION.md",
    "LICENSE-THIRD-PARTY.md",
)
# The files of the repository that go in the root of the installation, and the ones that are
# documentation and belong next to the documents (`data.lock` describes the data set).
ROOT_FILES = ("LICENSE", "NOTICE")
DOCUMENT_FILES = ("data.lock",)


def component_guid(relative: str) -> str:
    """A stable GUID for one staged file: the same path gives the same component in every build."""
    value = uuid.uuid5(uuid.NAMESPACE_URL, "https://astrot.invalid/" + relative)
    return "{" + str(value).upper() + "}"


def wix_id(prefix: str, relative: str) -> str:
    """A WiX identifier (letters, digits, underscores, 72 characters at most), unique per path.

    The Python runtime lives under python/Lib/site-packages, where many paths are longer than 72
    characters and share their head (astropy's ``lombscargle`` and ``lombscargle_multiband`` for
    example). Truncating alone would give two files the same identifier, which WiX rejects as a
    duplicate symbol, so an over-long identifier keeps a readable head and ends with a short hash
    of the whole path: different paths always give different identifiers.

    The underscore that replaces every other character is not one to one either: the tzdata of
    Tcl holds ``Etc/GMT+0``, ``Etc/GMT-0`` and ``Etc/GMT0``, the first two both ``Etc_GMT_0``.
    Any path that loses a character to the cleaning therefore ends with the hash as well; only a
    short path of letters and digits alone keeps its plain name.
    """
    cleaned = re.sub(r"[^A-Za-z0-9]", "_", relative)
    ident = prefix + cleaned
    if cleaned == relative and len(ident) <= 72:
        return ident
    digest = hashlib.sha1(relative.encode("utf-8")).hexdigest()[:12].upper()
    return ident[:59] + "_" + digest


def rtf_escape(text: str) -> str:
    """Escape one line of plain text for an RTF document (ASCII only, as Windows Installer needs)."""
    # A non-ASCII character becomes its Unicode escape, because the licence page of Windows
    # Installer reads RTF in the ANSI code page of the system.
    out: list[str] = []
    for character in text:
        code = ord(character)
        if character in "\\{}":
            out.append("\\" + character)
        elif code < 128:
            out.append(character)
        else:
            out.append(f"\\u{code}?")
    return "".join(out)


def write_licence_rtf(source: Path, target: Path) -> None:
    """Render the plain text of the licence as the RTF page the MSI shows before installing."""
    lines = [rtf_escape(line) for line in source.read_text(encoding="utf-8-sig").splitlines()]
    body = "\\par ".join(lines)
    target.write_text(
        "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fswiss Helvetica;}}\\f0\\fs18 " + body + "\\par}",
        encoding="ascii",
    )
    print(f"{target.relative_to(ROOT)}  ({len(lines)} lines)")


def stage(version: str, triple: str) -> Path:
    """Copy everything the MSI installs into the stage directory, then return it."""
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"error: invalid version {version!r}")
    arm64 = triple == "aarch64-pc-windows-msvc"
    release = ROOT / "target" / triple / "dist" if triple else ROOT / "target" / "dist"
    for name in ("astrot.exe", "astrot-cli.exe"):
        if not (release / name).is_file():
            raise SystemExit(f"error: {release / name} is missing, run the dist build first")
    data = Path(os.environ.get("ASTROT_PACKAGE_DATA_DIR", ROOT / "data"))
    if not (data / "spcc-database").is_dir():
        raise SystemExit(f"error: {data}/spcc-database is missing")

    # The icon and the two text pages (the licence in RTF, the changelog in plain text) come from
    # the master logo and the documents of the repository, like on macOS and Linux.
    subprocess.run([sys.executable, "packaging/scripts/make_assets.py"], cwd=ROOT, check=True)
    subprocess.run([sys.executable, "packaging/scripts/make_text_assets.py"], cwd=ROOT, check=True)
    write_licence_rtf(ROOT / "packaging/generated/LICENSE.txt", ROOT / "packaging/generated/LICENSE.rtf")

    if STAGE.exists():
        shutil.rmtree(STAGE)
    # The layout of the installation: `bin` next to `data` (the lookup of the application reads
    # `..\data` from the executable), `scripts` and `python` for the AI tools, `docs` for the
    # documents and the licences.
    (STAGE / "bin").mkdir(parents=True)
    (STAGE / "data").mkdir()
    (STAGE / "docs/licenses").mkdir(parents=True)
    (STAGE / "scripts").mkdir()
    shutil.copy2(release / "astrot.exe", STAGE / "bin")
    shutil.copy2(release / "astrot-cli.exe", STAGE / "bin")
    shutil.copytree(data, STAGE / "data", dirs_exist_ok=True)

    python_dir = ROOT / ("deps/python-arm64" if arm64 else "deps/python")
    if not (python_dir / "python.exe").is_file():
        raise SystemExit(f"error: {python_dir} is missing, run packaging/python/setup_python.py first")
    for bridge in ("astrot_onnx", "cosmic_setup", "graxpert_bridge", "rar_worker", "starnet_converter"):
        shutil.copy2(ROOT / "scripts" / f"{bridge}.py", STAGE / "scripts")
    for script in (ROOT / "scripts").glob("*.atsf"):
        shutil.copy2(script, STAGE / "scripts")
    # Robocopy semantics: everything, hidden files and junctions included, without following links.
    shutil.copytree(python_dir, STAGE / "python", symlinks=True)

    fftw = ROOT / "deps/fftw" / ("aarch64" if arm64 else "x86_64")
    if not any(fftw.glob("*.dll")):
        raise SystemExit(f"error: {fftw} is missing, run packaging/windows/fetch_fftw.py first")
    for dll in fftw.glob("*.dll"):
        shutil.copy2(dll, STAGE / "bin")
    if (fftw / "licenses").is_dir():
        shutil.copytree(fftw / "licenses", STAGE / "docs/licenses", dirs_exist_ok=True)

    target = "aarch64-pc-windows-msvc" if arm64 else "x86_64-pc-windows-msvc"
    licences = STAGE / "docs/licenses/RUST-CRATES.txt"
    subprocess.run([sys.executable, "packaging/scripts/crate_licenses.py", str(licences), target], cwd=ROOT, check=True)

    # The documents the user opens from the Start menu (docs) and the ones of the repository root.
    for name in DOCUMENTS:
        if (ROOT / name).is_file():
            shutil.copy2(ROOT / name, STAGE / "docs")
    for name in ROOT_FILES:
        if (ROOT / name).is_file():
            shutil.copy2(ROOT / name, STAGE)
    for name in DOCUMENT_FILES:
        if (ROOT / name).is_file():
            shutil.copy2(ROOT / name, STAGE / "docs")
    if (ROOT / "docs").is_dir():
        shutil.copytree(ROOT / "docs", STAGE / "docs/docs", dirs_exist_ok=True)
    (STAGE / "docs/packaging").mkdir(parents=True)
    if (ROOT / "packaging/README.md").is_file():
        shutil.copy2(ROOT / "packaging/README.md", STAGE / "docs/packaging")
    print(f"Staged {sum(1 for p in STAGE.rglob('*') if p.is_file())} files in {STAGE.relative_to(ROOT)}")
    return STAGE


def localization(culture: str) -> str:
    """The name of the localization file of one culture, next to the .wxs."""
    return f"AstroT.{culture}.wxl"


def write_localizations(staged: Path) -> None:
    """One localization file per culture: the texts of the package, its language, and the string
    that the finish page reads for its picture (the bitmap of AstroT instead of the one of the
    welcome page). Every language of AstroT is written in code page 1252."""
    from xml.sax.saxutils import quoteattr

    for culture, lcid in CULTURES:
        strings = {"ProductLanguage": str(lcid), "ExitDialogBitmap": FINISH_BITMAP_ID, **TEXTS[culture]}
        lines = [f'  <String Id="{key}" Value={quoteattr(value)} />' for key, value in strings.items()]
        (staged / localization(culture)).write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n'
            f'<WixLocalization Culture="{culture}" Codepage="1252" xmlns="{WIX_LOC_NS}">\n'
            + "\n".join(lines)
            + "\n</WixLocalization>\n",
            encoding="utf-8",
        )


def author(version: str, triple: str, staged: Path) -> Path:
    """Write the WiX source of the MSI from the staged tree."""
    arm64 = triple == "aarch64-pc-windows-msvc"

    # The default namespace of WiX and the `ui:` prefix of its standard user interface. ElementTree
    # writes the second declaration on the root element as soon as an element in that namespace
    # exists, so the source stays valid XML without a manual post-processing of the text.
    ET.register_namespace("", WIX_NS)
    ET.register_namespace("ui", WIX_UI_NS)
    wix = ET.Element(f"{{{WIX_NS}}}Wix")

    def sub(parent: ET.Element, tag: str, **attrs: str) -> ET.Element:
        return ET.SubElement(parent, f"{{{WIX_NS}}}{tag}", attrs)

    package = sub(
        wix,
        "Package",
        Name=PRODUCT_NAME,
        Manufacturer=MANUFACTURER,
        Version=version,
        UpgradeCode=UPGRADE_CODE,
        # One product code for every language of this build: the language transforms change the
        # texts, never the identity of the product.
        ProductCode="{"
        + str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://astrot.invalid/product/{version}/{triple}")).upper()
        + "}",
        Language="!(loc.ProductLanguage)",
        Codepage="1252",
        Scope="perMachine",
        InstallerVersion="500",
        Compressed="yes",
    )
    sub(package, "SummaryInformation", Description=f"{PRODUCT_NAME} {version} installer", Manufacturer=MANUFACTURER)
    # Replacing an installation of the same version is part of the release policy of the project
    # (publication replaces the release of the same version), so the upgrade table accepts it; a
    # lower version is refused with a message.
    sub(
        package,
        "MajorUpgrade",
        DowngradeErrorMessage="!(loc.DowngradeError)",
        AllowSameVersionUpgrades="yes",
    )
    sub(package, "MediaTemplate", EmbedCab="yes")
    # Windows Installer evaluates these before copying a single file: a clear message instead of a
    # half installation on a system older than the binaries.
    #
    # `VersionNT` alone cannot express "Windows 10 or later": Windows Installer derives it from the
    # version a process is allowed to see, and a process without a Windows 10 manifest is told
    # Windows 8.1 (603). On the release runners (Server 2022 and Windows 11 ARM) the property is
    # 603, so `VersionNT >= 1000` refused the very systems the package targets and every
    # installation ended with 1603. The registry major version does not lie: it is 10 on Windows 10
    # and 11, and absent on older systems. A raw REG_DWORD search reads it as the string "#10".
    major = sub(package, "Property", Id="ASTROT_OS_MAJOR")
    sub(
        major,
        "RegistrySearch",
        Id="AstrotOsMajor",
        Root="HKLM",
        Key="SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
        Name="CurrentMajorVersionNumber",
        Type="raw",
        Bitness="always64",
    )
    # Windows Installer defines no `ARM64` property: on Windows 11 ARM that term was false and the
    # arm64 package refused its own machine ("requires Windows 11 on ARM") even with the version
    # fixed. The native architecture is read from the registry instead, which holds the architecture
    # of the system and not the one an emulated process sees in its own environment.
    native = sub(package, "Property", Id="ASTROT_NATIVE_ARCH")
    sub(
        native,
        "RegistrySearch",
        Id="AstrotNativeArch",
        Root="HKLM",
        Key="SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment",
        Name="PROCESSOR_ARCHITECTURE",
        Type="raw",
    )
    # Either signal is enough: the registry one on a system that hides its version, the property one
    # wherever Windows Installer reports it. Windows 8.1 has neither, and is still refused.
    windows10 = '(ASTROT_OS_MAJOR = "#10" OR VersionNT >= 1000)'
    if arm64:
        sub(
            package,
            "Launch",
            Condition=f'Installed OR ({windows10} AND VersionNT64 AND ASTROT_NATIVE_ARCH = "ARM64")',
            Message="!(loc.NeedsWindowsArm)",
        )
    else:
        sub(
            package,
            "Launch",
            Condition=f'Installed OR ({windows10} AND ASTROT_NATIVE_ARCH <> "ARM64")',
            Message="!(loc.NeedsWindows10)",
        )
    # The entry of Installed apps: the icon of AstroT, the publisher and the links of the project.
    # No Modify button either (the package has one feature): `WixUI_InstallDir` already sets
    # ARPNOMODIFY, and a second Property of that id fails the build with WIX0091.
    sub(package, "Property", Id="ARPPRODUCTICON", Value=ICON_ID)
    sub(package, "Property", Id="ARPHELPLINK", Value=URL)
    sub(package, "Property", Id="ARPURLINFOABOUT", Value=URL)
    sub(package, "Property", Id="ARPCOMMENTS", Value=URL + "/releases")
    # The licence page shows the full text of the GPL-3.0, in the RTF page Windows Installer reads.
    # The icon, the two bitmaps and the RTF licence live outside the stage: the paths are relative
    # to the .wxs (packaging/stage/windows), not to the root of the repository, or WiX cannot find
    # them. Forward slashes are valid on every platform.
    outside = (Path("..") / Path("..")).as_posix()
    sub(package, "WixVariable", Id="WixUILicenseRtf", Value=f"{outside}/generated/LICENSE.rtf")
    # The pictures of the wizard (without them WiX would draw its default ones): a plain white
    # banner on the inner pages, the logo on the welcome page. The finish page has a picture of its
    # own, the look of the splash screen: its bitmap control reads the binary named by the string
    # ExitDialogBitmap, which the localization files (written next to the .wxs) point at this one.
    sub(package, "WixVariable", Id="WixUIBannerBmp", Value=f"{outside}/assets/wix-banner.bmp")
    sub(package, "WixVariable", Id="WixUIDialogBmp", Value=f"{outside}/assets/wix-dialog.bmp")
    sub(package, "Binary", Id=FINISH_BITMAP_ID, SourceFile=f"{outside}/assets/wix-finish.bmp")
    # Windows reads the icon of Installed apps from the Icon table only when the identifier keeps
    # the extension of the file.
    sub(package, "Icon", Id=ICON_ID, SourceFile=f"{outside}/assets/AstroT.ico")
    # `WixUI_InstallDir` reads the directory from the `WIXUI_INSTALLDIR` property; in WiX 4 and 5 the
    # `InstallDirectory` attribute defines that property itself, so a Property element of the same id
    # would be a duplicate symbol (WIX0091).
    ET.SubElement(package, f"{{{WIX_UI_NS}}}WixUI", {"Id": "WixUI_InstallDir", "InstallDirectory": "INSTALLFOLDER"})
    # The texts of the progress page and of the error messages, in the language of the package:
    # without them the progress page shows the raw templates ("File: [1], Directory: [9]").
    sub(package, "UIRef", Id="WixUI_ErrorProgressText")
    # The finish page offers to start AstroT, ticked by default: the check box of the standard exit
    # dialog runs the executable once the user presses Finish after an installation (not after a
    # removal or a repair). The command needs no WiX extension: the full path of the installed
    # executable, started without waiting for it.
    sub(package, "Property", Id="WIXUI_EXITDIALOGOPTIONALCHECKBOXTEXT", Value="!(loc.LaunchAfterInstall)")
    sub(package, "Property", Id="WIXUI_EXITDIALOGOPTIONALCHECKBOX", Value="1")
    sub(
        package,
        "CustomAction",
        Id="LaunchAstroT",
        Directory="INSTALLFOLDER",
        ExeCommand=f'"[#{wix_id("Fil_", "bin/astrot.exe")}]"',
        Return="asyncNoWait",
    )
    # The update of AstroT runs the package with a progress bar only (`/passive AUTOLAUNCH=1`): no
    # wizard and no final dialog, and AstroT starts again once the files are in place. The action
    # runs after `InstallFinalize`, in the process of the user, so AstroT does not start elevated.
    sequence = sub(package, "InstallExecuteSequence")
    sub(sequence, "Custom", Action="LaunchAstroT", After="InstallFinalize", Condition='AUTOLAUNCH = "1" AND NOT REMOVE')
    # An update leaves the shortcuts where they are and writes the same ones again: Windows unpins
    # from the taskbar the application whose shortcuts are removed.
    sub(sequence, "RemoveShortcuts", Condition="NOT UPGRADINGPRODUCTCODE")
    ui = sub(package, "UI")
    sub(
        ui,
        "Publish",
        Dialog="ExitDialog",
        Control="Finish",
        Event="DoAction",
        Value="LaunchAstroT",
        Condition="WIXUI_EXITDIALOGOPTIONALCHECKBOX = 1 AND NOT Installed",
    )

    # The default installation folder: Program Files\<Product>, 64-bit, whatever the language of
    # the Windows in use.
    standard = sub(package, "StandardDirectory", Id="ProgramFiles64Folder")
    install = sub(standard, "Directory", Id="INSTALLFOLDER", Name=PRODUCT_NAME)

    # The staged files nested in the directories of their relative paths, one component per
    # directory (see below); the GUID depends on the path, so every build gives the same one.
    directories: dict[str, ET.Element] = {"": install}
    components: dict[str, ET.Element] = {}
    # The Python of the AI tools stays out of the setup, in the portable package only: thousands of
    # small files that the antivirus opens one by one before the first page. AstroT takes it from
    # there the first time a tool needs it (`ai_runtime`).
    files = sorted(
        p
        for p in staged.rglob("*")
        if p.is_file() and p.name != "AstroT.wxs" and p.relative_to(staged).parts[0] != "python"
    )
    for path in files:
        relative = path.relative_to(staged)
        parent_key = "" if relative.parent.as_posix() == "." else relative.parent.as_posix()
        if parent_key not in directories:
            element = install
            parts: list[str] = []
            for part in relative.parent.parts:
                parts.append(part)
                key = "/".join(parts)
                if key not in directories:
                    directories[key] = sub(element, "Directory", Id=wix_id("Dir_", key), Name=part)
                element = directories[key]
        # One component per directory, not per file: Windows Installer computes the disk space and
        # migrates the feature states component by component before the first page of the wizard
        # accepts a click, and the Python runtime alone holds more than ten thousand files. The
        # executable keeps a component of its own (its shortcuts and the launch at the end point
        # to it). An upgrade removes the previous installation before it copies the new one
        # (`MajorUpgrade`), so the components of older installers never meet these.
        own = relative.as_posix() == "bin/astrot.exe"
        group_key = relative.as_posix() if own else "dir:" + parent_key
        component = components.get(group_key)
        first = component is None
        if first:
            component = sub(
                directories[parent_key],
                "Component",
                Id=wix_id("Cmp_", relative.as_posix() if own else parent_key + "/"),
                Guid=component_guid(group_key),
                # WiX v4/v5 rejects every component that no feature references ("orphaned
                # component"), so each one is assigned to the single Main feature.
                Feature="Main",
            )
            components[group_key] = component
        # The path of the source is relative to the .wxs file, which sits at the root of the stage.
        file_attrs = {"Id": wix_id("Fil_", relative.as_posix()), "Source": relative.as_posix()}
        if first:
            file_attrs["KeyPath"] = "yes"
        file_element = sub(component, "File", **file_attrs)
        if relative.as_posix() == "bin/astrot.exe":
            # Plain shortcuts to the executable: an advertised one makes Windows Installer verify
            # the installation at every start and run a repair (the "installer not responding"
            # window and the administrator prompts) whenever a per-user key is missing. They take the
            # icon of the executable: one of the package lives in a folder of its version, which the
            # next version deletes, and an icon pinned to the taskbar was left without a picture.
            for shortcut_id, folder in (("StartMenuShortcut", "ProgramMenuDir"), ("DesktopShortcut", "DesktopFolder")):
                sub(
                    file_element,
                    "Shortcut",
                    Id=shortcut_id,
                    Directory=folder,
                    Name=PRODUCT_NAME,
                    Description="!(loc.AppDescription)",
                    WorkingDirectory="INSTALLFOLDER",
                    Advertise="no",
                )
            associate_files(sub, component, file_attrs["Id"])
        if relative.as_posix() == "bin/astrot-cli.exe":
            # The command line: a Start menu entry that opens it in a console on the Documents
            # folder, and the bin folder on the PATH so `astrot-cli` runs from any terminal.
            sub(
                file_element,
                "Shortcut",
                Id="CliShortcut",
                Directory="ProgramMenuDir",
                Name="!(loc.CliName)",
                Description="!(loc.CliDescription)",
                WorkingDirectory="PersonalFolder",
                Advertise="no",
            )
            sub(
                component,
                "Environment",
                Id="PathBin",
                Name="PATH",
                Value=f"[{directories[parent_key].get('Id')}]",
                Part="last",
                Action="set",
                System="yes",
                Permanent="no",
            )
        if relative.as_posix() == "docs/CHANGELOG.md":
            sub(
                file_element,
                "Shortcut",
                Id="ChangelogShortcut",
                Directory="ProgramMenuDir",
                Name="!(loc.ChangelogName)",
            )

    # The Start menu folder exists for the shortcuts and is removed by the uninstaller; its
    # component carries a registry value as key path because a directory has none of its own, in
    # the machine hive like the rest of the per-machine installation.
    menu = sub(package, "StandardDirectory", Id="ProgramMenuFolder")
    menu_dir = sub(menu, "Directory", Id="ProgramMenuDir", Name=PRODUCT_NAME)
    remove = sub(menu_dir, "Component", Id="Cmp_ProgramMenuDir", Guid=component_guid("ProgramMenuDir"), Feature="Main")
    sub(remove, "RemoveFolder", Id="RemoveProgramMenuDir", On="uninstall")
    sub(
        remove,
        "RegistryValue",
        Root="HKMU",
        Key=f"Software\\{MANUFACTURER}\\{PRODUCT_NAME}",
        Name="installed",
        Type="integer",
        Value="1",
        KeyPath="yes",
    )
    # The desktop folder must exist even on a machine without a desktop: Windows Installer only
    # resolves a directory id it knows.
    sub(package, "StandardDirectory", Id="DesktopFolder")
    # The working folder of the command line shortcut.
    sub(package, "StandardDirectory", Id="PersonalFolder")

    sub(package, "Feature", Id="Main", Title=PRODUCT_NAME, Level="1")

    # WiX rejects duplicate identifiers ("duplicate symbol") within each element kind: fail here
    # with the offending id rather than let the installer build discover it deep in the log.
    seen: set[tuple[str, str]] = set()
    for element in wix.iter():
        ident = element.get("Id")
        # The verb of a file type is named within its extension ("open" of each of them).
        if not ident or element.tag.endswith("}Verb"):
            continue
        key = (element.tag.rsplit("}", 1)[-1], ident)
        if key in seen:
            raise SystemExit(f"error: duplicate WiX identifier {ident!r} on {key[0]}")
        seen.add(key)

    ET.indent(wix, space="  ")
    target = staged / "AstroT.wxs"
    body = ET.tostring(wix, encoding="unicode")
    target.write_text('<?xml version="1.0" encoding="utf-8"?>\n' + body + "\n", encoding="utf-8")
    write_localizations(staged)
    print(f"Wrote {target.relative_to(ROOT) if target.is_relative_to(ROOT) else target} ({len(files)} files)")
    return target


# The file types of AstroT. Its own projects and scripts open with AstroT by a double click; the
# images and the scripts of the other suites only gain AstroT in "Open with", and the program the
# user chose for them stays the default.
OWN_TYPES = (
    ("AstroT.Project", "AstroT project", "astrotproj", "application/x-astrot-project"),
    ("AstroT.Script", "AstroT script", "atsf", "application/x-astrot-script"),
)
# Every format AstroT opens (`astrot_io`), the camera RAW files last.
IMAGE_TYPES = tuple(
    "fits fit fts fz xisf tif tiff png jpg jpeg webp bmp jxl pnm ppm pgm "
    "cr2 cr3 crw nef nrw arw dng orf ori rw2 raf pef ptx raw rwl mrw srw "
    "erf mef mos x3f 3fr fff kdc ari cap iiq srf sr2 dcr tfr nkd dcs".split()
)
OPEN_WITH = (("AstroT.Script", ("ssf",)), ("AstroT.Image", IMAGE_TYPES))


def associate_files(sub, component: ET.Element, exe_id: str) -> None:
    """The file associations, in the component of the executable: removed with it."""
    command = f'"[#{exe_id}]" "%1"'
    for prog_id, description, extension, mime in OWN_TYPES:
        prog = sub(component, "ProgId", Id=prog_id, Description=description, Icon=exe_id, IconIndex="0")
        ext = sub(prog, "Extension", Id=extension, ContentType=mime)
        sub(ext, "Verb", Id="open", TargetFile=exe_id, Argument='"%1"')
    # A ProgId of its own for the images, with its command, and the entries of "Open with".
    image = "Software\\Classes\\AstroT.Image"
    sub(component, "RegistryValue", Root="HKMU", Key=image, Type="string", Value="Astronomical image")
    sub(component, "RegistryValue", Root="HKMU", Key=image + "\\DefaultIcon", Type="string", Value=f"[#{exe_id}],0")
    sub(component, "RegistryValue", Root="HKMU", Key=image + "\\shell\\open\\command", Type="string", Value=command)
    for prog_id, extensions in OPEN_WITH:
        for extension in extensions:
            sub(
                component,
                "RegistryValue",
                Root="HKMU",
                Key=f"Software\\Classes\\.{extension}\\OpenWithProgids",
                Name=prog_id,
                Type="string",
                Value="",
            )
    # The entry of the program in the list of "Open with" and the types it declares.
    app = "Software\\Classes\\Applications\\astrot.exe"
    sub(component, "RegistryValue", Root="HKMU", Key=app, Name="FriendlyAppName", Type="string", Value=PRODUCT_NAME)
    sub(component, "RegistryValue", Root="HKMU", Key=app + "\\shell\\open\\command", Type="string", Value=command)
    for _, _, extension, _ in OWN_TYPES:
        sub(
            component,
            "RegistryValue",
            Root="HKMU",
            Key=app + "\\SupportedTypes",
            Name=f".{extension}",
            Type="string",
            Value="",
        )
    for _, extensions in OPEN_WITH:
        for extension in extensions:
            sub(
                component,
                "RegistryValue",
                Root="HKMU",
                Key=app + "\\SupportedTypes",
                Name=f".{extension}",
                Type="string",
                Value="",
            )


def _msi():
    """The functions of msi.dll the language transforms need (Windows only)."""
    import ctypes
    from ctypes import wintypes

    dll = ctypes.WinDLL("msi.dll")
    handle = wintypes.DWORD
    sigs = {
        "MsiOpenDatabaseW": (wintypes.LPCWSTR, ctypes.c_void_p, ctypes.POINTER(handle)),
        "MsiDatabaseGenerateTransformW": (handle, handle, wintypes.LPCWSTR, ctypes.c_int, ctypes.c_int),
        "MsiCreateTransformSummaryInfoW": (handle, handle, wintypes.LPCWSTR, ctypes.c_int, ctypes.c_int),
        "MsiDatabaseOpenViewW": (handle, wintypes.LPCWSTR, ctypes.POINTER(handle)),
        "MsiViewExecute": (handle, handle),
        "MsiViewModify": (handle, ctypes.c_int, handle),
        "MsiCreateRecord": (wintypes.UINT,),
        "MsiRecordSetStringW": (handle, wintypes.UINT, wintypes.LPCWSTR),
        "MsiRecordSetStreamW": (handle, wintypes.UINT, wintypes.LPCWSTR),
        "MsiGetSummaryInformationW": (handle, wintypes.LPCWSTR, wintypes.UINT, ctypes.POINTER(handle)),
        "MsiSummaryInfoGetPropertyW": (
            handle,
            wintypes.UINT,
            ctypes.POINTER(wintypes.UINT),
            ctypes.c_void_p,
            ctypes.c_void_p,
            wintypes.LPWSTR,
            ctypes.POINTER(wintypes.DWORD),
        ),
        "MsiSummaryInfoSetPropertyW": (
            handle,
            wintypes.UINT,
            wintypes.UINT,
            ctypes.c_int,
            ctypes.c_void_p,
            wintypes.LPCWSTR,
        ),
        "MsiSummaryInfoPersist": (handle,),
        "MsiDatabaseCommit": (handle,),
        "MsiCloseHandle": (handle,),
    }
    for name, args in sigs.items():
        getattr(dll, name).argtypes = args
    dll.MsiCreateRecord.restype = handle
    return dll, handle


def embed_languages(base: Path, translated: dict[int, Path], work: Path) -> None:
    """Embed every translated package in the base one as a language transform, a sub-storage
    named by its language id, and list the languages in the summary information: Windows
    Installer then applies the transform of the language of the user by itself."""
    import ctypes
    from ctypes import wintypes

    dll, handle = _msi()

    def check(code: int, what: str) -> None:
        if code != 0:
            raise SystemExit(f"error: {what} failed with {code}")

    def open_db(path: Path, mode: int) -> int:
        h = handle()
        check(dll.MsiOpenDatabaseW(str(path), ctypes.c_void_p(mode), ctypes.byref(h)), f"opening {path.name}")
        return h.value

    reference = open_db(base, 0)  # read only
    transforms: dict[int, Path] = {}
    try:
        for lcid, msi in translated.items():
            other = open_db(msi, 0)
            mst = work / f"{lcid}.mst"
            try:
                check(dll.MsiDatabaseGenerateTransformW(other, reference, str(mst), 0, 0), f"the transform {lcid}")
                # No error condition and no validation: the transform applies to this package
                # whatever its language, which is the point of it.
                check(dll.MsiCreateTransformSummaryInfoW(other, reference, str(mst), 0, 0), f"the summary of {lcid}")
            finally:
                dll.MsiCloseHandle(other)
            transforms[lcid] = mst
    finally:
        dll.MsiCloseHandle(reference)

    db = open_db(base, 2)  # direct
    try:
        view = handle()
        check(
            dll.MsiDatabaseOpenViewW(db, "SELECT `Name`,`Data` FROM `_Storages`", ctypes.byref(view)),
            "the storages view",
        )
        check(dll.MsiViewExecute(view, 0), "the storages view")
        for lcid, mst in transforms.items():
            record = dll.MsiCreateRecord(2)
            check(dll.MsiRecordSetStringW(record, 1, str(lcid)), "a storage name")
            check(dll.MsiRecordSetStreamW(record, 2, str(mst)), "a storage stream")
            check(dll.MsiViewModify(view, 3, record), f"embedding {lcid}")  # MSIMODIFY_ASSIGN
            dll.MsiCloseHandle(record)
        dll.MsiCloseHandle(view)
        summary = handle()
        check(dll.MsiGetSummaryInformationW(db, None, 1, ctypes.byref(summary)), "the summary information")
        kind = wintypes.UINT()
        size = wintypes.DWORD(256)
        buffer = ctypes.create_unicode_buffer(256)
        check(
            dll.MsiSummaryInfoGetPropertyW(summary, 7, ctypes.byref(kind), None, None, buffer, ctypes.byref(size)),
            "the template",
        )
        platform = buffer.value.split(";", 1)[0]
        languages = ",".join(str(lcid) for _, lcid in CULTURES)
        check(
            dll.MsiSummaryInfoSetPropertyW(summary, 7, 30, 0, None, f"{platform};{languages}"), "the template"
        )  # VT_LPSTR
        check(dll.MsiSummaryInfoPersist(summary), "the summary information")
        dll.MsiCloseHandle(summary)
        check(dll.MsiDatabaseCommit(db), "the package")
    finally:
        dll.MsiCloseHandle(db)


def build(wix: str, target: str, staged: Path, output: Path) -> None:
    """Build the package of every culture from the stage and merge them into one MSI: the first
    culture is the package, the others its embedded language transforms."""
    import tempfile

    arch = "arm64" if target == "aarch64-pc-windows-msvc" else "x64"
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        built: dict[str, Path] = {}
        for culture, _ in CULTURES:
            msi = work / f"AstroT.{culture}.msi"
            # WiX resolves File/@Source and the WixVariable paths against the working directory:
            # the build runs from the stage, where the .wxs and the payload sit.
            subprocess.run(
                [
                    wix,
                    "build",
                    "-ext",
                    WIX_UI_EXTENSION,
                    "-culture",
                    culture,
                    "-loc",
                    localization(culture),
                    "-arch",
                    arch,
                    "-o",
                    str(msi),
                    "AstroT.wxs",
                ],
                cwd=staged,
                check=True,
            )
            built[culture] = msi
        base = built[CULTURES[0][0]]
        embed_languages(base, {lcid: built[culture] for culture, lcid in CULTURES[1:]}, work)
        shutil.copy2(base, output)
    print(f"Wrote {output} ({', '.join(c for c, _ in CULTURES)})")


# The file at the top of the portable package: the update check of AstroT reads it to replace a
# portable copy with the portable package (never with the MSI).
PORTABLE_MARKER = "AstroT.portable"
PORTABLE_TEXT = (
    "This folder is the portable AstroT: it runs from here, from any folder or drive, without an\r\n"
    "installation. Start astrot.exe. The settings, the downloaded models and the logs are kept in the\r\n"
    "folders of the user, as with the installed AstroT.\r\n"
)


def portable_zip(staged: Path, output: Path) -> None:
    """The portable package: the files the MSI installs, in one `AstroT` folder with the programs at
    its top (the data, the Python runtime and the scripts are found next to the executable), and
    the marker of a portable copy. The WiX sources of the stage stay out."""
    import zipfile

    output.parent.mkdir(parents=True, exist_ok=True)
    partial = output.with_name(output.name + ".part")
    with zipfile.ZipFile(partial, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for path in sorted(staged.rglob("*")):
            relative = path.relative_to(staged)
            if not path.is_file() or (len(relative.parts) == 1 and path.suffix in (".wxs", ".wxl")):
                continue
            inside = Path(*relative.parts[1:]) if relative.parts[0] == "bin" else relative
            archive.write(path, f"AstroT/{inside.as_posix()}")
        archive.writestr(f"AstroT/{PORTABLE_MARKER}", PORTABLE_TEXT)
    partial.replace(output)
    print(f"Wrote {output}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--target", default="x86_64-pc-windows-msvc")
    parser.add_argument("--stage-only", action="store_true")
    parser.add_argument("--check", action="store_true", help="validate the .wxs with `wix build` without packaging")
    parser.add_argument("--wix", default="wix", help="the wix executable")
    parser.add_argument("--build", type=Path, help="build the multilingual MSI at this path")
    parser.add_argument("--portable", type=Path, help="write the portable zip at this path")
    args = parser.parse_args()
    staged = stage(args.version, args.target)
    if args.stage_only:
        return 0
    source = author(args.version, args.target, staged)
    if args.check:
        # A syntax-only compile: `wix build` writes the MSI, so the check discards it. On Windows it
        # is the full authoring validation; on Linux the WiX bug WIX0389 rejects every Directory/@Name
        # and the linked-msi bind step cannot run (no msi.dll), which is expected there.
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "check.msi"
            # WiX resolves File/@Source and the WixVariable file paths against the working
            # directory, so the build runs from the stage (where the .wxs and the payload sit):
            # "bin/..." and "../../generated/..." then resolve to the staged files and the repo.
            result = subprocess.run(
                [
                    args.wix,
                    "build",
                    "-ext",
                    WIX_UI_EXTENSION,
                    "-culture",
                    CULTURES[0][0],
                    "-loc",
                    localization(CULTURES[0][0]),
                    "-arch",
                    "arm64" if args.target == "aarch64-pc-windows-msvc" else "x64",
                    "-o",
                    str(output),
                    source.name,
                ],
                cwd=staged,
                text=True,
                capture_output=True,
            )
            errors = [
                line
                for line in (result.stdout + result.stderr).splitlines()
                if line.startswith(source.name) or " : error " in line
            ]
            # WIX0389 is the open upstream bug of WiX on Linux (a fake C:\ root resolving Directory/@Name
            # against the working directory); every other error is an authoring problem.
            real = [line for line in errors if "WIX0389" not in line and "WIX0000" not in line]
            for line in real:
                print(line, file=sys.stderr)
            if real:
                print(f"error: {len(real)} authoring error(s) in {source.name}", file=sys.stderr)
                return 1
            print(f"WiX authoring OK: {source.name}")
    if args.build:
        build(args.wix, args.target, staged, args.build.resolve())
    if args.portable:
        portable_zip(staged, args.portable.resolve())
    return 0


if __name__ == "__main__":
    sys.exit(main())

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
# Prominent Notice of Modification and Original Copyright
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------
"""Check that the distributed binaries run on every machine of their system.

    python packaging/scripts/check_binaries.py windows target/x86_64-pc-windows-msvc/dist
    python packaging/scripts/check_binaries.py windows target/aarch64-pc-windows-msvc/dist
    python packaging/scripts/check_binaries.py linux   target/x86_64-unknown-linux-gnu/dist --max-glibc 2.31
    python packaging/scripts/check_binaries.py macos   target/aarch64-apple-darwin/dist --arch arm64 --min-macos 11.0

Windows: the executables import no Visual C++ runtime and no universal CRT DLL (the C runtime is
linked statically), only libraries every Windows 10 and 11 installation carries.
Linux: the executables need no glibc symbol newer than --max-glibc, and every library they link is
part of a desktop installation.
macOS: the executables link only the libraries and frameworks of the system, carry the expected
architecture, and run on --min-macos.

The script exits with status 1 and names the problem when a check fails. Only the Python standard
library is used.
"""

from __future__ import annotations

import argparse
import re
import struct
import subprocess
import sys
from pathlib import Path

BINARIES = ("astrot", "astrot-cli")

# DLLs that must not be imported: they are part of the Visual C++ Redistributable, not of Windows.
# The Universal C Runtime (ucrtbase.dll and its api-ms-win-crt-* forwarders) is part of Windows 10
# and 11 and is intentionally linked dynamically via the hybrid CRT in .cargo/config.toml.
WINDOWS_FORBIDDEN = re.compile(r"^(vcruntime\d+(_\d+)?|msvcp\d+(_\w+)?|concrt\d+|vcomp\d+)\.dll$", re.I)

# Libraries a Linux desktop provides; anything else must not be linked by the executables.
LINUX_ALLOWED = re.compile(
    r"^(libc|libm|libdl|libpthread|librt|libgcc_s|ld-linux(-x86-64|-aarch64)?|libutil"
    r"|libwayland-client|libwayland-egl|libxkbcommon|libX11|libX11-xcb|libxcb|libGL|libEGL)\.so(\.\d+)*$"
)


def fail(message: str) -> None:
    print(f"error: {message}")
    sys.exit(1)


# The PE machine of each Windows architecture the release builds.
PE_MACHINES = {"x86_64": (0x8664, "x86-64"), "aarch64": (0xAA64, "ARM64")}


def pe_imports(path: Path, arch: str) -> list[str]:
    """The DLL names of the import directory of a PE32+ executable of `arch`."""
    data = path.read_bytes()
    if data[:2] != b"MZ":
        fail(f"{path} is not a Windows executable")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        fail(f"{path} has no PE header")
    machine, sections = struct.unpack_from("<HH", data, pe + 4)
    want, label = PE_MACHINES[arch]
    if machine != want:
        fail(f"{path} is not an {label} executable (machine {machine:#x})")
    opt_size = struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    if struct.unpack_from("<H", data, opt)[0] != 0x20B:
        fail(f"{path} is not a PE32+ executable")
    import_rva = struct.unpack_from("<I", data, opt + 112 + 8)[0]
    table = []
    for i in range(sections):
        s = opt + opt_size + i * 40
        vsize, vaddr, rsize, raddr = struct.unpack_from("<IIII", data, s + 8)
        table.append((vaddr, max(vsize, rsize), raddr))

    def offset(rva: int) -> int:
        for vaddr, size, raddr in table:
            if vaddr <= rva < vaddr + size:
                return rva - vaddr + raddr
        fail(f"{path}: the address {rva:#x} is outside every section")
        return 0

    names = []
    at = offset(import_rva)
    while True:
        name_rva = struct.unpack_from("<I", data, at + 12)[0]
        if name_rva == 0:
            break
        start = offset(name_rva)
        names.append(data[start : data.index(b"\0", start)].decode("ascii"))
        at += 20
    return names


def check_windows(folder: Path) -> None:
    # The architecture is the one of the triple of the folder, target/<triple>/dist; the dist folder
    # of the host (target/dist) is x86-64.
    arch = "aarch64" if folder.resolve().parent.name.startswith("aarch64-") else "x86_64"
    for name in BINARIES:
        exe = folder / f"{name}.exe"
        if not exe.is_file():
            fail(f"{exe} is missing")
        imports = pe_imports(exe, arch)
        bad = [d for d in imports if WINDOWS_FORBIDDEN.match(d)]
        if bad:
            fail(f"{exe.name} imports {', '.join(bad)}: build with the static C runtime (.cargo/config.toml)")
        print(f"{exe.name}: {PE_MACHINES[arch][1]}, {len(imports)} system DLLs, static C runtime ({', '.join(sorted(d.lower() for d in imports))})")


def tool(*args: str) -> str:
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def version_tuple(v: str) -> tuple[int, ...]:
    return tuple(int(x) for x in v.split("."))


def check_linux(folder: Path, max_glibc: str) -> None:
    for name in BINARIES:
        exe = folder / name
        if not exe.is_file():
            fail(f"{exe} is missing")
        needed = re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", tool("readelf", "-d", str(exe)))
        bad = [lib for lib in needed if not LINUX_ALLOWED.match(lib)]
        if bad:
            fail(f"{name} links {', '.join(bad)}, which a desktop installation may not have")
        versions = set(re.findall(r"GLIBC_(\d+(?:\.\d+)+)", tool("objdump", "-T", str(exe))))
        newest = max(versions, key=version_tuple) if versions else "0"
        if version_tuple(newest) > version_tuple(max_glibc):
            fail(f"{name} needs glibc {newest}, newer than the {max_glibc} the packages promise")
        print(f"{name}: links {', '.join(needed)}; newest glibc symbol {newest} (limit {max_glibc})")


def check_macos(folder: Path, arch: str, min_macos: str) -> None:
    for name in BINARIES:
        exe = folder / name
        if not exe.is_file():
            fail(f"{exe} is missing")
        archs = tool("lipo", "-archs", str(exe)).split()
        if arch not in archs:
            fail(f"{name} carries {archs}, not {arch}")
        libs = [line.split()[0] for line in tool("otool", "-L", str(exe)).splitlines()[1:] if line.strip()]
        bad = [lib for lib in libs if not lib.startswith(("/usr/lib/", "/System/Library/"))]
        if bad:
            fail(f"{name} links {', '.join(bad)}, which is not part of macOS")
        minos = re.findall(r"minos (\d+(?:\.\d+)*)", tool("otool", "-l", str(exe)))
        if not minos or version_tuple(minos[0]) > version_tuple(min_macos):
            fail(f"{name} requires macOS {minos[0] if minos else 'unknown'}, the packages promise {min_macos}")
        print(f"{name}: {', '.join(archs)}, macOS {minos[0]} or newer, {len(libs)} system libraries")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("system", choices=["windows", "linux", "macos"])
    parser.add_argument("folder", type=Path)
    parser.add_argument("--max-glibc", default="2.31")
    parser.add_argument("--arch", default="arm64")
    parser.add_argument("--min-macos", default="11.0")
    args = parser.parse_args()
    if args.folder.name != "dist":
        fail(f"{args.folder} is not a dist profile folder: the packages carry only `cargo build --profile dist` binaries")
    if args.system == "windows":
        check_windows(args.folder)
    elif args.system == "linux":
        check_linux(args.folder, args.max_glibc)
    else:
        check_macos(args.folder, args.arch, args.min_macos)
    print("binaries OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())

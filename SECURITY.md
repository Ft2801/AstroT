# Security policy

AstroT reads files written by other programs, downloads catalogues and models, and launches the
external tools the user installs. Each of those is a boundary where a malformed input matters, so
this document says which versions receive fixes and how to report a problem.

## Supported versions

| Version            | Supported |
| ------------------ | --------- |
| The latest release | Yes       |
| Any earlier one    | No        |

Security fixes come in a new release: update to the latest one to receive them.

## Reporting a vulnerability

Do not open a public issue for a security problem.

- Use the private advisory form of the repository: **Security -> Advisories -> Report a
  vulnerability**.
- Include the version (`astrot --version`), the platform, the smallest input that reproduces the
  problem, and what an attacker gains.

You will receive an acknowledgement within seven days. A confirmed problem is fixed in a patch
release and credited in the advisory; when the input is a file, a regression test that opens the
smallest reproducing sample joins the suite of the reader, so that the problem cannot come back.

## What the suite does with untrusted input

- **File readers** are written against the specifications and are tested on truncated and hostile
  input: a FITS, XISF, TIFF, SER or ZIP file that lies about its sizes returns an error, it does not
  panic and it does not allocate memory proportional to a length field before reading the bytes.
- **Saving** writes a new file beside the old one and puts it in its place only when it is complete:
  an error or a power cut in the middle leaves the previous file as it was.
- **Model downloads** are checked against the size and the SHA-256 pinned in
  `crates/astrot-net/src/models.rs`. A payload that does not match is deleted. A model is data, not
  program code: inference runs in the Python runtime of AstroT, or in the optional external program
  the user installed for that tool.
- **The AI components** that the Windows installer and the macOS disk image leave out are taken from
  the portable package of an AstroT release, and only after it matches the release's
  `SHA256SUMS.txt`. The ones already installed are replaced only when the new ones work.
- **External tools** (the AI runners, the plate solvers) are launched directly with a command line
  built from validated parameters, so a file name cannot become a command. The one exception is
  astrometry.net on Windows, which needs the `bash` of its own installation: the paths in its script
  are quoted. The `pyscript` command runs the script the user names, with the user's rights.
- **Network access** is limited to the servers the command names: the TAP endpoints, the HiPS
  servers, the data and model mirrors. No telemetry is sent, and `offline` disables every request.

## Scope

In scope: memory safety, denial of service on a documented file format, path traversal, command
injection, a download that is accepted although it does not match its checksum.

Out of scope: the behaviour of the third-party programs the suite launches, the licences of the
model files (a legal matter, see `docs/models.md`), and a file that is valid per specification but
produces a poor image.

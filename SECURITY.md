# Security policy

AstroT reads files written by other programs, downloads catalogues and models, and launches the
external tools the user installs. Each of those is a boundary where a malformed input matters, so
this document says which versions receive fixes and how to report a problem.

## Supported versions

| Version | Supported |
| ------- | --------- |
| 1.0.x   | Yes       |
| < 1.0   | No        |

Only the latest patch release of the current minor version receives security fixes.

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
- **Archive extraction** of the model installer rejects absolute paths, `..` components and
  symlinks: nothing is written outside the models directory.
- **Model downloads** are checked against the size and the SHA-256 pinned in
  `crates/astrot-net/src/models.rs`. A payload that does not match is deleted. A model is data, not
  program code: inference runs in the bundled Python runtime, or in the optional external program
  the user installed for that tool.
- **External tools** (the AI runners, the planetary stacker) are launched directly with a command
  line built from validated parameters, never through a shell, so a file name cannot become a
  command.
- **Network access** is limited to the servers the command names: the TAP endpoints, the HiPS
  servers, the data and model mirrors. No telemetry is sent, and `offline` disables every request.

## Scope

In scope: memory safety, denial of service on a documented file format, path traversal, command
injection, a download that is accepted although it does not match its checksum.

Out of scope: the behaviour of the third-party programs the suite launches, the licences of the
model files (a legal matter, see `docs/models.md`), and a file that is valid per specification but
produces a poor image.
